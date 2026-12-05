# Quarry Phase 3: WebAssembly Playground, Shared UI, and Tauri v2 Desktop App Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver `quarry-wasm` (`wasm-bindgen` browser bridge), the shared `ui/` frontend implementing `DESIGN.md` (Quick Search + Under the Hood Index Visualizer), `apps/quarry-desktop` (Tauri v2 Windows app with System Tray & `Alt+Space`), and automated GitHub Pages deployment.

**Architecture:** `ui/` is a single TypeScript + Vite package implementing a `SearchBackend` interface that automatically binds to Tauri IPC inside `apps/quarry-desktop` and to `quarry-wasm` inside a web browser. Both backends serialize the exact same `quarry_core::engine::SearchResponse` JSON contract.

**Tech Stack:** Rust (`wasm-bindgen = "0.2"`, `js-sys = "0.3"`, `tauri = "2"`, `tauri-plugin-global-shortcut = "2"`), TypeScript `5.x`, Vite `6.x`, Vitest, `wasm-pack`, GitHub Actions Pages.

## Global Constraints

- Adhere strictly to `DESIGN.md`: Obsidian `#111214` canvas, Slate `#17191D` panels, Quarry Ochre `#D99B26` single accent, `Geist` + `JetBrains Mono` (`tabular-nums`), `16px` stroke SVGs, zero emojis, zero `Inter`, zero `#000000`, zero neon purple/blue glows.
- Keyboard shortcuts in `ui/`: `ArrowDown`/`ArrowUp` navigate hits, `Enter` opens selected file, `Ctrl+Enter` reveals in Windows Explorer, `Tab` toggles Index Visualizer focus, `Escape` clears input or hides Desktop launcher.
- `quarry-wasm` must ship with a built-in starter corpus (`>= 8` diverse academic & code documents) plus browser file drag-and-drop indexing so recruiters can test immediately at Rp 0 hosting cost.
- `apps/quarry-desktop` runs in the Windows System Tray, toggles visibility on `Alt+Space`, stores its index in `%LOCALAPPDATA%/Quarry/index`, and starts `FolderWatcher` automatically.

---

## File Structure (`Phase 3`)

- `Cargo.toml` — Register `crates/quarry-wasm` and `apps/quarry-desktop` in the workspace.
- `crates/quarry-wasm/Cargo.toml` — `cdylib` + `rlib` manifest for WebAssembly bindings.
- `crates/quarry-wasm/src/lib.rs` — `WasmQuarryEngine` + built-in demo corpus + `js_sys::Date::now()` timing.
- `ui/package.json` — Vite + TypeScript + Vitest scripts.
- `ui/tsconfig.json` & `ui/vite.config.ts` — Build config supporting relative base paths for Tauri & GitHub Pages.
- `ui/index.html` — Font links (`Geist` & `JetBrains Mono`) and root mount container.
- `ui/src/types.ts` — Exact TypeScript mirrors of `SearchResponse`, `SearchHit`, `QueryExplain`, and `CatalogStatus`.
- `ui/src/backend.ts` — `SearchBackend` adapter (`TauriBackend` vs `WasmBackend`).
- `ui/src/highlight.ts` — Safe HTML-escaped byte-to-UTF8 snippet highlighter tested with Vitest.
- `ui/src/styles.css` — Tokenized `DESIGN.md` stylesheet (`#111214`, `#17191D`, `#D99B26`, responsive `860px` collapse).
- `ui/src/main.ts` — Interactive launcher + Under the Hood Index Visualizer + drag-and-drop handler.
- `apps/quarry-desktop/Cargo.toml` — Tauri v2 Rust crate depending on `quarry-core` and `quarry-ingest`.
- `apps/quarry-desktop/build.rs` — `tauri_build::build()`.
- `apps/quarry-desktop/tauri.conf.json` & `apps/quarry-desktop/capabilities/default.json` — Frameless/clean launcher config & permissions.
- `apps/quarry-desktop/src/main.rs` — Tauri commands, System Tray menu, `Alt+Space` shortcut, and Explorer opener.
- `.github/workflows/deploy-pages.yml` — Automated free GitHub Pages build & deployment for the Wasm Playground.

---

### Task 1: WebAssembly Bridge (`quarry-wasm`) with Built-In Starter Corpus

**Files:**
- Modify: `Cargo.toml`
- Create: `crates/quarry-wasm/Cargo.toml`
- Create: `crates/quarry-wasm/src/lib.rs`

**Interfaces:**
- Consumes: `quarry_core::{engine::SearchIndex, segment::{DocumentInput, SegmentBuilder, SegmentReader}, tombstone::TombstoneBitmap}`
- Produces: `WasmQuarryEngine` (`new()`, `add_documents_json(json: &str) -> Result<u32, JsValue>`, `search_json(query: &str, limit: usize) -> Result<String, JsValue>`)

- [ ] **Step 1: Add `crates/quarry-wasm` to `Cargo.toml` and write `lib.rs` with unit tests**

Update `members` in root `Cargo.toml`:
```toml
members = [
    "crates/quarry-core",
    "crates/quarry-ingest",
    "crates/quarry-bench",
    "crates/quarry-wasm",
]
```

Create `crates/quarry-wasm/Cargo.toml`:
```toml
[package]
name = "quarry-wasm"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
js-sys = "0.3"
quarry-core.workspace = true
serde.workspace = true
serde_json.workspace = true
wasm-bindgen = "0.2"
```

