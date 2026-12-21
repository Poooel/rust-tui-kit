//! Input: movement keys, list selection, mouse rows and text fields.

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;
use unicode_width::UnicodeWidthStr;

use crate::theme::TEXT;
use crate::widgets::Shortcut;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Start,
    End,
}

/// Reads a movement key: the arrows and h/j/k/l, PageUp and PageDown, Home and g, End and G.
pub fn movement(key: &KeyEvent) -> Option<Move> {
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    Some(match key.code {
        KeyCode::Up | KeyCode::Char('k') => Move::Up,
        KeyCode::Down | KeyCode::Char('j') => Move::Down,
        KeyCode::Left | KeyCode::Char('h') => Move::Left,
        KeyCode::Right | KeyCode::Char('l') => Move::Right,
        KeyCode::PageUp => Move::PageUp,
        KeyCode::PageDown => Move::PageDown,
        KeyCode::Home | KeyCode::Char('g') => Move::Start,
        KeyCode::End | KeyCode::Char('G') => Move::End,
        _ => return None,
    })
}

/// Moves index by delta inside a list of len items.
pub fn moved_index(index: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    index.saturating_add_signed(delta).min(len - 1)
}

/// Keeps index inside a list of len items.
pub fn clamp_index(index: usize, len: usize) -> usize {
    if len == 0 { 0 } else { index.min(len - 1) }
}

/// The row of the mouse pointer inside area, counted from the top of area. None when the
/// pointer is outside area.
pub fn mouse_row(area: Rect, mouse: &MouseEvent) -> Option<usize> {
    area.contains(Position::new(mouse.column, mouse.row))
        .then(|| usize::from(mouse.row - area.y))
}

/// The marker in front of the selected row of a list.
pub const SELECTED_MARKER: char = '>';

/// A text input with a shortcut label, as a filter. The label shows ": text" while the field
/// is edited or holds text.
#[derive(Clone, Debug)]
pub struct TextField {
    shortcut: Shortcut,
    color: Color,
    input: Input,
    editing: bool,
}

/// What a key did to a text field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldEvent {
    /// The text changed.
    Edited,
    /// The key did not change the text.
    Unchanged,
    /// Editing ended with Enter, or with Esc on an empty field. The text stays.
    Finished,
    /// Esc cleared the text and ended editing.
    Cleared,
    /// Up or Down ended editing. The caller handles the key as a normal key.
    Leave,
}

impl TextField {
    /// Makes a field with a label and its key. color is the label color while the field is
    /// edited or holds text.
    pub fn new(label: &str, key: &str, color: Color) -> Self {
        Self {
            shortcut: Shortcut::new(label, key),
            color,
            input: Input::default(),
            editing: false,
        }
    }

    pub fn value(&self) -> &str {
        self.input.value()
    }

    /// Replaces the text and puts the cursor at its end.
    pub fn set_value(&mut self, value: &str) {
        self.input = Input::new(value.to_owned());
    }

    pub fn is_editing(&self) -> bool {
        self.editing
    }

    /// True while the field is edited or holds text.
    pub fn is_applied(&self) -> bool {
        self.editing || !self.value().is_empty()
    }

    pub fn start(&mut self) {
        self.editing = true;
    }

    /// Ends editing and clears the text. Returns true when the text changed.
    pub fn clear(&mut self) -> bool {
        self.editing = false;
        let changed = !self.value().is_empty();
        self.input.reset();
        changed
    }

    /// Handles a key while the field is edited. Enter keeps the text, Esc clears it, Up and
    /// Down end editing. tui-input handles the other keys.
    pub fn handle_key(&mut self, key: KeyEvent) -> FieldEvent {
        match key.code {
            KeyCode::Enter => {
                self.editing = false;
                FieldEvent::Finished
            }
            KeyCode::Esc => {
                if self.clear() {
                    FieldEvent::Cleared
                } else {
                    FieldEvent::Finished
                }
            }
            KeyCode::Up | KeyCode::Down => {
                self.editing = false;
                FieldEvent::Leave
            }
            _ => {
                let previous = self.value().to_owned();
                self.input.handle_event(&Event::Key(key));
                if self.value() == previous {
                    FieldEvent::Unchanged
                } else {
                    FieldEvent::Edited
                }
            }
        }
    }

