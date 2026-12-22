//! The searchable help overlay.

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::theme::{ACCENT, ERROR, WARNING, base_style};
use crate::ui::Ui;
use crate::widgets::{centered, centered_scroll, highlighted_spans, match_ranges, popup};

const QUERY_LABEL: &str = "find: ";
const NO_MATCH: &str = "  no match";

/// The global keys that the kit handles in every tool.
const KIT_GLOBAL_KEYS: [(&str, &str); 2] =
    [("q / ctrl-c", "quit"), ("? / esc", "open or close help")];

/// The text of the help: the global keys, the sections of the tool and an optional
/// footer line.
#[derive(Clone, Debug, Default)]
pub struct HelpContent {
    global: Vec<(String, String)>,
    sections: Vec<(String, Vec<(String, String)>)>,
    footer: Option<Line<'static>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LineKind {
    Heading,
    Text,
}

impl HelpContent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a global key after the quit and help keys of the kit.
    #[must_use]
    pub fn global(mut self, keys: impl Into<String>, description: impl Into<String>) -> Self {
        self.global.push((keys.into(), description.into()));
        self
    }

    /// Adds a section with (keys, description) entries.
    #[must_use]
    pub fn section<K, D>(
        mut self,
        heading: impl Into<String>,
        entries: impl IntoIterator<Item = (K, D)>,
    ) -> Self
    where
        K: Into<String>,
        D: Into<String>,
    {
        let entries = entries
            .into_iter()
            .map(|(keys, description)| (keys.into(), description.into()))
            .collect();
        self.sections.push((heading.into(), entries));
        self
    }

    /// Adds a line below the help text, after an empty line, outside the scrolled area.
    #[must_use]
    pub fn footer(mut self, footer: Line<'static>) -> Self {
        self.footer = Some(footer);
        self
    }

    /// The help as plain text lines, as the overlay shows them.
    pub fn text(&self) -> Vec<String> {
        self.lines().into_iter().map(|(text, _)| text).collect()
    }

    fn lines(&self) -> Vec<(String, LineKind)> {
        let global = KIT_GLOBAL_KEYS
            .iter()
            .map(|&(keys, description)| (keys.to_owned(), description.to_owned()))
            .chain(self.global.iter().cloned())
            .collect::<Vec<_>>();
        let sections = std::iter::once(("global", &global)).chain(
            self.sections
                .iter()
                .map(|(heading, entries)| (heading.as_str(), entries)),
        );
        let key_width = global
            .iter()
            .chain(self.sections.iter().flat_map(|(_, entries)| entries))
            .map(|(keys, _)| keys.chars().count())
            .max()
            .unwrap_or(0);

        let mut lines = Vec::new();
        for (heading, entries) in sections {
            if !lines.is_empty() {
                lines.push((String::new(), LineKind::Text));
            }
            lines.push((heading.to_owned(), LineKind::Heading));
            lines.extend(entries.iter().map(|(keys, description)| {
                (
                    format!("  {keys:<key_width$}  {description}"),
                    LineKind::Text,
                )
            }));
        }
        lines
    }
}

/// The empty columns at each side of the help.
const PADDING_COLUMNS: u16 = 2;

/// The part of the screen that the help uses when its content is smaller.
fn percent_of(size: u16) -> u16 {
    (u32::from(size) * 70 / 100) as u16
}

/// The open state, the search query and the scroll position of the help overlay.
#[derive(Debug, Default)]
pub struct Help {
    open: bool,
    query: Input,
    /// The first visible line that the mouse chose. Without it, the first match is visible.
    top: Option<usize>,
}

impl Help {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn query(&self) -> &str {
        self.query.value()
    }

    /// Opens the help with an empty query.
    pub fn open(&mut self) {
        self.query.reset();
        self.top = None;
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.reset();
    }

