//! The run loop: terminal setup, event routing, the outer frame, the help overlay and the
//! clickable labels.

use std::io::{self, Write};
use std::panic;
use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, KeyboardEnhancementFlags, MouseButton, MouseEvent, MouseEventKind,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::style::Print;
use ratatui::layout::{Margin, Position, Rect};
use ratatui::text::Line;
use ratatui::{DefaultTerminal, Frame};

use crate::help::{Help, HelpContent};
use crate::theme::{MUTED, SELECTION, TEXT};
use crate::ui::{Button, Clicks, Ui};
use crate::widgets::{Shortcut, app_frame};

/// The longest wait for an event before the next frame.
pub const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(16);

/// The lines that one wheel step moves in a popup.
const WHEEL_LINES: isize = 3;

/// OSC 22: shows the hand pointer of the terminal, as over a link.
const HAND_POINTER: &str = "\x1b]22;pointer\x1b\\";

/// OSC 22: shows the normal pointer of the terminal again.
const NORMAL_POINTER: &str = "\x1b]22;\x1b\\";

/// What a tool did with a key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyOutcome {
    /// The tool used the key.
    Handled,
    /// The tool did not use the key. The kit then handles ? and q.
    Ignored,
    /// The tool must stop.
    Quit,
}

/// Whether the run loop continues.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Flow {
    Continue,
    Quit,
}

/// A terminal tool that the kit runs.
pub trait Tool {
    /// Reads worker results and expires old statuses. The kit calls it before each frame.
    fn update(&mut self) -> io::Result<()> {
        Ok(())
    }

    /// Draws the tool in area, inside the outer frame. The labels of panels and popups are
    /// clickable.
    fn draw(&self, ui: &mut Ui, area: Rect);

    /// The text at the right of the top border.
    fn status(&self) -> Option<Line<'static>> {
        None
    }

    /// A value that the user changes with the - and + keys. It is at the right of the status,
    /// as "- 1000ms +", and its two keys are clickable.
    fn stepper(&self) -> Option<String> {
        None
    }

    /// The tool shortcuts in the bottom border. The kit adds "? help" before them and "quit"
    /// after them.
    fn shortcuts(&self) -> Vec<Shortcut> {
        Vec::new()
    }

    /// The searchable help. The kit adds its quit and help keys to the global section.
    fn help(&self) -> HelpContent;

    /// Handles a pressed or repeated key, or the key of a clicked label. Ctrl+C and keys for
    /// the open help do not come here.
    fn handle_key(&mut self, key: KeyEvent) -> KeyOutcome;

    /// Shows the lines from top on in the panel with the scroll bar name, which the user moved
    /// with the mouse. This also works in a popup.
    fn scroll_to(&mut self, _name: &str, _top: usize) {}

    /// Handles the other events: key releases, resizes and mouse events. The kit sends one
    /// resize event with the terminal size before the first frame. Mouse events do not come
    /// here while a popup is open. A click on a label comes here first, so that the tool can
    /// focus the pane under the pointer, and then its key comes to handle_key. A press on a
    /// scroll bar and the drag after it go to scroll_to instead.
    fn handle_event(&mut self, _event: &Event) {}
}

/// The state that the kit keeps for a tool: the help overlay, the clickable labels of the
/// last frame and the mouse.
#[derive(Debug, Default)]
pub struct Screen {
    help: Help,
    clicks: Clicks,
    pointer: Option<Position>,
    pressed: Option<Button>,
    /// The name of the scroll bar that the user drags.
    dragged: Option<&'static str>,
}

impl Screen {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn help(&self) -> &Help {
        &self.help
    }

