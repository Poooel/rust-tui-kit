# Rust TUI Kit Plan

Status: steps 1 to 6 done. The three tools use v0.4.0 on their rust-tui-kit
branches. Merging them to main is open (a merge creates a release).

Last updated: 2026-12-21

This document records the decisions for rust-tui-kit. It is the durable source
of truth for the work. Update this document when a decision changes.

## 1. Purpose

Extract the code that rs-logex, rs-logcfg and rs-procmon
repeat into one shared Rust crate.

The crate has two goals:

- Make the tools consistent. A change in the kit applies to all tools.
- Make it easy to build new terminal tools with the same look and behavior.

## 2. Core decisions

- Use a separate repository: Poooel/rust-tui-kit on GitHub.
- Make the repository public. A public repository needs no deploy keys, no CI
  secrets and no local Cargo configuration.
- Do not publish to crates.io. crates.io is always public and permanent, and
  each change needs a publish step. The tools are not on crates.io, so it gives
  nothing.
- Do not use a monorepo or a Cargo workspace for the tools.
- The tools use a git dependency on a tag:

      rust-tui-kit = { git = "https://github.com/Poooel/rust-tui-kit", tag = "v0.4.0" }

  Cargo.lock pins the exact commit.
- Make one crate with modules. Do not add feature flags. All tools need all
  parts, and no part adds a heavy dependency.
- Use Rust 1.100.1 (latest stable on 2026-12-21) for the kit and for the three
  tools. Set it as rust-version and as the CI toolchain. Expect small Clippy
  fixes in the tools, because CI uses -D warnings.
- Put only shared code in the kit. Business logic stays in the tools.
- Do not keep compatibility layers. When a tool moves to the kit, delete its
  own copy of the code.
- Because the repository is public, do not put hostnames, configuration
  examples or tool-specific text in it.
- When the copies of a component are different, list each difference. The user
  chooses which behavior wins.

## 3. Scope

### In scope

- Theme: colors and base styles.
- Widget helpers: centered area, border titles, rounded panels, focus and
  toggle colors.
- Shortcut labels (orange key, no bold).
- Glow animation for status text.
- Highlighted text spans.
- Searchable help overlay: drawing, state and keys.
- Text input in a panel border with a cursor: drawing and keys.
- Common key handling: help, quit, filter editing, both backspace encodings.
- Mouse handling (new feature, see step 5).
- Terminal setup, restore and run loop.
- Process execution with timeout, cancellation and background readers.
- SSH command execution (ssh binary, BatchMode, timeouts).
- Shell quoting for remote commands.
- Config loading: path resolution, read, TOML parse, value checks, error type.

### Out of scope

- Remote commands (ps, find, save) and the parsing of their output.
- Config structs of each tool.
- Domain state: hosts, files, loggers, processes, search, streams.
- Tool-specific help text and layouts.

## 4. Decisions from the analysis

The analysis of 2026-12-21 compared the three tools. The user accepted all
recommendations:

- The kit owns the run loop. Each tool implements the Tool trait. The kit
  draws the outer frame and the help, and handles Ctrl+C, ? and q (also Q).
- The loop waits at most 16 ms for events, reads all waiting events, and gives
  Press and Repeat keys to the tool. The kit asks the terminal to report key
  event types.
- The help comes from structured sections. The kit adds the global keys,
  aligns the columns and sizes the overlay from its content.
- Shortcut labels use a string key with an ASCII case-insensitive match. All
  items in a border share one bracket, separated by two spaces.
- Panels have bold titles and one empty column between them.
- Lists keep the selected row in the middle and mark it with ">". All lists
  accept j/k.
- Text fields: Enter keeps the text, Esc clears it, Up and Down end editing
  and move the selection. The field shows ": text" while it is applied.
- The status text is cut at the end to the screen width.
- SSH uses -T, BatchMode=yes, ConnectTimeout=10 and "--". Configs reject SSH
  targets that start with "-" and NUL characters.
- Commands run with a 10 ms poll, optional input and optional cancellation.
  Errors use thiserror.
- These stay in the tools: the CLI --config argument, the CI workflows, and
  the explorer-only features (navigation acceleration, diagnostics).

Defects that the kit fixes:

- rs-logcfg and rs-procmon did not restore the terminal after a
  panic.
- rs-logcfg and rs-procmon gave SSH targets that start with "-" to
  ssh.
- rs-logex and rs-procmon did not cut a long status text.

## 5. Proposed modules

- theme: colors and base styles.
- widgets: centered area, border titles, panels, popups, shortcut labels,
  glow, highlights, scrolling.
- status: task status (running, succeeded, failed) and its label.
- help: searchable help overlay.
- input: movement keys, list selection, text fields, the row under the mouse.
- terminal: the Tool trait, setup, restore and run loop.
- process: command execution with timeout and cancellation.
- ssh: SSH command execution and shell quoting.
- host: whether an SSH target is this machine, from `ssh -G` and the local
  user, names and addresses.
- config: config loading from ~/.config/<program name>.toml and value checks.
- program: the program name and command line parsing.
- testing: helpers for render tests.

