//! Drawing helpers: borders, panels, popups, shortcut labels, glow and highlights.

use std::time::{Duration, Instant};

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Flex, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, TitlePosition};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::input::TextField;
use crate::status::{TaskStatus, task_spans};
use crate::theme::{ACCENT, BACKGROUND, MATCH, MUTED, base_style};
use crate::ui::Ui;

/// The time that a glow band needs to cross its text.
pub const GLOW_PERIOD: Duration = Duration::from_secs(1);

/// The distance in characters from the center of a glow band to its edge.
const GLOW_RADIUS: f32 = 3.0;

/// The columns between the edge of an area and the items of its bottom title: the corner
/// and "─┘" at the left, or "└─" and the corner at the right.
const BOTTOM_TITLE_OFFSET: u16 = 3;

/// The columns around a right-aligned title in the outer frame: "╭─┐ " and " ┌─╮".
const FRAME_TITLE_BORDER: usize = 8;

/// The space between two items in a border: the right space of one item and the left space
/// of the next.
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

/// Opens a popup: clears area, draws a rounded block over it with "esc close" in its
/// bottom border, and returns the inner area. Only the labels of the popup work while it is
/// open.
pub fn popup(ui: &mut Ui, area: Rect, color: Color, title: Option<&str>) -> Rect {
    ui.open_popup(area);
    ui.render_widget(Clear, area);
    let close = Shortcut::new("esc close", "esc");
    let mut items = Items::default();
    items.push(close.spans(), close.column_keys());
    let mut block = rounded_block(color).title_bottom(border_title(
        Line::from(items.spans),
        TitlePosition::Bottom,
        color,
    ));
    if let Some(title) = title {
        block = block.title_top(border_title(Line::from(title), TitlePosition::Top, color));
    }
    let inner = block.inner(area);
    ui.render_widget(block, area);
    ui.add_label(
        bottom_items_start(area),
        &items.keys,
        bottom_title_area(area),
    );
    inner
}

/// Draws the border around the whole screen, with the status and the stepper at the top
/// right and the clickable shortcuts at the bottom right. The status is cut at the end when
/// it is wider than the frame. The shortcuts are cut at the start. The stepper is hidden
/// when it does not fit.
pub fn app_frame(
    ui: &mut Ui,
    area: Rect,
    status: Option<Line<'static>>,
    stepper: Option<&str>,
    shortcuts: &[Shortcut],
) {
    let mut items = Items::default();
    for shortcut in shortcuts {
        items.push(shortcut.spans(), shortcut.column_keys());
    }
    let width = items.keys.len();
    let mut block = rounded_block(MUTED).title_bottom(
        border_title(Line::from(items.spans), TitlePosition::Bottom, MUTED).right_aligned(),
    );
    let stepper = stepper
        .map(|value| border_title(stepper_line(value), TitlePosition::Top, MUTED))
        .filter(|title| title.width() + 2 <= usize::from(area.width));
    let stepper_width = stepper.as_ref().map_or(0, Line::width);
    let mut top = Line::default();
    if let Some(status) = status {
        let width = usize::from(area.width).saturating_sub(FRAME_TITLE_BORDER + stepper_width);
        if width > 0 {
            top = border_title(truncate_line(status, width), TitlePosition::Top, MUTED);
        }
    }
    top.spans.extend(stepper.into_iter().flatten());
    block = block.title_top(top.right_aligned());
    ui.render_widget(block, area);

    if stepper_width > 0 {
        // The border joints use two columns on each side. Each button has three columns.
        let end = area.right() - 1;
        let start = end - stepper_width as u16;
        for (x, key) in [(start + 2, '-'), (end - 5, '+')] {
            ui.add_label(Position::new(x, area.y), &[KeyCode::Char(key); 3], area);
        }
    }

    // A right-aligned title keeps its end and loses its start when it is too wide.
    let end = i32::from(area.right()) - i32::from(BOTTOM_TITLE_OFFSET);
    let start = end - i32::try_from(width).unwrap_or(i32::MAX);
    let first_column = i32::from(area.x) + 1;
    let hidden = usize::try_from(first_column - start).unwrap_or(0);
    let x = u16::try_from(start.max(first_column)).unwrap_or(u16::MAX);
    ui.add_label(
        Position::new(x, area.bottom().saturating_sub(1)),
        items.keys.get(hidden..).unwrap_or_default(),
        bottom_title_area(area),
    );
}

