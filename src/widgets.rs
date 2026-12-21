//! Drawing helpers: borders, panels, popups, shortcut labels, glow and highlights.

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, TitlePosition};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::input::TextField;
use crate::theme::{ACCENT, BACKGROUND, MATCH, MUTED, base_style};

/// The time that a glow band needs to cross its text.
pub const GLOW_PERIOD: Duration = Duration::from_secs(1);

/// The distance in characters from the center of a glow band to its edge.
const GLOW_RADIUS: f32 = 3.0;

/// The columns before the content of a left-aligned bottom title: the corner and "─┘ ".
const BOTTOM_TITLE_OFFSET: u16 = 4;

/// The columns around a right-aligned title in the outer frame: "╭─┐ " and " ┌─╮".
const FRAME_TITLE_BORDER: usize = 8;

/// The space between two items in a border.
const ITEM_SEPARATOR: &str = "  ";

/// Returns an area of the given size in the center of area.
pub fn centered(width: Constraint, height: Constraint, area: Rect) -> Rect {
    let [area] = Layout::vertical([height]).flex(Flex::Center).areas(area);
    let [area] = Layout::horizontal([width]).flex(Flex::Center).areas(area);
    area
}

/// Puts content between border joints, as "─┐ content ┌─" in a top border.
pub fn border_title<'a>(content: Line<'a>, position: TitlePosition, color: Color) -> Line<'a> {
    let (left, right) = match position {
        TitlePosition::Top => ("─┐ ", " ┌─"),
        TitlePosition::Bottom => ("─┘ ", " └─"),
    };
    let border_style = Style::default().fg(color);
    let mut spans = vec![Span::styled(left, border_style)];
    spans.extend(content.spans.into_iter().map(|mut span| {
        span.style = content.style.patch(span.style);
        span
    }));
    spans.push(Span::styled(right, border_style));
    Line::from(spans)
}

/// A rounded block with the base style and a border in color.
pub fn rounded_block(color: Color) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(color))
        .style(base_style())
}

/// Clears area, draws a rounded block over it and returns the inner area.
pub fn popup(frame: &mut Frame, area: Rect, color: Color, title: Option<&str>) -> Rect {
    frame.render_widget(Clear, area);
    let mut block = rounded_block(color);
    if let Some(title) = title {
        block = block.title_top(border_title(Line::from(title), TitlePosition::Top, color));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// The border around the whole screen, with the status at the top right and the shortcuts
/// at the bottom right. The status is cut at the end when it is wider than the frame.
pub fn app_frame(
    status: Option<Line<'static>>,
    shortcuts: &[Shortcut],
    width: u16,
) -> Block<'static> {
    let mut block = rounded_block(MUTED).title_bottom(
        border_title(shortcut_line(shortcuts), TitlePosition::Bottom, MUTED).right_aligned(),
    );
    if let Some(status) = status {
        let status = truncate_line(
            status,
            usize::from(width).saturating_sub(FRAME_TITLE_BORDER),
        );
        block = block.title_top(border_title(status, TitlePosition::Top, MUTED).right_aligned());
    }
    block
}

/// A label with a key inside it, as "? help" or "filter". The key is drawn in ACCENT.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shortcut {
    label: String,
    key: String,
    color: Color,
}

impl Shortcut {
    /// Makes a MUTED label.
    ///
    /// # Panics
    ///
    /// Panics when the key does not appear in the label (ASCII case-insensitive).
    pub fn new(label: impl Into<String>, key: impl Into<String>) -> Self {
        let shortcut = Self {
            label: label.into(),
            key: key.into(),
            color: MUTED,
        };
        assert!(
            shortcut.key_range().is_some(),
            "shortcut key {:?} must appear in its label {:?}",
            shortcut.key,
            shortcut.label
        );
        shortcut
    }

    /// Sets the color of the label. The key stays ACCENT.
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn label_color(&self) -> Color {
        self.color
    }