    /// Routes one event. Ctrl+C quits. The open help takes the keys. Then the tool gets the
    /// key. When the tool ignores it, ? opens the help and q or Q quits. A left press and
    /// release on the same label sends the key of the label in the same way. A click outside
    /// an open popup sends Esc.
    pub fn handle_event<T: Tool>(&mut self, tool: &mut T, event: Event) -> Flow {
        match event {
            Event::Key(key) if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) => {
                self.handle_key(tool, key)
            }
            Event::Mouse(mouse) => self.handle_mouse(tool, mouse),
            _ => {
                tool.handle_event(&event);
                Flow::Continue
            }
        }
    }

    fn handle_key<T: Tool>(&mut self, tool: &mut T, key: KeyEvent) -> Flow {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Flow::Quit;
        }
        if self.help.is_open() {
            self.help.handle_key(key);
            return Flow::Continue;
        }
        match tool.handle_key(key) {
            KeyOutcome::Handled => Flow::Continue,
            KeyOutcome::Quit => Flow::Quit,
            KeyOutcome::Ignored => match key.code {
                KeyCode::Char('?') => {
                    self.help.open();
                    Flow::Continue
                }
                KeyCode::Char('q' | 'Q') => Flow::Quit,
                _ => Flow::Continue,
            },
        }
    }

    fn handle_mouse<T: Tool>(&mut self, tool: &mut T, mouse: MouseEvent) -> Flow {
        let position = Position::new(mouse.column, mouse.row);
        self.pointer = Some(position);
        self.handle_popup_wheel(tool, mouse);
        if self.handle_scroll_bar(tool, mouse) {
            return Flow::Continue;
        }
        let target = self.clicks.target_at(position);
        let mut clicked = None;
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => self.pressed = target,
            MouseEventKind::Up(MouseButton::Left) => {
                clicked = self
                    .pressed
                    .take()
                    .filter(|pressed| Some(*pressed) == target);
            }
            _ => {}
        }
        if !self.clicks.has_popup() {
            tool.handle_event(&Event::Mouse(mouse));
        }
        match clicked {
            Some(button) => self.handle_key(tool, KeyEvent::new(button.key, KeyModifiers::NONE)),
            None => Flow::Continue,
        }
    }

    /// Moves a scroll bar from the press to the release, also when the pointer leaves the bar.
    /// False if the event is not for a scroll bar.
    fn handle_scroll_bar<T: Tool>(&mut self, tool: &mut T, mouse: MouseEvent) -> bool {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let position = Position::new(mouse.column, mouse.row);
                self.dragged = self.clicks.bar_at(position).map(|bar| bar.name);
            }
            MouseEventKind::Drag(MouseButton::Left) => {}
            MouseEventKind::Up(MouseButton::Left) => return self.dragged.take().is_some(),
            _ => return false,
        }
        let Some(name) = self.dragged else {
            return false;
        };
        let bar = self.clicks.bar_mut(name);
        if let Some(top) = bar.and_then(|bar| bar.move_to(mouse.row)) {
            self.scroll_to(tool, name, top);
        }
        true
    }

    /// Scrolls the open popup, because the tool gets no mouse events while it is open.
    fn handle_popup_wheel<T: Tool>(&mut self, tool: &mut T, mouse: MouseEvent) {
        let delta = match mouse.kind {
            MouseEventKind::ScrollUp => -WHEEL_LINES,
            MouseEventKind::ScrollDown => WHEEL_LINES,
            _ => return,
        };
        let position = Position::new(mouse.column, mouse.row);
        if let Some(bar) = self.clicks.popup_bar_mut(position) {
            let (name, top) = (bar.name, bar.move_by(delta));
            self.scroll_to(tool, name, top);
        }
    }

    /// The open help is on top of the tool, so the bar is then the one of the help.
    fn scroll_to<T: Tool>(&mut self, tool: &mut T, name: &str, top: usize) {
        if self.help.is_open() {
            self.help.scroll_to(top);
        } else {
            tool.scroll_to(name, top);
        }
    }

    /// Draws the outer frame, the tool and the open help. Keeps the clickable labels for the
    /// next mouse events and highlights the label under the pointer.
    pub fn draw<T: Tool>(&mut self, frame: &mut Frame, tool: &T) {
        let area = frame.area();
        let mut shortcuts = vec![Shortcut::new("? help", "?")];
        shortcuts.extend(tool.shortcuts());
        shortcuts.push(Shortcut::new("quit", "q"));
        let mut ui = Ui::new(frame);
        app_frame(
            &mut ui,
            area,
            tool.status(),
            tool.stepper().as_deref(),
            &shortcuts,
        );
        tool.draw(&mut ui, body_area(area));
        if self.help.is_open() {
            self.help.draw(&mut ui, &tool.help());
        }
        self.clicks = ui.into_clicks();
        if let Some(button) = self.hovered() {
            highlight(frame.buffer_mut(), button.area);
        }
    }

    /// True when the pointer is on a label.
    fn pointer_on_label(&self) -> bool {
        self.hovered().is_some()
    }

    /// The label under the pointer.
    fn hovered(&self) -> Option<Button> {
        self.pointer
            .and_then(|position| self.clicks.button_at(position))
    }
}

