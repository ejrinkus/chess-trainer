//! The app's single entry point: owns the scenarios, the game and the engines.
//!
//! Engine calls take a while, so no lock on the game is held during a search. A
//! result is thrown away if the game has changed in the meantime.

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};

use crate::{
    Error, Result, coach,
    coach::{Hint, MoveReview, Summary},
    engine::{Analysis, EngineInfo, Line, Score, UciEngine, find_engine},
    invalid,
    scenario::{Catalog, Endgame, Kind, Scenario, Side, StartPosition},
    session::{GameView, OpeningState, Session, Training},
    setup,
    setup::SetupCheck,
};

const ANALYSIS_TIME: Duration = Duration::from_millis(400);
const OPPONENT_TIME: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Serialize)]
pub struct ScenarioView {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub plan: Vec<String>,
    pub student: Side,
    #[serde(flatten)]
    pub kind: KindView,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum KindView {
    Endgame { positions: Vec<StartPosition> },
    Opener { lines: Vec<LineView> },
}

#[derive(Debug, Clone, Serialize)]
pub struct LineView {
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupView {
    pub title: String,
    pub summary: String,
    pub scenarios: Vec<ScenarioView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogView {
    pub groups: Vec<GroupView>,
    pub problems: Vec<String>,
    /// Where the user can put scenario files of their own.
    pub user_dir: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TrainingOptions {
    /// Endgames: the starting position, if customized.
    pub fen: Option<String>,
    /// Openers: which side to play, if not the usual one.
    pub side: Option<Side>,
    /// Openers: practice only this line.
    pub line: Option<usize>,
    /// Opponent strength; full strength if missing.
    pub elo: Option<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    theme: Theme,
    text_size: TextSize,
    window_size: Option<(i32, i32)>,
    engine_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the desktop's light or dark setting.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextSize {
    #[default]
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl TextSize {
    /// How much to enlarge the interface.
    pub fn zoom(self) -> f64 {
        match self {
            TextSize::Small => 1.0,
            TextSize::Medium => 1.15,
            TextSize::Large => 1.3,
            TextSize::ExtraLarge => 1.5,
        }
    }
}

/// The settings shown on the Settings screen.
#[derive(Debug, Clone, Serialize)]
pub struct SettingsView {
    pub theme: Theme,
    pub text_size: TextSize,
}

/// An engine process that is started on first use and restarted after a failure.
#[derive(Default)]
struct EngineSlot(Mutex<Option<UciEngine>>);

pub struct Trainer {
    catalog: Catalog,
    session: Mutex<Option<Session>>,
    epochs: AtomicU64,
    /// Plays the opposition, possibly at limited strength.
    opponent: EngineSlot,
    /// Always at full strength, for feedback and hints.
    analyst: EngineSlot,
    settings: Mutex<Settings>,
    config_dir: Option<PathBuf>,
}

/// A panic elsewhere shouldn't lock the user out of their game.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl EngineSlot {
    fn with<T>(&self, path: &Path, f: impl FnOnce(&mut UciEngine) -> Result<T>) -> Result<T> {
        let mut slot = lock(&self.0);
        let engine = match &mut *slot {
            Some(engine) => engine,
            empty => empty.insert(UciEngine::start(path)?),
        };
        let result = f(engine);
        if result.is_err() {
            *slot = None;
        }
        result
    }
}

impl Trainer {
    /// `config_dir` holds settings and the user's own scenarios. It doesn't need to exist.
    pub fn new(config_dir: Option<PathBuf>) -> Trainer {
        let settings = config_dir
            .as_ref()
            .and_then(|dir| std::fs::read_to_string(dir.join("settings.toml")).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        Trainer {
            catalog: Catalog::load(config_dir.as_ref().map(|d| d.join("scenarios")).as_deref()),
            session: Mutex::new(None),
            epochs: AtomicU64::new(1),
            opponent: EngineSlot::default(),
            analyst: EngineSlot::default(),
            settings: Mutex::new(settings),
            config_dir,
        }
    }

    pub fn catalog(&self) -> CatalogView {
        let scenario = |s: &Scenario| ScenarioView {
            id: s.id.clone(),
            title: s.title.clone(),
            summary: s.summary.clone(),
            plan: s.plan.clone(),
            student: s.student(),
            kind: match &s.kind {
                Kind::Endgame(e) => KindView::Endgame {
                    positions: e.positions.clone(),
                },
                Kind::Opener(o) => KindView::Opener {
                    lines: o
                        .lines
                        .iter()
                        .map(|l| LineView {
                            name: l.name.clone(),
                            summary: l.summary.clone(),
                        })
                        .collect(),
                },
            },
        };
        CatalogView {
            groups: self
                .catalog
                .groups
                .iter()
                .map(|g| GroupView {
                    title: g.title.clone(),
                    summary: g.summary.clone(),
                    scenarios: g.scenarios.iter().map(|s| scenario(s)).collect(),
                })
                .collect(),
            problems: self.catalog.problems.clone(),
            user_dir: self
                .config_dir
                .as_ref()
                .map(|d| d.join("scenarios").display().to_string()),
        }
    }

    // --- Settings ---------------------------------------------------------

    pub fn settings(&self) -> SettingsView {
        let settings = lock(&self.settings);
        SettingsView {
            theme: settings.theme,
            text_size: settings.text_size,
        }
    }

    pub fn set_theme(&self, theme: Theme) -> Result<()> {
        self.change_settings(|s| s.theme = theme)
    }

    pub fn set_text_size(&self, size: TextSize) -> Result<()> {
        self.change_settings(|s| s.text_size = size)
    }

    /// Width and height of the window, if the app saved them here.
    pub fn window_size(&self) -> Option<(i32, i32)> {
        lock(&self.settings).window_size
    }

    pub fn set_window_size(&self, size: (i32, i32)) -> Result<()> {
        if self.window_size() == Some(size) {
            return Ok(());
        }
        self.change_settings(|s| s.window_size = Some(size))
    }

    /// Applies a change right away and saves it for the next launch.
    fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut settings = lock(&self.settings);
        change(&mut settings);
        let Some(dir) = &self.config_dir else {
            return Ok(());
        };
        let text = toml::to_string(&*settings).map_err(|e| invalid(e.to_string()))?;
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join("settings.toml"), text))
            .map_err(|e| {
                invalid(format!(
                    "The setting works for now, but couldn't be saved: {e}."
                ))
            })
    }

    // --- Engine -----------------------------------------------------------

    fn engine_path(&self) -> Result<PathBuf> {
        // iOS never lets an app start another program, and Android only if it's in the package.
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return Err(Error::NoEngineSupport);
        }
        let chosen = lock(&self.settings)
            .engine_path
            .clone()
            .filter(|p| p.is_file());
        chosen.or_else(find_engine).ok_or_else(|| {
            Error::Engine("Stockfish wasn't found. Install it, or choose where it is.".into())
        })
    }

