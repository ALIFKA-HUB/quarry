# Quarry

**High-performance local full-text search engine for documents and source code, built from scratch in Rust.**

Quarry indexes thousands of `.txt`, Markdown, source code, `.pdf`, and `.docx` files into custom immutable binary segments (`.qseg`) and answers natural, exact-phrase, filtered, and typo-tolerant queries in under `15 ms` — running both as a lightweight **Windows Desktop Launcher (`Alt + Space`)** via Tauri v2 and as a zero-server **WebAssembly Live Playground** in the browser.

---

## Key Engineering Highlights

- **Custom Binary Search Engine (`quarry-core`):** Hand-rolled positional inverted index with `64-byte` header framing, `Delta + VarInt` compressed postings lists, `LZ4` compressed document store, and `CRC32` segment integrity verification.
- **Zero-Copy Memory-Mapped Reads (`mmap`):** Uses `memmap2` on Windows Desktop via a platform-agnostic `ByteSource` trait so the exact same engine compiles cleanly to `wasm32-unknown-unknown`.
- **Code-Aware Tokenizer & Typo Tolerance:** Splits `camelCase` and `snake_case` identifiers alongside natural prose, backed by a 3-gram Jaccard candidate index and Damerau-Levenshtein verification.
- **Okapi BM25 + Proximity Ranking:** Combines length-normalized BM25 (`k1 = 1.2`, `b = 0.75`) with minimum-span proximity boosting and exact phrase verification (`"..."`).
- **Live Incremental Updates & Compaction:** Debounced filesystem watcher (`500 ms`), `.del` tombstone bitmaps for instant invalidation, and atomic background segment merging.
- **Transparent "Under the Hood" Visualizer:** Surfaces per-stage microsecond timings, token expansions, edit distances, BM25 score decompositions, and segment compression telemetry in real time.

---

## Documentation Map

| Document | Purpose |
|---|---|
| [PRD.md](./PRD.md) | Product vision, user personas, functional/non-functional requirements, and v1.0 release criteria |
| [DESIGN.md](./DESIGN.md) | Precision-instrument UI/UX design system, color tokens, typography, layout, and interaction rules |
| [ARCHITECTURE.md](./ARCHITECTURE.md) | Workspace module boundaries, `.qseg` binary architecture, indexing/query pipelines, and compaction model |
| [2026-12-05-quarry-design.md](./docs/superpowers/specs/2026-12-05-quarry-design.md) | Detailed byte-level technical specification and Windows failure-handling matrix |
| [Implementation Plans](./docs/superpowers/plans/) | Phased TDD implementation blueprints (Phase 1 Core, Phase 2 Ingest & Bench, Phase 3 UI/Wasm/Desktop) |

---

## Workspace Structure

```text
quarry/
├── crates/
│   ├── quarry-core/       # Pure-Rust indexing, binary .qseg codec, fuzzy matcher & BM25 query engine
│   ├── quarry-ingest/     # Multi-threaded crawler, PDF/.docx extractors, mmap reader & watcher
│   ├── quarry-wasm/       # WebAssembly bindings for the static browser playground
│   └── quarry-bench/      # Deterministic 10,000-document corpus generator & benchmark suite
├── ui/                    # Shared TypeScript + Vite interface (Quick Launcher + Index Visualizer)
└── apps/
    └── quarry-desktop/    # Tauri v2 Windows application (System Tray & Alt+Space global shortcut)
```

---

## Running Locally on Windows

- **Embedded UI (`custom-protocol`):** `quarry-desktop` enables Tauri's `custom-protocol` feature by default so `cargo build --release -p quarry-desktop` embeds `ui/dist` directly into the executable (build `ui/` first via `npm run build`). Pass `--no-default-features` only when developing against Vite's `http://localhost:5173` dev server.
- **GNU toolchain (`x86_64-pc-windows-gnu`):** Local builds produce `target/release/quarry-desktop.exe` dynamically linked against `WebView2Loader.dll`. If you copy or move `quarry-desktop.exe` to another folder (such as `Downloads`), keep `target/release/WebView2Loader.dll` in the same directory alongside it.
- **MSVC toolchain (`x86_64-pc-windows-msvc`):** Building with the MSVC target statically links `WebView2LoaderStatic.lib` into a standalone single-file `.exe` with no sidecar DLL required.

---

## License

MIT