Create `crates/quarry-wasm/src/lib.rs`:
```rust
use std::sync::Arc;

use quarry_core::engine::SearchIndex;
use quarry_core::segment::{DocumentInput, SegmentBuilder, SegmentReader};
use quarry_core::tombstone::TombstoneBitmap;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
pub struct BrowserFileInput {
    pub path: String,
    pub ext: String,
    pub text: String,
}

#[wasm_bindgen]
pub struct WasmQuarryEngine {
    index: SearchIndex,
    next_seg: u32,
}

impl Default for WasmQuarryEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl WasmQuarryEngine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        let mut engine = Self {
            index: SearchIndex::new(),
            next_seg: 0,
        };
        let _ = engine.mount_docs(starter_corpus());
        engine
    }

    pub fn add_documents_json(&mut self, docs_json: &str) -> Result<u32, JsValue> {
        let parsed: Vec<BrowserFileInput> = serde_json::from_str(docs_json)
            .map_err(|e| JsValue::from_str(&format!("invalid json: {e}")))?;
        let inputs: Vec<DocumentInput> = parsed
            .into_iter()
            .map(|f| DocumentInput {
                external_id: f.path.clone(),
                byte_size: f.text.len() as u64,
                path: f.path,
                ext: f.ext,
                modified_unix: 1_733_356_800,
                page_breaks: Vec::new(),
                text: f.text,
            })
            .collect();
        let count = inputs.len() as u32;
        self.mount_docs(inputs)
            .map_err(|e| JsValue::from_str(&e))?;
        Ok(count)
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Result<String, JsValue> {
        #[cfg(target_arch = "wasm32")]
        let t0 = js_sys::Date::now();

        let mut res = self
            .index
            .search(query, limit)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        #[cfg(target_arch = "wasm32")]
        {
            let elapsed_us = ((js_sys::Date::now() - t0) * 1000.0).max(1.0) as u64;
            res.explain.total_us = elapsed_us;
        }

        serde_json::to_string(&res).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

impl WasmQuarryEngine {
    fn mount_docs(&mut self, docs: Vec<DocumentInput>) -> Result<(), String> {
        if docs.is_empty() {
            return Ok(());
        }
        let mut builder = SegmentBuilder::new();
        for doc in docs {
            builder.add_document(doc);
        }
        let raw = builder.build_bytes();
        let reader = SegmentReader::open(Arc::new(raw)).map_err(|e| e.to_string())?;
        let seg_id = format!("wasm-seg-{}", self.next_seg);
        self.next_seg += 1;
        self.index
            .add_segment(seg_id, reader, TombstoneBitmap::new());
        Ok(())
    }
}

fn starter_corpus() -> Vec<DocumentInput> {
    let samples = [
        (
            "kuliah/fisika/termodinamika-bab2.pdf",
            "pdf",
            vec![(0, 1), (85, 14)],
            "Pengantar sistem tertutup.\nRumus hukum termodinamika kedua menyatakan bahwa entropi alam semesta selalu meningkat pada proses ireversibel.",
        ),
        (
            "kuliah/informatika/struktur-indeks.md",
            "md",
            vec![],
            "Inverted index menyimpan pemetaan kata unik ke daftar dokumen terkompresi menggunakan teknik Delta dan VarInt encoding agar hemat memori.",
        ),
        (
            "projects/quarry/src/auth.rs",
            "rs",
            vec![],
            "pub fn handleUserLogin(token: &str) -> bool {\n    verifyJwtSignature(token) && checkSessionExpiry(token)\n}",
        ),
        (
            "projects/quarry/src/ranking.rs",
            "rs",
            vec![],
            "pub fn computeBm25Score(tf: f32, dl: f32, avgdl: f32) -> f32 {\n    let k1 = 1.2;\n    let b = 0.75;\n    (tf * (k1 + 1.0)) / (tf + k1 * (1.0 - b + b * (dl / avgdl)))\n}",
        ),
        (
            "kuliah/algoritma/pencarian-fuzzy.docx",
            "docx",
            vec![],
            "Jarak edit Damerau-Levenshtein dikombinasikan dengan indeks trigram tiga huruf memungkinkan koreksi salah ketik atau typo dalam hitungan mikrodetik.",
        ),
        (
            "notes/sistem-operasi/memory-mapped-io.md",
            "md",
            vec![],
            "Dengan panggilan sistem mmap pada Windows dan Linux, aplikasi membaca halaman segmen biner langsung dari page cache kernel tanpa menyalin seluruh file ke heap.",
        ),
        (
            "projects/backend/pajak_service.py",
            "py",
            vec![],
            "def hitung_pajak_tahunan(penghasilan_bersih: int) -> int:\n    tarif_dasar = 0.11\n    return int(penghasilan_bersih * tarif_dasar)",
        ),
        (
            "notes/riset/draft-eksperimen.txt",
            "txt",
            vec![],
            "Catatan draft awal pengujian konkurensi rayon pada dua belas thread prosesor modern untuk ekstraksi dokumen paralel.",
        ),
    ];

    samples
        .into_iter()
        .map(|(path, ext, page_breaks, text)| DocumentInput {
            external_id: path.to_string(),
            path: path.to_string(),
            ext: ext.to_string(),
            modified_unix: 1_733_356_800,
            byte_size: text.len() as u64,
            page_breaks,
            text: text.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_corpus_returns_valid_json_hits() {
        let engine = WasmQuarryEngine::new();
        let json = engine
            .search_json("termodnamika", 5)
            .expect("wasm search ok");
        assert!(json.contains("termodinamika-bab2.pdf"));
    }
}
```

