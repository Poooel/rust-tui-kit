//! The colors and base styles of all tools.

use ratatui::style::{Color, Style};

pub const BACKGROUND: Color = Color::Rgb(5, 8, 7);
pub const TEXT: Color = Color::Rgb(184, 192, 189);
pub const MUTED: Color = Color::Rgb(105, 115, 111);
pub const ACCENT: Color = Color::Rgb(255, 61, 0);
pub const SELECTION: Color = Color::Rgb(90, 36, 20);
pub const SUCCESS: Color = Color::Rgb(51, 240, 162);
pub const WARNING: Color = Color::Rgb(216, 165, 54);
pub const ERROR: Color = Color::Rgb(255, 75, 69);
/// The background of text that matches a search.
pub const MATCH: Color = Color::Rgb(216, 165, 54);
/// The bright color in the center of a glow band.
pub const GLOW: Color = Color::Rgb(255, 255, 255);

/// The text and background colors of the whole screen.
pub fn base_style() -> Style {
    Style::default().fg(TEXT).bg(BACKGROUND)
}

/// ACCENT for the focused panel, MUTED for the others.
pub fn focus_color(focused: bool) -> Color {
    if focused { ACCENT } else { MUTED }
}

/// SUCCESS for an enabled toggle, MUTED for a disabled one.
pub fn toggle_color(enabled: bool) -> Color {
    if enabled { SUCCESS } else { MUTED }
}

/// The style of the selected row in a list.
pub fn selected_style() -> Style {
    Style::default().fg(TEXT).bg(SELECTION)
}
