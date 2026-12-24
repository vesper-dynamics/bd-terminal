# Change history

## 0.5.0-dev · 2026-12-17 · unreleased

Add borrowed row presentation, failure invalidation, hardware cursor placement, F1–F12 decoding and modified navigation. Review exhaustive matches for the new Key variant.

Support explicit focus, SGR mouse and modified key input, host capability hints, validated rows, real and virtual event loops, and opt-in link and clipboard builders.

## 0.5.0-dev · 2026-12-16 · unreleased

- Added an exclusive alternate screen with differential redraw, bounded UTF-8 and paste input, and optional Linux signal handling for foreground apps.

Derived from the tracked Weft source at `9ec77472c43c595b4a873b20128f6551098765f3`. Earlier history remains in the original repository.

Lease::acquire saves stdin modes, enters raw input and enables requested protocols. Drop attempts to restore state. byte reads exactly one byte. ready polls without buffering. Weft owns escape decoding, signals, foreground jobs and resize policy. Forced termination cannot run a destructor.
