//! Turns engine results and board features into plain-language coaching.
//!
//! The engine says *which* move is good. The reasons come from comparing
//! [`Features`] before and after a move, and from the scenario's own advice.

use serde::Serialize;
use shakmaty::{Chess, Color, Move, Position, Role, Square, san::SanPlus, uci::UciMove};

use crate::{
    engine::{Analysis, Score},
    features::{Corners, Features, loose_pieces},
    scenario::{Kind, Scenario},
    session::{Ending, OpeningState, Session},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    Book,
    Best,
    Excellent,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

impl Grade {
    /// Worth going back to.
    pub fn is_slip(self) -> bool {
        self >= Grade::Inaccuracy
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub uci: String,
    pub san: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MoveReview {
    /// Index of the move in the game.
    pub ply: usize,
    pub number: u32,
    pub san: String,
    pub grade: Grade,
    pub headline: String,
    pub details: Vec<String>,
    /// A better move, when there was one worth showing.
    pub better: Option<Suggestion>,
    pub eval: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Advice {
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hint {
    pub suggestion: Suggestion,
    /// Advice for this stage of the endgame.
    pub stage: Option<Advice>,
    /// How play might continue, in standard notation.
    pub line: Option<String>,
    pub from_book: bool,
    pub eval: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub headline: String,
    pub points: Vec<String>,
    /// How many of the student's moves got each grade, best grade first.
    pub grades: Vec<(Grade, usize)>,
    /// The moves that cost the most, in game order.
    pub key_moments: Vec<MoveReview>,
    pub next_steps: Vec<String>,
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

fn plural(n: u32, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn endgame_corners(scenario: &Scenario) -> Option<Corners> {
    match &scenario.kind {
        Kind::Endgame(e) => Some(e.corners),
        Kind::Opener(_) => None,
    }
}

pub fn san(pos: &Chess, mv: Move) -> String {
    SanPlus::from_move(pos.clone(), mv).to_string()
}

fn parse(pos: &Chess, uci: &str) -> Option<Move> {
    uci.parse::<UciMove>().ok()?.to_move(pos).ok()
}

/// The first few moves of an engine line, in standard notation.
fn describe_line(pos: &Chess, pv: &[String]) -> Option<String> {
    let mut pos = pos.clone();
    let mut words = Vec::new();
    for uci in pv.iter().take(5) {
        let Some(mv) = parse(&pos, uci) else { break };
        words.push(SanPlus::from_move_and_play_unchecked(&mut pos, mv).to_string());
    }
    (words.len() > 1).then(|| words.join(" "))
}

/// Endings without pawns are either won or drawn, but a short search may only
/// report a modest plus for a won one. In those, any clear plus counts as winning.
fn is_decisive(pos: &Chess, endgame: Option<Corners>) -> bool {
    endgame.is_some() && pos.board().pawns().is_empty()
}

fn winning_chance(score: Score, decisive: bool) -> f64 {
    match score {
        Score::Cp(100..) if decisive => 1.0,
        Score::Cp(..=-100) if decisive => 0.0,
        Score::Cp(_) if decisive => 0.5,
        _ => score.winning_chance(),
    }
}

/// A score from the student's point of view.
fn describe_score(score: Score, decisive: bool) -> String {
    match score {
        Score::Cp(100..) if decisive => "You are winning".into(),
        Score::Cp(..=-100) if decisive => "You are losing".into(),
        Score::Cp(_) if decisive => "This is a draw".into(),
        Score::Mate(n) if n > 0 => format!("You have a forced mate in {n}"),
        Score::Mate(n) => format!("You are getting mated in {}", -n),
        Score::Cp(cp) => {
            let pawns = f64::from(cp) / 100.0;
            match cp {
                1000.. => "You are winning".into(),
                ..=-1000 => "You are losing".into(),
                -30..=30 => "About equal".into(),
                31.. => format!("You are better ({pawns:+.1})"),
                _ => format!("Your opponent is better ({pawns:+.1})"),
            }
        }
    }
}

/// What a move achieves, most important first. `endgame` enables king-hunting reasons.
fn reasons(before: &Chess, mv: Move, endgame: Option<Corners>) -> Vec<String> {
    let us = before.turn();
    let mut after = before.clone();
    after.play_unchecked(mv);
    if after.is_checkmate() {
        return vec!["It's checkmate.".into()];
    }
    let mut out = Vec::new();

    if let Some(captured) = mv.capture() {
        out.push(format!(
            "It captures the {} on {}.",
            role_name(captured),
            mv.to()
        ));
    }
    if let Some(role) = mv.promotion() {
        out.push(format!("The pawn becomes a {}.", role_name(role)));
    }
    if mv.is_castle() {
        out.push("It tucks your king away and brings the rook into the game.".into());
    }

    // New targets, for example the rook in a queen fork.
    let old_targets = loose_pieces(before.board(), !us);
    let target = loose_pieces(after.board(), !us)
        .into_iter()
        .filter(|sq| !old_targets.contains(sq))
        .filter_map(|sq| after.board().role_at(sq).map(|role| (role, sq)))
        .max_by_key(|(role, _)| crate::features::value(*role));
    match (after.is_check(), target) {
        (true, Some((role, sq))) => {
            out.push(format!(
                "It gives check and attacks the {} on {sq}.",
                role_name(role)
            ));
        }
        (false, Some((role, sq))) => {
            out.push(format!("It attacks the {} on {sq}.", role_name(role)))
        }
        (true, None) => out.push("It gives check, so your opponent has to respond.".into()),
        (false, None) => {}
    }

    let still_loose = loose_pieces(after.board(), us);
    for sq in loose_pieces(before.board(), us) {
        let Some(role) = before.board().role_at(sq) else {
            continue;
        };
        if mv.from() == Some(sq) {
            if !still_loose.contains(&mv.to()) && !mv.is_capture() {
                out.push(format!("It moves the {} out of danger.", role_name(role)));
            }
        } else if !still_loose.contains(&sq) {
            out.push(format!(
                "It saves the {} on {sq}, which was under attack.",
                role_name(role)
            ));
        }
    }

    match endgame {
        Some(corners) => endgame_reasons(before, &after, mv, us, corners, &mut out),
        None => opening_reasons(mv, us, &mut out),
    }
    out
}

fn endgame_reasons(
    before: &Chess,
    after: &Chess,
    mv: Move,
    us: Color,
    corners: Corners,
    out: &mut Vec<String>,
) {
    let (Some(old), Some(new)) = (
        Features::of(before, us, corners),
        Features::of(after, us, corners),
    ) else {
        return;
    };
    if new.room < old.room {
        out.push(format!(
            "It shrinks the enemy king's area from {} to {}.",
            plural(old.room, "square"),
            new.room
        ));
    }
    if new.king_distance < old.king_distance {
        out.push("It brings your king closer. Your king has to help deliver mate.".into());
    }
    if new.bishops_adjacent && !old.bishops_adjacent {
        out.push(
            "It puts the bishops side by side, where they form a wall the king can't cross.".into(),
        );
    }
    if new.opposition && !old.opposition && mv.role() == Role::King {
        out.push(
            "The kings now face each other, which takes three squares away from the enemy king."
                .into(),
        );
    }
    if out.is_empty() {
        out.push(if new.room == old.room {
            "It's a waiting move. Your pieces keep their grip, and the enemy king has to move."
                .into()
        } else {
            "It repositions your pieces so you can tighten the net on a later move.".into()
        });
    }
}

fn opening_reasons(mv: Move, us: Color, out: &mut Vec<String>) {
    let home = us.fold_wb(shakmaty::Rank::First, shakmaty::Rank::Eighth);
    let from_home = mv.from().is_some_and(|sq| sq.rank() == home);
    match mv.role() {
        role @ (Role::Knight | Role::Bishop) if from_home => {
            out.push(format!(
                "It develops the {} from its starting square.",
                role_name(role)
            ));
        }
        Role::Pawn if [Square::D4, Square::E4, Square::D5, Square::E5].contains(&mv.to()) => {
            out.push("It fights for the center.".into());
        }
        _ => {}
    }
}

/// What went wrong with a move, judged from the board alone.
fn problems(before: &Chess, after: &Chess, mv: Move, endgame: Option<Corners>) -> Vec<String> {
    let us = before.turn();
    let mut out = Vec::new();
    let old_loose = loose_pieces(before.board(), us);
    for sq in loose_pieces(after.board(), us) {
        let Some(role) = after.board().role_at(sq) else {
            continue;
        };
        let piece = role_name(role);
        if mv.to() == sq {
            out.push(format!("The {piece} can be taken on {sq}."));
        } else if old_loose.contains(&sq) {
            out.push(format!(
                "Your {piece} on {sq} was under attack and still is."
            ));
        } else {
            out.push(format!("It leaves your {piece} on {sq} open to capture."));
        }
    }
    let features =
        endgame.and_then(|c| Features::of(before, us, c).zip(Features::of(after, us, c)));
    if let Some((old, new)) = features
        && new.room >= old.room + 4
    {
        out.push(format!(
            "It lets the enemy king out: its area grows from {} to {}.",
            plural(old.room, "square"),
            new.room
        ));
    }
    out
}

/// Grades a move from the scores before and after it, both from the student's side.
fn grade(before: Score, after: Score, decisive: bool) -> Grade {
    let lost = winning_chance(before, decisive) - winning_chance(after, decisive);
    if lost >= 0.15 {
        return Grade::Blunder;
    } else if lost >= 0.10 {
        return Grade::Mistake;
    } else if lost >= 0.05 {
        return Grade::Inaccuracy;
    }
    match (before, after) {
        // Short searches don't always find the fastest mate, so allow some slack.
        (Score::Mate(had), Score::Mate(has)) if had > 0 && has > 0 => match has - (had - 1) {
            ..=1 => Grade::Excellent,
            2..=4 => Grade::Good,
            _ => Grade::Inaccuracy,
        },
        (Score::Mate(had), Score::Cp(_)) if had > 0 => Grade::Good,
        _ if lost < 0.02 => Grade::Excellent,
        _ => Grade::Good,
    }
}

fn suggestion(pos: &Chess, uci: &str, endgame: Option<Corners>) -> Option<Suggestion> {
    let mv = parse(pos, uci)?;
    Some(Suggestion {
        uci: uci.to_owned(),
        san: san(pos, mv),
        reasons: reasons(pos, mv, endgame),
    })
}

/// Reviews a move that is in the opening book, which needs no engine.
pub fn review_book_move(session: &Session, ply: usize) -> Option<MoveReview> {
    let (opener, training) = session.opener()?;
    match session.opening_state()? {
        OpeningState::LeftAt(left) if ply >= left => return None,
        _ => {}
    }
    let played = &session.history()[ply];
    let known = opener.book.moves(session.position_at(ply), training.line);
    let entry = known.into_iter().find(|m| m.uci == played.uci)?;
    Some(MoveReview {
        ply,
        number: session.position_at(ply).fullmoves().get(),
        san: played.san.clone(),
        grade: Grade::Book,
        headline: "Book move".into(),
        details: entry.note.clone().into_iter().collect(),
        better: None,
        eval: None,
    })
}

/// Reviews a student move from engine results for the positions before and after it.
pub fn review_move(
    session: &Session,
    ply: usize,
    before: &Analysis,
    after: &Analysis,
) -> Option<MoveReview> {
    let training = session.training.as_ref()?;
    let endgame = endgame_corners(&training.scenario);
    let pos = session.position_at(ply);
    let next = session.position_at(ply + 1);
    let played = &session.history()[ply];
    let mv = parse(pos, &played.uci)?;
    let review = |grade, headline: String, details, better, eval| MoveReview {
        ply,
        number: pos.fullmoves().get(),
        san: played.san.clone(),
        grade,
        headline,
        details,
        better,
        eval,
    };
    if next.is_checkmate() {
        return Some(review(Grade::Best, "Checkmate!".into(), vec![], None, None));
    }

    let is_best = before.pv.first() == Some(&played.uci);
    let now = after.score.flipped();
    let decisive = is_decisive(pos, endgame);
    let eval = Some(describe_score(now, decisive));
    let grade = if is_best {
        Grade::Best
    } else {
        grade(before.score, now, decisive)
    };

    let last = ply + 1 == session.len();
    if let Some(ending) = session.ending().filter(|_| last && grade.is_slip()) {
        let details = match ending {
            Ending::Stalemate => vec![
                "The enemy king isn't in check but has no legal move, so the game is drawn. \
                 Before each quiet move, check that the king still has a square."
                    .into(),
            ],
            _ => vec![format!("{}.", ending.describe())],
        };
        let better = before
            .pv
            .first()
            .and_then(|uci| suggestion(pos, uci, endgame));
        return Some(review(
            grade,
            "This throws away the win".into(),
            details,
            better,
            None,
        ));
    }

    let mut details = Vec::new();
    // In an opener, say what the book recommends before what the engine does.
    let mut better = None;
    if session.opening_state() == Some(OpeningState::LeftAt(ply))
        && let Some((opener, training)) = session.opener()
        && let Some(book) = opener.book.moves(pos, training.line).first()
    {
        details.push("This leaves the opening lines in this trainer.".into());
        better = suggestion(pos, &book.uci, None).map(|mut s| {
            if let Some(note) = &book.note {
                s.reasons = vec![note.clone()];
            }
            s
        });
    }
    if grade.is_slip() {
        details.extend(problems(pos, next, mv, endgame));
    } else {
        details.extend(reasons(pos, mv, endgame));
    }
    if better.is_none() && grade >= Grade::Good {
        better = before
            .pv
            .first()
            .and_then(|uci| suggestion(pos, uci, endgame));
    }
    let headline = match (grade, before.score, now) {
        (Grade::Best, ..) => "The engine's top choice".into(),
        (Grade::Excellent, ..) => "As good as the best move".into(),
        (Grade::Good, ..) => "Fine, but there was something more direct".into(),
        (Grade::Inaccuracy, Score::Mate(had), Score::Mate(has)) if had > 0 && has > 0 => {
            format!(
                "Still winning, but slower: mate in {had} became mate in {}",
                has + 1
            )
        }
        (Grade::Inaccuracy, ..) => "A little loose".into(),
        (Grade::Mistake, ..) => "This gives up part of your advantage".into(),
        (_, had, has)
            if winning_chance(had, decisive) > 0.8 && winning_chance(has, decisive) < 0.65 =>
        {
            "This throws away the win".into()
        }
        _ => "This costs you a lot".into(),
    };
    Some(review(grade, headline, details, better, eval))
}

fn stage(scenario: &Scenario, pos: &Chess, student: Color) -> Option<Advice> {
    let Kind::Endgame(endgame) = &scenario.kind else {
        return None;
    };
    let features = Features::of(pos, student, endgame.corners)?;
    let phase = endgame.phases.iter().find(|p| p.when.holds(&features))?;
    Some(Advice {
        title: phase.title.clone(),
        text: phase.advice.clone(),
    })
}

/// A hint from the opening book, if the game is still in it.
pub fn book_hint(session: &Session) -> Option<Hint> {
    let (opener, training) = session.opener()?;
    if session.opening_state()? != OpeningState::InBook {
        return None;
    }
    let pos = session.position();
    let known = opener.book.moves(pos, training.line);
    let book = known.first()?;
    let mut suggestion = suggestion(pos, &book.uci, None)?;
    if let Some(note) = &book.note {
        suggestion.reasons = vec![note.clone()];
    }
    let mut others: Vec<String> = Vec::new();
    for m in &known {
        if m.uci != book.uci && !others.contains(&m.san) {
            others.push(m.san.clone());
        }
    }
    if !others.is_empty() {
        suggestion
            .reasons
            .push(format!("{} is also a main line here.", others.join(" or ")));
    }
    Some(Hint {
        suggestion,
        stage: None,
        line: None,
        from_book: true,
        eval: None,
    })
}

pub fn engine_hint(session: &Session, analysis: &Analysis) -> Option<Hint> {
    let training = session.training.as_ref()?;
    let pos = session.position();
    let endgame = endgame_corners(&training.scenario);
    Some(Hint {
        suggestion: suggestion(pos, analysis.pv.first()?, endgame)?,
        stage: stage(&training.scenario, pos, training.student),
        line: describe_line(pos, &analysis.pv),
        from_book: false,
        eval: Some(describe_score(analysis.score, is_decisive(pos, endgame))),
    })
}

/// Sums up the practice so far. `final_score` is from the student's point of view.
pub fn summarize(
    session: &Session,
    reviews: &[MoveReview],
    final_score: Option<Score>,
) -> Option<Summary> {
    let training = session.training.as_ref()?;
    let count = |g: Grade| reviews.iter().filter(|r| r.grade == g).count();
    let slips = reviews.iter().filter(|r| r.grade.is_slip()).count();
    let mut points = Vec::new();
    let mut next_steps = Vec::new();

    let headline = match &training.scenario.kind {
        Kind::Endgame(endgame) => {
            let used = reviews.len() as u32;
            let won = session.ending() == Some(Ending::Checkmate)
                && session.position().turn() != training.student;
            if let Some(max) = endgame.max_moves {
                points.push(format!(
                    "You've played {}. Perfect play wins this endgame in at most {max} from any \
                     winning position.",
                    plural(used, "move")
                ));
            }
            let repeated_stage = reviews
                .iter()
                .filter(|r| r.grade.is_slip())
                .filter_map(|r| {
                    stage(
                        &training.scenario,
                        session.position_at(r.ply),
                        training.student,
                    )
                })
                .fold(Vec::<(Advice, usize)>::new(), |mut acc, advice| {
                    match acc.iter_mut().find(|(a, _)| a.title == advice.title) {
                        Some((_, n)) => *n += 1,
                        None => acc.push((advice, 1)),
                    }
                    acc
                })
                .into_iter()
                .max_by_key(|(_, n)| *n);
            if let Some((advice, n)) = repeated_stage {
                let which = match (n, slips) {
                    (1, 1) => "Your slip".to_owned(),
                    _ => format!("{n} of your {slips} slips"),
                };
                next_steps.push(format!(
                    "{which} came at the stage \"{}\". {}",
                    advice.title, advice.text
                ));
            }
            match session.ending() {
                Some(_) if won && slips == 0 => "Mate, without a single slip.".into(),
                Some(_) if won => "Mate! You got there, with some detours.".into(),
                Some(ending) => format!("{}. The win got away.", ending.describe()),
                None if slips == 0 => "Good so far: no slips.".into(),
                None => format!("In progress, with {} so far.", plural(slips as u32, "slip")),
            }
        }
        Kind::Opener(opener) => {
            let book = count(Grade::Book);
            if let Some(score) = final_score {
                points.push(format!(
                    "{}, according to the engine.",
                    describe_score(score, false)
                ));
            }
            match session.opening_state()? {
                OpeningState::Completed => {
                    points.push(format!(
                        "You played {} from the book.",
                        plural(book as u32, "move")
                    ));
                    let last_book = (0..session.len()).rev().find_map(|ply| {
                        let played = &session.history()[ply];
                        opener
                            .book
                            .moves(session.position_at(ply), training.line)
                            .into_iter()
                            .find(|m| m.uci == played.uci)
                            .map(|m| m.line)
                    });
                    next_steps.extend(training.scenario.plan.iter().cloned());
                    match last_book.and_then(|i| opener.lines.get(i)) {
                        Some(line) => {
                            points.push(line.summary.clone());
                            format!("You played the {} all the way through.", line.name)
                        }
                        None => "You played the opening all the way through.".into(),
                    }
                }
                OpeningState::LeftAt(ply) => {
                    let played = &session.history()[ply];
                    let known = opener.book.moves(session.position_at(ply), training.line);
                    if let Some(book) = known.first() {
                        let why = book.note.as_deref().unwrap_or("It's the main move here.");
                        points.push(format!("The book move was {}. {why}", book.san));
                    }
                    next_steps.push(
                        "Take the move back to try the book move, or play on from here.".into(),
                    );
                    format!(
                        "You left the book on move {} with {}.",
                        session.position_at(ply).fullmoves(),
                        played.san
                    )
                }
                OpeningState::InBook => "You're still in the book.".into(),
            }
        }
    };

    let mut key_moments: Vec<MoveReview> = reviews
        .iter()
        .filter(|r| r.grade.is_slip())
        .cloned()
        .collect();
    key_moments.sort_by_key(|r| std::cmp::Reverse(r.grade));
    key_moments.truncate(5);
    key_moments.sort_by_key(|r| r.ply);

    let grades = [
        Grade::Book,
        Grade::Best,
        Grade::Excellent,
        Grade::Good,
        Grade::Inaccuracy,
        Grade::Mistake,
        Grade::Blunder,
    ]
    .into_iter()
    .map(|g| (g, count(g)))
    .filter(|(_, n)| *n > 0)
    .collect();
    Some(Summary {
        headline,
        points,
        grades,
        key_moments,
        next_steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::position;

    fn why(fen: &str, uci: &str, endgame: Option<Corners>) -> String {
        let pos = position(fen).unwrap();
        reasons(&pos, parse(&pos, uci).unwrap(), endgame).join(" ")
    }

    #[test]
    fn grades_follow_lost_winning_chances() {
        assert_eq!(grade(Score::Cp(9000), Score::Cp(0), false), Grade::Blunder);
        assert_eq!(
            grade(Score::Mate(12), Score::Mate(11), false),
            Grade::Excellent
        );
        assert_eq!(grade(Score::Mate(12), Score::Mate(14), false), Grade::Good);
        assert_eq!(
            grade(Score::Mate(5), Score::Mate(15), false),
            Grade::Inaccuracy
        );
        assert_eq!(grade(Score::Mate(12), Score::Cp(9000), false), Grade::Good);
        assert_eq!(grade(Score::Cp(20), Score::Cp(15), false), Grade::Excellent);
        // In a pawnless ending, a small plus is still the whole win.
        assert_eq!(grade(Score::Cp(260), Score::Cp(20), true), Grade::Blunder);
        assert_eq!(
            grade(Score::Cp(9000), Score::Cp(260), true),
            Grade::Excellent
        );
    }

    #[test]
    fn explains_forks_and_mates() {
        let fork = why("8/8/8/k7/7r/8/8/3QK3 w - - 0 1", "d1d8", Some(Corners::Any));
        assert!(fork.contains("check and attacks the rook on h4"), "{fork}");
        let mate = why("k7/8/1K6/8/8/8/8/7R w - - 0 1", "h1h8", Some(Corners::Any));
        assert_eq!(mate, "It's checkmate.");
    }

    #[test]
    fn explains_cutting_off_the_king() {
        let text = why("8/8/8/3k4/8/8/8/R6K w - - 0 1", "a1a4", Some(Corners::Any));
        assert!(text.contains("shrinks the enemy king's area"), "{text}");
    }

    #[test]
    fn points_out_a_hanging_piece() {
        let pos = position("8/8/8/4k3/8/8/8/2B1KB2 w - - 0 1").unwrap();
        let mv = parse(&pos, "c1f4").unwrap();
        let mut after = pos.clone();
        after.play_unchecked(mv);
        let text = problems(&pos, &after, mv, Some(Corners::Any)).join(" ");
        assert!(text.contains("bishop can be taken on f4"), "{text}");
    }
}