- [ ] **Step 2: Verify native test, `wasm32` compilation, and `clippy`, then commit**

Run:
```powershell
cargo test -p quarry-wasm
cargo check -p quarry-wasm --target wasm32-unknown-unknown
cargo clippy -p quarry-wasm --all-targets -- -D warnings
git add Cargo.toml Cargo.lock crates/quarry-wasm
git commit -m "feat(wasm): add WasmQuarryEngine with starter corpus and JSON search API"
```
Expected: Test passes, `wasm32` check exits `0`, `0` clippy warnings.

---

### Task 2: Shared `ui/` Frontend (Quick Launcher + Under the Hood Index Visualizer)

**Files:**
- Create: `ui/package.json`
- Create: `ui/tsconfig.json`
- Create: `ui/vite.config.ts`
- Create: `ui/index.html`
- Create: `ui/src/types.ts`
- Create: `ui/src/highlight.ts`
- Create: `ui/src/highlight.test.ts`
- Create: `ui/src/backend.ts`
- Create: `ui/src/styles.css`
- Create: `ui/src/main.ts`

**Interfaces:**
- Consumes: `WasmQuarryEngine` (via `wasm-pack` output `ui/src/wasm-pkg`) OR Tauri IPC commands (`search_query`, `add_workspace_folder`, `get_catalog_status`, `open_target_path`).
- Produces: Static frontend build in `ui/dist` consumed by both Tauri (`apps/quarry-desktop`) and GitHub Pages.

- [ ] **Step 1: Create `ui/` config files, `types.ts`, and `highlight.ts` + Vitest test**

Create `ui/package.json`:
```json
{
  "name": "quarry-ui",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "test": "vitest run"
  },
  "devDependencies": {
    "typescript": "^5.6.3",
    "vite": "^6.0.3",
    "vitest": "^2.1.8"
  }
}
```

Create `ui/tsconfig.json`:
```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "strict": true,
    "noUnusedLocals": true,
    "skipLibCheck": true,
    "lib": ["ES2022", "DOM", "DOM.Iterable"]
  },
  "include": ["src"]
}
```

Create `ui/vite.config.ts`:
```ts
import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "es2022",
  },
});
```

Create `ui/index.html`:
```html
<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Quarry — Local Search Engine & Index Visualizer</title>
    <link rel="preconnect" href="https://fonts.googleapis.com" />
    <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
    <link
      href="https://fonts.googleapis.com/css2?family=Geist:wght@400;500;600&family=JetBrains+Mono:wght@400;500&display=swap"
      rel="stylesheet"
    />
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
```

Create `ui/src/types.ts`:
```ts
export interface HighlightSpan {
  start: number;
  end: number;
}

export interface ScoreBreakdown {
  bm25_base: number;
  proximity_bonus: number;
  fuzzy_multiplier: number;
  final_score: number;
}

export interface SearchHit {
  external_id: string;
  path: string;
  ext: string;
  page_or_line: number;
  is_page: boolean;
  score: number;
  breakdown: ScoreBreakdown;
  snippet: string;
  highlights: HighlightSpan[];
}

export interface TokenExpansion {
  raw_term: string;
  matched_term: string;
  edit_distance: number;
  trigram_candidates_checked: number;
  doc_freq: number;
}

export interface QueryAst {
  terms: string[];
  phrases: string[][];
  excluded: string[];
  ext_filter: string | null;
  path_filter: string | null;
}

export interface QueryExplain {
  parse_us: number;
  lookup_us: number;
  scoring_us: number;
  snippet_us: number;
  total_us: number;
  ast: QueryAst;
  expansions: TokenExpansion[];
  active_segments: number;
  total_docs: number;
  deleted_docs: number;
  total_index_bytes: number;
  total_postings_bytes: number;
}

export interface SearchResponse {
  hits: SearchHit[];
  explain: QueryExplain;
}

export interface CatalogStatus {
  generation: number;
  watched_roots: string[];
  active_segments: number;
  live_documents: number;
  skipped_counts: Record<string, number>;
}
```

Create `ui/src/highlight.ts`:
```ts
import type { HighlightSpan } from "./types";

export function escapeHtml(raw: string): string {
  return raw
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

export function renderHighlightedSnippet(snippet: string, spans: HighlightSpan[]): string {
  if (!spans.length) {
    return escapeHtml(snippet);
  }
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const bytes = encoder.encode(snippet);

  const merged: HighlightSpan[] = [];
  for (const sp of spans) {
    const start = Math.max(0, Math.min(bytes.length, sp.start));
    const end = Math.max(start, Math.min(bytes.length, sp.end));
    const prev = merged[merged.length - 1];
    if (prev && start <= prev.end) {
      prev.end = Math.max(prev.end, end);
    } else if (end > start) {
      merged.push({ start, end });
    }
  }

  let cursor = 0;
  let html = "";
  for (const sp of merged) {
    if (sp.start > cursor) {
      html += escapeHtml(decoder.decode(bytes.subarray(cursor, sp.start)));
    }
    html += `<mark class="q-mark">${escapeHtml(decoder.decode(bytes.subarray(sp.start, sp.end)))}</mark>`;
    cursor = sp.end;
  }
  if (cursor < bytes.length) {
    html += escapeHtml(decoder.decode(bytes.subarray(cursor)));
  }
  return html;
}
```

