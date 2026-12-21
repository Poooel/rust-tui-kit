//! The frame that a tool draws in, and the clickable labels in it.

use std::ops::{Deref, DerefMut};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Position, Rect};

/// A frame and the clickable labels drawn in it. It derefs to the frame, so all frame
/// methods work on it.
pub struct Ui<'frame, 'buffer> {
    frame: &'frame mut Frame<'buffer>,
    clicks: Clicks,
    typing: bool,
}

/// The area of a label and the key that a click on it sends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Button {
    pub area: Rect,
    pub key: KeyCode,
}

/// The clickable labels of one frame.
#[derive(Debug, Default)]
pub(crate) struct Clicks {
    /// The whole frame.
    area: Rect,
    buttons: Vec<Button>,
    popup: Option<Rect>,
}

impl Clicks {
    /// The label under position. A label drawn later is on top.
    pub fn button_at(&self, position: Position) -> Option<Button> {
        self.buttons
            .iter()
            .rev()
            .find(|button| button.area.contains(position))
            .copied()
    }

    /// What a click at position presses: the label under it, or the whole area outside an
    /// open popup, which closes the popup with Esc.
    pub fn target_at(&self, position: Position) -> Option<Button> {
        self.button_at(position).or_else(|| {
            self.popup
                .filter(|popup| !popup.contains(position))
                .map(|_| Button {
                    area: self.area,
                    key: KeyCode::Esc,
                })
        })
    }

    /// True while a popup is open. The mouse is then for the popup only.
    pub fn has_popup(&self) -> bool {
        self.popup.is_some()
    }
}

impl<'frame, 'buffer> Ui<'frame, 'buffer> {
    pub(crate) fn new(frame: &'frame mut Frame<'buffer>) -> Self {
        let area = frame.area();
        Self {
            frame,
            clicks: Clicks {
                area,
                ..Clicks::default()
            },
            typing: false,
        }
    }

    pub(crate) fn into_clicks(self) -> Clicks {
        self.clicks
    }

    /// Makes a label that starts at start clickable. keys has the key of each column, None
    /// for a column that is not clickable. Only the columns inside visible are clickable.
    pub(crate) fn add_label(&mut self, start: Position, keys: &[Option<KeyCode>], visible: Rect) {
        if self.typing {
            return;
        }
        for (offset, key) in keys.iter().enumerate() {
            let Ok(offset) = u16::try_from(offset) else {
                break;
            };
            let position = Position::new(start.x.saturating_add(offset), start.y);
            let Some(key) = *key else {
                continue;
            };
            if !visible.contains(position) {
                continue;
            }
            match self.clicks.buttons.last_mut() {
                Some(button)
                    if button.key == key
                        && button.area.y == position.y
                        && button.area.right() == position.x =>
                {
                    button.area.width += 1;
                }
                _ => self.clicks.buttons.push(Button {
                    area: Rect::new(position.x, position.y, 1, 1),
                    key,
                }),
            }
        }
    }

    /// Stops all labels while a text field takes the keys, because a click would type the
    /// key of the label. A popup starts new labels.
    pub(crate) fn start_typing(&mut self) {
        self.typing = true;
        self.clicks.buttons.clear();
    }

    /// Opens a popup over area. The labels under it stop working.
    pub(crate) fn open_popup(&mut self, area: Rect) {
        self.typing = false;
        self.clicks.buttons.clear();
        self.clicks.popup = Some(area);
    }
}

impl<'buffer> Deref for Ui<'_, 'buffer> {
    type Target = Frame<'buffer>;

    fn deref(&self) -> &Self::Target {
        self.frame
    }
}

impl DerefMut for Ui<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.frame
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    use super::*;

    /// Draws into a test terminal and returns the buffer and the clickable labels.
    pub(crate) fn draw_labels(
        width: u16,
        height: u16,
        draw: impl FnOnce(&mut Ui),
    ) -> (Buffer, Vec<Button>) {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
        let mut buttons = Vec::new();
        terminal
            .draw(|frame| {
                let mut ui = Ui::new(frame);
                draw(&mut ui);
                buttons = ui.into_clicks().buttons;
            })
            .expect("test draw");
        (terminal.backend().buffer().clone(), buttons)
    }

    /// The text under each label, with its key.
    pub(crate) fn label_texts(buffer: &Buffer, buttons: &[Button]) -> Vec<(String, KeyCode)> {
        buttons
            .iter()
            .map(|button| {
                let text = button
                    .area
                    .positions()
                    .map(|position| buffer[position].symbol())
                    .collect();
                (text, button.key)
            })
            .collect()
    }

    #[test]
    fn joins_the_columns_of_one_key_and_skips_hidden_columns() {
        let a = Some(KeyCode::Char('a'));
        let b = Some(KeyCode::Char('b'));
        let (_, buttons) = draw_labels(10, 1, |ui| {
            ui.add_label(
                Position::new(1, 0),
                &[a, a, None, b, b, b],
                Rect::new(0, 0, 6, 1),
            );
        });

        assert_eq!(
            buttons,
            [
                Button {
                    area: Rect::new(1, 0, 2, 1),
                    key: KeyCode::Char('a')
                },
                Button {
                    area: Rect::new(4, 0, 2, 1),
                    key: KeyCode::Char('b')
                },
            ]
        );
    }
}
