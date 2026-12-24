# Independent ownership of bd-terminal

**Accepted for the local development layout, 2026-12-16.**

Own and restore a Unix terminal during an interactive prompt. Embedding this behavior in a single application would couple its tests and release policy to that host. The project therefore has an independent manifest, test entry point and history. Derived from the tracked Weft source at `9ec77472c43c595b4a873b20128f6551098765f3`. Earlier history remains in the original repository.

Only one lease may exist in a process. Release it before launching another terminal owner. Only emit trusted control strings. A caller must check for a TTY and handle shutdown.

The tradeoff is a coordinated checkout for unpublished path dependencies. A lockfile alone does not freeze a sibling directory. The overview repository records tested revisions. Verify the local contract with `./scripts/check` and the actual consumer before changing an interface.
