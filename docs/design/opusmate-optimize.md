---
name: opusmate-optimize
description: Final full-codebase optimization, cleanup and hardening pass for OpusMate (Rust core + CLI, Tauri 2 app, React/TypeScript, CSS). Use when asked to optimize, clean up, refactor, reduce size, improve performance, remove dead code, audit dependencies or prepare a release/v1.0. Measure first, change second.
---

# OpusMate: optimization and cleanup pass

## Hard rules
- Do NOT make git commits or `git add`. The user reviews and commits.
- **No behavior changes.** Same features, same outputs, same file formats, same UI strings. If a bug is found, report it separately instead of silently changing behavior.
- **Measure before and after.** No optimization without a baseline number. If it cannot be measured, do not claim it.
- One category per pass (below). After each pass: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, frontend type-check + lint + tests. Stop and fix before the next pass.
- Prefer deleting code over adding code. No new dependency unless it removes more than it adds.

## Step 0: baseline (record in a table)
- Rust: release binary size, `cargo build --release` time, test time.
- App: installer and portable size, cold start time, idle RAM, RAM and CPU while converting ~100 files.
- Frontend: bundle size per chunk (Vite visualizer), first-render time of each screen, scroll smoothness on the Library with 10k rows.
- Core: conversion throughput (files/min), library scan time (cold and incremental), SQLite query times.

## Pass 1: dead code and dependencies
- Rust: `cargo machete` or `cargo udeps` for unused crates; `cargo clippy` warnings; remove unused features/flags on dependencies (`default-features = false` where possible).
- Frontend: `knip`/`depcheck` for unused files, exports and packages; delete unused CSS, assets, i18n keys (keep es/en parity).
- Investigate the JavaScript files (2.3% of the repo): convert to TypeScript or confirm they are config/build files.
- Remove commented-out code, stale TODOs (list them instead if real), duplicated helpers.

## Pass 2: Rust core performance
- Hot paths: conversion pipeline, scanning, hashing, duplicate detection, metadata. Profile first (`cargo flamegraph`, `criterion`).
- Avoid needless `clone`, `String` allocations, `collect` into temporary `Vec`s; use iterators, `Cow`, `&Path`.
- Parallelism: bounded worker pool (respect CPU count, leave headroom for the UI), never one thread per file. Jobs stay cancellable and report progress without flooding.
- I/O: buffered reads, avoid re-reading files for multiple passes (hash, tags, probe) when one pass can do it. Incremental scan must skip unchanged files by size+mtime.
- ffmpeg/ffprobe: reuse processes where safe, avoid spawning probes for already-known data, stream output instead of buffering it.
- SQLite: WAL mode, indexes for real queries (check with `EXPLAIN QUERY PLAN`), prepared statements, batch inserts in transactions, no N+1 queries.
- Errors: no `unwrap()`/`expect()` outside tests and truly impossible cases; typed errors (`thiserror`) in the core; messages travel as i18n keys.
- `cargo audit` and `cargo deny` for vulnerabilities and licenses.

## Pass 3: build profile and binary size
- `[profile.release]`: `lto = "thin"` or `"fat"`, `codegen-units = 1`, `strip = true`, `opt-level = 3` (try `"s"`/`"z"` only for size-critical crates and measure). `panic = "abort"` only if it does not break Tauri or cancellation; test it.
- `cargo bloat` to find heavy crates. Check the installer for stray files.
- Plan for the trimmed ffmpeg build (roadmap item) as the biggest size win, but only with its own plan and tests.

## Pass 4: frontend performance
- Code-split by screen (`React.lazy` + `Suspense`); load heavy things (charts, waveform, command palette) on demand.
- Virtualize long lists (Library, Duplicates). Update only the affected row on progress events; throttle events to ~10/s; no state updates per audio frame.
- `memo`/`useMemo`/`useCallback` only where the React Profiler shows a real cost. Stable keys, no inline object creation in hot lists.
- Debounce search/filter inputs. Move heavy computation (sorting, grouping thousands of rows) out of render or into the backend.
- Remove layout thrash and forced reflows; no polling timers when idle; pause animations when the window is hidden.
- `tsc` strict mode on; fix `any` in core data paths; ESLint clean.

## Pass 5: CSS and rendering
- One token file, no duplicated rules, no unused selectors. Flatten deep selectors.
- Animate only `transform`/`opacity`. No large `backdrop-filter`/blur, no animated shadows or gradients. `content-visibility: auto` and `contain` on independent panels. `will-change` only during animations.
- Fonts: self-hosted woff2 subsets only. Icons: inline SVG/sprite.
- Verify the glow/ambient effects and glass surfaces do not tank performance on weak GPUs (WebKitGTK/WebView2 on integrated graphics); provide a "reduce effects" setting if they do.

## Pass 6: Tauri and security
- Capabilities and permissions: least privilege, only the commands and plugins actually used.
- Strict CSP, no remote content. Validate every path/argument coming from the UI in Rust (no path traversal, no shell injection when launching ffmpeg: pass args as arrays, never a shell string).
- Registry/context-menu code only under `HKEY_CURRENT_USER`, with a clean uninstall path. Updater keys never in the repo.
- Review startup: defer non-critical work (update check, library scan) until after first paint.

## Pass 7: tests, CI, docs
- Add or fix tests for anything refactored. Keep the i18n key-parity test.
- CI: cache cargo and npm, run fmt/clippy/test/lint/build, benchmarks with generous thresholds.
- Sync docs: README (es/en), CHANGELOG, PROGRESS, ROADMAP, CONTRIBUTING, THIRD-PARTY-NOTICES if dependencies changed.

## Final report (always)
1. Before/after table with every baseline metric.
2. Per pass: what changed, what was removed, any risk.
3. Findings you did NOT change (suspected bugs, risky refactors) with a recommendation.
4. Exact commands for the user to re-verify. Remember: no commits.