    /// The label as one span per character, with the key in ACCENT.
    pub fn spans(&self) -> Vec<Span<'static>> {
        let mut spans = colored_spans(&self.label, self.color);
        self.accent_key(&mut spans);
        spans
    }

    /// Paints the key in ACCENT. spans must have one span per character of the label.
    pub fn accent_key(&self, spans: &mut [Span<'static>]) {
        let (start, end) = self.key_range().expect("Shortcut::new checks the key");
        for span in &mut spans[start..end] {
            span.style = Style::default().fg(ACCENT);
        }
    }

    /// The character range of the first ASCII case-insensitive match of the key.
    fn key_range(&self) -> Option<(usize, usize)> {
        let byte_start = self
            .label
            .to_ascii_lowercase()
            .find(&self.key.to_ascii_lowercase())?;
        let start = self.label[..byte_start].chars().count();
        Some((start, start + self.key.chars().count()))
    }
}

/// Joins shortcut labels with two spaces.
pub fn shortcut_line(shortcuts: &[Shortcut]) -> Line<'static> {
    let mut spans = Vec::new();
    for shortcut in shortcuts {
        push_item(&mut spans, shortcut.spans());
    }
    Line::from(spans)
}

/// A rounded panel with a bold title in the top border and items in the bottom border.
#[derive(Debug)]
pub struct Panel<'a> {
    title: Line<'a>,
    color: Color,
    bottom: Vec<Span<'a>>,
    cursor: Option<usize>,
}

impl<'a> Panel<'a> {
    pub fn new(title: impl Into<Line<'a>>, color: Color) -> Self {
        Self {
            title: title.into(),
            color,
            bottom: Vec::new(),
            cursor: None,
        }
    }

    /// Adds one shortcut label to the bottom border.
    #[must_use]
    pub fn shortcut(self, shortcut: &Shortcut) -> Self {
        self.item(shortcut.spans())
    }

    /// Adds shortcut labels to the bottom border.
    #[must_use]
    pub fn shortcuts(mut self, shortcuts: &[Shortcut]) -> Self {
        for shortcut in shortcuts {
            self = self.shortcut(shortcut);
        }
        self
    }

    /// Adds a text field to the bottom border. While the field is edited, the panel shows the
    /// text cursor in it.
    #[must_use]
    pub fn field(mut self, field: &TextField) -> Self {
        if field.is_editing() {
            let separator = if self.bottom.is_empty() {
                0
            } else {
                ITEM_SEPARATOR.len()
            };
            let start = self.bottom.iter().map(Span::width).sum::<usize>() + separator;
            self.cursor = Some(start + field.cursor_offset());
        }
        self.item(field.spans())
    }

    /// Adds any spans as one item to the bottom border.
    #[must_use]
    pub fn item(mut self, spans: Vec<Span<'a>>) -> Self {
        push_item(&mut self.bottom, spans);
        self
    }

    /// Draws the panel and returns its inner area.
    pub fn render(self, frame: &mut Frame, area: Rect) -> Rect {
        let title = self
            .title
            .patch_style(Style::default().add_modifier(Modifier::BOLD));
        let mut block = rounded_block(self.color).title_top(border_title(
            title,
            TitlePosition::Top,
            self.color,
        ));
        if !self.bottom.is_empty() {
            block = block.title_bottom(border_title(
                Line::from(self.bottom),
                TitlePosition::Bottom,
                self.color,
            ));
        }
        let inner = block.inner(area);
        frame.render_widget(block, area);
        if let Some(cursor) = self.cursor {
            let cursor = u16::try_from(cursor).unwrap_or(u16::MAX);
            let x = area
                .x
                .saturating_add(BOTTOM_TITLE_OFFSET)
                .saturating_add(cursor)
                .min(area.right().saturating_sub(2));
            frame.set_cursor_position((x, area.bottom().saturating_sub(1)));
        }
        inner
    }
}

fn push_item<'a>(spans: &mut Vec<Span<'a>>, item: Vec<Span<'a>>) {
    if item.is_empty() {
        return;
    }
    if !spans.is_empty() {
        spans.push(Span::raw(ITEM_SEPARATOR));
    }
    spans.extend(item);
}

/// One span per character, all in color.
pub fn colored_spans(text: &str, color: Color) -> Vec<Span<'static>> {
    text.chars()
        .map(|character| Span::styled(character.to_string(), Style::default().fg(color)))
        .collect()
}

