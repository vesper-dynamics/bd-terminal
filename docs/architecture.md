# Terminal ownership

Lease::acquire saves stdin modes, enters raw input and enables requested protocols. Drop attempts to restore state. byte reads exactly one byte. ready polls without buffering. Weft owns escape decoding, signals, foreground jobs and resize policy. Forced termination cannot run a destructor.

## Invariant

Only one lease may exist in a process. Release it before launching another terminal owner. Only emit trusted control strings. A caller must check for a TTY and handle shutdown.

## Change one behavior

Start with [src/lib.rs](../src/lib.rs). Reproduce it in [src/lib.rs](../src/lib.rs) before changing the implementation. Run `cargo run --locked --example basic` for a small working example.

Direct sibling dependencies in the manifest — None. Other packages resolve through Cargo.lock.

## Full-screen applications

[Screen](../src/screen.rs) takes the same exclusive raw lease as an inline prompt without writing prompt padding. It tracks geometry and prior rows. [Input](../src/input.rs) processes at most 512 bytes per turn. It retains split UTF-8 and escape sequences and drains bracketed pastes through the terminator, even after the 4096-byte limit. An unfinished paste stays data until completed or the session ends.

[Signals](../src/signals.rs) uses Linux signalfd on the calling thread. The guard restores that thread's previous mask. A multithreaded shell and its foreground jobs need their own signal policy. Weft uses its existing prompt lease and decoder. Application screens and temporary text panels need alternate screen support.

## Current integration

Start at [runtime.rs](../src/runtime.rs) and [events.rs](../src/events.rs). The gallery checks reload, resize, literal paste and restoration. The process browser checks suspension and termination. The signal guard remains single-threaded and Linux-specific.

## Temporary display under an existing lease

On a DEC 1049 terminal request one `Lease::overlay` per prompt. Reuse it across nested tools. Supply sanitized, pre-clipped rows, including empty rows for unused space. Check the boolean returned by `present` for stale geometry. A write failure attempts restoration and invalidates all rows. Call `close` before primary output, then reuse the same handle for the next tool. Lease destruction also revokes outstanding handles. No additional input reader runs. This protocol cannot recover arbitrary background cells on terminals ignoring 1049.

## Native placements

With the optional `graphics` feature, supply an opaque packed RGB8 panel to `Overlay::present_graphic` on a known [Kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/) display. The host chooses the zero-based cell rectangle and handles a stale-size result. `cell_pixels()` estimates font cell size from the kernel window dimensions. No terminal query or separate reader runs.

The encoder validates dimensions and byte length, compresses with zlib and bounds each base64 chunk to 4096 bytes. One randomized image ID belongs to the interaction. Replacement, cursor save and restore, and image deletion use synchronized updates. Quiet mode suppresses terminal replies. Call `close` before changing protocols. Drop or lease revocation also attempts cleanup. Terminal storage quotas, unsupported graphics, a broken output stream and SIGKILL can defeat display or cleanup. The protocol does not save a second copy of the primary cells.
