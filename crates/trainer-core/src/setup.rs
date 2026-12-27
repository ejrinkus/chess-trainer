//! Checking and generating starting positions.

use serde::Serialize;
use shakmaty::{
    CastlingMode, Chess, Color, EnPassantMode, Position, PositionErrorKinds, Square,
    fen::{Epd, Fen},
};

use crate::{Result, features::loose_pieces, invalid, scenario::Endgame};

pub fn position(fen: &str) -> Result<Chess> {
    let parsed: Fen = fen
        .parse()
        .map_err(|_| invalid("That isn't a valid FEN position."))?;
    parsed.into_position(CastlingMode::Standard).map_err(|e| {
        let kinds = e.kinds();
        invalid(if kinds.contains(PositionErrorKinds::MISSING_KING) {
            "Each side needs a king."
        } else if kinds.contains(PositionErrorKinds::TOO_MANY_KINGS) {
            "Each side can only have one king."
        } else if kinds.contains(PositionErrorKinds::PAWNS_ON_BACKRANK) {
            "Pawns can't stand on the first or last rank."
        } else if kinds.contains(PositionErrorKinds::OPPOSITE_CHECK) {
            "The side that just moved is still in check. Move a piece or change who moves first."
        } else {
            "This position couldn't happen in a real game."
        })
    })
}

pub fn fen(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

/// Identifies a position without its move counters, for repetition and book lookups.
pub fn key(pos: &Chess) -> String {
    Epd::from_position(pos, EnPassantMode::Legal).to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct SetupCheck {
    pub error: Option<String>,
    pub warning: Option<String>,
}

/// Decides whether a customized endgame can be played, and whether the coaching still fits it.
pub fn check_endgame(endgame: &Endgame, start_fen: &str) -> SetupCheck {
    let fail = |message: String| SetupCheck {
        error: Some(message),
        warning: None,
    };
    let pos = match position(start_fen) {
        Ok(pos) => pos,
        Err(e) => return fail(e.to_string()),
    };
    if pos.is_insufficient_material() {
        return fail(
            "Neither side can checkmate with these pieces. Two bishops must be on opposite colors."
                .into(),
        );
    }
    if pos.legal_moves().is_empty() {
        return fail("The game is already over in this position.".into());
    }
    let expected = position(&endgame.positions[0].fen).map(|p| p.board().material());
    let changed = expected.is_ok_and(|m| m != pos.board().material());
    let loose = pos.turn() != endgame.student.color()
        && !loose_pieces(pos.board(), endgame.student.color()).is_empty();
    SetupCheck {
        error: None,
        warning: if changed {
            Some(
                "These aren't this endgame's usual pieces, so the coaching tips may not fit."
                    .into(),
            )
        } else if loose {
            Some("Your opponent moves first and can take one of your pieces.".into())
        } else {
            None
        },
    }
}

/// Scatters the endgame's pieces at random, with the student to move and nothing hanging.
pub fn random_endgame(endgame: &Endgame) -> Result<String> {
    let base = position(&endgame.positions[0].fen)?;
    let student = endgame.student.color();
    let pieces: Vec<_> = base.board().iter().map(|(_, piece)| piece).collect();
    for _ in 0..10_000 {
        let mut squares: Vec<Square> = Square::ALL.to_vec();
        fastrand::shuffle(&mut squares);
        let mut board = shakmaty::Board::empty();
        for (&square, &piece) in squares.iter().zip(&pieces) {
            board.set_piece_at(square, piece);
        }
        let turn = if student == Color::White { 'w' } else { 'b' };
        let candidate = format!("{} {turn} - - 0 1", board.board_fen());
        if check_endgame(endgame, &candidate).error.is_none()
            && position(&candidate).is_ok_and(|p| !p.is_check())
            && loose_pieces(&board, student).is_empty()
        {
            return Ok(candidate);
        }
    }
    Err(invalid("Couldn't find a random position for this endgame."))
}
