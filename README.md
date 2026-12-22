# rust-tui-kit

Shared code for the Rust terminal tools: one look, one key behavior, and one way
to run commands over SSH.

## Modules

- `theme`: colors and base styles.
- `widgets`: border titles, panels, popups, shortcut labels, glow, highlights.
- `ui`: the frame that a tool draws in, with its clickable labels and scroll bars.
- `status`: task status (running, succeeded, failed) shown in a shortcut label.
- `help`: the searchable help overlay.
- `input`: movement keys, list selection, mouse rows, text fields.
- `terminal`: the `Tool` trait and the run loop.
- `process`: command execution with timeout, input and cancellation.
- `ssh`: SSH commands with shared options, quoting and error texts.
- `host`: whether an SSH target is this machine, and commands that run locally or over SSH.
- `config`: config files in `~/.config`, named after the program, read as TOML.
- `program`: the name that the program was started with.
- `testing`: helpers for render, key and mouse tests.

## Use

Add a git dependency on a tag:

```toml
rust-tui-kit = { git = "https://github.com/Poooel/rust-tui-kit", tag = "v0.10.0" }
```

A tool never shows a fixed name, because each project renames the binaries (for
example `X-procmon`). `program::name` gives the name that the program was
started with, for error messages. `program::parse` parses the command line, and
`--version` shows this name. The default config file is
`~/.config/<program name>.toml`.

Implement `terminal::Tool` and call `terminal::run`. The kit draws the outer
frame and the help, and handles Ctrl+C, `?` and `q`.

The kit captures the mouse. Every shortcut label is a button, with the space on
each side of its text: a click on it sends its key, after the tool gets the mouse event. The label under the pointer
is highlighted, and the terminal shows its hand pointer there (OSC 22, as in
Ghostty and kitty). While a text field is edited, labels do nothing. A popup closes
with its `esc close` label or with a click outside it, and only its labels and scroll
bars work while it is open.

`Ui::scroll_bar` draws the scroll position on the right border of a panel. The
user can click and drag it. The kit then calls `Tool::scroll_to` with the name of
the bar and the new first line. In a popup, the wheel moves the bar too.

Mouse capture turns off the text selection of the terminal, so the user holds
Shift to select text.

## Update a tool

Change the tag in `Cargo.toml`, then run `cargo update -p rust-tui-kit`.

## Develop

```sh
cargo +1.100.1 fmt --check
cargo +1.100.1 clippy --all-targets -- -D warnings
cargo +1.100.1 test
```