/// Shows a label as pressable: SELECTION background, and TEXT in place of MUTED.
fn highlight(buffer: &mut Buffer, area: Rect) {
    for position in area.positions() {
        let cell = &mut buffer[position];
        cell.set_bg(SELECTION);
        if cell.fg == MUTED {
            cell.set_fg(TEXT);
        }
    }
}

/// The area inside the outer frame.
pub fn body_area(area: Rect) -> Rect {
    area.inner(Margin::new(1, 1))
}

/// Runs a tool until it quits. The terminal is restored at the end and after a panic.
pub fn run<T: Tool>(tool: &mut T) -> io::Result<()> {
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            ratatui::restore();
            return Err(error);
        }
    };
    let result = run_loop(&mut terminal, tool);
    ratatui::restore();
    result
}

fn run_loop<T: Tool>(terminal: &mut DefaultTerminal, tool: &mut T) -> io::Result<()> {
    let _key_event_types = KeyEventTypes::enable()?;
    let _mouse_capture = MouseCapture::enable()?;
    let mut screen = Screen::new();
    let size = terminal.size()?;
    tool.handle_event(&Event::Resize(size.width, size.height));
    let mut hand_pointer = false;
    loop {
        tool.update()?;
        terminal.draw(|frame| screen.draw(frame, tool))?;
        if screen.pointer_on_label() != hand_pointer {
            hand_pointer = !hand_pointer;
            let shape = if hand_pointer {
                HAND_POINTER
            } else {
                NORMAL_POINTER
            };
            let mut stdout = io::stdout();
            stdout.write_all(shape.as_bytes())?;
            stdout.flush()?;
        }
        if event::poll(EVENT_POLL_INTERVAL)? {
            loop {
                if screen.handle_event(tool, event::read()?) == Flow::Quit {
                    return Ok(());
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
    }
}

/// Asks the terminal to report repeated and released keys while it lives.
struct KeyEventTypes;

impl KeyEventTypes {
    fn enable() -> io::Result<Self> {
        execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::REPORT_EVENT_TYPES)
        )?;
        Ok(Self)
    }
}

impl Drop for KeyEventTypes {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
}

/// Captures the mouse while it lives. At the end it releases the mouse and shows the
/// normal pointer. A panic hook does the same, because a tool built with panic = "abort"
/// does not run Drop.
struct MouseCapture;

impl MouseCapture {
    fn enable() -> io::Result<Self> {
        execute!(io::stdout(), EnableMouseCapture)?;
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            release_mouse();
            previous(info);
        }));
        Ok(Self)
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        release_mouse();
    }
}

