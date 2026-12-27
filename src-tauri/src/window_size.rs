//! Remembers the window's size on Linux.
//!
//! The window-state plugin does this on other systems. Under Wayland it saves a size
//! that includes the title bar and shadow, but restores it without them, so the window
//! grows with each launch. GTK's own `size` and `resize` leave them out both times.

use std::sync::Mutex;

use gtk::prelude::*;
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};
use trainer_core::trainer::Trainer;

/// The latest size while not maximized.
#[derive(Default)]
struct NormalSize(Mutex<Option<(i32, i32)>>);

/// Applies the saved size and starts following changes.
pub fn restore(window: &WebviewWindow, trainer: &Trainer) -> tauri::Result<()> {
    window.manage(NormalSize::default());
    if let Some((width, height)) = trainer.window_size() {
        window.gtk_window()?.resize(width.max(1), height.max(1));
    }
    let resized = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Resized(_) = event
            && let Ok(gtk_window) = resized.gtk_window()
            && !gtk_window.is_maximized()
            && let Ok(mut size) = resized.state::<NormalSize>().0.lock()
        {
            *size = Some(gtk_window.size());
        }
    });
    Ok(())
}

/// Saves the size for the next launch.
pub fn save(app: &AppHandle, trainer: &Trainer) {
    let size = app.state::<NormalSize>().0.lock().ok().and_then(|s| *s);
    if let Some(size) = size
        && let Err(e) = trainer.set_window_size(size)
    {
        eprintln!("couldn't save the window size: {e}");
    }
}
