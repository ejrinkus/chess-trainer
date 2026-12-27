use trainer_core::trainer::{TextSize, Theme, Trainer};

#[test]
fn settings_are_remembered_and_keep_the_engine() {
    let dir = std::env::temp_dir().join(format!("chess-trainer-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.toml");
    // A file from before themes existed.
    std::fs::write(&file, "engine_path = \"/my/engine\"\n").unwrap();

    let trainer = Trainer::new(Some(dir.clone()));
    assert_eq!(trainer.settings().theme, Theme::System);
    assert_eq!(trainer.settings().text_size, TextSize::Small);
    trainer.set_theme(Theme::Dark).unwrap();
    trainer.set_text_size(TextSize::ExtraLarge).unwrap();
    trainer.set_window_size((1300, 900)).unwrap();

    let relaunched = Trainer::new(Some(dir.clone()));
    let saved = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(relaunched.settings().theme, Theme::Dark);
    assert_eq!(relaunched.settings().text_size, TextSize::ExtraLarge);
    assert_eq!(relaunched.window_size(), Some((1300, 900)));
    assert!(saved.contains("/my/engine"), "{saved}");
}
