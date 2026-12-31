# Working on bd-terminal

Own and restore a Unix terminal during an interactive prompt.

Follow the [shared rules](../baby-dragon/AGENTS.md). [HANDOFF.md](HANDOFF.md) says what is true now.

**Start in** [src/runtime.rs](src/runtime.rs) and [src/input.rs](src/input.rs); [ownership](docs/architecture.md).

**Rules here**

- Only one lease may exist in a process. Release it before launching another terminal owner.
- Only emit trusted control strings.
- A caller must check for a TTY and handle shutdown.