/// The position of a glow band that started at since: 0 at the left, 1 at the right.
pub fn glow_progress(since: Instant) -> f32 {
    (since.elapsed().as_secs_f32() / GLOW_PERIOD.as_secs_f32()).fract()
}

/// Moves a band from base to glow across text as progress goes from 0 to 1.
/// Returns one span per character.
pub fn glowing_spans(text: &str, progress: f32, base: Color, glow: Color) -> Vec<Span<'static>> {
    let (Some(base_rgb), Some(glow_rgb)) = (rgb(base), rgb(glow)) else {
        return colored_spans(text, base);
    };
    let center = progress * (text.chars().count() as f32 - 1.0 + 2.0 * GLOW_RADIUS) - GLOW_RADIUS;

    text.chars()
        .enumerate()
        .map(|(index, character)| {
            let brightness = (1.0 - (index as f32 - center).abs() / GLOW_RADIUS).clamp(0.0, 1.0);
            let brightness = brightness * brightness * (3.0 - 2.0 * brightness);
            let [red, green, blue] = std::array::from_fn(|channel| {
                let base = f32::from(base_rgb[channel]);
                let glow = f32::from(glow_rgb[channel]);
                (base + (glow - base) * brightness).round() as u8
            });
            Span::styled(
                character.to_string(),
                Style::default().fg(Color::Rgb(red, green, blue)),
            )
        })
        .collect()
}

fn rgb(color: Color) -> Option<[u8; 3]> {
    match color {
        Color::Rgb(red, green, blue) => Some([red, green, blue]),
        _ => None,
    }
}

/// The byte ranges of query in text, ASCII case-insensitive.
pub fn match_ranges(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let text_lower = text.to_ascii_lowercase();
    let query_lower = query.to_ascii_lowercase();
    text_lower
        .match_indices(&query_lower)
        .map(|(start, matched)| (start, start + matched.len()))
        .collect()
}

/// Splits text into spans and paints the byte ranges in highlights with MATCH.
pub fn highlighted_spans(text: &str, highlights: &[(usize, usize)]) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut cursor = 0;
    for &(start, end) in highlights {
        if start > cursor {
            spans.push(Span::raw(text[cursor..start].to_owned()));
        }
        if end > start {
            spans.push(Span::styled(
                text[start..end].to_owned(),
                Style::default().fg(BACKGROUND).bg(MATCH),
            ));
        }
        cursor = end;
    }
    if cursor < text.len() {
        spans.push(Span::raw(text[cursor..].to_owned()));
    }
    if spans.is_empty() {
        spans.push(Span::raw(text.to_owned()));
    }
    spans
}

/// The first visible row that puts row in the middle of height rows, without empty rows
/// at the end.
pub fn centered_scroll(row: usize, len: usize, height: usize) -> usize {
    if height == 0 {
        return 0;
    }
    row.saturating_sub(height / 2)
        .min(len.saturating_sub(height))
}