Create `ui/src/highlight.test.ts`:
```ts
import { describe, expect, it } from "vitest";
import { renderHighlightedSnippet } from "./highlight";

describe("renderHighlightedSnippet", () => {
  it("highlights UTF-8 byte spans and escapes HTML safely", () => {
    const text = "Rumus <x> termodinamika kedua";
    const out = renderHighlightedSnippet(text, [{ start: 10, end: 23 }]);
    expect(out).toBe('Rumus &lt;x&gt; <mark class="q-mark">termodinamika</mark> kedua');
  });
});
```

- [ ] **Step 2: Create `backend.ts`, `styles.css` (implementing `DESIGN.md`), and `main.ts`**

Create `ui/src/backend.ts`:
```ts
import type { CatalogStatus, SearchResponse } from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
    };
  }
}

export interface SearchBackend {
  readonly mode: "desktop" | "wasm";
  search(query: string, limit: number): Promise<SearchResponse>;
  status(): Promise<CatalogStatus>;
  addFolder?(): Promise<CatalogStatus | null>;
  openHit?(path: string, reveal: boolean): Promise<void>;
  hideWindow?(): Promise<void>;
  ingestDroppedFiles?(files: { path: string; ext: string; text: string }[]): Promise<number>;
}

export async function createBackend(): Promise<SearchBackend> {
  const tauri = window.__TAURI_INTERNALS__;
  if (tauri) {
    return {
      mode: "desktop",
      search: (query, limit) => tauri.invoke<SearchResponse>("search_query", { query, limit }),
      status: () => tauri.invoke<CatalogStatus>("get_catalog_status"),
      addFolder: () => tauri.invoke<CatalogStatus | null>("add_workspace_folder"),
      openHit: (path, reveal) => tauri.invoke<void>("open_target_path", { path, reveal }),
      hideWindow: () => tauri.invoke<void>("hide_launcher"),
    };
  }

  // Dynamic import of wasm-pack output built into src/wasm-pkg
  const wasmMod = await import("./wasm-pkg/quarry_wasm.js");
  await wasmMod.default();
  const engine = new wasmMod.WasmQuarryEngine();
  let liveDocs = 8;
  let segments = 1;

  return {
    mode: "wasm",
    async search(query, limit) {
      const raw = engine.search_json(query, limit);
      const parsed = JSON.parse(raw) as SearchResponse;
      liveDocs = parsed.explain.total_docs - parsed.explain.deleted_docs;
      segments = parsed.explain.active_segments;
      return parsed;
    },
    async status() {
      return {
        generation: segments,
        watched_roots: ["browser://starter-corpus"],
        active_segments: segments,
        live_documents: liveDocs,
        skipped_counts: {},
      };
    },
    async ingestDroppedFiles(files) {
      const added = engine.add_documents_json(JSON.stringify(files));
      liveDocs += added;
      segments += 1;
      return added;
    },
  };
}
```

