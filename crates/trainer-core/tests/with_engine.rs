//! End-to-end tests against a real engine. They are skipped when Stockfish isn't
//! installed; set `CHESS_TRAINER_ENGINE` to point at one elsewhere.

use trainer_core::{
    coach::Grade,
    engine::find_engine,
    session::{Ending, GameView, Phase},
    trainer::{KindView, Trainer, TrainingOptions},
};

fn trainer() -> Option<Trainer> {
    if find_engine().is_none() {
        eprintln!("skipped: Stockfish isn't installed");
        return None;
    }
    Some(Trainer::new(None))
}

fn from_fen(fen: &str) -> TrainingOptions {
    TrainingOptions {
        fen: Some(fen.into()),
        ..Default::default()
    }
}

/// Plays the trainer's own hints until the game ends or `limit` moves are made.
fn follow_hints(t: &Trainer, mut game: GameView, limit: usize) -> GameView {
    for _ in 0..limit {
        if game.phase != Phase::Playing {
            break;
        }
        let hint = t.hint().unwrap();
        assert!(
            !hint.suggestion.reasons.is_empty(),
            "no reason given in {}",
            game.fen
        );
        assert!(hint.stage.is_some());
        game = t.play(&hint.suggestion.uci).unwrap();
        if game.opponent_to_move {
            game = t.play_opponent().unwrap();
        }
    }
    game
}

#[test]
fn hints_win_the_two_bishops_endgame() {
    let Some(t) = trainer() else { return };
    let game = t
        .start_training("endgames/two-bishops", Default::default())
        .unwrap();
    // 19 moves is the theoretical maximum; short searches may take a few more.
    let game = follow_hints(&t, game, 30);
    assert_eq!(game.outcome.map(|o| o.ending), Some(Ending::Checkmate));
}

#[test]
fn hints_win_from_the_edge_and_corner() {
    let Some(t) = trainer() else { return };
    for fen in [
        "4k3/8/4K3/3BB3/8/8/8/8 w - - 0 1",
        "5k2/8/6K1/8/4BB2/8/8/8 w - - 0 1",
    ] {
        let game = t
            .start_training("endgames/two-bishops", from_fen(fen))
            .unwrap();
        let game = follow_hints(&t, game, 20);
        assert_eq!(
            game.outcome.map(|o| o.ending),
            Some(Ending::Checkmate),
            "{fen}"
        );
    }
}

#[test]
fn every_starting_position_is_winning() {
    let Some(t) = trainer() else { return };
    for scenario in t.catalog().groups.into_iter().flat_map(|g| g.scenarios) {
        let KindView::Endgame { positions } = scenario.kind else {
            continue;
        };
        for start in positions {
            t.start_training(&scenario.id, from_fen(&start.fen))
                .unwrap();
            let eval = t.hint().unwrap().eval.unwrap();
            assert!(
                eval.contains("forced mate") || eval.contains("winning"),
                "{} / {}: {eval}",
                scenario.id,
                start.name
            );
            println!("{} / {}: {eval}", scenario.id, start.name);
        }
    }
}

#[test]
fn losing_a_bishop_is_a_blunder() {
    let Some(t) = trainer() else { return };
    t.start_training("endgames/two-bishops", Default::default())
        .unwrap();
    let game = t.play("c1f4").unwrap();
    let review = t.review(game.epoch, 0).unwrap();
    assert_eq!(review.grade, Grade::Blunder);
    assert_eq!(review.headline, "This throws away the win");
    assert!(
        review.details[0].contains("can be taken on f4"),
        "{:?}",
        review.details
    );
    assert!(review.better.is_some());
}

#[test]
fn stalemate_is_explained() {
    let Some(t) = trainer() else { return };
    let start = from_fen("7k/8/5K2/8/8/8/8/6Q1 w - - 0 1");
    t.start_training("endgames/queen", start).unwrap();
    let game = t.play("g1g6").unwrap();
    assert_eq!(game.phase, Phase::Over);
    let review = t.review(game.epoch, 0).unwrap();
    assert_eq!(review.grade, Grade::Blunder);
    assert!(review.details[0].contains("no legal move"));
    assert!(t.summary().unwrap().headline.contains("stalemate"));
}

#[test]
fn an_opener_follows_the_book_and_then_continues() {
    let Some(t) = trainer() else { return };
    let options = TrainingOptions {
        line: Some(0),
        elo: Some(1500),
        ..Default::default()
    };
    let mut game = t
        .start_training("openers/sicilian-defense", options)
        .unwrap();
    while game.phase == Phase::Opening {
        game = if game.opponent_to_move {
            t.play_opponent().unwrap()
        } else {
            let hint = t.hint().unwrap();
            assert!(hint.from_book);
            t.play(&hint.suggestion.uci).unwrap()
        };
    }
    assert_eq!(game.phase, Phase::OpeningDone);
    let summary = t.summary().unwrap();
    assert!(summary.headline.contains("Najdorf"), "{}", summary.headline);
    assert_eq!(summary.grades, [(Grade::Book, 7)]);

    let game = t.continue_after_opening().unwrap();
    assert!(game.opponent_to_move);
    assert_eq!(t.play_opponent().unwrap().phase, Phase::Playing);
}

#[test]
fn leaving_the_book_can_be_taken_back() {
    let Some(t) = trainer() else { return };
    t.start_training("openers/italian-game", Default::default())
        .unwrap();
    let game = t.play("f2f3").unwrap();
    assert_eq!(game.phase, Phase::OpeningDone);
    let review = t.review(game.epoch, 0).unwrap();
    assert_eq!(review.better.unwrap().san, "e4");
    assert!(
        t.summary()
            .unwrap()
            .headline
            .contains("left the book on move 1 with f3")
    );
    let game = t.undo().unwrap();
    assert_eq!((game.phase, game.moves.len()), (Phase::Opening, 0));
}

#[test]
fn random_positions_are_playable() {
    let Some(t) = trainer() else { return };
    for id in [
        "endgames/two-bishops",
        "endgames/bishop-and-knight",
        "endgames/queen-vs-rook",
    ] {
        let fen = t.random_setup(id).unwrap();
        assert!(t.check_setup(id, &fen).unwrap().error.is_none());
        t.start_training(id, from_fen(&fen)).unwrap();
    }
}

#[test]
fn reviews_of_an_old_game_are_discarded() {
    let Some(t) = trainer() else { return };
    t.start_training("endgames/queen", Default::default())
        .unwrap();
    let old = t.play("d1d4").unwrap().epoch;
    t.start_training("endgames/queen", Default::default())
        .unwrap();
    assert!(t.review(old, 0).is_err());
}