## 6. Steps

Each step ends with a working product. Stop for user approval after steps 1
and 2.

1. Analysis. Read the three tools in full. Write a report with each duplicate,
   each difference between the copies, and the proposed API. The user chooses
   for each difference.
2. Kit. Create the crate in ~/Documents/git/rust-tui-kit: Cargo.toml (edition
   2024, rust-version 1.100.1, ratatui 0.30.2, tui-input 0.15.4), modules,
   tests moved from the tools, and a CI workflow (fmt, clippy -D warnings,
   test). Create the public GitHub repository and push. Tag v0.1.0 when the
   three tools build with it.
3. First tool. Move one tool to the kit and to Rust 1.100.1. Delete its copies.
   Keep its behavior. Run its tests and run the tool to check it.
4. Other tools. Do the same for the two other tools.
5. Mouse. Add mouse handling to the kit, then use it in the tools. Decide the
   mouse actions first. Note: when a TUI captures the mouse, normal
   click-and-drag text selection in the terminal stops working. In most
   terminals the user must hold Shift to select text.
6. Cleanup. Delete the empty ~/Documents/git/rust-common-ui folder and the
   local ANALYSIS.md (it is not in git, because the repository is public).

## 7. Versioning

- Tag each release as vX.Y.Z.
- While the version is 0.x, a breaking change increases the minor number.
- A tool updates by changing the tag in Cargo.toml and running
  cargo update -p rust-tui-kit.

## 8. Mouse

- The kit always captures the mouse. It turns capture off and resets the
  pointer shape on exit and after a panic.
- Every shortcut label is a button, as in OpenCode: a left press and release on
  the same label sends its key. The tool gets the mouse event first, so it can
  focus the pane under the pointer. Text-field and task labels are buttons too.
  In "n/N match", the N column sends N and the other columns send n. The space on
  each side of the text is part of the button.
- The label under the pointer gets the SELECTION background, and the terminal
  shows its hand pointer there (OSC 22, as in OpenTUI).
- While a text field is edited, labels do nothing, because a click would type
  their key.
- A scroll bar is on the right border of a panel, in the ACCENT color. The kit
  handles the press and the drag, and the tool gets only the new first line. A
  press on the mark does not move it, because one row can stand for many lines.
- A popup is modal: only its labels and its scroll bar work, and the tool gets no
  other mouse events. The wheel moves the scroll bar of the popup, also in the
  help.
  Each popup has an "esc close" label, and a click outside it closes it.
- rs-logex: the wheel scrolls the pane under the pointer. A click
  focuses a pane and selects the browser file or viewer line under it. A click
  does not load a file.
- rs-logcfg: the wheel moves the selection in the pane under the
  pointer. A click focuses a pane and selects the file or logger under it.
- rs-procmon: only the labels. Text selection needs Shift, as in the other
  tools.

## 9. Names

- The tools are rs-procmon (was rust-monitor), rs-logcfg (was
  rust-logs-monitor) and rs-logex (was rust-logs-explorer). The kit keeps its
  name.
- Each project renames the binaries, for example to X-procmon. So a tool never
  shows a fixed name. program::name gives the name that the program was started
  with. Error messages use it, and --version uses it through program::parse.
- The help has no title.
- The default config file is ~/.config/<program name>.toml. There is no
  fallback to the old file names.
- rust-cpu-monitor is not part of the family yet. It will be rebuilt from the
  start as rs-resmon. Then the temperature and CPU recording of rs-procmon
  moves to it.

## 10. Open questions

- When to merge the rust-tui-kit branch of each tool to main. A push to main
  creates a release.

## 11. Decision log

- 2026-12-21: Shared crate named rust-tui-kit. Scope covers UI, input, mouse,
  terminal, process, SSH and config. No business logic.
- 2026-12-21: Public GitHub repository and git dependency on a tag. No
  crates.io, no monorepo.
- 2026-12-21: Rust 1.100.1 for the kit and all tools.
- 2026-12-21: One crate with modules, no feature flags.
- 2026-12-21: The user accepted all recommendations of the analysis
  (section 4). Migration order: rs-procmon, rs-logcfg,
  rs-logex.
- 2026-12-21: v0.1.0 released; the three tools moved to it.
- 2026-12-21: Mouse actions as in section 8. v0.2.0 released with mouse
  capture.
- 2026-12-21: Shortcut labels are buttons, popups close with a click outside,
  hand pointer over labels. v0.3.0 released. Mouse capture is always on.
- 2026-12-21: New names rs-procmon, rs-logcfg and rs-logex. No fixed name in
  the tools, and the config file is named after the program (section 9).
  v0.4.0 released.
- 2026-12-21: The space on each side of a label is part of its button. v0.5.0
  released.
- 2026-12-22: rs-resmon joins the family (see its own PLAN.md). It also needs
  local host detection, so this code moves from rs-logex to the kit as the host
  module. v0.6.0 released.
- 2026-12-22: Scroll bars that the mouse can drag, first used in rs-dds. v0.9.0
  released.
- 2026-12-22: The wheel scrolls popups and the help. v0.10.0 released.
