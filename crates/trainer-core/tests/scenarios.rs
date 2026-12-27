//! Checks on the built-in scenario files.

use trainer_core::scenario::{Catalog, Condition, Kind, Scenario};

#[test]
fn every_built_in_scenario_loads() {
    let catalog = Catalog::load(None);
    assert_eq!(catalog.problems, Vec::<String>::new());
    let titles: Vec<Vec<&str>> = catalog
        .groups
        .iter()
        .map(|g| g.scenarios.iter().map(|s| s.title.as_str()).collect())
        .collect();
    assert_eq!(
        titles,
        [
            vec![
                "Two rooks",
                "One rook",
                "Queen",
                "Two bishops",
                "Bishop and knight",
                "Queen vs. rook"
            ],
            vec![
                "Italian Game",
                "Sicilian Defense",
                "French Defense",
                "Ruy Lopez",
                "Slav Defense"
            ],
        ]
    );
}

#[test]
fn every_student_move_in_an_opener_is_explained() {
    for group in Catalog::load(None).groups {
        for scenario in group.scenarios {
            let Kind::Opener(opener) = &scenario.kind else {
                continue;
            };
            let first = if opener.student.color().is_white() {
                0
            } else {
                1
            };
            for line in &opener.lines {
                let words: Vec<&str> = line.moves.split_whitespace().collect();
                for ply in (first..words.len()).step_by(2) {
                    let path = words[..=ply].join(" ");
                    assert!(
                        opener.notes.contains_key(&path),
                        "{}: no note for {path}",
                        scenario.id
                    );
                }
            }
        }
    }
}

#[test]
fn endgames_always_have_advice() {
    for group in Catalog::load(None).groups {
        for scenario in group.scenarios {
            let Kind::Endgame(endgame) = &scenario.kind else {
                continue;
            };
            // The last phase must apply everywhere, so there's never a gap.
            let last = endgame
                .phases
                .last()
                .unwrap_or_else(|| panic!("{}", scenario.id));
            let always = format!("{:?}", Condition::default());
            assert_eq!(format!("{:?}", last.when), always, "{}", scenario.id);
        }
    }
}

#[test]
fn mistakes_in_scenario_files_are_explained() {
    let bad_move = r#"
        kind = "opener"
        title = "T"
        summary = "S"
        student = "white"
        lines = [{ name = "L", summary = "S", moves = "e4 e5 Ke3" }]
    "#;
    let error = Scenario::parse("x/bad", bad_move).unwrap_err().to_string();
    assert!(
        error.contains("\"Ke3\" isn't a legal move in \"L\""),
        "{error}"
    );

    let bad_condition = r#"
        kind = "endgame"
        title = "T"
        summary = "S"
        student = "white"
        positions = [{ name = "P", fen = "8/8/8/4k3/8/8/8/R3K3 w - - 0 1" }]
        phases = [{ title = "A", advice = "B", when = { rooom_max = 3 } }]
    "#;
    let error = Scenario::parse("x/bad", bad_condition)
        .unwrap_err()
        .to_string();
    assert!(error.contains("rooom_max"), "{error}");
}

#[test]
fn user_files_add_and_replace_scenarios() {
    let root = std::env::temp_dir().join(format!("chess-trainer-test-{}", std::process::id()));
    std::fs::create_dir_all(root.join("traps")).unwrap();
    let text = r#"
        kind = "endgame"
        title = "My endgame"
        summary = "S"
        student = "white"
        positions = [{ name = "P", fen = "8/8/8/4k3/8/8/8/R3K3 w - - 0 1" }]
    "#;
    std::fs::write(root.join("traps/mine.toml"), text).unwrap();
    std::fs::write(root.join("traps/broken.toml"), "kind = 3").unwrap();
    let catalog = Catalog::load(Some(&root));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(catalog.get("traps/mine").unwrap().title, "My endgame");
    assert!(catalog.get("endgames/two-bishops").is_some());
    assert_eq!(catalog.problems.len(), 1);
}
