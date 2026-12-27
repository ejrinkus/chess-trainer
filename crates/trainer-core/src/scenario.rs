//! Scenarios are TOML files, grouped into directories. Adding one of an existing
//! kind needs no code: see `scenarios/README.md`.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::Arc,
};

use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position, san::San, uci::UciMove};

use crate::{
    Result,
    features::{Corners, Features},
    invalid, setup,
};

static BUILT_IN: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../scenarios");
const GROUP_FILE: &str = "_group.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    White,
    Black,
}

impl Side {
    pub fn color(self) -> Color {
        match self {
            Side::White => Color::White,
            Side::Black => Color::Black,
        }
    }
}

impl From<Color> for Side {
    fn from(color: Color) -> Side {
        color.fold_wb(Side::White, Side::Black)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupFile {
    title: String,
    summary: String,
    #[serde(default)]
    order: i32,
}

#[derive(Debug, Clone, Deserialize)]
struct ScenarioFile {
    title: String,
    summary: String,
    #[serde(default)]
    order: i32,
    /// Shown while practicing: the overall plan, one step per entry.
    #[serde(default)]
    plan: Vec<String>,
    #[serde(flatten)]
    kind: Kind,
}

/// What a scenario trains. New kinds of training are added here.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Kind {
    Endgame(Endgame),
    Opener(Opener),
}

/// Start from a position and win it.
#[derive(Debug, Clone, Deserialize)]
pub struct Endgame {
    pub student: Side,
    /// The most moves this ever takes with perfect play.
    pub max_moves: Option<u32>,
    #[serde(default)]
    pub corners: Corners,
    /// Starting positions to choose from; the first is the default.
    pub positions: Vec<StartPosition>,
    /// Advice for each stage. The first phase whose conditions all hold applies.
    #[serde(default)]
    pub phases: Vec<Phase>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartPosition {
    pub name: String,
    pub fen: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub title: String,
    pub advice: String,
    #[serde(default)]
    pub when: Condition,
}

/// Every field that is set must hold. See [`Features`] for what they measure.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub room_min: Option<u32>,
    pub room_max: Option<u32>,
    pub king_distance_min: Option<u32>,
    pub king_distance_max: Option<u32>,
    pub edge_distance_min: Option<u32>,
    pub edge_distance_max: Option<u32>,
    pub corner_distance_min: Option<u32>,
    pub corner_distance_max: Option<u32>,
    pub enemy_pieces_min: Option<u32>,
    pub enemy_pieces_max: Option<u32>,
    pub bishops_adjacent: Option<bool>,
    pub opposition: Option<bool>,
    pub loose_piece: Option<bool>,
}

impl Condition {
    pub fn holds(&self, f: &Features) -> bool {
        let range = |min: Option<u32>, max: Option<u32>, value: u32| {
            min.is_none_or(|m| value >= m) && max.is_none_or(|m| value <= m)
        };
        let flag = |want: Option<bool>, value: bool| want.is_none_or(|w| w == value);
        range(self.room_min, self.room_max, f.room)
            && range(
                self.king_distance_min,
                self.king_distance_max,
                f.king_distance,
            )
            && range(
                self.edge_distance_min,
                self.edge_distance_max,
                f.edge_distance,
            )
            && range(
                self.corner_distance_min,
                self.corner_distance_max,
                f.corner_distance,
            )
            && range(self.enemy_pieces_min, self.enemy_pieces_max, f.enemy_pieces)
            && flag(self.bishops_adjacent, f.bishops_adjacent)
            && flag(self.opposition, f.opposition)
            && flag(self.loose_piece, !f.loose.is_empty())
    }
}

/// Play known opening moves from the starting position.
#[derive(Debug, Clone, Deserialize)]
pub struct Opener {
    pub student: Side,
    pub lines: Vec<OpeningLine>,
    /// Why a move is played, keyed by all moves up to and including it: "e4 e5 Nf3".
    #[serde(default)]
    pub notes: HashMap<String, String>,
    #[serde(skip)]
    pub book: Book,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningLine {
    pub name: String,
    pub summary: String,
    /// Moves in standard notation, separated by spaces, without move numbers.
    pub moves: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookMove {
    pub uci: String,
    pub san: String,
    pub note: Option<String>,
    /// Index into [`Opener::lines`].
    pub line: usize,
}

/// Book moves by position, so that transpositions are recognized.
#[derive(Debug, Clone, Default)]
pub struct Book(HashMap<String, Vec<BookMove>>);

impl Book {
    /// Moves known in this position, optionally only those of one line.
    pub fn moves(&self, pos: &Chess, line: Option<usize>) -> Vec<&BookMove> {
        self.0
            .get(&setup::key(pos))
            .into_iter()
            .flatten()
            .filter(|m| line.is_none_or(|l| m.line == l))
            .collect()
    }
}

impl Opener {
    fn build_book(&mut self) -> Result<()> {
        let mut unused: Vec<&String> = self.notes.keys().collect();
        for (index, line) in self.lines.iter().enumerate() {
            let mut pos = Chess::default();
            let mut path = String::new();
            for word in line.moves.split_whitespace() {
                let bad = || {
                    invalid(format!(
                        "\"{word}\" isn't a legal move in \"{}\"",
                        line.name
                    ))
                };
                let san: San = word
                    .trim_end_matches(['+', '#'])
                    .parse()
                    .map_err(|_| bad())?;
                let mv = san.to_move(&pos).map_err(|_| bad())?;
                if !path.is_empty() {
                    path.push(' ');
                }
                path.push_str(word);
                unused.retain(|key| **key != path);
                self.book
                    .0
                    .entry(setup::key(&pos))
                    .or_default()
                    .push(BookMove {
                        uci: UciMove::from_standard(mv).to_string(),
                        san: word.to_owned(),
                        note: self.notes.get(&path).cloned(),
                        line: index,
                    });
                pos.play_unchecked(mv);
            }
            if path.is_empty() {
                return Err(invalid(format!("the line \"{}\" has no moves", line.name)));
            }
        }
        if let Some(key) = unused.first() {
            return Err(invalid(format!(
                "the note for \"{key}\" doesn't match any line"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct Scenario {
    /// `directory/file-name`, for example `endgames/two-bishops`.
    pub id: String,
    pub title: String,
    pub summary: String,
    pub plan: Vec<String>,
    pub kind: Kind,
    order: i32,
}

impl Scenario {
    pub fn parse(id: &str, text: &str) -> Result<Scenario> {
        let mut file: ScenarioFile =
            toml::from_str(text).map_err(|e| invalid(format!("{id}: {e}")))?;
        match &mut file.kind {
            Kind::Endgame(endgame) => {
                if endgame.positions.is_empty() {
                    return Err(invalid(format!(
                        "{id}: needs at least one starting position"
                    )));
                }
                for start in &endgame.positions {
                    if let Some(error) = setup::check_endgame(endgame, &start.fen).error {
                        return Err(invalid(format!("{id}: \"{}\": {error}", start.name)));
                    }
                }
            }
            Kind::Opener(opener) => {
                if opener.lines.is_empty() {
                    return Err(invalid(format!("{id}: needs at least one line")));
                }
                opener
                    .build_book()
                    .map_err(|e| invalid(format!("{id}: {e}")))?;
            }
        }
        Ok(Scenario {
            id: id.to_owned(),
            title: file.title,
            summary: file.summary,
            plan: file.plan,
            kind: file.kind,
            order: file.order,
        })
    }

    pub fn student(&self) -> Side {
        match &self.kind {
            Kind::Endgame(e) => e.student,
            Kind::Opener(o) => o.student,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Group {
    pub title: String,
    pub summary: String,
    pub scenarios: Vec<Arc<Scenario>>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub groups: Vec<Group>,
    /// Problems with the user's own scenario files.
    pub problems: Vec<String>,
}

/// File contents by directory name and file name.
type Files = BTreeMap<String, BTreeMap<String, String>>;

impl Catalog {
    /// Loads the built-in scenarios, then any in `user_dir`, which is laid out the
    /// same way. A user file replaces a built-in one with the same name.
    pub fn load(user_dir: Option<&Path>) -> Catalog {
        let mut files = Files::new();
        for dir in BUILT_IN.dirs() {
            for file in dir.files() {
                if let (Some(d), Some(f), Some(text)) = (
                    dir.path().to_str(),
                    file.path().file_name(),
                    file.contents_utf8(),
                ) {
                    add_file(&mut files, d, &f.to_string_lossy(), text.to_owned());
                }
            }
        }
        let mut problems = Vec::new();
        if let Some(root) = user_dir {
            read_user_files(root, &mut files, &mut problems);
        }

        let mut groups = Vec::new();
        for (dir, mut entries) in files {
            let header = entries
                .remove(GROUP_FILE)
                .map(|t| toml::from_str::<GroupFile>(&t));
            let header = match header {
                Some(Ok(header)) => header,
                other => {
                    if let Some(Err(e)) = other {
                        problems.push(format!("{dir}/{GROUP_FILE}: {e}"));
                    }
                    GroupFile {
                        title: dir.clone(),
                        summary: String::new(),
                        order: i32::MAX,
                    }
                }
            };
            let mut scenarios = Vec::new();
            for (name, text) in entries {
                let id = format!("{dir}/{}", name.trim_end_matches(".toml"));
                match Scenario::parse(&id, &text) {
                    Ok(scenario) => scenarios.push(Arc::new(scenario)),
                    Err(e) => problems.push(e.to_string()),
                }
            }
            scenarios.sort_by_key(|s| s.order);
            if !scenarios.is_empty() {
                let GroupFile {
                    title,
                    summary,
                    order,
                } = header;
                groups.push((
                    order,
                    Group {
                        title,
                        summary,
                        scenarios,
                    },
                ));
            }
        }
        groups.sort_by_key(|(order, _)| *order);
        Catalog {
            groups: groups.into_iter().map(|(_, g)| g).collect(),
            problems,
        }
    }

    pub fn get(&self, id: &str) -> Option<Arc<Scenario>> {
        self.groups
            .iter()
            .flat_map(|g| &g.scenarios)
            .find(|s| s.id == id)
            .cloned()
    }
}

fn add_file(files: &mut Files, dir: &str, name: &str, text: String) {
    if name.ends_with(".toml") {
        files
            .entry(dir.to_owned())
            .or_default()
            .insert(name.to_owned(), text);
    }
}

fn read_user_files(root: &Path, files: &mut Files, problems: &mut Vec<String>) {
    // A missing directory is normal: most people won't add their own scenarios.
    let Ok(dirs) = std::fs::read_dir(root) else {
        return;
    };
    for dir in dirs.flatten() {
        let Ok(entries) = std::fs::read_dir(dir.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".toml") {
                continue;
            }
            match std::fs::read_to_string(entry.path()) {
                Ok(text) => add_file(files, &dir.file_name().to_string_lossy(), &name, text),
                Err(e) => problems.push(format!("{}: {e}", entry.path().display())),
            }
        }
    }
}
