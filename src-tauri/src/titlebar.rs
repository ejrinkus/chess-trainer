//! Under Wayland, GTK draws the title bar itself, with the buttons the desktop asks
//! for. GNOME's default, which other setups such as WSL inherit, is only a close button.

use gtk::prelude::*;

/// Adds minimize and maximize buttons if the desktop's layout leaves them out.
pub fn show_window_buttons() {
    if let Some(settings) = gtk::Settings::default() {
        let current = settings.gtk_decoration_layout().unwrap_or_default();
        settings.set_gtk_decoration_layout(Some(&with_window_buttons(&current)));
    }
}

/// A layout lists the buttons left of the title, a colon, then those right of it.
fn with_window_buttons(layout: &str) -> String {
    let (left, right) = layout.split_once(':').unwrap_or((layout, ""));
    let split = |side: &str| -> Vec<String> {
        side.split(',')
            .filter(|b| !b.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (mut left, mut right) = (split(left), split(right));
    let missing: Vec<String> = ["minimize", "maximize"]
        .into_iter()
        .filter(|b| !left.iter().chain(&right).any(|have| have == b))
        .map(str::to_owned)
        .collect();
    // Keep the buttons together: after a close button on the left, or before one on the right.
    if let Some(close) = left.iter().position(|b| b == "close") {
        left.splice(close + 1..close + 1, missing);
    } else {
        let close = right.iter().position(|b| b == "close");
        let at = close.unwrap_or(right.len());
        right.splice(at..at, missing);
    }
    format!("{}:{}", left.join(","), right.join(","))
}

#[cfg(test)]
mod tests {
    use super::with_window_buttons;

    #[test]
    fn adds_only_the_missing_buttons_next_to_close() {
        for (desktop, expected) in [
            ("appmenu:close", "appmenu:minimize,maximize,close"),
            ("close:", "close,minimize,maximize:"),
            (
                "menu:minimize,maximize,close",
                "menu:minimize,maximize,close",
            ),
            ("menu:minimize,close", "menu:minimize,maximize,close"),
            ("", ":minimize,maximize"),
        ] {
            assert_eq!(with_window_buttons(desktop), expected);
        }
    }
}
