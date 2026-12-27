//! One game on the board: its moves, takebacks, result and opening-book progress.

use std::{collections::BTreeMap, sync::Arc};

use serde::Serialize;
use shakmaty::{Chess, Color, Position, san::SanPlus, uci::UciMove};

use crate::{
    Result,
    engine::{Analysis, Line},
    invalid,
    scenario::{Kind, Opener, Scenario, Side},
    setup,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ending {
    Checkmate,
    Stalemate,
    InsufficientMaterial,
    Repetition,
    FiftyMoves,
}

impl Ending {
    pub fn describe(self) -> &'static str {
        match self {
            Ending::Checkmate => "Checkmate",
            Ending::Stalemate => "Draw by stalemate",
            Ending::InsufficientMaterial => "Draw: not enough pieces left to checkmate",
            Ending::Repetition => "Draw: the same position came up three times",
            Ending::FiftyMoves => "Draw: fifty moves without a capture or pawn move",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub ending: Ending,
    pub winner: Option<Side>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningState {
    /// Every move so far is in the book and the book has more.
    InBook,
    /// A known line was played to its end.
    Completed,
    /// The move at this index left the book.
    LeftAt(usize),
}

/// What the interface should be doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Following the opening book.
    Opening,
    /// The opening is finished; waiting for the user to continue or retry.
    OpeningDone,
    Playing,
    Over,
}

pub struct Played {
    pub uci: String,
    pub san: String,
    pub by: Color,
    /// The position after the move.
    pub after: Chess,
}

pub struct Training {
    pub scenario: Arc<Scenario>,
    pub student: Color,
    /// Restricts an opener to one of its lines.
    pub line: Option<usize>,
    /// `None` plays at full strength.
    pub elo: Option<u32>,
}

pub struct Session {
    /// Changes whenever earlier moves may have changed (new game or takeback).
    pub epoch: u64,
    /// `None` is a plain game between two people.
    pub training: Option<Training>,
    start: Chess,
    history: Vec<Played>,
    /// Engine results, indexed by number of moves played.
    analyses: BTreeMap<usize, Analysis>,
    /// Set when the user chose to play on after the opening, at this many moves.
    continued_at: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MoveView {
    pub san: String,
    pub uci: String,
    pub by: Side,
    pub number: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct GameView {
    pub epoch: u64,
    pub scenario: Option<String>,
    pub phase: Phase,
    pub fen: String,
    pub turn: Side,
    /// The side the user plays, or `None` when they play both.
    pub student: Option<Side>,
    pub check: bool,
    /// Legal destinations by square, for the side the user may move now.
    pub dests: BTreeMap<String, Vec<String>>,
    pub moves: Vec<MoveView>,
    pub outcome: Option<Outcome>,
    pub can_undo: bool,
    pub opponent_to_move: bool,
}

impl Session {
    pub fn new(epoch: u64, start: Chess, training: Option<Training>) -> Session {
        Session {
            epoch,
            training,
            start,
            history: Vec::new(),
            analyses: BTreeMap::new(),
            continued_at: None,
        }
    }

    pub fn len(&self) -> usize {
        self.history.len()
    }

    pub fn is_empty(&self) -> bool {
        self.history.is_empty()
    }

    pub fn history(&self) -> &[Played] {
        &self.history
    }

    /// The position after `ply` moves.
    pub fn position_at(&self, ply: usize) -> &Chess {
        if ply == 0 {
            &self.start
        } else {
            &self.history[ply - 1].after
        }
    }

    pub fn position(&self) -> &Chess {
        self.position_at(self.len())
    }

    pub fn line_to(&self, ply: usize) -> Line {
        Line {
            start_fen: setup::fen(&self.start),
            moves: self.history[..ply].iter().map(|m| m.uci.clone()).collect(),
        }
    }

    pub fn analysis(&self, ply: usize) -> Option<&Analysis> {
        self.analyses.get(&ply)
    }

    pub fn store_analysis(&mut self, ply: usize, analysis: Analysis) {
        self.analyses.insert(ply, analysis);
    }

    pub fn student(&self) -> Option<Color> {
        self.training.as_ref().map(|t| t.student)
    }

    pub fn opener(&self) -> Option<(&Opener, &Training)> {
        let training = self.training.as_ref()?;
        match &training.scenario.kind {
            Kind::Opener(opener) => Some((opener, training)),
            Kind::Endgame(_) => None,
        }
    }

    pub fn opening_state(&self) -> Option<OpeningState> {
        let (opener, training) = self.opener()?;
        for (ply, played) in self.history.iter().enumerate() {
            let known = opener.book.moves(self.position_at(ply), training.line);
            if known.is_empty() {
                return Some(OpeningState::Completed);
            }
            if !known.iter().any(|m| m.uci == played.uci) {
                return Some(OpeningState::LeftAt(ply));
            }
        }
        Some(
            if opener.book.moves(self.position(), training.line).is_empty() {
                OpeningState::Completed
            } else {
                OpeningState::InBook
            },
        )
    }

    pub fn ending(&self) -> Option<Ending> {
        let pos = self.position();
        if pos.is_checkmate() {
            Some(Ending::Checkmate)
        } else if pos.is_stalemate() {
            Some(Ending::Stalemate)
        } else if pos.is_insufficient_material() {
            Some(Ending::InsufficientMaterial)
        } else if self.repetitions() >= 3 {
            Some(Ending::Repetition)
        } else if pos.halfmoves() >= 100 {
            Some(Ending::FiftyMoves)
        } else {
            None
        }
    }

    fn repetitions(&self) -> usize {
        let now = setup::key(self.position());
        (0..=self.len())
            .filter(|&ply| setup::key(self.position_at(ply)) == now)
            .count()
    }

    pub fn phase(&self) -> Phase {
        if self.ending().is_some() {
            return Phase::Over;
        }
        match self.opening_state() {
            Some(OpeningState::InBook) => Phase::Opening,
            Some(_) if self.continued_at.is_none() => Phase::OpeningDone,
            _ => Phase::Playing,
        }
    }

    pub fn opponent_to_move(&self) -> bool {
        self.student()
            .is_some_and(|student| student != self.position().turn())
            && matches!(self.phase(), Phase::Opening | Phase::Playing)
    }

    pub fn play(&mut self, uci: &str) -> Result<()> {
        if matches!(self.phase(), Phase::Over | Phase::OpeningDone) {
            return Err(invalid("The game is paused or over."));
        }
        let illegal = || invalid(format!("{uci} isn't a legal move here."));
        let parsed: UciMove = uci.parse().map_err(|_| illegal())?;
        let mut pos = self.position().clone();
        let mv = parsed.to_move(&pos).map_err(|_| illegal())?;
        let by = pos.turn();
        let san = SanPlus::from_move_and_play_unchecked(&mut pos, mv).to_string();
        let uci = UciMove::from_standard(mv).to_string();
        self.history.push(Played {
            uci,
            san,
            by,
            after: pos,
        });
        Ok(())
    }

    /// Play on after the opening has finished.
    pub fn continue_after_opening(&mut self) {
        if self.phase() == Phase::OpeningDone {
            self.continued_at = Some(self.len());
        }
    }

    /// How many moves would be left after a takeback, if one is possible. In
    /// training this goes back to the student's previous decision.
    fn undo_target(&self) -> Option<usize> {
        match self.student() {
            None => self.len().checked_sub(1),
            Some(student) => self.history.iter().rposition(|m| m.by == student),
        }
    }

    pub fn undo(&mut self, new_epoch: u64) -> Result<()> {
        let target = self
            .undo_target()
            .ok_or_else(|| invalid("There is no move to take back."))?;
        self.history.truncate(target);
        self.analyses.retain(|&ply, _| ply <= target);
        self.continued_at = self.continued_at.filter(|&at| at <= target);
        self.epoch = new_epoch;
        Ok(())
    }

    pub fn outcome(&self) -> Option<Outcome> {
        let ending = self.ending()?;
        let winner = (ending == Ending::Checkmate).then(|| !self.position().turn());
        let text = match winner {
            Some(Color::White) => "Checkmate. White wins.".into(),
            Some(Color::Black) => "Checkmate. Black wins.".into(),
            None => format!("{}.", ending.describe()),
        };
        Some(Outcome {
            ending,
            winner: winner.map(Side::from),
            text,
        })
    }

    pub fn view(&self) -> GameView {
        let pos = self.position();
        let phase = self.phase();
        let opponent_to_move = self.opponent_to_move();
        let mut dests: BTreeMap<String, Vec<String>> = BTreeMap::new();
        if matches!(phase, Phase::Opening | Phase::Playing) && !opponent_to_move {
            for mv in pos.legal_moves() {
                let uci = UciMove::from_standard(mv);
                if let (Some(from), Some(to)) = (uci.from(), uci.to()) {
                    let targets = dests.entry(from.to_string()).or_default();
                    let to = to.to_string();
                    // The four promotions share a destination.
                    if !targets.contains(&to) {
                        targets.push(to);
                    }
                }
            }
        }
        GameView {
            epoch: self.epoch,
            scenario: self.training.as_ref().map(|t| t.scenario.id.clone()),
            phase,
            fen: setup::fen(pos),
            turn: pos.turn().into(),
            student: self.student().map(Side::from),
            check: pos.is_check(),
            dests,
            moves: (0..self.len())
                .map(|i| MoveView {
                    san: self.history[i].san.clone(),
                    uci: self.history[i].uci.clone(),
                    by: self.history[i].by.into(),
                    number: self.position_at(i).fullmoves().get(),
                })
                .collect(),
            outcome: self.outcome(),
            can_undo: self.undo_target().is_some(),
            opponent_to_move,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(session: &mut Session, moves: &str) {
        for uci in moves.split_whitespace() {
            session.play(uci).unwrap();
        }
    }

    fn game(fen: &str) -> Session {
        Session::new(1, setup::position(fen).unwrap(), None)
    }

    #[test]
    fn fools_mate_ends_the_game() {
        let mut s = Session::new(1, Chess::default(), None);
        play(&mut s, "f2f3 e7e5 g2g4 d8h4");
        let outcome = s.outcome().unwrap();
        assert_eq!(
            (outcome.ending, outcome.winner),
            (Ending::Checkmate, Some(Side::Black))
        );
        assert_eq!(s.view().moves[3].san, "Qh4#");
        assert!(s.play("a2a3").is_err());
        s.undo(2).unwrap();
        assert_eq!(s.phase(), Phase::Playing);
    }

    #[test]
    fn repetition_and_stalemate_are_draws() {
        let mut s = Session::new(1, Chess::default(), None);
        play(&mut s, "g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1");
        assert_eq!(s.ending(), None);
        play(&mut s, "f6g8");
        assert_eq!(s.ending(), Some(Ending::Repetition));

        let mut s = game("7k/8/5K2/8/8/8/8/6Q1 w - - 0 1");
        play(&mut s, "g1g6");
        assert_eq!(s.ending(), Some(Ending::Stalemate));
    }

    #[test]
    fn castling_and_promotion_use_standard_notation() {
        let mut s = game("4k3/P7/8/8/8/8/8/4K2R w K - 0 1");
        let dests = s.view().dests;
        assert!(dests["e1"].contains(&"g1".to_string()));
        assert_eq!(dests["a7"], ["a8"]);
        play(&mut s, "a7a8n");
        assert_eq!(s.view().moves[0].san, "a8=N");
    }
}
