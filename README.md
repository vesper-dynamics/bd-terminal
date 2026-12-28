# bd-terminal

<img align="right" src="assets/repo-mark.svg" alt="bd-terminal repository mark: terminal window, caret and restoration loop" width="96" height="96">

Own and restore a Unix terminal during an interactive prompt.

[Build & run](#try-it) · [Checks](scripts/check) · [Development checkpoint](HANDOFF.md) · [Baby Dragon](https://github.com/vesper-dynamics/baby-dragon)

Lease::acquire saves stdin modes, enters raw input and enables requested protocols. Drop attempts to restore state. byte reads exactly one byte. ready polls without buffering. Weft owns escape decoding, signals, foreground jobs and resize policy. Forced termination cannot run a destructor.

## Try it

Use Rust 1.100.1 on Linux. This crate builds independently and has no Baby Dragon dependencies. The development version is unpublished. For a local application, add this checkout with `cargo add --path ../bd-terminal`.

```sh
cargo run --locked --example basic
cargo test --locked --all-features
./scripts/check
```

Read the [working example](examples/basic.rs), [architecture](docs/architecture.md) or [current checkpoint](HANDOFF.md). Run `cargo doc --locked --no-deps --all-features` for the public API.

## Contract

Only one lease may exist in a process. Release it before launching another terminal owner. Only emit trusted control strings. A caller must check for a TTY and handle shutdown.

## Full-screen applications

Use `Screen::enter()` for a foreground application with interactive stdin and stderr. `read(timeout_ms)` returns an optional `Key`. Treat `Paste` as one edit, even if it contains shortcut characters. Check `size()` on idle ticks. `draw` accepts trusted clipped rows from a renderer such as `bd_ui::Panel::styled_rows`. The screen uses stderr, refreshes changed rows together and restores the primary display when dropped.

The optional Linux `signals` feature exposes `Signals` for single-threaded foreground programs without children. Install it before entering the screen, poll between reads, and drop the screen before suspending or terminating. Use the [virtual example](examples/virtual.rs) for a deterministic event test without terminal ownership.

## Event loop

`Capabilities::detect` reads conventional environment hints. Use `Screen::with_options` to opt into SGR mouse, focus reports or Kitty disambiguation. `Terminal::next` yields input, resize or idle. Call `present` after drawing. Rows accept printable text and SGR only. Use `Screen::poll_async` with a host timer for cooperative async updates. Escape disambiguation may still wait 32 ms. `Virtual` accepts scripted events, advances an idle clock and retains the latest frame for tests.

`link` constructs OSC 8 for an HTTPS URL. Optional `clipboard` builds an OSC 52 write only. Emit these separately through a trusted host action. Never copy on receipt of arbitrary text. No automated clipboard access is required. Drop screen ownership before handing off to another terminal program.

## Reusable displays

`Screen::present_rows` accepts a complete borrowed image. It validates changed visible rows before writing, emits one synchronized update and keeps a shadow after success. The host clips text to terminal width before presentation. Unchanged displays produce no output. Call `invalidate` when external output has damaged the screen. A write failure invalidates the shadow automatically. Restore or replace the failing device before retrying.

Call `cursor(Some((x, y, Cursor::Bar)))` after presentation for a hardware caret or `cursor(None)` to hide it. Coordinates are zero-based. The lease restores the default cursor on drop. The application decoder recognizes F1–F12 and modified Delete and Page keys. Match `Key::Function(n)` when upgrading exhaustive matches. Enable protocols explicitly. Capability hints do not imply a negotiated response.

Application shortcuts can use `Key::shortcut_parts()` to normalize one decoded
key without coupling to a UI crate. Pasted text, focus, mouse and rejected
reports never become shortcut keys. Unsupported terminal control strings are drained
without exposing their payload as input; an incomplete string stays discarded until
its terminator, like incomplete bracketed paste. Legacy terminal limitations still apply.

## Desktop application identity

This crate is a terminal-ownership library, not a terminal emulator or
standalone interactive application. The installable shell entry belongs
to [Weft](https://github.com/vesper-dynamics/weft/blob/main/README.md), which uses bd-terminal and runs through
the user's configured terminal. Do not install a desktop entry whose Exec
is `bd-terminal`; the library does not provide that executable.