    /// The label, then ": text" while the field is applied.
    pub fn spans(&self) -> Vec<Span<'static>> {
        if !self.is_applied() {
            return self.shortcut.spans();
        }
        let mut spans = self.shortcut.clone().color(self.color).spans();
        spans.push(Span::styled(
            format!(": {}", self.value()),
            Style::default().fg(TEXT),
        ));
        spans
    }

    /// The key that a click on each column of spans sends: the key of the field.
    pub(crate) fn column_keys(&self) -> Vec<Option<KeyCode>> {
        let mut keys = self.shortcut.column_keys();
        let width = self.spans().iter().map(Span::width).sum();
        let key = keys.first().copied().flatten();
        keys.resize(width, key);
        keys
    }

    /// The column of the text cursor inside spans.
    pub fn cursor_offset(&self) -> usize {
        self.shortcut.label().width() + ": ".len() + self.input.visual_cursor()
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyModifiers, MouseEventKind};

    use super::*;
    use crate::testing::{ctrl, key, mouse};
    use crate::theme::{ACCENT, MUTED};

    fn typed(field: &mut TextField, text: &str) {
        for character in text.chars() {
            field.handle_key(key(KeyCode::Char(character)));
        }
    }

    #[test]
    fn reads_arrows_and_vim_keys_but_not_control_keys() {
        assert_eq!(movement(&key(KeyCode::Char('j'))), Some(Move::Down));
        assert_eq!(movement(&key(KeyCode::Up)), Some(Move::Up));
        assert_eq!(
            movement(&KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT)),
            Some(Move::End)
        );
        assert_eq!(movement(&ctrl('h')), None);
        assert_eq!(movement(&key(KeyCode::Char('x'))), None);
    }

    #[test]
    fn moving_selection_stays_inside_the_list() {
        assert_eq!(moved_index(0, 3, -1), 0);
        assert_eq!(moved_index(1, 3, 5), 2);
        assert_eq!(moved_index(4, 0, 1), 0);
        assert_eq!(clamp_index(7, 3), 2);
        assert_eq!(clamp_index(7, 0), 0);
    }

    #[test]
    fn enter_keeps_the_text_and_esc_clears_it() {
        let mut field = TextField::new("filter", "f", ACCENT);
        field.start();
        typed(&mut field, "ab");

        assert_eq!(field.handle_key(key(KeyCode::Enter)), FieldEvent::Finished);
        assert_eq!(field.value(), "ab");
        assert!(!field.is_editing());
        assert!(field.is_applied());

        field.start();
        assert_eq!(field.handle_key(key(KeyCode::Esc)), FieldEvent::Cleared);
        assert_eq!(field.value(), "");
        assert!(!field.is_applied());

        field.start();
        assert_eq!(field.handle_key(key(KeyCode::Esc)), FieldEvent::Finished);
    }

    #[test]
    fn arrows_leave_the_field_and_backspace_works_in_both_encodings() {
        let mut field = TextField::new("filter", "f", ACCENT);
        field.start();
        typed(&mut field, "abc");

        assert_eq!(
            field.handle_key(key(KeyCode::Backspace)),
            FieldEvent::Edited
        );
        assert_eq!(field.handle_key(ctrl('h')), FieldEvent::Edited);
        assert_eq!(field.value(), "a");
        assert_eq!(field.handle_key(key(KeyCode::Down)), FieldEvent::Leave);
        assert!(!field.is_editing());
    }

    #[test]
    fn shows_the_text_and_the_field_color_while_applied() {
        let mut field = TextField::new("- exclude", "-", ACCENT);
        assert_eq!(field.spans()[2].style.fg, Some(MUTED));

        field.start();
        typed(&mut field, "xy");
        let spans = field.spans();
        let text: String = spans.iter().map(|span| span.content.as_ref()).collect();

        assert_eq!(text, "- exclude: xy");
        assert_eq!(spans[2].style.fg, Some(ACCENT));
        assert_eq!(field.cursor_offset(), "- exclude: xy".len());
    }

    #[test]
    fn finds_the_mouse_row_inside_an_area() {
        let area = Rect::new(2, 3, 10, 4);
        let at = |column, row| mouse(MouseEventKind::ScrollDown, column, row);

        assert_eq!(mouse_row(area, &at(2, 3)), Some(0));
        assert_eq!(mouse_row(area, &at(11, 6)), Some(3));
        assert_eq!(mouse_row(area, &at(12, 6)), None);
        assert_eq!(mouse_row(area, &at(5, 7)), None);
    }
}