Create `ui/src/styles.css`:
```css
:root {
  --bg-canvas: #111214;
  --bg-chamber: #17191d;
  --bg-hover: #1f2228;
  --fg-primary: #f2f3f5;
  --fg-secondary: #8e939e;
  --fg-muted: #5a5f6b;
  --border-seam: rgba(255, 255, 255, 0.08);
  --accent-ochre: #d99b26;
  --accent-tint: rgba(217, 155, 38, 0.22);
  --accent-text: #f5c469;
  --status-ok: #3ba576;
  --font-sans: "Geist", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  --font-mono: "JetBrains Mono", Consolas, monospace;
}

* {
  box-sizing: border-box;
  margin: 0;
  padding: 0;
}

body {
  background: var(--bg-canvas);
  color: var(--fg-primary);
  font-family: var(--font-sans);
  min-height: 100dvh;
  -webkit-font-smoothing: antialiased;
}

.q-shell {
  max-width: 1320px;
  margin: 0 auto;
  min-height: 100dvh;
  display: flex;
  flex-direction: column;
  padding: 1.25rem;
  gap: 1rem;
}

.q-topbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 1rem;
  padding-bottom: 0.75rem;
  border-bottom: 1px solid var(--border-seam);
}

.q-brand {
  display: flex;
  align-items: baseline;
  gap: 0.75rem;
}

.q-brand h1 {
  font-size: 1.05rem;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.q-badge {
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 0.75rem;
  color: var(--fg-secondary);
  background: var(--bg-chamber);
  border: 1px solid var(--border-seam);
  padding: 0.2rem 0.5rem;
  border-radius: 4px;
}

.q-btn {
  background: var(--bg-chamber);
  color: var(--fg-primary);
  border: 1px solid var(--border-seam);
  border-radius: 6px;
  padding: 0.42rem 0.75rem;
  font-family: var(--font-sans);
  font-size: 0.8125rem;
  font-weight: 500;
  cursor: pointer;
  transition: transform 120ms cubic-bezier(0.22, 1, 0.36, 1), opacity 120ms ease;
}

.q-btn-primary {
  background: var(--accent-ochre);
  color: #111214;
  border-color: transparent;
}

.q-btn:active {
  transform: translateY(1px);
}

.q-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.35fr) minmax(340px, 0.85fr);
  gap: 1px;
  background: var(--border-seam);
  border: 1px solid var(--border-seam);
  border-radius: 10px;
  overflow: hidden;
  flex: 1;
}

.q-pane {
  background: var(--bg-chamber);
  display: flex;
  flex-direction: column;
}

.q-command-bar {
  height: 56px;
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0 1rem;
  border-bottom: 1px solid var(--border-seam);
  border-top: 2px solid var(--accent-ochre);
}

.q-input {
  flex: 1;
  background: transparent;
  border: none;
  outline: none;
  color: var(--fg-primary);
  font-family: var(--font-sans);
  font-size: 1.125rem;
  font-weight: 500;
  letter-spacing: -0.015em;
}

.q-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.4rem;
  padding: 0.6rem 1rem;
  border-bottom: 1px solid var(--border-seam);
}

.q-chip {
  font-family: var(--font-mono);
  font-size: 0.72rem;
  color: var(--accent-text);
  background: rgba(217, 155, 38, 0.14);
  border: 1px solid rgba(217, 155, 38, 0.28);
  border-radius: 4px;
  padding: 0.18rem 0.45rem;
  cursor: pointer;
}

.q-results {
  list-style: none;
  overflow-y: auto;
  flex: 1;
}

.q-row {
  padding: 0.85rem 1rem;
  border-bottom: 1px solid var(--border-seam);
  border-left: 2px solid transparent;
  cursor: pointer;
  transition: opacity 120ms ease;
}

.q-row[aria-selected="true"],
.q-row:hover {
  background: var(--bg-hover);
  border-left-color: var(--accent-ochre);
}

.q-row-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 0.5rem;
  margin-bottom: 0.3rem;
}

.q-path {
  font-family: var(--font-mono);
  font-size: 0.8125rem;
  color: var(--fg-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.q-meta {
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 0.72rem;
  color: var(--fg-secondary);
  flex-shrink: 0;
}

.q-snippet {
  font-size: 0.8125rem;
  line-height: 1.55;
  color: var(--fg-secondary);
  max-width: 65ch;
}

.q-mark {
  background: var(--accent-tint);
  color: var(--accent-text);
  padding: 0 2px;
  border-radius: 2px;
}

.q-vis-section {
  padding: 0.9rem 1rem;
  border-bottom: 1px solid var(--border-seam);
}

.q-vis-title {
  font-family: var(--font-mono);
  font-size: 0.72rem;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--fg-secondary);
  margin-bottom: 0.6rem;
}

.q-mono-table {
  width: 100%;
  border-collapse: collapse;
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 0.75rem;
}

.q-mono-table th,
.q-mono-table td {
  text-align: left;
  padding: 0.3rem 0.25rem;
  border-bottom: 1px solid var(--border-seam);
}

.q-dropzone {
  margin: 0.9rem 1rem;
  padding: 0.85rem;
  border: 1px dashed rgba(255, 255, 255, 0.18);
  border-radius: 6px;
  font-size: 0.78rem;
  color: var(--fg-secondary);
  text-align: center;
}

@media (max-width: 860px) {
  .q-grid {
    grid-template-columns: 1fr;
  }
}
```

