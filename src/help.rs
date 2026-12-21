//! The searchable help overlay.

use ratatui::Frame;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Margin};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::theme::{ACCENT, ERROR, WARNING, base_style};
use crate::widgets::{centered, centered_scroll, highlighted_spans, match_ranges, popup};

const QUERY_LABEL: &str = "find: ";
const NO_MATCH: &str = "  no match";

/// The global keys that the kit handles in every tool.
const KIT_GLOBAL_KEYS: [(&str, &str); 2] =
    [("q / ctrl-c", "quit"), ("? / esc", "open or close help")];

/// The text of the help: a title, the global keys, the sections of the tool and an optional
/// footer line.
#[derive(Clone, Debug, Default)]
pub struct HelpContent {
    title: String,
    global: Vec<(String, String)>,
    sections: Vec<(String, Vec<(String, String)>)>,
    footer: Option<Line<'static>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LineKind {
    Title,
    Heading,
    Text,
}

impl HelpContent {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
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

    /// Adds a line below the help text, outside the scrolled area.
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

        let mut lines = vec![(self.title.clone(), LineKind::Title)];
        for (heading, entries) in sections {
            lines.push((String::new(), LineKind::Text));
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

/// The open state and the search query of the help overlay.
#[derive(Debug, Default)]
pub struct Help {
    open: bool,
    query: Input,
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
        }
    }

    /// Draws the help in the center of the screen. The size comes from the content and is
    /// limited to the screen.
    pub fn draw(&self, frame: &mut Frame, content: &HelpContent) {
        let lines = content.lines();
        let footer_height = u16::from(content.footer.is_some());
        let text_width = lines
            .iter()
            .map(|(text, _)| text.chars().count())
            .chain(content.footer.iter().map(Line::width))
            .max()
            .unwrap_or(0);
        let width = u16::try_from(text_width + 3).unwrap_or(u16::MAX);
        let height = u16::try_from(lines.len() + 3)
            .unwrap_or(u16::MAX)
            .saturating_add(footer_height);
        let area = centered(
            Constraint::Length(width),
            Constraint::Length(height),
            frame.area().inner(Margin::new(2, 1)),
        );
        let inner = popup(frame, area, ACCENT, Some("help"));
        let [query_area, text_area, footer_area] = Layout::vertical([
            Constraint::Length(1),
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
        frame.render_widget(
            Paragraph::new(Line::from(query_spans)).style(base_style()),
            query_area,
        );

        let text = lines
            .iter()
            .map(|(text, kind)| {
                let line = Line::from(highlighted_spans(text, &match_ranges(text, query)));
                match kind {
                    LineKind::Title => {
                        line.style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
                    }
                    LineKind::Heading => {
                        line.style(Style::default().fg(WARNING).add_modifier(Modifier::BOLD))
                    }
                    LineKind::Text => line,
                }
            })
            .collect::<Vec<_>>();
        let scroll = centered_scroll(
            first_match.unwrap_or(0),
            text.len(),
            usize::from(text_area.height),
        );
        frame.render_widget(
            Paragraph::new(text)
                .style(base_style())
                .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
            text_area,
        );
        if let Some(footer) = &content.footer {
            frame.render_widget(
                Paragraph::new(footer.clone()).style(base_style()),
                footer_area,
            );
        }

        let cursor_x = query_area
            .x
            .saturating_add(QUERY_LABEL.len() as u16)
            .saturating_add(u16::try_from(self.query.visual_cursor()).unwrap_or(u16::MAX))
            .min(query_area.right().saturating_sub(1));
        frame.set_cursor_position((cursor_x, query_area.y));
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::testing::{key, render, row};
    use crate::theme::BACKGROUND;

    fn content() -> HelpContent {
        HelpContent::new("rust tool")
            .global("tab", "change pane")
            .section(
                "files",
                [("up/down, j/k", "select a file"), ("f", "edit the filter")],
            )
    }

    #[test]
    fn aligns_entries_and_adds_the_global_keys() {
        assert_eq!(
            content().text(),
            [
                "rust tool",
                "",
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

        let buffer = render(60, 20, |frame| help.draw(frame, &content()));
        let rows = (0..20).map(|y| row(&buffer, y)).collect::<Vec<_>>();

        let query_row = rows
            .iter()
            .position(|row| row.contains("find: FILTER"))
            .unwrap();
        assert!(rows[query_row - 1].contains("help"));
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

        let buffer = render(60, 20, |frame| help.draw(frame, &content()));

        assert!((0..20).any(|y| row(&buffer, y).contains("find: z  no match")));
    }

    #[test]
    fn scrolls_to_center_the_first_match() {
        let mut content = HelpContent::new("long");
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

        let buffer = render(60, 20, |frame| help.draw(frame, &content));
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

        let buffer = render(60, 20, |frame| help.draw(frame, &content));
        let rows = (0..20).map(|y| row(&buffer, y)).collect::<Vec<_>>();
        let footer = rows
            .iter()
            .position(|row| row.contains("recording disabled"))
            .unwrap();
        let last = rows
            .iter()
            .position(|row| row.contains("edit the filter"))
            .unwrap();

        assert_eq!(footer, last + 1);
        assert!(rows[footer + 1].contains('╰'));
    }
}
