//! The run loop: terminal setup, event routing, the outer frame and the help overlay.

use std::io;
use std::panic;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Margin, Rect};
use ratatui::text::Line;
use ratatui::{DefaultTerminal, Frame};

use crate::help::{Help, HelpContent};
use crate::widgets::{Shortcut, app_frame};

/// The longest wait for an event before the next frame.
pub const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(16);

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

    /// Draws the tool in area, inside the outer frame.
    fn draw(&self, frame: &mut Frame, area: Rect);

    /// The text at the right of the top border.
    fn status(&self) -> Option<Line<'static>> {
        None
    }

    /// The tool shortcuts in the bottom border. The kit adds "? help" before them and "quit"
    /// after them.
    fn shortcuts(&self) -> Vec<Shortcut> {
        Vec::new()
    }

    /// The searchable help. The kit adds its quit and help keys to the global section.
    fn help(&self) -> HelpContent;

    /// Handles a pressed or repeated key. Ctrl+C and keys for the open help do not come here.
    fn handle_key(&mut self, key: KeyEvent) -> KeyOutcome;

    /// Handles the other events: key releases, resizes, and mouse events when the tool
    /// captures the mouse. The kit sends one resize event with the terminal size before the
    /// first frame. Mouse events do not come here while the help is open.
    fn handle_event(&mut self, _event: &Event) {}

    /// True when the tool reads mouse events. The kit then captures the mouse, and the
    /// terminal's own text selection needs Shift.
    fn captures_mouse(&self) -> bool {
        false
    }
}

/// The state that the kit keeps for a tool: the help overlay.
#[derive(Debug, Default)]
pub struct Screen {
    help: Help,
}

impl Screen {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn help(&self) -> &Help {
        &self.help
    }

    /// Routes one event. Ctrl+C quits. The open help takes the keys. Then the tool gets the
    /// key. When the tool ignores it, ? opens the help and q or Q quits.
    pub fn handle_event<T: Tool>(&mut self, tool: &mut T, event: Event) -> Flow {
        if self.help.is_open() && matches!(event, Event::Mouse(_)) {
            return Flow::Continue;
        }
        let Event::Key(key) = event else {
            tool.handle_event(&event);
            return Flow::Continue;
        };
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            tool.handle_event(&event);
            return Flow::Continue;
        }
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

    /// Draws the outer frame, the tool and the open help.
    pub fn draw<T: Tool>(&self, frame: &mut Frame, tool: &T) {
        let area = frame.area();
        let mut shortcuts = vec![Shortcut::new("? help", "?")];
        shortcuts.extend(tool.shortcuts());
        shortcuts.push(Shortcut::new("quit", "q"));
        frame.render_widget(app_frame(tool.status(), &shortcuts, area.width), area);
        tool.draw(frame, body_area(area));
        if self.help.is_open() {
            self.help.draw(frame, &tool.help());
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
    let _mouse_capture = if tool.captures_mouse() {
        Some(MouseCapture::enable()?)
    } else {
        None
    };
    let mut screen = Screen::new();
    let size = terminal.size()?;
    tool.handle_event(&Event::Resize(size.width, size.height));
    loop {
        tool.update()?;
        terminal.draw(|frame| screen.draw(frame, tool))?;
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

/// Captures the mouse while it lives. A panic hook also releases the mouse, because a tool
/// built with panic = "abort" does not run Drop.
struct MouseCapture;

impl MouseCapture {
    fn enable() -> io::Result<Self> {
        execute!(io::stdout(), EnableMouseCapture)?;
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let _ = execute!(io::stdout(), DisableMouseCapture);
            previous(info);
        }));
        Ok(Self)
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyEventState, KeyModifiers, MouseButton, MouseEventKind};
    use ratatui::widgets::Paragraph;

    use super::*;
    use crate::testing::{ctrl, key, mouse, render_screen, row};
    use crate::theme::{BACKGROUND, TEXT};

    #[derive(Default)]
    struct Counter {
        keys: Vec<KeyCode>,
        releases: usize,
        clicks: usize,
        size: Option<(u16, u16)>,
    }

    impl Tool for Counter {
        fn draw(&self, frame: &mut Frame, area: Rect) {
            frame.render_widget(Paragraph::new(format!("keys {}", self.keys.len())), area);
        }

        fn status(&self) -> Option<Line<'static>> {
            Some(Line::from("ready"))
        }

        fn shortcuts(&self) -> Vec<Shortcut> {
            vec![Shortcut::new("count", "c")]
        }

        fn help(&self) -> HelpContent {
            HelpContent::new("counter").section("keys", [("c", "count")])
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
        let screen = Screen::new();

        let buffer = render_screen(&screen, &tool, 40, 5);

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

        let buffer = render_screen(&screen, &tool, 60, 20);

        assert!((0..20).any(|y| row(&buffer, y).contains("q / ctrl-c")));
        assert!((0..20).any(|y| row(&buffer, y).contains("counter")));
    }

    #[test]
    fn sends_mouse_events_to_the_tool_only_while_the_help_is_closed() {
        let mut tool = Counter::default();
        let mut screen = Screen::new();
        let click = Event::Mouse(mouse(MouseEventKind::Down(MouseButton::Left), 3, 2));

        screen.handle_event(&mut tool, click.clone());
        assert_eq!(tool.clicks, 1);

        screen.handle_event(&mut tool, Event::Key(key(KeyCode::Char('?'))));
        screen.handle_event(&mut tool, click);
        assert_eq!(tool.clicks, 1);
    }
}
