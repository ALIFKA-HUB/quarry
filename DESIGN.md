# Design System: Quarry

## 1. Visual Theme & Atmosphere

Quarry adopts a **Precision Instrument** aesthetic — calm, high-contrast, tactile, and stripped of decorative noise. Inspired by hardware field recorders and native developer launchers, every pixel exists to surface file paths, matched snippets, and engine telemetry at sub-second reading speed.

- **Density:** `7 / 10` (Cockpit-Balanced — compact enough to scan 8 search hits without scrolling, spacious enough to keep highlighted text breathable)
- **Variance:** `6 / 10` (Asymmetric Split — primary search stream paired with a collapsible diagnostic inspector rail on wide viewports)
- **Motion:** `5 / 10` (Crisp Mechanical — weighted spring transitions under `140ms` so the launcher never feels sluggish)

---

## 2. Color Palette & Roles

Quarry uses a disciplined mineral dark palette anchored on warm obsidian surfaces and a single muted ochre accent evoking quarried stone and archival highlighter ink.

- **Obsidian Canvas** (`#111214`) — Primary window and page background surface (never pure `#000000`)
- **Slate Chamber** (`#17191D`) — Elevated search modal surface, result list container, and inspector rail
- **Basalt Hover** (`#1F2228`) — Active/keyboard-focused result row fill and segmented tab pill background
- **Chalk Primary** (`#F2F3F5`) — Primary document titles, query input text, and active metric readouts
- **Ash Secondary** (`#8E939E`) — Secondary file paths, breadcrumb directories, and prose labels
- **Graphite Muted** (`#5A5F6B`) — Keyboard shortcut hints (`Alt+Space`, `Enter`, `Esc`) and inactive states
- **Hairline Seam** (`rgba(255, 255, 255, 0.08)`) — `1px` structural borders separating input, results, and inspector panels
- **Quarry Ochre** (`#D99B26`) — Single brand accent (HSL `39°, 70%, 50%`, saturation `< 80%`) used for focus rings, active tab indicators, BM25 score bars, and matched snippet highlights (`rgba(217, 155, 38, 0.22)` background fill with `#F5C469` text)
- **Diagnostic Status Tokens (Telemetry Only):**
  - **Indexed Ok** (`#3BA576`) — Healthy segment CRC32 badge and watcher idle indicator
  - **Skipped Amber** (`#C98A2E`) — Locked or password-protected skipped file counter
  - **Fault Clay** (`#C9544D`) — Corrupt segment or permission fault inline notice

---

## 3. Typography Rules

Quarry pairs a clean geometric sans-serif for natural-language snippets with a crisp engineered monospace for paths, query operators, byte offsets, and latency figures.

- **UI & Document Snippets:** `'Geist', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif`
  - Query Input: `1.125rem` (`18px`), weight `500`, letter-spacing `-0.015em`, line-height `1.35`
  - Result Title: `0.9375rem` (`15px`), weight `500`, letter-spacing `-0.01em`
  - Snippet Excerpt: `0.8125rem` (`13px`), weight `400`, line-height `1.55`, max-width `65ch`
- **Paths, Operators & All Numeric Telemetry:** `'JetBrains Mono', 'Geist Mono', Consolas, monospace`
  - Mandatory `font-variant-numeric: tabular-nums` on all latency (`us`/`ms`), BM25 scores, byte counts, page numbers, and compression ratios so live numbers never jitter horizontally.
  - Query syntax tokens (`ext:pdf`, `path:notes`, `"exact phrase"`, `-exclude`) styled inline with subtle monospace pill tint (`rgba(217, 155, 38, 0.14)`).
- **Strict Bans:** `Inter` is banned. All serif typefaces are banned across both the Desktop launcher and the WebAssembly playground.

---

## 4. Component Stylings

- **Launcher Command Bar:**
  - Full-width top input header (`56px` height) separated from results by a `1px` **Hairline Seam** (`rgba(255, 255, 255, 0.08)`).
  - Left subtle search glyph (`16px` stroke SVG, `#8E939E`); right live latency badge (`e.g., 1.8 ms · 10,000 docs` in `JetBrains Mono` `11px`).
  - Zero outer neon glow on focus; active state indicated by a crisp `1px` **Quarry Ochre** (`#D99B26`) top accent bar.
- **Result List Rows:**
  - Divided by `1px` horizontal hairlines rather than bloated cards-inside-cards.
  - Selected keyboard row (`aria-selected="true"`) uses **Basalt Hover** (`#1F2228`) with a `2px` left **Quarry Ochre** indicator bar.
  - Each row displays: SVG file-type badge (`PDF`, `DOCX`, `RS`, `MD`), filename, truncated monospace relative path, page/line tag (`p.14` or `L42`), BM25 score pill, and a 2-line highlighted snippet.
