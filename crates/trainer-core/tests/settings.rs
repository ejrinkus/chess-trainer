use trainer_core::trainer::{Theme, Trainer};

#[test]
fn the_theme_is_remembered_and_keeps_other_settings() {
    let dir = std::env::temp_dir().join(format!("chess-trainer-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.toml");
    // A file from before themes existed.
    std::fs::write(&file, "engine_path = \"/my/engine\"\n").unwrap();

    let trainer = Trainer::new(Some(dir.clone()));
    assert_eq!(trainer.settings().theme, Theme::System);
    trainer.set_theme(Theme::Dark).unwrap();

    let relaunched = Trainer::new(Some(dir.clone()));
    let saved = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(relaunched.settings().theme, Theme::Dark);
    assert!(saved.contains("/my/engine"), "{saved}");
}
