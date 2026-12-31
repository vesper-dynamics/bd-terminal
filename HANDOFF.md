# bd-terminal · handoff

Updated 2026-12-31.

## True now

- Leases and restores a terminal around one interactive prompt, with overlays,
  changed-row drawing and optional native image placement.
- Discards unsolicited control-string payloads, so replies never become shortcuts.
- Linux only. The signal guard is single-threaded.

## Broken or untested

- Physical terminals, multiplexers and SSH need independent checks.
- A client that silently disables graphics needs text mode.

## Next

- Verify shutdown during a prompt, panel and incomplete paste on a controlling terminal.
- Test repeated handoff and stopped jobs before distribution.