- **Under the Hood Index Visualizer Panel:**
  - Structured into three clean flat sections separated by `1px` top borders:
    1. **Pipeline Timing Bar:** Segmented horizontal bar showing proportion of `parse_us`, `lookup_us`, `scoring_us`, and `snippet_us`.
    2. **Token & Fuzzy Inspector:** Monospace table mapping raw input terms -> normalized tokens -> trigram candidates -> Damerau-Levenshtein edit distance (`d=0`, `d=1`, `d=2`).
    3. **BM25 Score Decomposition & Segment Health:** Per-hit breakdown (`BM25 Base + Proximity Bonus x Fuzzy Penalty = Final Score`) alongside `.qseg` segment count, `VarInt` postings size, and `CRC32` integrity status.
- **Buttons & Keycaps:**
  - Flat rectangular surfaces (`6px` border-radius). Tactile `translateY(1px)` press feedback on `:active`.
  - Keyboard hints rendered as physical low-profile keycaps (`#17191D` fill, `1px` `rgba(255,255,255,0.12)` border, `11px` monospace).
- **Loading & Indexing Progress:**
  - Determinate `2px` linear progress bar along the bottom edge of the command bar plus skeletal row placeholders matching exact result dimensions (`72px` height). Circular spinners are banned.
- **Empty & First-Run States:**
  - Structured technical prompt showing clickable folder-add action (Desktop) or interactive sample query chips + drag-and-drop file zone (WebAssembly Playground).

---

## 5. Layout Principles

1. **Desktop Quick Launcher Mode (`Alt + Space`):**
   - Frameless floating window (`760px` width, adaptive height `120px` collapsed up to `560px` with results, `12px` window corner radius, centered horizontally in the upper third of the screen at `18vh`).
2. **Expanded Workspace & WebAssembly Playground Mode:**
   - Contained asymmetric 2-column CSS Grid (`max-width: 1320px`, `grid-template-columns: minmax(0, 1.35fr) minmax(340px, 0.85fr)`, `gap: 1px` hairline split over `#111214`):
     - **Left Column:** Command search bar, filter chips, and scrollable result stream.
     - **Right Column:** Live **Under the Hood Index Visualizer** and `.qseg` segment telemetry (plus drag-and-drop corpus uploader on Web).
3. **Responsive Collapse (`< 860px`):**
   - Collapses cleanly to a single column (`100%` width, zero horizontal scroll); the Visualizer switches cleanly via a top segmented tab (`Results` | `Index Internals` | `Folders`).
   - Full-viewport web playground uses `min-height: 100dvh` (never `100vh`).

---

## 6. Motion & Interaction

- **Keyboard-First Navigation:**
  - `Alt + Space`: Toggle Desktop window visibility and auto-focus query input.
  - `ArrowDown` / `ArrowUp`: Move active selection across results without losing input focus.
  - `Enter`: Open selected file in default OS application (Desktop) or expand full document preview (Web).
  - `Ctrl + Enter`: Reveal file in Windows Explorer.
  - `Tab`: Toggle focus/visibility of the **Index Visualizer** breakdown for the selected hit.
  - `Escape`: Clear query if non-empty; hide launcher window if empty.
- **Hardware-Accelerated Motion Only:**
  - Animate exclusively via `transform` and `opacity` using `cubic-bezier(0.22, 1, 0.36, 1)` (`120ms` duration). Never animate `height`, `width`, `top`, or `left`.

---

## 7. Anti-Patterns (Strictly Banned)

- **No Emojis Anywhere:** Use crisp `16px` stroke SVG icons (`stroke-width: 1.75`) for file formats, folders, and status indicators.
- **No AI Purple/Blue Neon:** Zero purple gradients, zero glowing cyan drop-shadows, zero rainbow text headers.
- **No Pure Black (`#000000`):** Always ground surfaces on **Obsidian Canvas** (`#111214`) and **Slate Chamber** (`#17191D`).
- **No `Inter` or Serif Fonts:** Strictly `Geist` + `JetBrains Mono`.
- **No Nested Card Soup:** Never place bordered cards inside bordered cards inside a bordered modal; use `1px` hairline dividers and surface tonal shifts.
- **No Marketing Cliché Copy:** Never write "Unleash Next-Gen AI Search" or "Seamless Workflow". Write concrete engineering copy (e.g., `Indexed 10,000 files in 2.4s · Segment #04 CRC32 Verified`).
