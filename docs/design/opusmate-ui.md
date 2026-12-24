---
name: opusmate-ui
description: Complete visual redesign of OpusMate (Tauri app, frontend in apps/opusmate-app, TypeScript + CSS). Use whenever asked to redesign, restyle, polish or add UI, components, animations, themes or icons in OpusMate. Goal, a striking "wow" interface that stays light and fast on low-end PCs.
---

# OpusMate UI: full visual redesign ("Analog Studio")

## Mission
Redesign the whole look and feel of OpusMate from scratch: layout, colors, typography, components, icons, motion. It must look like a premium, brand-new product. The old look (lime green on flat black, identical boxed cards, tiny text) is DISCARDED. Do not reuse its colors or card structure.

## Hard rules
- REPLACE, DON'T LAYER. The v0.8.5 "Estudio visual" is removed entirely (see section below). Do not keep old styles "just in case".
- VISUAL LAYER ONLY. Do not change business logic, Tauri commands, data models, file formats or behavior. Keep every existing feature and every Spanish UI string (rewrite a string only if it is unclear).
- Do NOT make git commits. The user reviews changes before committing.
- No new UI frameworks, no animation libraries, no icon fonts. Plain CSS + the existing stack. New dependencies only if tiny and clearly justified.
- Work in phases (below). After each phase, run the existing build/lint/type-check and fix errors before continuing.

## Replace v0.8.5 completely
The whole v0.8.5 visual system is deleted and replaced by this design. Specifically:
- **Remove the "Estudio visual" feature**: custom accent color (8 presets + free picker), the 5 ambients (Obsidiana, Grafito, Océano, Bosque, Arena), wide/compact navigation toggle, density, content-width, border style and ambient glow settings, plus their live preview in Ajustes.
- **Remove its glass surfaces, gradients, glow, button depth and old token/CSS files.** Delete the old stylesheets and dead selectors, do not override them.
- **Clean its state**: remove the related `localStorage` keys (add a one-time silent cleanup of those keys on startup), related settings fields/types, and unused i18n keys in BOTH `es.json` and `en.json` (keep parity).
- **Keep only**: theme choice Dark / Light / System (it predates 0.8.5 and stays in the saved config) and the language setting. The accent is fixed (ember); the only appearance options in Ajustes are Theme and, optionally, "Reduce effects".
- Old saved appearance data must not break startup: ignore unknown or legacy keys safely.
- Update docs: ROADMAP.md (mark the 0.8.5 "Estudio visual" entry as replaced by the redesign), CHANGELOG.md, PROGRESS.md and both READMEs (es/en) including new screenshots notes. Do not bump the version unless asked.

## Design concept: "Analog Studio"
A modern take on high-end audio hardware: warm graphite surfaces, an ember-orange accent, cream text, level-meter and knob details. Confident, tactile, calm. NOT neon, NOT "AI purple gradient", NOT lime.

