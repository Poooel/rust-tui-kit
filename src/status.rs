//! The state of a background task, shown in its shortcut label.

use std::time::{Duration, Instant};

use ratatui::text::Span;

use crate::theme::{ACCENT, ERROR, MUTED, SUCCESS};
use crate::widgets::{Shortcut, glow_progress, glowing_spans};

/// How long a finished status stays visible.
pub const TASK_STATUS_VISIBLE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskState {
    Running,
    Succeeded,
    Failed,
}

#[derive(Clone, Copy, Debug)]
pub struct TaskStatus {
    pub state: TaskState,
    pub updated_at: Instant,
}

impl TaskStatus {
    pub fn running() -> Self {
        Self {
            state: TaskState::Running,
            updated_at: Instant::now(),
        }
    }

    pub fn finished(succeeded: bool) -> Self {
        Self {
            state: if succeeded {
                TaskState::Succeeded
            } else {
                TaskState::Failed
            },
            updated_at: Instant::now(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.state == TaskState::Running
    }

    /// A finished status expires after TASK_STATUS_VISIBLE. A running status never expires.
    pub fn expired(&self) -> bool {
        !self.is_running() && self.updated_at.elapsed() >= TASK_STATUS_VISIBLE
    }
}

/// A shortcut label that shows the state of its task: a glow while it runs, SUCCESS or
/// ERROR when it ends, and the label color without a status. The key stays ACCENT.
pub(crate) fn task_spans(shortcut: &Shortcut, status: Option<TaskStatus>) -> Vec<Span<'static>> {
    let color = match status.map(|status| status.state) {
        Some(TaskState::Running) => {
            let progress = glow_progress(status.expect("matched Some").updated_at);
            let mut spans = glowing_spans(shortcut.label(), progress, MUTED, ACCENT);
            shortcut.accent_key(&mut spans);
            return spans;
        }
        Some(TaskState::Succeeded) => SUCCESS,
        Some(TaskState::Failed) => ERROR,
        None => shortcut.label_color(),
    };
    shortcut.clone().color(color).spans()
}

#[cfg(test)]
mod tests {
    use ratatui::style::Style;

    use super::*;

    #[test]
    fn colors_the_label_by_state_and_keeps_an_orange_key() {
        let shortcut = Shortcut::new("save", "s");
        let label_color = |status: Option<TaskStatus>| task_spans(&shortcut, status)[1].style.fg;

        assert_eq!(label_color(None), Some(MUTED));
        assert_eq!(label_color(Some(TaskStatus::finished(true))), Some(SUCCESS));
        assert_eq!(label_color(Some(TaskStatus::finished(false))), Some(ERROR));
        for status in [
            None,
            Some(TaskStatus::running()),
            Some(TaskStatus::finished(false)),
        ] {
            assert_eq!(
                task_spans(&shortcut, status)[0].style,
                Style::default().fg(ACCENT)
            );
        }
    }

    #[test]
    fn finished_status_expires_but_running_status_stays() {
        let old = Instant::now() - TASK_STATUS_VISIBLE;

        let finished = TaskStatus {
            state: TaskState::Succeeded,
            updated_at: old,
        };
        let running = TaskStatus {
            state: TaskState::Running,
            updated_at: old,
        };

        assert!(finished.expired());
        assert!(!running.expired());
        assert!(!TaskStatus::finished(true).expired());
    }
}
