// Don't open a console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The desktop shell. Each command forwards to [`Trainer`], which has all the logic.

#[cfg(target_os = "linux")]
mod titlebar;

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use trainer_core::{
    Error,
    coach::{Hint, MoveReview, Summary},
    engine::EngineInfo,
    session::GameView,
    setup::SetupCheck,
    trainer::{CatalogView, SettingsView, TextSize, Theme, Trainer, TrainingOptions},
};

#[derive(Serialize)]
struct CommandError {
    kind: &'static str,
    message: String,
}

impl From<Error> for CommandError {
    fn from(error: Error) -> CommandError {
        let kind = match error {
            Error::Engine(_) => "engine",
            Error::Stale => "stale",
            Error::Invalid(_) | Error::NoGame => "invalid",
        };
        CommandError {
            kind,
            message: error.to_string(),
        }
    }
}

type Reply<T> = Result<T, CommandError>;
type App<'a> = State<'a, Arc<Trainer>>;

/// Runs engine work off the main thread, so the window stays responsive.
async fn in_background<T: Send + 'static>(
    trainer: App<'_>,
    work: impl FnOnce(&Trainer) -> trainer_core::Result<T> + Send + 'static,
) -> Reply<T> {
    let trainer = Arc::clone(&trainer);
    match tauri::async_runtime::spawn_blocking(move || work(&trainer)).await {
        Ok(result) => Ok(result?),
        Err(e) => Err(CommandError {
            kind: "invalid",
            message: format!("Something went wrong: {e}"),
        }),
    }
}

#[tauri::command]
fn catalog(trainer: App) -> CatalogView {
    trainer.catalog()
}

#[tauri::command]
fn settings(trainer: App) -> SettingsView {
    trainer.settings()
}

#[tauri::command]
fn set_theme(trainer: App, theme: Theme) -> Reply<()> {
    Ok(trainer.set_theme(theme)?)
}

/// Enlarges the whole interface, so that buttons and spacing grow with the text.
fn apply_text_size(window: &WebviewWindow, size: TextSize) {
    if let Err(e) = window.set_zoom(size.zoom()) {
        eprintln!("couldn't change the text size: {e}");
    }
}

#[tauri::command]
fn set_text_size(window: WebviewWindow, trainer: App, size: TextSize) -> Reply<()> {
    apply_text_size(&window, size);
    Ok(trainer.set_text_size(size)?)
}

#[tauri::command]
async fn engine_info(trainer: App<'_>) -> Reply<EngineInfo> {
    in_background(trainer, |t| t.engine_info()).await
}

#[tauri::command]
async fn set_engine(trainer: App<'_>, path: String) -> Reply<EngineInfo> {
    in_background(trainer, move |t| t.set_engine(&path)).await
}

#[tauri::command]
fn start_game(trainer: App) -> GameView {
    trainer.start_game()
}

#[tauri::command]
fn start_training(trainer: App, id: String, options: TrainingOptions) -> Reply<GameView> {
    Ok(trainer.start_training(&id, options)?)
}

#[tauri::command]
fn check_setup(trainer: App, id: String, fen: String) -> Reply<SetupCheck> {
    Ok(trainer.check_setup(&id, &fen)?)
}

#[tauri::command]
async fn random_setup(trainer: App<'_>, id: String) -> Reply<String> {
    in_background(trainer, move |t| t.random_setup(&id)).await
}

#[tauri::command]
fn play(trainer: App, uci: String) -> Reply<GameView> {
    Ok(trainer.play(&uci)?)
}

#[tauri::command]
async fn play_opponent(trainer: App<'_>) -> Reply<GameView> {
    in_background(trainer, |t| t.play_opponent()).await
}

#[tauri::command]
fn undo(trainer: App) -> Reply<GameView> {
    Ok(trainer.undo()?)
}

#[tauri::command]
fn continue_after_opening(trainer: App) -> Reply<GameView> {
    Ok(trainer.continue_after_opening()?)
}

#[tauri::command]
async fn review(trainer: App<'_>, epoch: u64, ply: usize) -> Reply<MoveReview> {
    in_background(trainer, move |t| t.review(epoch, ply)).await
}

#[tauri::command]
async fn hint(trainer: App<'_>) -> Reply<Hint> {
    in_background(trainer, |t| t.hint()).await
}

#[tauri::command]
async fn summary(trainer: App<'_>) -> Reply<Summary> {
    in_background(trainer, |t| t.summary()).await
}

#[tauri::command]
fn exit(app: AppHandle) {
    app.exit(0);
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(target_os = "linux")]
            titlebar::show_window_buttons();

            let config_dir = app.path().app_config_dir().ok();
            let trainer = Trainer::new(config_dir);
            if let Some(window) = app.get_webview_window("main") {
                apply_text_size(&window, trainer.settings().text_size);
            }
            app.manage(Arc::new(trainer));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            catalog,
            settings,
            set_theme,
            set_text_size,
            engine_info,
            set_engine,
            start_game,
            start_training,
            check_setup,
            random_setup,
            play,
            play_opponent,
            undo,
            continue_after_opening,
            review,
            hint,
            summary,
            exit
        ])
        .run(tauri::generate_context!())
        .expect("error while running Chess Trainer");
}