fn release_mouse() {
    let _ = execute!(io::stdout(), DisableMouseCapture, Print(NORMAL_POINTER));
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyEventState, KeyModifiers, MouseButton, MouseEventKind};
    use ratatui::widgets::Paragraph;

    use super::*;
    use crate::testing::{click, ctrl, find, key, mouse, render_screen, row, text};
    use crate::theme::{ACCENT, BACKGROUND, SELECTION, TEXT};
    use crate::widgets::popup;

    #[derive(Default)]
    struct Counter {
        keys: Vec<KeyCode>,
        releases: usize,
        clicks: usize,
        size: Option<(u16, u16)>,
    }

    impl Tool for Counter {
        fn draw(&self, ui: &mut Ui, area: Rect) {
            ui.render_widget(Paragraph::new(format!("keys {}", self.keys.len())), area);
        }

        fn status(&self) -> Option<Line<'static>> {
            Some(Line::from("ready"))
        }

        fn shortcuts(&self) -> Vec<Shortcut> {
            vec![Shortcut::new("count", "c")]
        }

        fn help(&self) -> HelpContent {
            HelpContent::new().section("keys", [("c", "count")])
        }

        fn handle_key(&mut self, key: KeyEvent) -> KeyOutcome {
            match key.code {
                KeyCode::Char('c') => {
                    self.keys.push(key.code);
                    KeyOutcome::Handled
                }
                KeyCode::Char('x') => KeyOutcome::Quit,
                _ => KeyOutcome::Ignored,
            }
        }

        fn handle_event(&mut self, event: &Event) {
            match event {
                Event::Key(_) => self.releases += 1,
                Event::Mouse(_) => self.clicks += 1,
                Event::Resize(width, height) => self.size = Some((*width, *height)),
                _ => {}
            }
        }
    }

    fn release(code: KeyCode) -> Event {
        Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        })
    }

    #[test]
    fn routes_keys_to_the_tool_then_to_help_and_quit() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();

        assert_eq!(
            screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('c')))),
            Flow::Continue
        );
        assert_eq!(tool.keys.len(), 1);

        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));
        assert!(screen.help().is_open());
        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('c'))));
        assert_eq!(tool.keys.len(), 1, "the open help takes the keys");
        assert_eq!(screen.help().query(), "c");
        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Esc)));
        assert!(!screen.help().is_open());

        assert_eq!(
            screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('Q')))),
            Flow::Quit
        );
        assert_eq!(
            screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('x')))),
            Flow::Quit
        );
    }

    #[test]
    fn ctrl_c_quits_even_with_the_help_open() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));

        assert_eq!(
            screen.handle_event(&mut tool, Event::Key(ctrl('c'))),
            Flow::Quit
        );
    }

    #[test]
    fn sends_releases_and_resizes_to_the_tool() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();

        screen.handle_event(&mut tool, release(KeyCode::Char('c')));
        screen.handle_event(&mut tool, Event::Resize(80, 24));

        assert_eq!(tool.releases, 1);
        assert!(tool.keys.is_empty());
        assert_eq!(tool.size, Some((80, 24)));
    }

    #[test]
    fn paints_the_frame_the_tool_and_the_application_background() {
        let tool = Counter::default();
        let mut screen = Screen::new();

        let buffer = render_screen(&mut screen, &tool, 40, 5);

        assert!(row(&buffer, 0).ends_with("─┐ ready ┌─╮"));
        assert_eq!(row(&buffer, 1), "│keys 0                                │");
        assert!(row(&buffer, 4).ends_with("─┘ ? help  count  quit └─╯"));
        for y in 0..5 {
            for x in 0..40 {
                assert_eq!(buffer[(x, y)].bg, BACKGROUND, "cell {x},{y}");
            }
        }
        assert_eq!(buffer[(1, 1)].fg, TEXT);
    }

    #[test]
    fn draws_the_open_help_over_the_tool() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));

        let buffer = render_screen(&mut screen, &tool, 60, 20);

        assert!((0..20).any(|y| row(&buffer, y).contains("q / ctrl-c")));
        assert!((0..20).any(|y| {
            let row = row(&buffer, y);
            row.contains("  c ") && row.contains("count")
        }));
    }

    #[test]
    fn sends_mouse_events_to_the_tool_only_without_a_popup() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        let press = Event::Mouse(mouse(MouseEventKind::Down(MouseButton::Left), 3, 2));
        render_screen(&mut screen, &tool, 60, 20);

        screen.handle_event(&mut tool, press.clone());
        assert_eq!(tool.clicks, 1);

        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));
        render_screen(&mut screen, &tool, 60, 20);
        screen.handle_event(&mut tool, press);
        assert_eq!(tool.clicks, 1);
    }

    fn click_at(screen: &mut Screen, tool: &mut Counter, (x, y): (u16, u16)) -> Flow {
        let [press, release] = click(x, y);
        screen.handle_event(tool, press);
        screen.handle_event(tool, release)
    }

    #[test]
    fn a_click_on_a_label_sends_its_key_after_the_mouse_events() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        let buffer = render_screen(&mut screen, &tool, 40, 5);
        let count = find(&buffer, "count");

        click_at(&mut screen, &mut tool, (count.0 + 2, count.1));
        assert_eq!(tool.keys, [KeyCode::Char('c')]);
        assert_eq!(tool.clicks, 2);

        screen.handle_event(
            &mut tool,
            Event::Mouse(mouse(
                MouseEventKind::Down(MouseButton::Left),
                count.0,
                count.1,
            )),
        );
        screen.handle_event(
            &mut tool,
            Event::Mouse(mouse(MouseEventKind::Up(MouseButton::Left), 1, 1)),
        );
        assert_eq!(
            tool.keys.len(),
            1,
            "a release outside the label does nothing"
        );

        click_at(&mut screen, &mut tool, (count.0 - 1, count.1));
        assert_eq!(tool.keys.len(), 2, "the space beside the text is a button");

        assert_eq!(
            click_at(&mut screen, &mut tool, find(&buffer, "quit")),
            Flow::Quit
        );
    }

    #[test]
    fn the_help_label_opens_the_help_and_its_close_label_closes_it() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        let buffer = render_screen(&mut screen, &tool, 60, 20);

        click_at(&mut screen, &mut tool, find(&buffer, "? help"));
        assert!(screen.help().is_open());

        let buffer = render_screen(&mut screen, &tool, 60, 20);
        click_at(&mut screen, &mut tool, find(&buffer, "esc close"));
        assert!(!screen.help().is_open());
    }

    /// 100 lines with a scroll bar, in the tool area or in a popup.
    #[derive(Default)]
    struct Lines {
        top: usize,
        popup: bool,
        events: usize,
    }

    impl Tool for Lines {
        fn draw(&self, ui: &mut Ui, area: Rect) {
            let inner = area.inner(Margin::new(1, 1));
            ui.scroll_bar("lines", inner, self.top, 100);
            if self.popup {
                let inner = popup(ui, area, ACCENT, Some("lines"));
                ui.scroll_bar("popup", inner, self.top, 100);
            }
        }

        fn help(&self) -> HelpContent {
            HelpContent::new()
        }

        fn handle_key(&mut self, _key: KeyEvent) -> KeyOutcome {
            KeyOutcome::Ignored
        }

        fn scroll_to(&mut self, name: &str, top: usize) {
            assert_eq!(name, if self.popup { "popup" } else { "lines" });
            self.top = top;
        }

        fn handle_event(&mut self, _event: &Event) {
            self.events += 1;
        }
    }

    #[test]
    fn drags_a_scroll_bar_until_the_release() {
        for popup in [false, true] {
            let mut tool = Lines {
                popup,
                ..Lines::default()
            };
            let mut screen = Screen::new();
            let buffer = render_screen(&mut screen, &tool, 40, 15);
            let (x, y) = find(&buffer, "█");
            let mut send = |tool: &mut Lines, kind, x, y| {
                screen.handle_event(tool, Event::Mouse(mouse(kind, x, y)));
                render_screen(&mut screen, tool, 40, 15)
            };

            send(&mut tool, MouseEventKind::Down(MouseButton::Left), x, y);
            assert_eq!(tool.top, 0);
            let drag = MouseEventKind::Drag(MouseButton::Left);
            let buffer = send(&mut tool, drag, x - 5, y + 5);
            assert_eq!(tool.top, 50);
            assert_eq!(find(&buffer, "█"), (x, y + 5));
            send(&mut tool, drag, x, 14);
            assert_eq!(tool.top, 100);
            send(&mut tool, MouseEventKind::Up(MouseButton::Left), 0, 0);
            assert_eq!(tool.events, 0);

            send(&mut tool, drag, x, y);
            assert_eq!(tool.top, 100, "the release ends the drag");
        }
    }

    #[test]
    fn the_wheel_scrolls_an_open_popup() {
        let mut tool = Lines {
            popup: true,
            ..Lines::default()
        };
        let mut screen = Screen::new();
        render_screen(&mut screen, &tool, 40, 15);
        let mut wheel = |kind, x| {
            screen.handle_event(&mut tool, Event::Mouse(mouse(kind, x, 5)));
            tool.top
        };

        assert_eq!(wheel(MouseEventKind::ScrollDown, 5), 3);
        assert_eq!(wheel(MouseEventKind::ScrollDown, 5), 6);
        assert_eq!(wheel(MouseEventKind::ScrollDown, 0), 6, "outside the popup");
        for top in [3, 0, 0] {
            assert_eq!(wheel(MouseEventKind::ScrollUp, 5), top);
        }
        assert_eq!(tool.events, 0);
    }

    #[test]
    fn the_wheel_scrolls_the_help_and_a_search_moves_it_again() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));
        let buffer = render_screen(&mut screen, &tool, 60, 9);
        find(&buffer, "global");
        find(&buffer, "█");

        for _ in 0..3 {
            let down = mouse(MouseEventKind::ScrollDown, 30, 5);
            screen.handle_event(&mut tool, Event::Mouse(down));
        }
        let shown = text(&render_screen(&mut screen, &tool, 60, 9));
        assert!(shown.contains("c           count"), "{shown}");
        assert!(!shown.contains("global"), "{shown}");

        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('g'))));
        find(&render_screen(&mut screen, &tool, 60, 9), "global");
    }

    #[test]
    fn highlights_the_label_under_the_pointer() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        let buffer = render_screen(&mut screen, &tool, 40, 5);
        let (x, y) = find(&buffer, "count");

        screen.handle_event(
            &mut tool,
            Event::Mouse(mouse(MouseEventKind::Moved, x + 1, y)),
        );
        let buffer = render_screen(&mut screen, &tool, 40, 5);

        assert!(screen.pointer_on_label());
        assert_eq!(buffer[(x, y)].bg, SELECTION);
        assert_eq!(buffer[(x, y)].fg, ACCENT);
        assert_eq!(buffer[(x + 1, y)].fg, TEXT);
        let end = x + "count".len() as u16;
        assert_eq!(buffer[(x - 1, y)].bg, SELECTION);
        assert_eq!(buffer[(end, y)].bg, SELECTION);
        assert_eq!(buffer[(x - 2, y)].bg, BACKGROUND);
        assert_eq!(buffer[(end + 1, y)].bg, BACKGROUND);
    }

    #[test]
    fn a_click_outside_the_help_closes_it_and_a_click_inside_does_not() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));
        let buffer = render_screen(&mut screen, &tool, 60, 20);

        click_at(&mut screen, &mut tool, find(&buffer, "global"));
        assert!(screen.help().is_open());

        click_at(&mut screen, &mut tool, (0, 0));
        assert!(!screen.help().is_open());
        assert_eq!(
            tool.clicks, 0,
            "the tool gets no mouse events under a popup"
        );
    }
}