    pub fn engine_info(&self) -> Result<EngineInfo> {
        self.analyst
            .with(&self.engine_path()?, |e| Ok(e.info().clone()))
    }

    /// Uses the engine at `path` from now on, after checking that it works.
    pub fn set_engine(&self, path: &str) -> Result<EngineInfo> {
        let path = PathBuf::from(path.trim());
        if !path.is_file() {
            return Err(invalid(format!("There's no file at {}.", path.display())));
        }
        let engine = UciEngine::start(&path)?;
        let info = engine.info().clone();
        *lock(&self.analyst.0) = Some(engine);
        *lock(&self.opponent.0) = None;
        self.change_settings(|s| s.engine_path = Some(path))?;
        Ok(info)
    }

    // --- Starting a game --------------------------------------------------

    fn next_epoch(&self) -> u64 {
        self.epochs.fetch_add(1, Ordering::Relaxed)
    }

    fn begin(&self, start: Chess, training: Option<Training>) -> GameView {
        let session = Session::new(self.next_epoch(), start, training);
        let view = session.view();
        *lock(&self.session) = Some(session);
        view
    }

    pub fn start_game(&self) -> GameView {
        self.begin(Chess::default(), None)
    }

    pub fn start_training(&self, id: &str, options: TrainingOptions) -> Result<GameView> {
        let scenario = self.scenario(id)?;
        let mut student = scenario.student().color();
        let start = match &scenario.kind {
            Kind::Endgame(endgame) => {
                let fen = options.fen.as_deref().unwrap_or(&endgame.positions[0].fen);
                if let Some(error) = setup::check_endgame(endgame, fen).error {
                    return Err(invalid(error));
                }
                setup::position(fen)?
            }
            Kind::Opener(opener) => {
                if options.line.is_some_and(|l| l >= opener.lines.len()) {
                    return Err(invalid("That opening line doesn't exist."));
                }
                student = options.side.map_or(student, Side::color);
                Chess::default()
            }
        };
        let training = Training {
            scenario,
            student,
            line: options.line,
            elo: options.elo,
        };
        Ok(self.begin(start, Some(training)))
    }

