//! The frame that a tool draws in, and the clickable labels in it.

use std::ops::{Deref, DerefMut};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::widgets::Paragraph;

use crate::theme::{ACCENT, BACKGROUND};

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

/// A scroll bar on the right border of a panel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ScrollBar {
    pub name: &'static str,
    /// The border cells that the mark moves on.
    track: Rect,
    top: usize,
    /// The largest value of top. It is not 0.
    last: usize,
}

impl ScrollBar {
    /// The row of the mark. The first and the last row show only the start and the end.
    fn row(&self) -> usize {
        let end = usize::from(self.track.height - 1);
        if self.top == 0 {
            0
        } else if self.top >= self.last {
            end
        } else {
            rounded(self.top * end, self.last)
                .clamp(1, end.saturating_sub(1).max(1))
                .min(end)
        }
    }

    /// Moves the mark to the screen row y and returns the new top. None if nothing changes.
    pub fn move_to(&mut self, y: u16) -> Option<usize> {
        let end = self.track.height - 1;
        let row = usize::from(y.saturating_sub(self.track.y).min(end));
        let top = rounded(row * self.last, usize::from(end).max(1));
        // One row can stand for many lines, so a press on the mark must not move it.
        if row == self.row() || top == self.top {
            return None;
        }
        self.top = top;
        Some(top)
    }

    /// Moves the lines by delta and returns the new top.
    pub fn move_by(&mut self, delta: isize) -> usize {
        self.top = self.top.saturating_add_signed(delta).min(self.last);
        self.top
    }
}

fn rounded(value: usize, divisor: usize) -> usize {
    (value + divisor / 2) / divisor
}

/// The clickable labels and the scroll bars of one frame.
#[derive(Debug, Default)]
pub(crate) struct Clicks {
    /// The whole frame.
    area: Rect,
    buttons: Vec<Button>,
    bars: Vec<ScrollBar>,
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

    /// The scroll bar under position.
    pub fn bar_at(&self, position: Position) -> Option<&ScrollBar> {
        self.bars.iter().find(|bar| bar.track.contains(position))
    }

    pub fn bar_mut(&mut self, name: &str) -> Option<&mut ScrollBar> {
        self.bars.iter_mut().find(|bar| bar.name == name)
    }

    /// The scroll bar of the open popup, if position is in the popup.
    pub fn popup_bar_mut(&mut self, position: Position) -> Option<&mut ScrollBar> {
        self.popup.filter(|popup| popup.contains(position))?;
        self.bars.first_mut()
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

    /// Draws the scroll position on the right border of a panel. inner is the area inside the
    /// border, top is the first visible line and last is the largest value of top. Nothing
    /// is drawn if all lines fit. The user can click and drag the bar, and the kit then calls
    /// `Tool::scroll_to` with name. In a popup, the wheel moves the bar too. Each bar of a
    /// frame has its own name, and a popup has at most one bar.
    pub fn scroll_bar(&mut self, name: &'static str, inner: Rect, top: usize, last: usize) {
        if inner.is_empty() || last == 0 {
            return;
        }
        let bar = ScrollBar {
            name,
            track: Rect::new(inner.right(), inner.y, 1, inner.height),
            top,
            last,
        };
        let mark = Rect::new(bar.track.x, bar.track.y + bar.row() as u16, 1, 1);
        let style = Style::default().fg(ACCENT).bg(BACKGROUND);
        self.render_widget(Paragraph::new("█").style(style), mark);
        self.clicks.bars.push(bar);
    }

    /// Makes a label that starts at start clickable. keys has the key of each column.
    /// Only the columns inside visible are clickable.
    pub(crate) fn add_label(&mut self, start: Position, keys: &[KeyCode], visible: Rect) {
        if self.typing {
            return;
        }
        for (offset, &key) in keys.iter().enumerate() {
            let Ok(offset) = u16::try_from(offset) else {
                break;
            };
            let position = Position::new(start.x.saturating_add(offset), start.y);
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

    /// Opens a popup over area. The labels and scroll bars under it stop working.
    pub(crate) fn open_popup(&mut self, area: Rect) {
        self.typing = false;
        self.clicks.buttons.clear();
        self.clicks.bars.clear();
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

    fn bar(height: u16, top: usize, last: usize) -> ScrollBar {
        ScrollBar {
            name: "bar",
            track: Rect::new(9, 5, 1, height),
            top,
            last,
        }
    }

    #[test]
    fn the_end_rows_show_only_the_start_and_the_end() {
        assert_eq!(bar(10, 0, 1000).row(), 0);
        assert_eq!(bar(10, 1, 1000).row(), 1);
        assert_eq!(bar(10, 999, 1000).row(), 8);
        assert_eq!(bar(10, 1000, 1000).row(), 9);
        assert_eq!(bar(2, 5, 10).row(), 1);
        assert_eq!(bar(1, 5, 10).row(), 0);
    }

    #[test]
    fn the_mark_stays_under_the_pointer() {
        for last in [9, 10, 57, 300_000] {
            for row in 1..10 {
                let mut bar = bar(10, 0, last);
                assert!(bar.move_to(5 + row).is_some());
                assert_eq!(bar.row(), usize::from(row));
                assert_eq!(bar.move_to(5 + row), None);
            }
        }
        assert_eq!(bar(10, 500, 1000).move_to(0), Some(0));
        assert_eq!(bar(10, 500, 1000).move_to(99), Some(1000));
        assert_eq!(bar(1, 0, 10).move_to(5), None);
    }

    #[test]
    fn joins_the_columns_of_one_key_and_skips_hidden_columns() {
        let a = KeyCode::Char('a');
        let b = KeyCode::Char('b');
        let (_, buttons) = draw_labels(10, 1, |ui| {
            ui.add_label(Position::new(1, 0), &[a, a, b, b, b], Rect::new(0, 0, 5, 1));
        });

        assert_eq!(
            buttons,
            [
                Button {
                    area: Rect::new(1, 0, 2, 1),
                    key: KeyCode::Char('a')
                },
                Button {
                    area: Rect::new(3, 0, 2, 1),
                    key: KeyCode::Char('b')
                },
            ]
        );
    }
}
