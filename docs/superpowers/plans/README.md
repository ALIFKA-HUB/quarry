# Quarry — Implementation Plans Index

Rencana implementasi **Quarry v1.0** dipecah menjadi 3 tahap berurutan yang masing-masing menghasilkan perangkat lunak utuh, teruji otomatis, dan siap di-*commit*:

1. **[Phase 1: Core Search Engine (`quarry-core`)](./2026-12-05-quarry-phase1-core-engine.md)**
   - Setup *toolchain* Rust + `wasm32-unknown-unknown` di Windows, `ByteSource`, kompresi `Delta + VarInt`, *code-aware tokenizer*, `QueryAst`, *fuzzy matcher* (`Trigram + Damerau-Levenshtein`), format segmen biner `.qseg` + `CRC32`, `.del` *tombstones*, dan mesin *ranking* `BM25 + Proximity` beserta `QueryExplain`.
2. **[Phase 2: Filesystem Ingestion & 10,000-Doc Benchmark (`quarry-ingest` & `quarry-bench`)](./2026-12-05-quarry-phase2-ingest-and-bench.md)**
   - Pemindai paralel `.gitignore`-aware (`ignore` + `rayon`), ekstraktor `.txt`/kode, `.docx`, dan `.pdf` (mode *shared-read* Windows + *lock retry*), pembaca `memmap2`, katalog `manifest.json` atomik + *background compaction*, *file watcher* `500 ms` (`notify`), serta generator korpus deterministik 10.000 dokumen yang mencetak `BENCHMARK_REPORT.md`.
3. **[Phase 3: WebAssembly Playground, Shared UI & Tauri v2 Desktop (`quarry-wasm`, `ui/`, `apps/quarry-desktop`)](./2026-12-05-quarry-phase3-ui-wasm-desktop.md)**
   - Pengikat `wasm-bindgen` beserta korpus contoh bawaan, antarmuka pengguna bersama sesuai `DESIGN.md` (Quick Search + *Under the Hood Index Visualizer*), aplikasi Windows Tauri v2 (*System Tray* + `Alt + Space`), serta *workflow* GitHub Pages otomatis.
