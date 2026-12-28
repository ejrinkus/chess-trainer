//! Release archives hold the program next to its settings and scenarios.

use std::path::{Path, PathBuf};

/// The directory to use for settings and scenarios if this copy of the app is portable,
/// meaning that there's a `settings.toml` next to it.
pub fn config_dir() -> Option<PathBuf> {
    beside(&std::env::current_exe().ok()?)
}

fn beside(exe: &Path) -> Option<PathBuf> {
    let mut dir = exe.parent()?;
    // On macOS the program is in `Chess Trainer.app/Contents/MacOS`: look next to the bundle.
    if dir.ends_with("Contents/MacOS") {
        dir = dir.ancestors().nth(3)?;
    }
    dir.join("settings.toml")
        .is_file()
        .then(|| dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::beside;

    #[test]
    fn only_a_settings_file_makes_the_app_portable() {
        let dir =
            std::env::temp_dir().join(format!("chess-trainer-portable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("chess-trainer");
        let bundled = dir.join("Chess Trainer.app/Contents/MacOS/chess-trainer");

        let before = beside(&program);
        std::fs::write(dir.join("settings.toml"), "").unwrap();
        let after = [beside(&program), beside(&bundled)];
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(before, None);
        assert_eq!(after, [Some(dir.clone()), Some(dir)]);
    }
}
