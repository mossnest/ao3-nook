# AGENTS.md

## Project

ao3-nook is a small, personal, local-first index for downloaded AO3 works.

See `docs/design.md` for the current design and scope.

If `.dev/README.md` exists, read it for local development notes.

## Principles

- Prefer simple, explicit solutions over unnecessary abstraction.
- Follow KISS and YAGNI; do not build for hypothetical future requirements.
- Prefer reuse and modularization over duplication.
- Fix problems at their cause rather than masking symptoms.
- Avoid speculative defensive code and unnecessary error handling.
- Keep functions and types focused on their primary intent.
- Surface uncertainty and trade-offs instead of making assumptions.
- Avoid unrelated refactors when implementing a feature or fix.
- Preserve existing comments unless they are outdated or incorrect.

## Rust

- Idiomatic, readable Rust over cleverness.
- Use the stack and module shape in `docs/design.md`.
- Prefer `cargo fmt`, `cargo clippy`, and `cargo test` as the default quality loop.
- Prefer tests with synthetic fixtures over broad mocks.
- Prefer `anyhow` at the binary boundary; introduce typed errors only when they earn their keep.
