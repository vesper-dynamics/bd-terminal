# Working on bd-terminal

Own and restore a Unix terminal during an interactive prompt.

1. Check `git status -sb`, recent commits and [HANDOFF.md](HANDOFF.md). Preserve local work.
2. Start in [src/lib.rs](src/lib.rs) and [src/input.rs](src/input.rs). Read [ownership](docs/architecture.md) when the change touches another subsystem. Keep requests narrow and examples synthetic.
3. Only one lease may exist in a process. Release it before launching another terminal owner. Only emit trusted control strings. A caller must check for a TTY and handle shutdown.
4. Keep modules focused. Use a `//!` ownership header, Rustdoc for public APIs, blank lines between decisions and comments explaining constraints or unusual behavior. Format with Rustfmt.
5. Run `./scripts/check`. Check callers for changed behavior and document any missed coverage. Never collect credentials, personal logs or session material as test data.
6. Review the staged diff. Include `Agent:` and `Requested-by:` trailers on each commit. Keep commits local unless publishing is explicitly requested.

Next design question — Verify shutdown during prompt, panel and incomplete paste on a controlling terminal. Test multiplexers, SSH, repeated handoff and stopped jobs before distribution.
