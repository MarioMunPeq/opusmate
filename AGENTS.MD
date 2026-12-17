# OpusMate: agent instructions

Rust workspace (`crates/opusmate-core`, `opusmate-cli`) + Tauri 2 app with React/TypeScript in `apps/opusmate-app`.

## Rules (always)
- NEVER make git commits or run `git add`. The user reviews and commits.
- Never touch the user's original audio files.
- Business logic lives in `opusmate-core`. The UI only displays and calls it.
- Every UI string goes in both `es.json` and `en.json` (keys must stay in parity).
- Before finishing, run: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, and the frontend type-check, lint and tests.

## Task guides (read the matching file first)
- UI work (design, styles, components, animations): `docs/design/opusmate-ui.md`
- Roadmap features: `docs/design/opusmate-roadmap.md`
- Cleanup, performance, optimization: `docs/design/opusmate-optimize.md`