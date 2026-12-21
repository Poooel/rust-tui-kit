# rust-tui-kit

Shared code for the Rust terminal tools: one look, one key behavior, and one way
to run commands over SSH.

## Modules

- `theme`: colors and base styles.
- `widgets`: border titles, panels, popups, shortcut labels, glow, highlights.
- `status`: task status (running, succeeded, failed) shown in a shortcut label.
- `help`: the searchable help overlay.
- `input`: movement keys, list selection, text fields.
- `terminal`: the `Tool` trait and the run loop.
- `process`: command execution with timeout, input and cancellation.
- `ssh`: SSH commands with shared options, quoting and error texts.
- `config`: config files in `~/.config`, read as TOML.
- `testing`: helpers for render and key tests.

## Use

Add a git dependency on a tag:

```toml
rust-tui-kit = { git = "https://github.com/Poooel/rust-tui-kit", tag = "v0.1.0" }
```

Implement `terminal::Tool` and call `terminal::run`. The kit draws the outer
frame and the help, and handles Ctrl+C, `?` and `q`.

## Update a tool

Change the tag in `Cargo.toml`, then run `cargo update -p rust-tui-kit`.

## Develop

```sh
cargo +1.100.1 fmt --check
cargo +1.100.1 clippy --all-targets -- -D warnings
cargo +1.100.1 test
```
