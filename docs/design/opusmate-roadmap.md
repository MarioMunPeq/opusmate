---
name: opusmate-roadmap
description: Implement the pending items of OpusMate's ROADMAP.md (phases 1, 3 and 4) safely and in order. Use whenever asked to add a roadmap feature (acoustic fingerprint, watch mode, device profiles, A/B player, lyrics, reports, undo history, trimmed ffmpeg, E2E tests, benchmarks, Linux/macOS, packaging, v1.0), to "continue the roadmap", or to decide what to build next.
---

# OpusMate: roadmap completion

## Context
OpusMate is a Rust workspace (`crates/opusmate-core`, `opusmate-cli`) plus a Tauri 2 + React/TypeScript app in `apps/opusmate-app`. ROADMAP.md lists done and pending items. Current version: v0.8.5. Pending: Phase 1 (outreach), Phase 3 (smart features), Phase 4 (quality and reach).

## Hard rules
- Do NOT make git commits or `git add`. The user reviews and commits.
- Never touch the user's original audio files. Everything stays non-destructive and undoable.
- Core logic lives in `opusmate-core`. CLI and Tauri only call it. No business logic in React.
- Every user-facing string goes in BOTH `es.json` and `en.json` (the key-parity test must pass).
- UI work follows `docs/design/opusmate-ui.md`. Respect its performance budget.
- Any network feature is opt-in, cached locally, rate-limited, and fails gracefully offline.
- One roadmap item per session. Do not start the next one unprompted.

## Workflow for every item
1. **Plan first** (max 15 lines): files to touch, new dependencies (justify each), risks, how to test. Wait for approval if the plan adds dependencies or changes the data model.
2. **Core** (Rust): types, logic, errors with `thiserror`, unit tests. Cancellable and progress-reporting like existing jobs.
3. **CLI parity**: expose it in `opusmate-cli` when it makes sense.
4. **Tauri command + UI**: thin command layer, then screen/inspector following the design doc, i18n keys, empty/error/loading states.
5. **Verify**: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, frontend type-check + lint + tests, a manual smoke path.
6. **Docs**: tick the item in ROADMAP.md, add a CHANGELOG.md entry, update PROGRESS.md and both READMEs if user-visible. Do not bump the version unless asked.
7. **Report**: what changed, what was tested, what could not be verified, and the exact manual steps for the user to try it.

## Recommended order (highest value / lowest risk first)
1. Phase 4 foundations: E2E tests (Playwright), benchmarks in CI (`criterion`), CI matrix for Linux/macOS. These protect everything after.
2. Exportable library reports (JSON/CSV/HTML) with total space saved.
3. Global undo/history with timeline view.
4. Watch mode (folder watching).
5. Device profiles with "sync only new".
6. A/B comparator with synchronized player and waveform/spectrogram.
7. Acoustic fingerprint (the biggest one, do it last of the smart features).
8. Lyrics search and optional embedding.
9. Trimmed ffmpeg, packaging (`winget`, `scoop`, Chocolatey), license review, docs, v1.0.
Phase 1 items (pin the repo, ask testers, community posts) are not code: only help with drafts (README polish, issue templates, a short launch post for r/rust, r/DataHoarder, Show HN) when asked.

## Item notes
- **Acoustic fingerprint**: Chromaprint (`fpcalc` or a Rust binding) + AcoustID + MusicBrainz. Needs an AcoustID API key (never hardcode or commit it; read from settings/env). Respect rate limits (about 3 requests/s, set a proper User-Agent). Cache results in SQLite. Low-confidence matches go to a manual review list, never auto-applied. Check licenses before bundling `fpcalc`. Opt-in network and clear privacy note.
- **Watch mode**: `notify` crate with debounce; wait until a file's size is stable before processing (downloads in progress); ignore temp/partial files; avoid re-processing outputs (loop guard); start/stop and status in the UI; low CPU when idle.
- **Device profiles**: profile = format, bitrate cap, folder layout, filename rules. Sync compares a manifest (hash or size+mtime) to copy only new/changed; never delete on the device without explicit confirmation.
- **A/B player**: sample-accurate sync, instant switching without gaps, level-matched playback (otherwise louder sounds "better"), keyboard shortcuts. Decode via the existing ffmpeg pipeline, keep memory bounded.
- **Reports**: stream large libraries, do not build giant strings in memory; HTML report self-contained and offline.
- **Undo/history**: log operations with enough info to revert (old paths, tags, backups); timeline UI is virtualized.
- **Trimmed ffmpeg**: custom build with only needed codecs/muxers (opus, mp3, aac, flac, wav, common inputs). Keep LICENSE/THIRD-PARTY notices accurate. Verify every format the app advertises still works. Target well below the current ~128 MB.
- **Linux/macOS**: Windows-only features (context menu, `shutdown /s`) must be feature-gated per OS with sane fallbacks. Portable/installed logic and updater differ per platform. Test WebKitGTK performance.
- **E2E/benchmarks**: deterministic tiny audio fixtures in the repo (generated or very small), benchmarks that fail CI only on large regressions.
- **Code signing, v1.0**: only if real usage justifies it; v1.0 = stable, documented, auto-updates, at least two platforms.