/// Cuts line at the end so that it is at most width columns wide.
pub fn truncate_line(line: Line<'static>, width: usize) -> Line<'static> {
    let mut remaining = width;
    let mut spans = Vec::new();
    for span in line.spans {
        let span_width = span.content.width();
        if span_width <= remaining {
            remaining -= span_width;
            spans.push(span);
            continue;
        }
        let mut text = String::new();
        for character in span.content.chars() {
            let character_width = character.width().unwrap_or(0);
            if character_width > remaining {
                break;
            }
            remaining -= character_width;
            text.push(character);
        }
        if !text.is_empty() {
            spans.push(Span::styled(text, span.style));
        }
        break;
    }
    Line {
        spans,
        style: line.style,
        alignment: line.alignment,
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::Color;

    use super::*;
    use crate::testing::{render, row};
    use crate::theme::{GLOW, TEXT};

    #[test]
    fn colors_only_the_shortcut_key_orange_without_bold() {
        let spans = Shortcut::new("n/N match", "n/N").color(TEXT).spans();

        let accent: String = spans
            .iter()
            .filter(|span| span.style == Style::default().fg(ACCENT))
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(accent, "n/N");
        assert!(
            spans
                .iter()
                .all(|span| !span.style.add_modifier.contains(Modifier::BOLD))
        );
        assert_eq!(spans[3].style, Style::default().fg(TEXT));
    }

    #[test]
    fn finds_the_shortcut_key_without_case_sensitivity() {
        let spans = Shortcut::new("Restart", "r").spans();

        assert_eq!(spans[0].style, Style::default().fg(ACCENT));
        assert_eq!(spans[3].style, Style::default().fg(MUTED));
    }

    #[test]
    #[should_panic(expected = "must appear in its label")]
    fn rejects_a_key_outside_its_label() {
        let _ = Shortcut::new("save", "x");
    }

    #[test]
    fn joins_shortcuts_with_two_spaces() {
        let line = shortcut_line(&[Shortcut::new("? help", "?"), Shortcut::new("quit", "q")]);

        assert_eq!(line.to_string(), "? help  quit");
    }

    #[test]
    fn glows_only_near_the_moving_band() {
        let spans = glowing_spans("abcdefghij", 0.5, MUTED, GLOW);
        let brightness = |index: usize| match spans[index].style.fg {
            Some(Color::Rgb(red, _, _)) => red,
            _ => panic!("glow spans use RGB colors"),
        };

        assert_eq!(spans.len(), 10);
        assert_eq!(brightness(0), 105);
        assert!(brightness(5) > 200);
        assert_eq!(brightness(9), 105);
    }

    #[test]
    fn finds_matches_without_case_sensitivity() {
        assert_eq!(match_ranges("Quit and QUIT", "quit"), vec![(0, 4), (9, 13)]);
        assert!(match_ranges("quit", "").is_empty());
    }

    #[test]
    fn highlights_the_match_ranges() {
        let spans = highlighted_spans("find me", &[(5, 7)]);

        assert_eq!(spans[0].content, "find ");
        assert_eq!(spans[1].content, "me");
        assert_eq!(spans[1].style, Style::default().fg(BACKGROUND).bg(MATCH));
    }

    #[test]
    fn centers_the_row_without_empty_rows_at_the_end() {
        assert_eq!(centered_scroll(0, 100, 10), 0);
        assert_eq!(centered_scroll(50, 100, 10), 45);
        assert_eq!(centered_scroll(99, 100, 10), 90);
        assert_eq!(centered_scroll(5, 3, 10), 0);
        assert_eq!(centered_scroll(5, 100, 0), 0);
    }

    #[test]
    fn cuts_a_long_line_at_the_end() {
        let line = Line::from(vec![
            Span::raw("abc"),
            Span::styled("défg", Style::default().fg(ACCENT)),
        ]);

        let cut = truncate_line(line, 5);

        assert_eq!(cut.to_string(), "abcdé");
        assert_eq!(cut.spans[1].style, Style::default().fg(ACCENT));
    }

    #[test]
    fn places_the_status_and_shortcuts_in_the_frame_borders() {
        let block = app_frame(
            Some(Line::from("status message that is too long")),
            &[Shortcut::new("quit", "q")],
            30,
        );

        let buffer = render(30, 3, |frame| frame.render_widget(block, frame.area()));

        assert_eq!(row(&buffer, 0), "╭─┐ status message that is ┌─╮");
        assert!(row(&buffer, 2).ends_with("─┘ quit └─╯"));
    }

    #[test]
    fn draws_panel_items_in_one_bracket_and_places_the_field_cursor() {
        let mut field = TextField::new("filter", "f", ACCENT);
        field.start();
        field.set_value("ab");

        let buffer = render(40, 3, |frame| {
            Panel::new("files", ACCENT)
                .shortcut(&Shortcut::new("reload", "r"))
                .field(&field)
                .render(frame, frame.area());
        });

        assert!(row(&buffer, 0).starts_with("╭─┐ files ┌──"));
        assert!(row(&buffer, 2).starts_with("╰─┘ reload  filter: ab └──"));
        assert_eq!(buffer[(4, 0)].modifier, Modifier::BOLD);
    }

    #[test]
    fn centers_an_area() {
        let area = centered(
            Constraint::Length(10),
            Constraint::Length(4),
            Rect::new(0, 0, 30, 10),
        );

        assert_eq!(area, Rect::new(10, 3, 10, 4));
    }
}
