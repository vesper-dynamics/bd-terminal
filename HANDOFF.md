# bd-terminal checkpoint · 2026-12-28

The application decoder treats complete OSC/DCS/SOS/PM/APC response strings as rejected input, discarding payloads in constant space until the terminator. This prevents unsolicited terminal response text from becoming shortcuts. Fixture tests cover long and incomplete strings, OSC BEL, ST and literal bracketed paste.

## 2026-12-18

The optional graphics feature adds [one native placement](docs/architecture.md#native-placements) to the existing revocable prompt display. Its cleanup targets only the allocated image. The DEC 1049 path begins synchronized output before switching screens. The separate Screen API is unchanged.

`./scripts/check` passed all 11 unit tests and examples. The Weft libghostty-vt replay verified one positive-z placement during History, Workspace and History again, then zero placements. Its formatted grid, cursor coordinates and scrollback count matched at each step. Kwi offscreen reported the same cursor through nested replacement. On a private Xvfb display the Kwi frames before opening and after cancellation were pixel-identical. Check the actual workstation compositor and font scaling. A client that silently disables graphics can require text mode.

## Earlier checkpoint · 2026-12-17

## Implemented locally

Lease::overlay lends one revocable DEC 1049 presentation handle. Screen caches caret state. The interrupted-write regression verifies restoration, full retry, resize and idle suppression. scripts/check passed. Weft exercises primary restoration. Physical terminals and multiplexers remain unverified.

## Original acceptance criteria

Support [bd-ui composition](../bd-ui/HANDOFF.md) under Weft's existing terminal ownership. Inspect [screen.rs](src/screen.rs) and [runtime.rs](src/runtime.rs). Screen owns a lease already. Do not acquire a second one inside the prompt or let two decoders race.

- Separate known, restorable cells from unknown terminal content. Present only changed rows or spans, including cursor shape, position and visibility. Avoid scrolling at the bottom right. Never clear native scrollback.
- For unknown external output, prove a safe fallback with Weft, such as a temporary alternate screen under the active lease where supported. Keep the original screen intact. Do not claim the alternate screen reproduces the background. Never replay external control bytes. Keep nested layers within one presentation session.
- Invalidate on resize, interrupted writes, suspend/resume and child handoff. Recover modes on cancel, error, unwind and shutdown. Test re-entry and continued input after each transition.

Run `./scripts/check` and Weft's PTY tests. Compare synthetic primary-screen contents, cursor and scrollback before and after repeated overlays. Distinguish byte-stream checks from emulator observations. Record any untested physical terminal, SSH and multiplexer paths.

## Prior checkpoint

Add borrowed row presentation, failure invalidation, hardware cursor placement, F1–F12 decoding and modified navigation. Review exhaustive matches for the new Key variant.

Start at [runtime.rs](src/runtime.rs) and [events.rs](src/events.rs). The gallery checks reload, resize, literal paste and restoration. The process browser checks suspension and termination. The signal guard remains single-threaded and Linux-specific.

**Development branch.** Own and restore a Unix terminal during an interactive prompt.

Read [src/lib.rs](src/lib.rs) for the current contract. Use `./scripts/check` for formatting, type checks, Clippy, tests, Rustdoc and the example. The ecosystem checkpoint tracks the separate archive consumer test.

Start with [screen.rs](src/screen.rs) and [input.rs](src/input.rs). The downstream PTY test in bd-process checks ordinary quit, suspend, resume, SIGTERM and mode restoration.

**Next investigation.** Verify shutdown during prompt, panel and incomplete paste on a controlling terminal. Test multiplexers, SSH, repeated handoff and stopped jobs before distribution.