    fn scenario(&self, id: &str) -> Result<std::sync::Arc<Scenario>> {
        self.catalog
            .get(id)
            .ok_or_else(|| invalid(format!("There's no scenario called {id}.")))
    }

    fn with_endgame<T>(&self, id: &str, f: impl FnOnce(&Endgame) -> T) -> Result<T> {
        match &self.scenario(id)?.kind {
            Kind::Endgame(endgame) => Ok(f(endgame)),
            Kind::Opener(_) => Err(invalid("Only endgames have a custom starting position.")),
        }
    }

    pub fn check_setup(&self, id: &str, fen: &str) -> Result<SetupCheck> {
        self.with_endgame(id, |endgame| setup::check_endgame(endgame, fen))
    }

    /// A random starting position that the engine, if there is one, agrees is winning.
    pub fn random_setup(&self, id: &str) -> Result<String> {
        self.with_endgame(id, |endgame| {
            let path = self.engine_path();
            for _ in 0..20 {
                let fen = setup::random_endgame(endgame)?;
                let Ok(path) = &path else { return Ok(fen) };
                let line = Line {
                    start_fen: fen.clone(),
                    moves: vec![],
                };
                let time = Duration::from_millis(150);
                let analysis = self.analyst.with(path, |e| e.search(&line, time, None))?;
                // These endings are won or drawn, and draws score close to zero.
                if matches!(analysis.score, Score::Mate(1..) | Score::Cp(150..)) {
                    return Ok(fen);
                }
            }
            Err(invalid(
                "Couldn't find a winning position. Please try again.",
            ))
        })?
    }

    // --- Playing ----------------------------------------------------------

    fn read<T>(&self, f: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        f(lock(&self.session).as_ref().ok_or(Error::NoGame)?)
    }

    fn update(&self, f: impl FnOnce(&mut Session) -> Result<()>) -> Result<GameView> {
        let mut guard = lock(&self.session);
        let session = guard.as_mut().ok_or(Error::NoGame)?;
        f(session)?;
        Ok(session.view())
    }

    pub fn play(&self, uci: &str) -> Result<GameView> {
        self.update(|s| {
            if s.opponent_to_move() {
                return Err(invalid("It's your opponent's turn."));
            }
            s.play(uci)
        })
    }

    pub fn undo(&self) -> Result<GameView> {
        let epoch = self.next_epoch();
        self.update(|s| s.undo(epoch))
    }

    pub fn continue_after_opening(&self) -> Result<GameView> {
        self.update(|s| {
            s.continue_after_opening();
            Ok(())
        })
    }

    pub fn play_opponent(&self) -> Result<GameView> {
        let (epoch, ply, line, elo, book) = self.read(|s| {
            let training = s.training.as_ref().filter(|_| s.opponent_to_move());
            let training = training.ok_or_else(|| invalid("It's your turn."))?;
            let book = match (s.opening_state(), s.opener()) {
                (Some(OpeningState::InBook), Some((opener, t))) => {
                    let moves = opener.book.moves(s.position(), t.line);
                    fastrand::choice(moves).map(|m| m.uci.clone())
                }
                _ => None,
            };
            Ok((s.epoch, s.len(), s.line_to(s.len()), training.elo, book))
        })?;
        let uci = match book {
            Some(uci) => uci,
            None => {
                let path = self.engine_path()?;
                let found = self
                    .opponent
                    .with(&path, |e| e.search(&line, OPPONENT_TIME, elo))?;
                found.pv.into_iter().next().ok_or(Error::Stale)?
            }
        };
        self.update(|s| {
            if s.epoch != epoch || s.len() != ply {
                return Err(Error::Stale);
            }
            s.play(&uci)
        })
    }