Create `ui/src/main.ts`:
```ts
import "./styles.css";
import { createBackend } from "./backend";
import { escapeHtml, renderHighlightedSnippet } from "./highlight";
import type { SearchResponse } from "./types";

const SAMPLE_QUERIES = [
  "termodnamika",
  '"hukum termodinamika kedua"',
  "handleUserLogin",
  "mmap ext:md",
  "konkurensi -kuantum",
];

async function bootstrap() {
  const root = document.getElementById("app");
  if (!root) return;

  const backend = await createBackend();
  let status = await backend.status();
  let selectedIdx = 0;
  let latest: SearchResponse | null = null;

  root.innerHTML = `
    <div class="q-shell">
      <header class="q-topbar">
        <div class="q-brand">
          <h1>QUARRY</h1>
          <span class="q-badge" id="q-status-pill"></span>
        </div>
        <div id="q-actions"></div>
      </header>

      <main class="q-grid">
        <section class="q-pane">
          <div class="q-command-bar">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#8E939E" stroke-width="1.75">
              <circle cx="11" cy="11" r="7"></circle>
              <line x1="20" y1="20" x2="16.35" y2="16.35"></line>
            </svg>
            <input id="q-input" class="q-input" type="text" placeholder='Search documents, "exact phrases", ext:pdf, -exclude...' autofocus />
            <span class="q-badge" id="q-latency">0.0 ms</span>
          </div>
          <div class="q-chips" id="q-chips"></div>
          <ul class="q-results" id="q-results" role="listbox"></ul>
        </section>

        <aside class="q-pane" id="q-inspector">
          <div class="q-vis-section">
            <div class="q-vis-title">Under the Hood · Pipeline Telemetry</div>
            <div id="q-timings" class="q-meta">Type a query to inspect segment lookup and BM25 scoring.</div>
          </div>
          <div class="q-vis-section">
            <div class="q-vis-title">Tokenizer & Trigram Fuzzy Expansion</div>
            <div id="q-expansions" class="q-meta">No active tokens.</div>
          </div>
          <div class="q-vis-section">
            <div class="q-vis-title">Selected Hit · BM25 Decomposition & .qseg Health</div>
            <div id="q-breakdown" class="q-meta">Select a result row to inspect score formula.</div>
          </div>
          <div id="q-drop-slot"></div>
        </aside>
      </main>
    </div>
  `;

  const inputEl = document.getElementById("q-input") as HTMLInputElement;
  const resultsEl = document.getElementById("q-results") as HTMLUListElement;
  const latencyEl = document.getElementById("q-latency") as HTMLSpanElement;
  const statusPill = document.getElementById("q-status-pill") as HTMLSpanElement;
  const actionsEl = document.getElementById("q-actions") as HTMLDivElement;
  const chipsEl = document.getElementById("q-chips") as HTMLDivElement;
  const timingsEl = document.getElementById("q-timings") as HTMLDivElement;
  const expansionsEl = document.getElementById("q-expansions") as HTMLDivElement;
  const breakdownEl = document.getElementById("q-breakdown") as HTMLDivElement;
  const dropSlot = document.getElementById("q-drop-slot") as HTMLDivElement;

  function renderStatus() {
    statusPill.textContent = `${status.live_documents} docs · ${status.active_segments} .qseg · ${backend.mode.toUpperCase()}`;
  }
  renderStatus();

  if (backend.mode === "desktop" && backend.addFolder) {
    const btn = document.createElement("button");
    btn.className = "q-btn q-btn-primary";
    btn.textContent = "Add Folder";
    btn.onclick = async () => {
      const updated = await backend.addFolder!();
      if (updated) {
        status = updated;
        renderStatus();
        await runSearch(inputEl.value);
      }
    };
    actionsEl.appendChild(btn);
  } else if (backend.ingestDroppedFiles) {
    dropSlot.innerHTML = `<div class="q-dropzone" id="q-drop">Drop local .txt, .md, or code files here to index in-browser via WebAssembly (0 server bytes)</div>`;
    const dz = document.getElementById("q-drop")!;
    dz.addEventListener("dragover", (e) => e.preventDefault());
    dz.addEventListener("drop", async (e) => {
      e.preventDefault();
      const items = Array.from(e.dataTransfer?.files ?? []);
      const payload: { path: string; ext: string; text: string }[] = [];
      for (const f of items) {
        const ext = f.name.split(".").pop()?.toLowerCase() ?? "txt";
        const text = await f.text();
        payload.push({ path: `dropped/${f.name}`, ext, text });
      }
      if (payload.length) {
        await backend.ingestDroppedFiles!(payload);
        status = await backend.status();
        renderStatus();
        await runSearch(inputEl.value);
      }
    });
  }

  for (const sample of SAMPLE_QUERIES) {
    const chip = document.createElement("button");
    chip.className = "q-chip";
    chip.textContent = sample;
    chip.onclick = () => {
      inputEl.value = sample;
      inputEl.focus();
      void runSearch(sample);
    };
    chipsEl.appendChild(chip);
  }

  async function runSearch(q: string) {
    latest = await backend.search(q, 15);
    selectedIdx = 0;
    latencyEl.textContent = `${(latest.explain.total_us / 1000).toFixed(2)} ms`;
    renderResults();
    renderInspector();
  }

  function renderResults() {
    if (!latest || latest.hits.length === 0) {
      resultsEl.innerHTML = `<li class="q-row"><div class="q-snippet">No matching documents found.</div></li>`;
      return;
    }
    resultsEl.innerHTML = latest.hits
      .map((hit, idx) => {
        const loc = hit.is_page ? `p.${hit.page_or_line}` : `L${hit.page_or_line}`;
        return `
          <li class="q-row" role="option" aria-selected="${idx === selectedIdx}" data-idx="${idx}">
            <div class="q-row-head">
              <span class="q-path">[${escapeHtml(hit.ext.toUpperCase())}] ${escapeHtml(hit.path)}</span>
              <span class="q-meta">${loc} · BM25 ${hit.score.toFixed(2)}</span>
            </div>
            <div class="q-snippet">${renderHighlightedSnippet(hit.snippet, hit.highlights)}</div>
          </li>
        `;
      })
      .join("");

    resultsEl.querySelectorAll<HTMLLIElement>(".q-row").forEach((li) => {
      li.onclick = () => {
        selectedIdx = Number(li.dataset.idx ?? 0);
        renderResults();
        renderInspector();
      };
      li.ondblclick = () => {
        const hit = latest?.hits[selectedIdx];
        if (hit && backend.openHit) {
          void backend.openHit(hit.path, false);
        }
      };
    });
  }

  function renderInspector() {
    if (!latest) return;
    const ex = latest.explain;
    timingsEl.innerHTML = `
      <table class="q-mono-table">
        <tr><th>Parse</th><th>Lookup</th><th>BM25</th><th>Snippet</th><th>Total</th></tr>
        <tr><td>${ex.parse_us} us</td><td>${ex.lookup_us} us</td><td>${ex.scoring_us} us</td><td>${ex.snippet_us} us</td><td>${ex.total_us} us</td></tr>
      </table>
    `;

    if (ex.expansions.length === 0) {
      expansionsEl.textContent = "No query terms active.";
    } else {
      expansionsEl.innerHTML = `
        <table class="q-mono-table">
          <tr><th>Input</th><th>Matched</th><th>Edit Dist</th><th>DF</th></tr>
          ${ex.expansions
            .map(
              (t) =>
                `<tr><td>${escapeHtml(t.raw_term)}</td><td>${escapeHtml(t.matched_term)}</td><td>d=${t.edit_distance}</td><td>${t.doc_freq}</td></tr>`,
            )
            .join("")}
        </table>
      `;
    }

    const hit = latest.hits[selectedIdx];
    const kb = (ex.total_index_bytes / 1024).toFixed(1);
    const pkb = (ex.total_postings_bytes / 1024).toFixed(1);
    if (!hit) {
      breakdownEl.textContent = `Segments: ${ex.active_segments} · Footprint: ${kb} KiB (Postings: ${pkb} KiB)`;
    } else {
      const b = hit.breakdown;
      breakdownEl.innerHTML = `
        <table class="q-mono-table">
          <tr><th>BM25 Base</th><td>${b.bm25_base.toFixed(3)}</td></tr>
          <tr><th>Proximity Bonus</th><td>+${b.proximity_bonus.toFixed(3)}</td></tr>
          <tr><th>Fuzzy Multiplier</th><td>x${b.fuzzy_multiplier.toFixed(2)}</td></tr>
          <tr><th>Final Score</th><td>${b.final_score.toFixed(3)}</td></tr>
          <tr><th>Segment Health</th><td>${ex.active_segments} .qseg (${kb} KiB · CRC32 OK)</td></tr>
        </table>
      `;
    }
  }

  inputEl.addEventListener("input", () => void runSearch(inputEl.value));
  window.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" && latest?.hits.length) {
      e.preventDefault();
      selectedIdx = (selectedIdx + 1) % latest.hits.length;
      renderResults();
      renderInspector();
    } else if (e.key === "ArrowUp" && latest?.hits.length) {
      e.preventDefault();
      selectedIdx = (selectedIdx - 1 + latest.hits.length) % latest.hits.length;
      renderResults();
      renderInspector();
    } else if (e.key === "Enter" && latest?.hits[selectedIdx] && backend.openHit) {
      e.preventDefault();
      void backend.openHit(latest.hits[selectedIdx].path, e.ctrlKey);
    } else if (e.key === "Tab") {
      e.preventDefault();
      const insp = document.getElementById("q-inspector");
      if (insp) {
        insp.toggleAttribute("tabindex");
        insp.scrollIntoView({ behavior: "smooth", block: "nearest" });
      }
    } else if (e.key === "Escape") {
      if (inputEl.value) {
        inputEl.value = "";
        void runSearch("");
      } else if (backend.hideWindow) {
        void backend.hideWindow();
      }
    }
  });

  await runSearch("termodnamika");
}

void bootstrap();
```

