//! Helpers for render, key and mouse tests in the kit and in the tools.

use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::{Frame, Terminal};

use crate::terminal::{Screen, Tool};

/// Draws into a test terminal of the given size and returns its buffer.
pub fn render(width: u16, height: u16, draw: impl FnOnce(&mut Frame)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal.draw(draw).expect("test draw");
    terminal.backend().buffer().clone()
}

/// Draws a tool with the kit frame and help, as the run loop does.
pub fn render_screen<T: Tool>(screen: &Screen, tool: &T, width: u16, height: u16) -> Buffer {
    render(width, height, |frame| screen.draw(frame, tool))
}

/// The symbols of one buffer row.
pub fn row(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect()
}

/// All rows of a buffer, joined with new lines.
pub fn text(buffer: &Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| row(buffer, y))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A pressed key without modifiers.
pub fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// A pressed key with Ctrl.
pub fn ctrl(character: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(character), KeyModifiers::CONTROL)
}

/// A mouse event without modifiers at a terminal cell.
pub fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}