    // --- Coaching ---------------------------------------------------------

    /// Engine analysis after `ply` moves, from the cache if possible.
    fn analyse(&self, epoch: u64, ply: usize) -> Result<Analysis> {
        let current = |s: &Session| {
            if s.epoch == epoch && ply <= s.len() {
                Ok(())
            } else {
                Err(Error::Stale)
            }
        };
        let line = self.read(|s| {
            current(s)?;
            if let Some(known) = s.analysis(ply) {
                return Ok(Err(known.clone()));
            }
            if ply == s.len()
                && let Some(ending) = s.ending()
            {
                let mated = ending == crate::session::Ending::Checkmate;
                let score = if mated { Score::Mate(0) } else { Score::Cp(0) };
                return Ok(Err(Analysis { score, pv: vec![] }));
            }
            Ok(Ok(s.line_to(ply)))
        })?;
        let line = match line {
            Ok(line) => line,
            Err(known) => return Ok(known),
        };
        let path = self.engine_path()?;
        let analysis = self
            .analyst
            .with(&path, |e| e.search(&line, ANALYSIS_TIME, None))?;
        self.update(|s| {
            current(s)?;
            s.store_analysis(ply, analysis.clone());
            Ok(())
        })?;
        Ok(analysis)
    }

    /// Reviews one of the student's moves.
    pub fn review(&self, epoch: u64, ply: usize) -> Result<MoveReview> {
        let book = self.read(|s| {
            if s.epoch != epoch || ply >= s.len() {
                return Err(Error::Stale);
            }
            if s.student() != Some(s.history()[ply].by) {
                return Err(invalid("Only your own moves are reviewed."));
            }
            Ok(coach::review_book_move(s, ply))
        })?;
        if let Some(review) = book {
            return Ok(review);
        }
        let before = self.analyse(epoch, ply)?;
        let after = self.analyse(epoch, ply + 1)?;
        self.read(|s| {
            if s.epoch != epoch {
                return Err(Error::Stale);
            }
            coach::review_move(s, ply, &before, &after).ok_or(Error::Stale)
        })
    }

    pub fn hint(&self) -> Result<Hint> {
        let (epoch, ply, book) = self.read(|s| {
            let student = s
                .student()
                .ok_or_else(|| invalid("Hints are only for training."))?;
            if s.position().turn() != student || s.ending().is_some() {
                return Err(invalid("Hints are available when it's your turn."));
            }
            Ok((s.epoch, s.len(), coach::book_hint(s)))
        })?;
        if let Some(hint) = book {
            return Ok(hint);
        }
        let analysis = self.analyse(epoch, ply)?;
        self.read(|s| {
            if s.epoch != epoch || s.len() != ply {
                return Err(Error::Stale);
            }
            coach::engine_hint(s, &analysis).ok_or(Error::Stale)
        })
    }

    /// Reviews everything the student has played so far.
    pub fn summary(&self) -> Result<Summary> {
        let (epoch, student, plies, end) = self.read(|s| {
            let student = s
                .student()
                .ok_or_else(|| invalid("Feedback is only for training."))?;
            let plies: Vec<usize> = (0..s.len())
                .filter(|&i| s.history()[i].by == student)
                .collect();
            if plies.is_empty() {
                return Err(invalid("Play a move first, then ask for feedback."));
            }
            Ok((s.epoch, student, plies, s.len()))
        })?;
        let reviews = plies
            .into_iter()
            .map(|ply| self.review(epoch, ply))
            .collect::<Result<Vec<_>>>()?;
        let score = self.analyse(epoch, end)?.score;
        self.read(|s| {
            if s.epoch != epoch {
                return Err(Error::Stale);
            }
            let to_move: Color = s.position_at(end).turn();
            let score = if to_move == student {
                score
            } else {
                score.flipped()
            };
            coach::summarize(s, &reviews, Some(score)).ok_or(Error::Stale)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn released_settings_file_lists_the_defaults() {
        let released = include_str!("../../../tools/release/settings.toml");
        let defaults = toml::to_string(&Settings::default()).unwrap();
        assert_eq!(
            released.parse::<toml::Table>().unwrap(),
            defaults.parse::<toml::Table>().unwrap()
        );
    }
}