/// A value between its two keys, as "- 1000ms +".
fn stepper_line(value: &str) -> Line<'static> {
    let key = Style::default().fg(ACCENT);
    Line::from(vec![
        Span::styled("-", key),
        Span::styled(format!(" {value} "), Style::default().fg(MUTED)),
        Span::styled("+", key),
    ])
}

/// The first column of the items in a left-aligned bottom title.
fn bottom_items_start(area: Rect) -> Position {
    Position::new(
        area.x.saturating_add(BOTTOM_TITLE_OFFSET),
        area.bottom().saturating_sub(1),
    )
}

/// The bottom border between its corners, where a title can draw.
fn bottom_title_area(area: Rect) -> Rect {
    Rect::new(
        area.x.saturating_add(1),
        area.bottom().saturating_sub(1),
        area.width.saturating_sub(2),
        area.height.min(1),
    )
}

/// A label with a key inside it, as "? help" or "filter". The key is drawn in ACCENT. A
/// click on the label sends the key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shortcut {
    label: String,
    key: String,
    color: Color,
}

impl Shortcut {
    /// Makes a MUTED label. The key is one character, "tab", "esc", or such keys split by
    /// "/", as "n/N".
    ///
    /// # Panics
    ///
    /// Panics when the key does not appear in the label (ASCII case-insensitive), or when it
    /// is not a key.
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
        assert!(
            key_parts(&shortcut.key).is_some(),
            "shortcut key {:?} must be one character, tab, esc, or such keys split by /",
            shortcut.key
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

    /// The key that a click on each column of the label sends. Each key of "n/N" is sent
    /// from its own column, and the first key from the other columns.
    pub(crate) fn column_keys(&self) -> Vec<KeyCode> {
        let parts = key_parts(&self.key).expect("Shortcut::new checks the key");
        let (start, _) = self.key_range().expect("Shortcut::new checks the key");
        let first = parts[0].1;
        self.label
            .chars()
            .enumerate()
            .flat_map(|(index, character)| {
                let key = parts
                    .iter()
                    .find(|(offset, _)| start + offset == index)
                    .map_or(first, |(_, key)| *key);
                std::iter::repeat_n(key, character.width().unwrap_or(0))
            })
            .collect()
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

/// The keys in a shortcut key, each with its character offset: "n/N" gives n at 0 and N
/// at 2.
fn key_parts(key: &str) -> Option<Vec<(usize, KeyCode)>> {
    if let Some(code) = key_code(key) {
        return Some(vec![(0, code)]);
    }
    let mut parts = Vec::new();
    let mut offset = 0;
    for part in key.split('/') {
        parts.push((offset, key_code(part)?));
        offset += part.chars().count() + 1;
    }
    (parts.len() > 1).then_some(parts)
}

fn key_code(key: &str) -> Option<KeyCode> {
    match key {
        "tab" => Some(KeyCode::Tab),
        "esc" => Some(KeyCode::Esc),
        _ => {
            let mut characters = key.chars();
            let character = characters.next()?;
            characters
                .next()
                .is_none()
                .then_some(KeyCode::Char(character))
        }
    }
}

/// Labels in a border, with the key of each column. The space on each side of a label is
/// part of its button. border_title and ITEM_SEPARATOR draw these spaces.
#[derive(Debug, Default)]
struct Items {
    spans: Vec<Span<'static>>,
    keys: Vec<KeyCode>,
}

impl Items {
    fn push(&mut self, spans: Vec<Span<'static>>, keys: Vec<KeyCode>) {
        if !self.spans.is_empty() {
            self.spans.push(Span::raw(ITEM_SEPARATOR));
        }
        self.spans.extend(spans);
        self.keys.extend(keys.first());
        self.keys.extend(&keys);
        self.keys.extend(keys.last());
    }

    /// The column where the text of the next item starts, after its left space.
    fn next_text_column(&self) -> usize {
        self.keys.len() + 1
    }
}

/// A rounded panel with a bold title in the top border and clickable items in the bottom
/// border.
#[derive(Debug)]
pub struct Panel<'a> {
    title: Line<'a>,
    color: Color,
    bottom: Items,
    cursor: Option<usize>,
    typing: bool,
}

impl<'a> Panel<'a> {
    pub fn new(title: impl Into<Line<'a>>, color: Color) -> Self {
        Self {
            title: title.into(),
            color,
            bottom: Items::default(),
            cursor: None,
            typing: false,
        }
    }

    /// Adds one shortcut label to the bottom border.
    #[must_use]
    pub fn shortcut(mut self, shortcut: &Shortcut) -> Self {
        self.bottom.push(shortcut.spans(), shortcut.column_keys());
        self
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
    /// text cursor in it, and no label works, because a click would type its key.
    #[must_use]
    pub fn field(mut self, field: &TextField) -> Self {
        if field.is_editing() {
            self.cursor = Some(self.bottom.next_text_column() + field.cursor_offset());
            self.typing = true;
        }
        self.bottom.push(field.spans(), field.column_keys());
        self
    }

    /// Adds a shortcut label that shows the state of its task: a glow while it runs, SUCCESS
    /// or ERROR when it ends.
    #[must_use]
    pub fn task(mut self, shortcut: &Shortcut, status: Option<TaskStatus>) -> Self {
        self.bottom
            .push(task_spans(shortcut, status), shortcut.column_keys());
        self
    }

    /// Draws the panel and returns its inner area.
    pub fn render(self, ui: &mut Ui, area: Rect) -> Rect {
        let title = self
            .title
            .patch_style(Style::default().add_modifier(Modifier::BOLD));
        let mut block = rounded_block(self.color).title_top(border_title(
            title,
            TitlePosition::Top,
            self.color,
        ));
        if !self.bottom.spans.is_empty() {
            block = block.title_bottom(border_title(
                Line::from(self.bottom.spans),
                TitlePosition::Bottom,
                self.color,
            ));
        }
        let inner = block.inner(area);
        ui.render_widget(block, area);
        if self.typing {
            ui.start_typing();
        }
        ui.add_label(
            bottom_items_start(area),
            &self.bottom.keys,
            bottom_title_area(area),
        );
        if let Some(cursor) = self.cursor {
            let cursor = u16::try_from(cursor).unwrap_or(u16::MAX);
            let x = area
                .x
                .saturating_add(BOTTOM_TITLE_OFFSET)
                .saturating_add(cursor)
                .min(area.right().saturating_sub(2));
            ui.set_cursor_position((x, area.bottom().saturating_sub(1)));
        }
        inner
    }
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
    use crate::ui::tests::{draw_labels, label_texts};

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
    #[should_panic(expected = "must be one character")]
    fn rejects_a_key_that_is_not_a_key() {
        let _ = Shortcut::new("page down", "page");
    }

    #[test]
    fn sends_each_key_of_a_label_from_its_own_column() {
        let n = KeyCode::Char('n');

        let keys = Shortcut::new("n/N match", "n/N").column_keys();

        assert_eq!(keys.len(), 9);
        assert_eq!(keys[..4], [n, n, KeyCode::Char('N'), n]);
        assert_eq!(
            Shortcut::new("tab pane", "tab").column_keys()[7],
            KeyCode::Tab
        );
        assert_eq!(
            Shortcut::new("Restart", "r").column_keys()[6],
            KeyCode::Char('r')
        );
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
        let buffer = render(30, 3, |ui| {
            let area = ui.area();
            app_frame(
                ui,
                area,
                Some(Line::from("status message that is too long")),
                None,
                &[Shortcut::new("quit", "q")],
            );
        });

        assert_eq!(row(&buffer, 0), "╭─┐ status message that is ┌─╮");
        assert!(row(&buffer, 2).ends_with("─┘ quit └─╯"));
    }

    #[test]
    fn places_the_stepper_in_its_own_part_of_the_top_border() {
        let draw = |width| {
            draw_labels(width, 3, |ui| {
                let area = ui.area();
                app_frame(ui, area, Some(Line::from("ready")), Some("5ms"), &[]);
            })
        };

        let (buffer, buttons) = draw(30);
        assert!(row(&buffer, 0).ends_with("─┐ ready ┌──┐ - 5ms + ┌─╮"));
        assert_eq!(
            label_texts(&buffer, &buttons),
            [
                (" - ".to_owned(), KeyCode::Char('-')),
                (" + ".to_owned(), KeyCode::Char('+')),
            ]
        );

        // The status is cut first, then the stepper is hidden.
        assert_eq!(row(&draw(23).0, 0), "╭─┐ re ┌──┐ - 5ms + ┌─╮");
        assert!(draw(10).1.is_empty());
    }

    #[test]
    fn frame_labels_match_the_drawn_text_at_any_width() {
        let shortcuts = [
            Shortcut::new("? help", "?"),
            Shortcut::new("tab pane", "tab"),
            Shortcut::new("quit", "q"),
        ];
        for width in 4..40 {
            let (buffer, buttons) = draw_labels(width, 3, |ui| {
                let area = ui.area();
                app_frame(ui, area, None, None, &shortcuts);
            });
            for (text, key) in label_texts(&buffer, &buttons) {
                let label = shortcuts
                    .iter()
                    .find(|shortcut| shortcut.column_keys().contains(&key))
                    .map(Shortcut::label)
                    .expect("a frame shortcut");
                assert!(
                    format!(" {label} ").ends_with(&text),
                    "width {width}: {text:?} in {label:?}"
                );
            }
            if width >= 30 {
                assert_eq!(
                    label_texts(&buffer, &buttons),
                    [
                        (" ? help ".to_owned(), KeyCode::Char('?')),
                        (" tab pane ".to_owned(), KeyCode::Tab),
                        (" quit ".to_owned(), KeyCode::Char('q')),
                    ]
                );
            }
        }
    }

    #[test]
    fn makes_the_panel_items_clickable() {
        let field = TextField::new("filter", "f", ACCENT);

        let (buffer, buttons) = draw_labels(40, 3, |ui| {
            let area = ui.area();
            Panel::new("files", ACCENT)
                .shortcut(&Shortcut::new("n/N match", "n/N"))
                .field(&field)
                .task(&Shortcut::new("save", "s"), None)
                .render(ui, area);
        });

        assert_eq!(
            label_texts(&buffer, &buttons),
            [
                (" n/".to_owned(), KeyCode::Char('n')),
                ("N".to_owned(), KeyCode::Char('N')),
                (" match ".to_owned(), KeyCode::Char('n')),
                (" filter ".to_owned(), KeyCode::Char('f')),
                (" save ".to_owned(), KeyCode::Char('s')),
            ]
        );
        assert_eq!(buttons[0].area, Rect::new(3, 2, 3, 1));
    }

    #[test]
    fn stops_all_labels_while_a_field_is_edited() {
        let mut field = TextField::new("filter", "f", ACCENT);
        field.start();

        let (_, buttons) = draw_labels(40, 9, |ui| {
            let [first, second, third] =
                Layout::vertical([Constraint::Length(3); 3]).areas(ui.area());
            Panel::new("a", ACCENT)
                .shortcut(&Shortcut::new("reload", "r"))
                .render(ui, first);
            Panel::new("b", ACCENT).field(&field).render(ui, second);
            Panel::new("c", ACCENT)
                .shortcut(&Shortcut::new("wrap", "w"))
                .render(ui, third);
        });

        assert!(buttons.is_empty());
    }

    #[test]
    fn a_popup_stops_the_labels_under_it_and_closes_with_esc() {
        let (buffer, buttons) = draw_labels(40, 8, |ui| {
            let area = ui.area();
            Panel::new("a", ACCENT)
                .shortcut(&Shortcut::new("reload", "r"))
                .render(ui, area);
            popup(ui, Rect::new(5, 1, 30, 5), ACCENT, Some("note"));
        });

        assert_eq!(
            label_texts(&buffer, &buttons),
            [(" esc close ".to_owned(), KeyCode::Esc)]
        );
        assert!(row(&buffer, 5).contains("╰─┘ esc close └─"));
    }

    #[test]
    fn draws_panel_items_in_one_bracket_and_places_the_field_cursor() {
        let mut field = TextField::new("filter", "f", ACCENT);
        field.start();
        field.set_value("ab");

        let buffer = render(40, 3, |ui| {
            let area = ui.area();
            Panel::new("files", ACCENT)
                .shortcut(&Shortcut::new("reload", "r"))
                .field(&field)
                .render(ui, area);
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