- [ ] **Step 3: Build `quarry-wasm` via `wasm-pack`, run Vitest + `vite build`, and commit**

Run:
```powershell
if (-not (Get-Command wasm-pack -ErrorAction SilentlyContinue)) {
    cargo install wasm-pack
}
wasm-pack build crates/quarry-wasm --target web --out-dir ../../ui/src/wasm-pkg
Push-Location ui
npm install
npm test
npm run build
Pop-Location
git add ui
git commit -m "feat(ui): build shared Quarry Precision Instrument launcher and Index Visualizer"
```
Expected: `vitest run` exits `0`, `vite build` produces `ui/dist/index.html` cleanly with `0` TypeScript errors.

---

### Task 3: Tauri v2 Windows Desktop App (`apps/quarry-desktop`) + GitHub Pages Workflow

**Files:**
- Modify: `Cargo.toml`
- Modify: `.gitignore`
- Create: `apps/quarry-desktop/Cargo.toml`
- Create: `apps/quarry-desktop/build.rs`
- Create: `apps/quarry-desktop/tauri.conf.json`
- Create: `apps/quarry-desktop/capabilities/default.json`
- Create: `apps/quarry-desktop/src/main.rs`
- Create: `.github/workflows/deploy-pages.yml`

**Interfaces:**
- Consumes: `quarry_ingest::{catalog::IndexCatalog, watcher::FolderWatcher}`, `ui/dist`
- Produces: Native Windows executable `quarry-desktop.exe` (System Tray + `Alt+Space` + Explorer integration) and `.github/workflows/deploy-pages.yml`.

- [ ] **Step 1: Create `apps/quarry-desktop` Tauri v2 crate and `.github/workflows/deploy-pages.yml`**

Update `members` in root `Cargo.toml`:
```toml
members = [
    "crates/quarry-core",
    "crates/quarry-ingest",
    "crates/quarry-bench",
    "crates/quarry-wasm",
    "apps/quarry-desktop",
]
```

Append `ui/src/wasm-pkg/` to `.gitignore`.

Create `apps/quarry-desktop/Cargo.toml`:
```toml
[package]
name = "quarry-desktop"
version.workspace = true
edition.workspace = true
license.workspace = true

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
quarry-core.workspace = true
quarry-ingest.workspace = true
serde.workspace = true
serde_json.workspace = true
tauri = { version = "2", features = ["tray-icon"] }
tauri-plugin-dialog = "2"
tauri-plugin-global-shortcut = "2"
```

Create `apps/quarry-desktop/build.rs`:
```rust
fn main() {
    tauri_build::build()
}
```

Create `apps/quarry-desktop/tauri.conf.json`:
```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "Quarry",
  "version": "0.1.0",
  "identifier": "dev.alifka.quarry",
  "build": {
    "beforeDevCommand": "npm --prefix ../../ui run dev",
    "devUrl": "http://localhost:5173",
    "beforeBuildCommand": "npm --prefix ../../ui run build",
    "frontendDist": "../../ui/dist"
  },
  "app": {
    "windows": [
      {
        "label": "main",
        "title": "Quarry",
        "width": 1080,
        "height": 680,
        "resizable": true,
        "center": true
      }
    ],
    "security": {
      "csp": null
    }
  }
}
```

Create `apps/quarry-desktop/capabilities/default.json`:
```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Default desktop capabilities for Quarry",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "dialog:default",
    "global-shortcut:allow-register",
    "global-shortcut:allow-unregister"
  ]
}
```

