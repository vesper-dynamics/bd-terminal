# bd-terminal

<img align="right" src="assets/repo-mark.svg" alt="bd-terminal repository mark: terminal window, caret and restoration loop" width="96" height="96">

Own and restore a Unix terminal during an interactive prompt.

[Build & run](#try-it) · [Checks](scripts/check) · [Development checkpoint](HANDOFF.md) · [Baby Dragon](https://github.com/vesper-dynamics/baby-dragon)

`Lease::open` saves stdin modes, enters raw input and enables requested protocols. Drop attempts to restore state. `read_byte` reads exactly one byte. `ready` polls without buffering. Forced termination cannot run a destructor. Full-screen applications use `runner::run`, which owns signals, redraws, suspension and handoff. Weft keeps its own escape decoding, signals, foreground jobs and resize policy.

## Try it

Use Rust 1.100.1 on Linux. This crate builds independently and has no Baby Dragon dependencies. The development version is unpublished. For a local application, add this checkout with `cargo add --path ../bd-terminal`.

```sh
cargo run --locked --example basic
cargo test --locked --all-features
./scripts/check
```

Read the [full-screen example](examples/runner.rs), [working example](examples/basic.rs), [architecture](docs/architecture.md) or [current checkpoint](HANDOFF.md). Run `cargo doc --locked --no-deps --all-features` for the public API.

## Contract

Only one lease may exist in a process. Release it before launching another terminal owner. Only emit trusted control strings. A caller must check for a TTY and handle shutdown.

## Full-screen applications

Implement `runner::Interactive` and call `runner::run(&mut app, options)`. It needs the optional Linux `signals` feature and a single-threaded program.

| Method | Application's part |
| --- | --- |
| `render(size)` | Return clipped rows from a renderer such as `bd_ui::surface::Surface` |
| `handle(event, size)` | Apply input and return a `Flow` |
| `update()` | Advance timers, once per turn even during sustained input |
| `wait()` | Longest wait for input, 80 ms by default |
| `handoff()` | Run a child or another terminal owner while the terminal is released |

`Flow` is `Idle`, `Redraw`, `Suspend`, `Handoff` or `Exit`. The runner redraws after a resize, resume or handoff without being asked. It delivers `Event::Resize` once per new size and `Event::Resume` after a suspension, so the application can cancel a drag. `Exit::code()` is zero or 128 plus the signal number. Every exit and error restores the terminal. Treat `Paste` as one edit, even if it contains shortcut characters.

## Own loop

Use `Screen::open(options)` with interactive stdin and stderr when the runner does not fit. `Terminal::read(timeout)` yields input, resize or idle, and `present(&rows)` draws. Open `Signals` before the screen, poll it between reads, and drop the screen before suspending or terminating. `Options` opts into SGR mouse, focus reports or Kitty disambiguation. Escape disambiguation may wait 32 ms beyond the timeout. `Virtual` accepts scripted events, advances an idle clock and retains the latest frame for [tests without a terminal](examples/virtual.rs).

`Capabilities::detect` reads conventional environment hints. `Capabilities::has_prompt_protocols` reports terminals known to support Kitty keys and prompt markers.

`link` constructs OSC 8 for an HTTPS URL. Optional `clipboard` builds an OSC 52 write only. Emit these separately through a trusted host action. Never copy on receipt of arbitrary text. No automated clipboard access is required. Drop screen ownership before handing off to another terminal program.

## Reusable displays

`present` accepts a complete borrowed image of printable text and SGR only. It validates changed visible rows before writing, emits one synchronized update and keeps a shadow after success. The host clips text to terminal width before presentation. Unchanged displays produce no output. Call `invalidate` when external output has damaged the screen. A write failure invalidates the shadow automatically. Restore or replace the failing device before retrying.

Call `Screen::set_cursor(Some((x, y, Cursor::Bar)))` after presentation for a hardware caret or `set_cursor(None)` to hide it. Coordinates are zero-based. The lease restores the default cursor on drop. The application decoder recognizes F1–F12 and modified Delete and Page keys. Match `Key::Function(n)` when upgrading exhaustive matches. Enable protocols explicitly. Capability hints do not imply a negotiated response.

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
