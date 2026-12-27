//! A small blocking client for engines that speak UCI, such as Stockfish.

use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::{Error, Result};

/// A score from the point of view of the side to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Score {
    Cp(i32),
    /// Positive: we mate in this many moves. Zero or negative: we get mated.
    Mate(i32),
}

impl Score {
    /// The same score seen by the other player.
    pub fn flipped(self) -> Score {
        match self {
            Score::Cp(cp) => Score::Cp(-cp),
            // "Mated now" becomes "we have mated".
            Score::Mate(n) => Score::Mate(-n),
        }
    }

    /// Expected result from 0 (lost) to 1 (won), using Lichess's published curve.
    pub fn winning_chance(self) -> f64 {
        match self {
            Score::Cp(cp) => 1.0 / (1.0 + (-0.003_682_08 * f64::from(cp)).exp()),
            Score::Mate(n) if n > 0 => 1.0,
            Score::Mate(_) => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub score: Score,
    /// Best line in UCI notation, best move first. Empty if the game is over.
    pub pv: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineInfo {
    pub name: String,
    pub path: String,
    /// The range accepted by `UCI_Elo`, if the engine can limit its strength.
    pub elo_range: Option<(u32, u32)>,
}

/// A game so far, in the form engines want it. Sending the moves, not just the
/// final position, lets the engine see draws by repetition coming.
#[derive(Debug, Clone)]
pub struct Line {
    pub start_fen: String,
    pub moves: Vec<String>,
}

pub struct UciEngine {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    info: EngineInfo,
    elo: Option<u32>,
}

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

impl UciEngine {
    pub fn start(path: &Path) -> Result<UciEngine> {
        let mut command = Command::new(path);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|e| Error::Engine(format!("Couldn't start {}: {e}.", path.display())))?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let (tx, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout)
                .lines()
                .map_while(std::io::Result::ok)
            {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });

        let mut engine = UciEngine {
            child,
            stdin,
            lines,
            info: EngineInfo {
                name: "UCI engine".into(),
                path: path.display().to_string(),
                elo_range: None,
            },
            elo: None,
        };
        engine.send("uci")?;
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        loop {
            let line = engine.read(deadline)?;
            if let Some(name) = line.strip_prefix("id name ") {
                engine.info.name = name.trim().to_owned();
            } else if line.starts_with("option name UCI_Elo ") {
                engine.info.elo_range = number_after(&line, "min").zip(number_after(&line, "max"));
            } else if line.trim() == "uciok" {
                break;
            }
        }
        let threads = thread::available_parallelism().map_or(1, |n| (n.get() / 4).clamp(1, 4));
        engine.send(&format!("setoption name Threads value {threads}"))?;
        engine.send("setoption name Hash value 128")?;
        engine.sync()?;
        Ok(engine)
    }

    pub fn info(&self) -> &EngineInfo {
        &self.info
    }

    /// Searches the final position of `line`. `elo` limits playing strength;
    /// `None` means full strength.
    ///
    /// The caller must only pass legal positions that aren't over: engines are
    /// allowed to crash on anything else, and Stockfish does.
    pub fn search(&mut self, line: &Line, time: Duration, elo: Option<u32>) -> Result<Analysis> {
        let elo = elo
            .zip(self.info.elo_range)
            .map(|(elo, (min, max))| elo.clamp(min, max));
        if elo != self.elo {
            self.send(&format!(
                "setoption name UCI_LimitStrength value {}",
                elo.is_some()
            ))?;
            if let Some(elo) = elo {
                self.send(&format!("setoption name UCI_Elo value {elo}"))?;
            }
            self.elo = elo;
        }
        let mut position = format!("position fen {}", line.start_fen);
        if !line.moves.is_empty() {
            position.push_str(" moves ");
            position.push_str(&line.moves.join(" "));
        }
        self.send(&position)?;
        self.sync()?;
        self.send(&format!("go movetime {}", time.as_millis()))?;

        let deadline = Instant::now() + time + Duration::from_secs(10);
        let mut best: Option<Analysis> = None;
        loop {
            let text = self.read(deadline)?;
            if let Some(rest) = text.strip_prefix("bestmove ") {
                let played = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let mut analysis = best.ok_or_else(|| {
                    Error::Engine("The engine moved without giving a score.".into())
                })?;
                // With limited strength, the move played is often not the top line.
                if analysis.pv.first() != Some(&played) {
                    analysis.pv = vec![played];
                }
                return Ok(analysis);
            }
            if let Some(analysis) = parse_info(&text) {
                best = Some(analysis);
            }
        }
    }

    fn sync(&mut self) -> Result<()> {
        self.send("isready")?;
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        while self.read(deadline)?.trim() != "readyok" {}
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<()> {
        writeln!(self.stdin, "{command}")
            .and_then(|()| self.stdin.flush())
            .map_err(|_| Error::Engine("The chess engine stopped unexpectedly.".into()))
    }

    fn read(&self, deadline: Instant) -> Result<String> {
        let wait = deadline.saturating_duration_since(Instant::now());
        self.lines.recv_timeout(wait).map_err(|e| {
            Error::Engine(match e {
                RecvTimeoutError::Timeout => "The chess engine didn't respond in time.".into(),
                RecvTimeoutError::Disconnected => {
                    "The chess engine stopped unexpectedly, or isn't a UCI engine.".into()
                }
            })
        })
    }
}

impl Drop for UciEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn number_after(line: &str, key: &str) -> Option<u32> {
    let mut words = line.split_whitespace();
    words.find(|w| *w == key)?;
    words.next()?.parse().ok()
}

/// Reads an `info` line. Bounds are skipped because they aren't real scores.
fn parse_info(line: &str) -> Option<Analysis> {
    if !line.starts_with("info ") || line.contains(" lowerbound") || line.contains(" upperbound") {
        return None;
    }
    let mut words = line.split_whitespace();
    words.find(|w| *w == "score")?;
    let kind = words.next()?;
    let value: i32 = words.next()?.parse().ok()?;
    let score = match kind {
        "cp" => Score::Cp(value),
        "mate" => Score::Mate(value),
        _ => return None,
    };
    words.find(|w| *w == "pv")?;
    let pv: Vec<String> = words.map(str::to_owned).collect();
    (!pv.is_empty()).then_some(Analysis { score, pv })
}

/// Looks for Stockfish in `$CHESS_TRAINER_ENGINE`, on `PATH`, and in a few usual places.
pub fn find_engine() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CHESS_TRAINER_ENGINE").map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let exe = format!("stockfish{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    // Desktop launchers often start apps without the shell's PATH.
    if let Some(home) = std::env::home_dir() {
        dirs.push(home.join(".local/bin"));
    }
    dirs.extend(
        [
            "/usr/local/bin",
            "/usr/bin",
            "/usr/games",
            "/opt/homebrew/bin",
        ]
        .map(PathBuf::from),
    );
    dirs.into_iter()
        .map(|dir| dir.join(&exe))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_scores_and_skips_bounds() {
        let a = parse_info("info depth 9 score mate -3 nodes 5 pv e1e2 e7e8").unwrap();
        assert_eq!(a.score, Score::Mate(-3));
        assert_eq!(a.pv, ["e1e2", "e7e8"]);
        assert!(parse_info("info depth 9 score cp 184 upperbound nodes 5 pv e1e2").is_none());
        assert!(parse_info("info string pv score").is_none());
    }

    #[test]
    fn winning_chances_are_symmetric() {
        let up = Score::Cp(250);
        assert!((up.winning_chance() + up.flipped().winning_chance() - 1.0).abs() < 1e-9);
        // Being checkmated is a loss for us and a win for them.
        assert_eq!(Score::Mate(0).winning_chance(), 0.0);
    }

    #[test]
    fn reads_the_elo_range() {
        let line = "option name UCI_Elo type spin default 1320 min 1320 max 3190";
        assert_eq!(
            number_after(line, "min").zip(number_after(line, "max")),
            Some((1320, 3190))
        );
    }
}