    /// Handles a key while the help is open: ? and Esc close it, other keys edit the query.
    pub fn handle_key(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
            self.close();
        } else {
            self.query.handle_event(&Event::Key(key));
            self.top = None;
        }
    }

    pub(crate) fn scroll_to(&mut self, top: usize) {
        self.top = Some(top);
    }

    /// Draws the help in the center of the screen. It uses 70% of the screen, or more when the
    /// content needs it. A low screen has no empty rows around the content.
    pub fn draw(&self, ui: &mut Ui, content: &HelpContent) {
        let lines = content.lines();
        // The footer has an empty line above it.
        let footer_height = if content.footer.is_some() { 2 } else { 0 };
        let text_width = lines
            .iter()
            .map(|(text, _)| text.chars().count())
            .chain(content.footer.iter().map(Line::width))
            .max()
            .unwrap_or(0);
        let screen = ui.area().inner(Margin::new(2, 1));
        // Two border columns, the padding, and one column for the cursor.
        let width = u16::try_from(text_width + 3)
            .unwrap_or(u16::MAX)
            .saturating_add(2 * PADDING_COLUMNS);
        // Two border rows and the query.
        let height = u16::try_from(lines.len() + 3)
            .unwrap_or(u16::MAX)
            .saturating_add(footer_height);
        // One row above the query, one below it, and one at the end.
        let padded_height = height.saturating_add(3);
        let padding = u16::from(padded_height <= screen.height);
        let height = if padding > 0 { padded_height } else { height };
        let area = centered(
            Constraint::Length(width.max(percent_of(screen.width))),
            Constraint::Length(height.max(percent_of(screen.height))),
            screen,
        );
        let popup_inner = popup(ui, area, ACCENT, Some("help"));
        let inner = popup_inner.inner(Margin::new(PADDING_COLUMNS, padding));
        let [query_area, _, text_area, footer_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(padding),
            Constraint::Min(0),
            Constraint::Length(footer_height),
        ])
        .areas(inner);

        let query = self.query.value();
        let first_match = (!query.is_empty())
            .then(|| {
                lines
                    .iter()
                    .position(|(text, _)| !match_ranges(text, query).is_empty())
            })
            .flatten();
        let mut query_spans = vec![
            Span::styled(QUERY_LABEL, Style::default().fg(ACCENT)),
            Span::raw(query.to_owned()),
        ];
        if !query.is_empty() && first_match.is_none() {
            query_spans.push(Span::styled(NO_MATCH, Style::default().fg(ERROR)));
        }
        ui.render_widget(
            Paragraph::new(Line::from(query_spans)).style(base_style()),
            query_area,
        );

        let text = lines
            .iter()
            .map(|(text, kind)| {
                let line = Line::from(highlighted_spans(text, &match_ranges(text, query)));
                match kind {
                    LineKind::Heading => {
                        line.style(Style::default().fg(WARNING).add_modifier(Modifier::BOLD))
                    }
                    LineKind::Text => line,
                }
            })
            .collect::<Vec<_>>();
        let height = usize::from(text_area.height);
        let last = text.len().saturating_sub(height);
        let scroll = self.top.map_or_else(
            || centered_scroll(first_match.unwrap_or(0), text.len(), height),
            |top| top.min(last),
        );
        ui.render_widget(
            Paragraph::new(text)
                .style(base_style())
                .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
            text_area,
        );
        // The bar is on the border, outside the padding.
        let bar_area = Rect {
            y: text_area.y,
            height: text_area.height,
            ..popup_inner
        };
        ui.scroll_bar("help", bar_area, scroll, last);
        if let Some(footer) = &content.footer {
            ui.render_widget(
                Paragraph::new(vec![Line::default(), footer.clone()]).style(base_style()),
                footer_area,
            );
        }

        let cursor_x = query_area
            .x
            .saturating_add(QUERY_LABEL.len() as u16)
            .saturating_add(u16::try_from(self.query.visual_cursor()).unwrap_or(u16::MAX))
            .min(query_area.right().saturating_sub(1));
        ui.set_cursor_position((cursor_x, query_area.y));
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::testing::{key, render, row};
    use crate::theme::BACKGROUND;

    fn content() -> HelpContent {
        HelpContent::new().global("tab", "change pane").section(
            "files",
            [("up/down, j/k", "select a file"), ("f", "edit the filter")],
        )
    }

    #[test]
    fn aligns_entries_and_adds_the_global_keys() {
        assert_eq!(
            content().text(),
            [
                "global",
                "  q / ctrl-c    quit",
                "  ? / esc       open or close help",
                "  tab           change pane",
                "",
                "files",
                "  up/down, j/k  select a file",
                "  f             edit the filter",
            ]
        );
    }

    #[test]
    fn query_keys_edit_the_search_and_close_the_help() {
        let mut help = Help::default();
        help.open();

        help.handle_key(key(KeyCode::Char('f')));
        assert_eq!(help.query(), "f");
        help.handle_key(key(KeyCode::Char('?')));
        assert!(!help.is_open());

        help.open();
        assert_eq!(help.query(), "");
        help.handle_key(key(KeyCode::Esc));
        assert!(!help.is_open());
    }

    #[test]
    fn draws_the_query_and_highlights_matches() {
        let mut help = Help::default();
        help.open();
        for character in "FILTER".chars() {
            help.handle_key(key(KeyCode::Char(character)));
        }

        let buffer = render(60, 20, |ui| help.draw(ui, &content()));
        let rows = (0..20).map(|y| row(&buffer, y)).collect::<Vec<_>>();

        let query_row = rows
            .iter()
            .position(|row| row.contains("find: FILTER"))
            .unwrap();
        assert!(rows[query_row - 2].contains("help"));
        let match_row = rows
            .iter()
            .position(|row| row.contains("edit the filter"))
            .unwrap();
        let x = rows[match_row].find("filter").unwrap();
        let x = rows[match_row][..x].chars().count() as u16;
        assert_eq!(buffer[(x, match_row as u16)].bg, crate::theme::MATCH);
        assert_eq!(buffer[(x, match_row as u16)].fg, BACKGROUND);
    }

    #[test]
    fn reports_a_query_without_match() {
        let mut help = Help::default();
        help.open();
        help.handle_key(key(KeyCode::Char('z')));

        let buffer = render(60, 20, |ui| help.draw(ui, &content()));

        assert!((0..20).any(|y| row(&buffer, y).contains("find: z  no match")));
    }

    #[test]
    fn scrolls_to_center_the_first_match() {
        let mut content = HelpContent::new();
        for index in 0..40 {
            content = content.section(
                format!("section {index}"),
                [("x", format!("entry {index}"))],
            );
        }
        let mut help = Help::default();
        help.open();
        for character in "entry 30".chars() {
            help.handle_key(key(KeyCode::Char(character)));
        }

        let buffer = render(60, 20, |ui| help.draw(ui, &content));
        let rows = (0..20).map(|y| row(&buffer, y)).collect::<Vec<_>>();
        let match_row = rows
            .iter()
            .position(|row| row.contains("entry 30") && !row.contains("find:"))
            .unwrap();

        assert!((8..=12).contains(&match_row), "row {match_row}");
    }

    #[test]
    fn shows_the_footer_below_the_text() {
        let content = content().footer(Line::from("recording disabled"));
        let mut help = Help::default();
        help.open();

        let buffer = render(60, 20, |ui| help.draw(ui, &content));
        let rows = (0..20).map(|y| row(&buffer, y)).collect::<Vec<_>>();
        let footer = rows
            .iter()
            .position(|row| row.contains("recording disabled"))
            .unwrap();
        let last = rows
            .iter()
            .position(|row| row.contains("edit the filter"))
            .unwrap();

        assert_eq!(footer, last + 2);
        assert!(rows[footer + 2].contains('╰'));
    }

    #[test]
    fn uses_most_of_a_large_screen_and_no_empty_rows_on_a_low_one() {
        let mut help = Help::default();
        help.open();
        let rows = |width, height| {
            let buffer = render(width, height, |ui| help.draw(ui, &content()));
            (0..height).map(|y| row(&buffer, y)).collect::<Vec<_>>()
        };

        let large = rows(104, 42);
        let top = large.iter().position(|row| row.contains('╭')).unwrap();
        assert_eq!(large[top].trim().chars().count(), 70);
        assert_eq!(
            large.iter().filter(|row| !row.trim().is_empty()).count(),
            28
        );
        assert!(large[top + 2].contains("│  find:"));

        // All eight lines of the content are visible.
        let low = rows(60, 13);
        assert!(low[2].contains("find:"));
        assert!(low[10].contains("edit the filter"));
    }
}
