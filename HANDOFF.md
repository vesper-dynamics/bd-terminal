# bd-terminal · handoff

## True now

- Leases and restores a terminal around one interactive prompt, with overlays,
  changed-row drawing and optional native image placement.
- `runner::run` is the event loop for full-screen applications: signals, redraws,
  suspension, resume and handoff. bd-process, bd-skills, bd-showcase and Spool use it.
- Discards unsolicited control-string payloads, so replies never become shortcuts.
- Linux only for signals and the runner, which need a single-threaded program.

## Broken or untested

- Physical terminals, multiplexers and SSH need independent checks.
- A client that silently disables graphics needs text mode.

## Next

- Verify shutdown during a prompt, panel and incomplete paste on a controlling terminal.
- Test stopped jobs before distribution.
