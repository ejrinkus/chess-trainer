//! Measurements of a position that a coach would talk about: how much room the
//! enemy king has, how close the kings are, whether something is hanging.

use serde::Deserialize;
use shakmaty::{Bitboard, Board, Chess, Color, Position, Role, Square, attacks};

/// Which corners the enemy king can be mated in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corners {
    #[default]
    Any,
    /// Only corners of the color our bishop controls (bishop and knight mate).
    BishopColor,
}

/// All values are from the point of view of the player being coached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Features {
    /// Squares the enemy king could wander to if we never moved again.
    pub room: u32,
    /// King moves between the two kings.
    pub king_distance: u32,
    /// Steps from the enemy king to the nearest edge.
    pub edge_distance: u32,
    /// Steps from the enemy king to the nearest corner where mate is possible.
    pub corner_distance: u32,
    /// Our two bishops stand next to each other.
    pub bishops_adjacent: bool,
    /// The kings face each other with one square between them.
    pub opposition: bool,
    /// How many pieces the enemy has besides the king.
    pub enemy_pieces: u32,
    /// Our pieces that the enemy could profitably capture.
    pub loose: Vec<Square>,
}

impl Features {
    /// `None` if a king is missing, which can't happen in a legal position.
    pub fn of(pos: &Chess, us: Color, corners: Corners) -> Option<Features> {
        let board = pos.board();
        let ours = board.king_of(us)?;
        let theirs = board.king_of(!us)?;
        let bishops: Vec<Square> = (board.bishops() & board.by_color(us)).into_iter().collect();

        let corner_distance = [Square::A1, Square::H1, Square::A8, Square::H8]
            .into_iter()
            .filter(|corner| match corners {
                Corners::Any => true,
                Corners::BishopColor => {
                    bishops.is_empty() || bishops.iter().any(|b| b.is_light() == corner.is_light())
                }
            })
            .map(|corner| corner.distance(theirs))
            .min()?;
        let (file, rank) = (u32::from(theirs.file()), u32::from(theirs.rank()));

        Some(Features {
            room: king_room(board, us, theirs),
            king_distance: ours.distance(theirs),
            edge_distance: file.min(7 - file).min(rank).min(7 - rank),
            corner_distance,
            bishops_adjacent: matches!(bishops[..], [a, b] if a.distance(b) == 1),
            opposition: ours.distance(theirs) == 2
                && (ours.file() == theirs.file() || ours.rank() == theirs.rank()),
            enemy_pieces: board.by_color(!us).count() as u32 - 1,
            loose: loose_pieces(board, us),
        })
    }
}

/// Flood-fills outwards from the enemy king over squares we don't control. Our
/// pieces count as walls, unless the king can take them right now: from further
/// away there is time to move them.
fn king_room(board: &Board, us: Color, king: Square) -> u32 {
    // The king can't hide behind itself, so sliders see through it.
    let occupied = board.occupied().without(king);
    let walls = board.by_color(!us) | (board.by_color(us) & !attacks::king_attacks(king));
    let mut seen = Bitboard::from_square(king);
    let mut queue = vec![king];
    while let Some(from) = queue.pop() {
        for to in attacks::king_attacks(from) & !seen & !walls {
            if board.attacks_to(to, us, occupied).is_empty() {
                seen.add(to);
                queue.push(to);
            }
        }
    }
    seen.count() as u32
}

pub fn value(role: Role) -> u32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 100,
    }
}

/// Pieces of `us` that are attacked and either undefended or worth more than an attacker.
pub fn loose_pieces(board: &Board, us: Color) -> Vec<Square> {
    let occupied = board.occupied();
    (board.by_color(us) & !board.kings())
        .into_iter()
        .filter(|&sq| {
            let Some(role) = board.role_at(sq) else {
                return false;
            };
            let attackers = board.attacks_to(sq, !us, occupied);
            if attackers.is_empty() {
                return false;
            }
            let defended = board.attacks_to(sq, us, occupied).any();
            !defended
                || attackers
                    .into_iter()
                    .filter_map(|a| board.role_at(a))
                    .any(|attacker| value(attacker) < value(role))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::position;

    fn features(fen: &str, corners: Corners) -> Features {
        Features::of(&position(fen).unwrap(), Color::White, corners).unwrap()
    }

    #[test]
    fn a_rook_fences_in_the_king() {
        // The e-file is cut off, which leaves files a-d,
        // minus the first rank that the rook also covers.
        let f = features("8/8/8/3k4/8/8/8/4R2K w - - 0 1", Corners::Any);
        assert_eq!(f.room, 28);
        assert_eq!(f.edge_distance, 3);
    }

    #[test]
    fn adjacent_bishops_build_a_wall() {
        let f = features("7k/8/8/8/3BB3/8/8/K7 b - - 0 1", Corners::Any);
        assert!(f.bishops_adjacent);
        let apart = features("7k/8/8/8/8/8/8/KB5B b - - 0 1", Corners::Any);
        assert!(!apart.bishops_adjacent);
        assert!(f.room < apart.room);
    }

    #[test]
    fn only_corners_of_the_bishops_color_count() {
        // Dark-squared bishop; the king is in a light corner.
        let fen = "k7/8/8/8/8/8/8/2B1K1N1 w - - 0 1";
        assert_eq!(features(fen, Corners::Any).corner_distance, 0);
        assert_eq!(features(fen, Corners::BishopColor).corner_distance, 7);
    }

    #[test]
    fn an_attacked_undefended_piece_is_loose() {
        let f = features("8/8/8/3k4/3B4/8/8/K7 w - - 0 1", Corners::Any);
        assert_eq!(f.loose, [Square::D4]);
        let defended = features("8/8/8/3k4/3B4/2K5/8/8 w - - 0 1", Corners::Any);
        assert!(defended.loose.is_empty());
    }
}
