# Design System: Quarry

## 1. Design Read & Core Dials

Reading this as: a systems-engineering product showcase and live WebAssembly workbench for technical recruiters and developers, with a precision-instrument mineral aesthetic, leaning toward React + Tailwind v4 + Motion + Phosphor Icons over semantic CSS custom properties.

- **`DESIGN_VARIANCE: 7`** - Asymmetric split hero (`7fr / 5fr`), 5-cell asymmetric architecture bento (`7+5` / `4+4+4`), asymmetric live search workbench (`1.35fr / 0.85fr`), and strict single-column collapse below `md:` / `lg:`.
- **`MOTION_INTENSITY: 5`** - Motivated hardware-accelerated (`transform`, `opacity`) choreography via `motion/react` (`whileInView` section reveals, spring-weighted `layoutId` active tab indicator, tactile `:active` feedback), honoring `useReducedMotion()` and `@media (prefers-reduced-motion: reduce)`.
- **`VISUAL_DENSITY: 5` (Showcase) / `7` (Workbench)** - Architectural breathing room across portfolio showcase sections paired with compact `1px` hairline density inside the live search and telemetry workbench.

---

## 2. Dual-Mode Semantic Color Palette

Quarry locks a single accent hue (**Quarry Ochre**, saturation `< 80%`) across the entire interface and supports both **Obsidian Dark** and **Limestone Slate Light** themes without mid-page theme inversion or pure `#000000` / `#ffffff` surfaces.

### Obsidian Dark (`[data-theme="dark"]`)
- **Canvas** (`#111214`) - Primary page and desktop window surface
- **Chamber** (`#17191D`) - Workbench, bento, and metric tile surface
- **Hover** (`#21252C`) - Selected result row and active tab fill
- **Primary Text** (`#F2F3F5`) - Headlines, query input, and active metrics (`16.0:1` contrast)
- **Secondary Text** (`#9EA4B0`) - Body copy, snippets, and directory paths (`7.1:1` contrast)
- **Muted Text** (`#8C93A2`) - Form labels, placeholders, helper text, and keycaps (`5.7:1` WCAG AA contrast)
- **Quarry Ochre** (`#D99B26` fill / `#111214` CTA text / `#EBB54A` inline accent text) - Single accent across CTAs, focus rings, snippet `<mark>` highlights, and `.qseg` verification badges

### Limestone Slate Light (`[data-theme="light"]`)
- **Canvas** (`#F2F4F7`) - Cool mineral off-white page surface
- **Chamber** (`#FAFBFC`) - Elevated panel surface with cool slate-tinted shadow
- **Hover** (`#E2E7EF`) - Active row and interactive hover fill
- **Primary Text** (`#13161B`) - Off-black headlines and query input (`17.6:1` contrast)
- **Secondary Text** (`#3E4552`) - Body prose and snippets (`9.4:1` contrast)
- **Muted Text** (`#525A6A`) - Labels, placeholders, and keycaps (`6.7:1` WCAG AA contrast)
- **Deep Quarry Ochre** (`#7A5311` fill / `#FAFBFC` CTA text / `#744E0E` inline accent text) - Calibrated ochre maintaining `> 6.5:1` contrast on light mineral surfaces

---

## 3. Typography & Icons

- **Sans-Serif Display & UI:** Self-hosted `Geist Variable` (`@fontsource-variable/geist`) bundled locally with `font-display: swap` for offline Desktop reliability and zero external font requests.
- **Engineered Monospace:** Self-hosted `JetBrains Mono Variable` (`@fontsource-variable/jetbrains-mono`) with `font-variant-numeric: tabular-nums` on all latency (`us` / `ms`), BM25 scores, byte counts, and benchmark metrics.
- **Iconography:** Single family (`@phosphor-icons/react` direct CSR subpath imports) standardized at `weight="regular"`. Hand-rolled SVG icon paths, emojis, `Inter`, and serif typefaces are banned.
- **Shape Consistency Lock:** Strict two-tier corner-radius system across all components: `rounded-xl` (`12px`) for elevated chambers and media frames; `rounded-md` (`6px`) for interactive buttons, inputs, inline tokens, and snippet `<mark>` highlights.

---

## 4. Dual-Surface Architecture (`ui/src/backend.ts`)

1. **WebAssembly Showcase & Live Workbench (`mode: "wasm"`):**
   - Renders above-the-fold static showcase markup immediately on first paint while `quarry_wasm` compiles asynchronously inside `#workbench`.
   - Sticky single-line top navigation (`64px` height) with Light/Dark theme switch (persisting to `localStorage` only on explicit user toggle so OS `prefers-color-scheme` stays reactive by default) and repository link.
   - Asymmetric Split Hero fitting initial laptop viewports (`1366x768`) with studio hardware photography and height-matched CTAs.
   - Bounded interactive `quarry_wasm` search & index visualizer workbench (`lg:h-[580px]`, internal scroll, WAI-ARIA 1.2 combobox/listbox separation, hairline-divided telemetry without nested card soup, and chunked drag-and-drop file mounting with `.del` tombstone deduplication).
   - 5-cell asymmetric `.qseg` architecture bento, open `1px`-hairline `10,000`-document benchmark ledger, native Windows `Alt + Space` hardware showcase with hairline spec rows, and minimal footer.
2. **Windows Tauri v2 Desktop Launcher (`mode: "desktop"`):**
   - Renders `SearchWorkbench` inside a viewport-locked `100dvh` (`1080x680`) native container so multi-hit result streams and telemetry scroll strictly inside their panes without outer window overflow, preserving instant `Alt + Space` focus, full `Tab` keyboard reachability, `ArrowUp`/`ArrowDown` selection, `Enter` open, `Ctrl+Enter` Explorer reveal, and `Escape` clear/hide.
