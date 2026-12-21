//! Shared code for the Rust terminal tools: theme, widgets, clickable labels, help, input,
//! run loop, process and SSH execution, and config loading. Business logic stays in the
//! tools.

pub mod config;
pub mod help;
pub mod input;
pub mod process;
pub mod ssh;
pub mod status;
pub mod terminal;
pub mod testing;
pub mod theme;
pub mod ui;
pub mod widgets;