### Color tokens (dark default)
```css
:root {
  --bg: #0f0e0d;          /* warm graphite, never pure black */
  --surface-1: #171514;   /* panels */
  --surface-2: #1f1c1a;   /* raised elements */
  --surface-3: #2a2623;   /* hover / pressed */
  --line: rgb(255 244 230 / .08);
  --text: #f4ede4;        /* warm cream */
  --text-dim: #a69d93;
  --text-faint: #6f675f;
  --accent: #ff6a3d;      /* ember, the ONLY strong accent */
  --accent-2: #ffb347;    /* amber, only for gradients with accent */
  --accent-ink: #1a0e08;  /* text on accent */
  --ok: #5fd3a6;  --warn: #ffc857;  --danger: #ff5d6c;
  --radius-lg: 18px; --radius: 12px; --radius-sm: 8px;
  --shadow-1: 0 1px 0 rgb(255 255 255 / .04) inset, 0 8px 24px rgb(0 0 0 / .35);
  --ease: cubic-bezier(.22, 1, .36, 1); --dur: 180ms;
}
```
Accent gradient (CTA, progress only): `linear-gradient(135deg, var(--accent), var(--accent-2))`.
Provide a light theme ("Paper": warm off-white #f6f1ea, ink #1c1815, same ember accent) via `:root[data-theme="light"]` using the same token names. Ship dark first, respect `prefers-color-scheme` by default.

### Typography (self-hosted woff2, latin subset, `font-display: swap`)
- Display / headings: "Space Grotesk" (or system fallback). Body: "Inter" variable or system UI stack.
- Numbers, bitrates, sizes, times, paths: "JetBrains Mono" with `font-variant-numeric: tabular-nums`.
- Scale: 12 / 14 / 15 (body) / 18 / 24 / 36 (screen titles) / 56 (hero numbers). Never below 12px.

### Shape and feel
- Large radii, generous spacing (4px scale), few borders, depth through surface tone steps + soft static shadows.
- Hardware details: segmented level meters for progress, knob-style toggles, thin engraved dividers, subtle noise-free grain only as a static tiny SVG/CSS pattern (optional).
- One hero accent moment per screen. Everything else stays neutral.

## Layout (replaces sidebar + stacked cards)
- **Left rail** (72px, icons + tiny labels; expands to 220px on hover/pin). Groups: Work (Convertir, Normalizar, Comparar, Biblioteca), quick online actions (lyrics and cover search), Metadata, Covers, and Organize/Review. Operation links stay in the left rail and are expanded by default; the inspector holds options for the selected operation. Ajustes stays at the bottom. Active item: ember pill + 2px indicator.
- **Stage + Inspector**: main area is a large "stage" (the content of the screen). Settings live in a right-side **inspector panel** (~320px, collapsible), not in giant stacked forms.
- **Transport bar** (fixed bottom, 64px): global progress meter, files done / total, ETA, speed, and the primary action button. Visible on every screen that runs jobs.
- **Command palette** (Ctrl/Cmd+K): jump to any screen or action. Fuzzy filter, keyboard only, no libraries.
- Responsive down to ~900px width: inspector becomes a drawer, rail stays collapsed.

## Screens
- **Convertir**: giant drop zone as the hero (animated idle waveform, see Motion), file list below as compact rows with cover thumb, name, codec badge, size. Inspector: quality as 3-4 preset chips (e.g. Voz / Música / Alta / Transparente) with kbps in mono, advanced options in an expandable section, destination picker, filename template with live preview. Skipped/already-Opus files shown as a calm info strip, not a blue box.
- **Comparar**: A/B stage. Two big stat columns (Original vs Converted: size, bitrate, loudness) with an animated delta in the middle ("-62 % peso" as the hero number, mono, 56px). Dual bar meters for loudness. Swap A/B with a segmented control.
- **Biblioteca**: top row of 4 big stat tiles (count, converted, pending, total size) with mono numbers. Below, a dense virtualized table: cover, title/artist, format badge, bitrate, size, actions. Sticky filter/search bar, row density toggle, multi-select with a floating action bar.
- **Marcas de agua / Metadatos / Cabeceras / Duplicados**: same stage + inspector pattern. Results as grouped lists with clear before/after diffs (removed in danger tint, kept in dim, added in ok tint). Duplicates as side-by-side groups with a "keep best" action.
- **Ajustes**: grouped sections with a left sub-nav, knob-style toggles, Theme switcher (Dark / Light / System) and language. No accent/ambient/density/width/border customization (removed with 0.8.5). Optional "Reduce effects" toggle.
- **Empty states**: icon (inline SVG), one-line explanation, one primary action. **Error states**: say what happened and what to do.

## Motion (cheap and meaningful)
- Animate ONLY `transform` and `opacity`. 120-260ms, `var(--ease)`. Never animate width/height/top/box-shadow/filter.
- Screen change: content fades in + moves up 8px; list items stagger (max 6 items, 25ms apart), the rest appear instantly.
- Press feedback: buttons scale to .98. Hover: surface step up, never layout shift.
- Idle waveform in the drop zone: max 32 bars, `transform: scaleY()` with staggered CSS keyframes, paused (`animation-play-state`) when the window is hidden or the zone is not visible.
- Conversion meter: segmented bar; the active segment pulses via opacity. Progress value updates throttled to ~10/s.
- Completion moment: savings number counts up once (requestAnimationFrame, <=600ms), ember glow fades in via an opacity-animated pseudo-element, small checkmark draw with `stroke-dashoffset`.
- Toasts slide from the bottom-right (transform/opacity), auto-dismiss, stack max 3.
- `@media (prefers-reduced-motion: reduce)`: disable all non-essential animation and counters.

## Performance budget (non-negotiable, "anyone can use it")
- No `backdrop-filter` or `filter: blur` on large areas or lists. At most one tiny static blurred element, if any. No animated gradients or shadows.
- Virtualize long lists (Biblioteca, Duplicados) or use `content-visibility: auto` with `contain-intrinsic-size`. Never render thousands of rows.
- `contain: layout paint` on independent panels. `will-change` only during an animation, never permanent.
- Backend progress events: batch and throttle, never re-render the whole list per event; update only the affected row.
- Everything bundled locally: fonts (woff2 subset), icons (inline SVG / sprite), no CDN, works offline. No heavy PNG/JPG decoration; use CSS/SVG.
- Check bundle size before and after; the redesign must not noticeably increase it.
- Target WebView2 on Windows, including integrated graphics. Avoid very recent CSS features without a fallback. Feature-detect anything fancy.

## Accessibility
- Text contrast AA (4.5:1). Ember on graphite is fine for large text and UI; use `--accent-ink` text on ember buttons.
- Visible `:focus-visible` ring (2px ember + offset), full keyboard navigation, targets >= 32px, `aria-label` on icon-only buttons, no information by color alone.

## Phases
0. **Teardown**: inventory everything from v0.8.5 (styles, components, settings, localStorage keys, i18n keys), list it, then delete it as the new system replaces it.
1. **Foundation**: tokens, fonts, reset, base components (button, chip, input, select, toggle, badge, tooltip, toast, modal). Add a single `tokens.css`.
2. **Shell**: rail, stage/inspector layout, transport bar, command palette, theme switch.
3. **Convertir** (reference screen). Stop and show the result before continuing.
4. **Rest of screens**, reusing components. No one-off styles.
5. **Polish**: states (hover/focus/active/disabled/loading/empty/error), motion pass, reduced-motion, perf check, light theme.

## Final report (always)
List: v0.8.5 code/settings/keys removed, screens changed, tokens/components added, dependencies added (ideally none), bundle size delta, perf risks, and anything you could not verify. Remember: no commits.
