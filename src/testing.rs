//! Helpers for render, key and mouse tests in the kit and in the tools.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use crate::terminal::{Screen, Tool};
use crate::ui::Ui;

/// Draws into a test terminal of the given size and returns its buffer.
pub fn render(width: u16, height: u16, draw: impl FnOnce(&mut Ui)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| draw(&mut Ui::new(frame)))
        .expect("test draw");
    terminal.backend().buffer().clone()
}

/// Draws a tool with the kit frame and help, as the run loop does. The screen keeps the
/// clickable labels for the next mouse events.
pub fn render_screen<T: Tool>(screen: &mut Screen, tool: &T, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| screen.draw(frame, tool))
        .expect("test draw");
    terminal.backend().buffer().clone()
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

/// The cell where wanted first starts, row by row. wanted has one-column characters.
///
/// # Panics
///
/// Panics when the buffer does not show wanted.
pub fn find(buffer: &Buffer, wanted: &str) -> (u16, u16) {
    let area = buffer.area;
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let mut column = x;
            let found = wanted.chars().all(|character| {
                let same = column < area.right()
                    && buffer[(column, y)].symbol() == character.encode_utf8(&mut [0; 4]);
                column += 1;
                same
            });
            if found {
                return (x, y);
            }
        }
    }
    panic!("{wanted:?} is not on the screen:\n{}", text(buffer));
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

/// A left click at a terminal cell: a press and a release.
pub fn click(column: u16, row: u16) -> [Event; 2] {
    [
        Event::Mouse(mouse(MouseEventKind::Down(MouseButton::Left), column, row)),
        Event::Mouse(mouse(MouseEventKind::Up(MouseButton::Left), column, row)),
    ]
}
