//! Shared code for the Rust terminal tools: theme, widgets, clickable labels, help, input,
//! run loop, process and SSH execution, local host detection, config loading and the program name. Business
//! logic stays in the tools.

pub mod config;
pub mod help;
pub mod host;
pub mod input;
pub mod process;
pub mod program;
pub mod ssh;
pub mod status;
pub mod terminal;
pub mod testing;
pub mod theme;
pub mod ui;
pub mod widgets;