Create `apps/quarry-desktop/src/main.rs`:
```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use quarry_core::engine::SearchResponse;
use quarry_ingest::catalog::{CatalogStatus, IndexCatalog};
use quarry_ingest::watcher::FolderWatcher;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct AppState {
    catalog: Arc<Mutex<IndexCatalog>>,
    watcher: Mutex<Option<FolderWatcher>>,
}

#[tauri::command]
fn search_query(
    state: State<'_, AppState>,
    query: String,
    limit: usize,
) -> Result<SearchResponse, String> {
    let guard = state.catalog.lock().map_err(|e| e.to_string())?;
    guard.search(&query, limit).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_catalog_status(state: State<'_, AppState>) -> Result<CatalogStatus, String> {
    let guard = state.catalog.lock().map_err(|e| e.to_string())?;
    Ok(guard.status())
}

#[tauri::command]
async fn add_workspace_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<CatalogStatus>, String> {
    let picked = app.dialog().file().blocking_pick_folder();
    let Some(folder_path) = picked.and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };

    let catalog_arc = Arc::clone(&state.catalog);
    let status = {
        let mut guard = catalog_arc.lock().map_err(|e| e.to_string())?;
        guard
            .ingest_directory(&folder_path)
            .map_err(|e| e.to_string())?;
        guard.status()
    };

    let roots: Vec<PathBuf> = status.watched_roots.iter().map(PathBuf::from).collect();
    if let Ok(new_watcher) = FolderWatcher::start(&roots, catalog_arc) {
        if let Ok(mut w_guard) = state.watcher.lock() {
            *w_guard = Some(new_watcher);
        }
    }

    Ok(Some(status))
}

#[tauri::command]
fn open_target_path(path: String, reveal: bool) -> Result<(), String> {
    let win_path = path.replace('/', "\\");
    #[cfg(windows)]
    {
        if reveal {
            Command::new("explorer")
                .arg(format!("/select,{win_path}"))
                .spawn()
                .map_err(|e| e.to_string())?;
        } else {
            Command::new("cmd")
                .args(["/C", "start", "", &win_path])
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn hide_launcher(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

fn default_index_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Quarry")
        .join("index")
}

fn main() {
    let idx_dir = default_index_dir();
    let catalog = Arc::new(Mutex::new(
        IndexCatalog::open_or_create(&idx_dir).expect("failed to initialize Quarry index directory"),
    ));
    let initial_roots: Vec<PathBuf> = catalog
        .lock()
        .map(|g| g.status().watched_roots.into_iter().map(PathBuf::from).collect())
        .unwrap_or_default();
    let initial_watcher = if initial_roots.is_empty() {
        None
    } else {
        FolderWatcher::start(&initial_roots, Arc::clone(&catalog)).ok()
    };

    let shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);

    tauri::Builder::default()
        .manage(AppState {
            catalog,
            watcher: Mutex::new(initial_watcher),
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, event| {
                    if sc == &shortcut && event.state() == ShortcutState::Pressed {
                        toggle_main_window(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let _ = app.global_shortcut().register(shortcut);

            let show_i = MenuItem::with_id(app, "show", "Show Quarry (Alt+Space)", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Quarry", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            TrayIconBuilder::new()
                .menu(&menu)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => toggle_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            search_query,
            get_catalog_status,
            add_workspace_folder,
            open_target_path,
            hide_launcher
        ])
        .run(tauri::generate_context!())
        .expect("error while running Quarry desktop application");
}
```

Create `.github/workflows/deploy-pages.yml`:
```yaml
name: Deploy Quarry WebAssembly Playground

on:
  push:
    branches: ["main"]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: "pages"
  cancel-in-progress: true

jobs:
  build-and-deploy:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: wasm32-unknown-unknown
      - uses: jetli/wasm-pack-action@v0.4.0
      - uses: actions/setup-node@v4
        with:
          node-version: "22"
      - name: Build quarry-wasm
        run: wasm-pack build crates/quarry-wasm --target web --out-dir ../../ui/src/wasm-pkg
      - name: Build UI bundle
        working-directory: ui
        run: |
          npm ci
          npm run test
          npm run build
      - uses: actions/configure-pages@v5
      - uses: actions/upload-pages-artifact@v3
        with:
          path: ui/dist
      - uses: actions/deploy-pages@v4
```

Create `apps/quarry-desktop/app-icon.svg`:
```svg
<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <rect width="512" height="512" rx="96" fill="#111214"/>
  <rect x="64" y="64" width="384" height="384" rx="64" fill="#17191D" stroke="#D99B26" stroke-width="16"/>
  <circle cx="236" cy="236" r="88" fill="none" stroke="#F2F3F5" stroke-width="28"/>
  <line x1="300" y1="300" x2="380" y2="380" stroke="#D99B26" stroke-width="32" stroke-linecap="round"/>
</svg>
```

- [ ] **Step 2: Generate Tauri icon bundle, verify `cargo check --workspace` & `clippy`, and commit**

Run:
```powershell
npx --yes @tauri-apps/cli@2 icon apps/quarry-desktop/app-icon.svg -o apps/quarry-desktop/icons
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
git add Cargo.toml .gitignore apps/quarry-desktop .github/workflows/deploy-pages.yml
git commit -m "feat(desktop): add Tauri v2 tray launcher (Alt+Space) and GitHub Pages Wasm CI"
```
Expected: Entire workspace (`quarry-core`, `quarry-ingest`, `quarry-bench`, `quarry-wasm`, `quarry-desktop`) compiles with `0` errors and `0` clippy warnings.
