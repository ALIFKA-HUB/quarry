# Quarry Phase 2: Filesystem Ingestion & 10,000-Doc Benchmark (`quarry-ingest` & `quarry-bench`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `quarry-ingest` (parallel `.gitignore`-aware crawler, Windows shared-read text/PDF/`.docx` extractors, `memmap2` reader, atomic `manifest.json` + `.del` catalog, background segment compactor, and `500 ms` debounced `notify` watcher) and `quarry-bench` (reproducible 10,000-document benchmark generating `BENCHMARK_REPORT.md`).

**Architecture:** `quarry-ingest` wraps OS files via `MmapSource` (implementing `quarry_core::bytes::ByteSource`), extracts documents across CPU cores with `rayon`, commits `.qseg`/`.del`/`manifest.json` atomically via `.qtmp` renames, and compacts segments when active segments `>= 8` or deleted ratio `> 0.25`. `quarry-bench` drives `quarry-ingest` over a seeded 10,000-file corpus to verify `p99 < 15 ms` query latency and crash-truncation safety.

**Tech Stack:** Rust (`edition = "2021"`), `quarry-core`, `ignore = "0.4"`, `memmap2 = "0.9"`, `notify = "6.1"`, `pdf-extract = "0.7"`, `zip = "2.2"`, `quick-xml = "0.37"`, `rayon = "1.10"`.

## Global Constraints

- Zero `.unwrap()` or `.expect()` on filesystem paths, user documents, or segment files in `quarry-ingest`.
- Open files on Windows with `share_mode(0x07)` (`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`); if locked (`raw_os_error == Some(32)`), retry once after `3000 ms`, then record `SkipReason::Locked`.
- Skip files `> 50 MiB` (`52_428_800` bytes) or text files containing a `0x00` byte in the first `8192` bytes (`SkipReason::BinaryOrOversized`).
- Wrap `pdf_extract` calls in `std::panic::catch_unwind` so malformed PDFs never crash worker threads.
- Clean stale `*.qtmp` files on catalog startup; reject any `.qseg` failing `CRC32` verification.
- Compact segments automatically when `active_segments >= 8` or `deleted_docs / total_docs > 0.25`.
- Debounce filesystem watcher events over a `500 ms` quiet window.

---

## File Structure (`Phase 2`)

- `Cargo.toml` — Add `crates/quarry-ingest` and `crates/quarry-bench` plus workspace dependencies.
- `crates/quarry-ingest/Cargo.toml` — Dependencies for `quarry-ingest`.
- `crates/quarry-ingest/src/lib.rs` — Public exports for `quarry-ingest`.
- `crates/quarry-ingest/src/error.rs` — `IngestError` and `Result<T>`.
- `crates/quarry-ingest/src/mmap.rs` — `MmapSource` implementing `quarry_core::bytes::ByteSource`.
- `crates/quarry-ingest/src/extract.rs` — Shared-read file opener, UTF-8/code, `.docx`, and `.pdf` extractors, plus `SkipReason`.
- `crates/quarry-ingest/src/catalog.rs` — `IndexCatalog` managing `manifest.json`, `.qseg`, `.del`, `rayon` ingestion, `3000 ms` lock retry, and segment compaction.
- `crates/quarry-ingest/src/watcher.rs` — `FolderWatcher` with `500 ms` deduplicated debounce loop.
- `crates/quarry-bench/Cargo.toml` — Manifest for `quarry-bench`.
- `crates/quarry-bench/src/main.rs` — Deterministic 10,000-doc corpus generator, `p50`/`p95`/`p99` benchmark runner, crash-truncation verifier, and `BENCHMARK_REPORT.md` writer.

---

### Task 1: `MmapSource` and Multi-Format Document Extractors (`txt`/code, `.docx`, `.pdf`)

**Files:**
- Modify: `Cargo.toml`
- Create: `crates/quarry-ingest/Cargo.toml`
- Create: `crates/quarry-ingest/src/error.rs`
- Create: `crates/quarry-ingest/src/mmap.rs`
- Create: `crates/quarry-ingest/src/extract.rs`
- Create: `crates/quarry-ingest/src/lib.rs`

**Interfaces:**
- Consumes: `quarry_core::bytes::ByteSource`, `quarry_core::error::QuarryError`
- Produces:
  - `quarry_ingest::mmap::MmapSource`
  - `quarry_ingest::extract::{MAX_FILE_BYTES, SkipReason, ExtractedDoc, ExtractOutcome, is_supported_extension, extract_path}`

- [ ] **Step 1: Register `quarry-ingest` in `Cargo.toml` and write `extract.rs` + `mmap.rs` with unit tests**

Update root `Cargo.toml`:
```toml
[workspace]
resolver = "2"
members = [
    "crates/quarry-core",
    "crates/quarry-ingest",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"

[workspace.dependencies]
crc32fast = "1.4"
ignore = "0.4"
lz4_flex = { version = "0.11", default-features = false, features = ["safe-encode", "safe-decode", "std"] }
memmap2 = "0.9"
notify = "6.1"
pdf-extract = "0.7"
quick-xml = "0.37"
quarry-core = { path = "crates/quarry-core" }
rayon = "1.10"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
thiserror = "2.0"
zip = { version = "2.2", default-features = false, features = ["deflate"] }
```

Create `crates/quarry-ingest/Cargo.toml`:
```toml
[package]
name = "quarry-ingest"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
ignore.workspace = true
memmap2.workspace = true
notify.workspace = true
pdf-extract.workspace = true
quick-xml.workspace = true
quarry-core.workspace = true
rayon.workspace = true
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
zip.workspace = true

[dev-dependencies]
tempfile = "3.14"
```

Create `crates/quarry-ingest/src/error.rs`:
```rust
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IngestError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("core engine error: {0}")]
    Core(#[from] quarry_core::error::QuarryError),
    #[error("manifest serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("watcher error: {0}")]
    Watch(#[from] notify::Error),
}

pub type Result<T> = std::result::Result<T, IngestError>;
```

Create `crates/quarry-ingest/src/mmap.rs`:
```rust
use std::fs::File;
use std::path::Path;

use memmap2::Mmap;
use quarry_core::bytes::ByteSource;

use crate::error::Result;

pub struct MmapSource {
    mmap: Mmap,
}

impl MmapSource {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        // SAFETY: Quarry `.qseg` files are immutable once renamed from `.qtmp`.
        let mmap = unsafe { Mmap::map(&file)? };
        Ok(Self { mmap })
    }
}

impl ByteSource for MmapSource {
    fn as_slice(&self) -> &[u8] {
        &self.mmap
    }
}
```

Create `crates/quarry-ingest/src/extract.rs`:
```rust
use std::fs::{File, OpenOptions};
use std::io::{Cursor, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::time::UNIX_EPOCH;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkipReason {
    Locked,
    Encrypted,
    Corrupted,
    EmptyText,
    BinaryOrOversized,
    UnsupportedExtension,
    PermissionDenied,
}

#[derive(Debug, Clone)]
pub struct ExtractedDoc {
    pub path_str: String,
    pub ext: String,
    pub modified_unix: u64,
    pub byte_size: u64,
    pub page_breaks: Vec<(u32, u32)>,
    pub text: String,
}

#[derive(Debug)]
pub enum ExtractOutcome {
    Indexed(ExtractedDoc),
    Skipped(SkipReason),
}

pub fn is_supported_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "txt" | "md" | "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "json"
            | "toml" | "yaml" | "yml" | "csv" | "c" | "cpp" | "h" | "hpp" | "java" | "go"
            | "pdf" | "docx"
    )
}

fn open_shared(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
        opts.share_mode(0x07);
    }
    opts.open(path)
}

pub fn extract_path(path: &Path) -> ExtractOutcome {
    let Some(ext_os) = path.extension() else {
        return ExtractOutcome::Skipped(SkipReason::UnsupportedExtension);
    };
    let ext = ext_os.to_string_lossy().to_lowercase();
    if !is_supported_extension(&ext) {
        return ExtractOutcome::Skipped(SkipReason::UnsupportedExtension);
    }

    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => return classify_io_err(&e),
    };
    let byte_size = meta.len();
    if byte_size > MAX_FILE_BYTES {
        return ExtractOutcome::Skipped(SkipReason::BinaryOrOversized);
    }
    if byte_size == 0 {
        return ExtractOutcome::Skipped(SkipReason::EmptyText);
    }

    let modified_unix = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());

    let mut file = match open_shared(path) {
        Ok(f) => f,
        Err(e) => return classify_io_err(&e),
    };

    let mut raw = Vec::with_capacity((byte_size as usize).min(1024 * 1024));
    if let Err(e) = file.read_to_end(&mut raw) {
        return classify_io_err(&e);
    }

    let path_str = path.to_string_lossy().replace('\\', "/");

    match ext.as_str() {
        "docx" => extract_docx_bytes(&raw, path_str, ext, modified_unix, byte_size),
        "pdf" => extract_pdf_bytes(&raw, path_str, ext, modified_unix, byte_size),
        _ => extract_text_bytes(&raw, path_str, ext, modified_unix, byte_size),
    }
}

fn classify_io_err(err: &std::io::Error) -> ExtractOutcome {
    if err.raw_os_error() == Some(32) || err.raw_os_error() == Some(33) {
        ExtractOutcome::Skipped(SkipReason::Locked)
    } else if err.kind() == std::io::ErrorKind::PermissionDenied {
        ExtractOutcome::Skipped(SkipReason::PermissionDenied)
    } else {
        ExtractOutcome::Skipped(SkipReason::Corrupted)
    }
}

fn extract_text_bytes(
    raw: &[u8],
    path_str: String,
    ext: String,
    modified_unix: u64,
    byte_size: u64,
) -> ExtractOutcome {
    let head = &raw[..raw.len().min(8192)];
    if head.contains(&0) {
        return ExtractOutcome::Skipped(SkipReason::BinaryOrOversized);
    }
    let text = match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(raw).into_owned(),
    };
    if text.trim().is_empty() {
        return ExtractOutcome::Skipped(SkipReason::EmptyText);
    }
    ExtractOutcome::Indexed(ExtractedDoc {
        path_str,
        ext,
        modified_unix,
        byte_size,
        page_breaks: Vec::new(),
        text,
    })
}

fn extract_docx_bytes(
    raw: &[u8],
    path_str: String,
    ext: String,
    modified_unix: u64,
    byte_size: u64,
) -> ExtractOutcome {
    let Ok(mut archive) = ZipArchive::new(Cursor::new(raw)) else {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    };
    let Ok(mut xml_file) = archive.by_name("word/document.xml") else {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    };
    let mut xml_str = String::new();
    if xml_file.read_to_string(&mut xml_str).is_err() {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    }

    let mut reader = Reader::from_str(&xml_str);
    let mut out = String::new();
    let mut in_wt = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                if name.as_ref() == b"w:t" {
                    in_wt = true;
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                if name.as_ref() == b"w:t" {
                    in_wt = false;
                } else if name.as_ref() == b"w:p" {
                    out.push('\n');
                }
            }
            Ok(Event::Text(t)) if in_wt => {
                if let Ok(unescaped) = t.unescape() {
                    out.push_str(&unescaped);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return ExtractOutcome::Skipped(SkipReason::Corrupted),
            _ => {}
        }
    }

    if out.trim().is_empty() {
        ExtractOutcome::Skipped(SkipReason::EmptyText)
    } else {
        ExtractOutcome::Indexed(ExtractedDoc {
            path_str,
            ext,
            modified_unix,
            byte_size,
            page_breaks: Vec::new(),
            text: out,
        })
    }
}

fn extract_pdf_bytes(
    raw: &[u8],
    path_str: String,
    ext: String,
    modified_unix: u64,
    byte_size: u64,
) -> ExtractOutcome {
    if raw.windows(8).any(|w| w == b"/Encrypt") {
        return ExtractOutcome::Skipped(SkipReason::Encrypted);
    }
    let extracted = catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(raw)));
    let Ok(Ok(raw_text)) = extracted else {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    };

    let mut clean_text = String::with_capacity(raw_text.len());
    let mut page_breaks = Vec::new();
    for (idx, page_chunk) in raw_text.split('\u{000C}').enumerate() {
        let page_num = (idx + 1) as u32;
        page_breaks.push((clean_text.len() as u32, page_num));
        clean_text.push_str(page_chunk);
        clean_text.push('\n');
    }

    if clean_text.trim().is_empty() {
        ExtractOutcome::Skipped(SkipReason::EmptyText)
    } else {
        ExtractOutcome::Indexed(ExtractedDoc {
            path_str,
            ext,
            modified_unix,
            byte_size,
            page_breaks,
            text: clean_text,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use super::*;

    #[test]
    fn extracts_docx_archive_and_rejects_binary_disguised_as_txt() {
        let dir = tempfile::tempdir().expect("tempdir");

        // 1. Valid .docx
        let docx_path = dir.path().join("materi.docx");
        {
            let f = File::create(&docx_path).expect("create docx");
            let mut zip = zip::ZipWriter::new(f);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .expect("start xml");
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body><w:p><w:r><w:t>Catatan struktur data pohon biner</w:t></w:r></w:p></w:body>
                </w:document>"#,
            )
            .expect("write xml");
            zip.finish().expect("finish zip");
        }
        match extract_path(&docx_path) {
            ExtractOutcome::Indexed(doc) => {
                assert!(doc.text.contains("struktur data pohon biner"));
            }
            other => panic!("expected Indexed, got {other:?}"),
        }

        // 2. Binary file disguised as .txt
        let fake_txt = dir.path().join("binary.txt");
        std::fs::write(&fake_txt, b"hello\x00world\x00binary").expect("write fake txt");
        assert!(matches!(
            extract_path(&fake_txt),
            ExtractOutcome::Skipped(SkipReason::BinaryOrOversized)
        ));
    }
}
```

Create `crates/quarry-ingest/src/lib.rs`:
```rust
pub mod error;
pub mod extract;
pub mod mmap;
```

- [ ] **Step 2: Run tests and `clippy`, then commit**

Run:
```powershell
cargo test -p quarry-ingest
cargo clippy -p quarry-ingest --all-targets -- -D warnings
git add Cargo.toml Cargo.lock crates/quarry-ingest
git commit -m "feat(ingest): add MmapSource and shared-read text/DOCX/PDF extractors"
```
Expected: Tests pass and `clippy` reports `0` warnings.

---

### Task 2: `IndexCatalog` (Parallel Walker, Lock Retry, `.del` Updates, Atomic `manifest.json`, and Compaction) + `FolderWatcher`

**Files:**
- Create: `crates/quarry-ingest/src/catalog.rs`
- Create: `crates/quarry-ingest/src/watcher.rs`
- Modify: `crates/quarry-ingest/src/lib.rs`

**Interfaces:**
- Consumes: `MmapSource`, `extract::*`, `quarry_core::{segment::*, tombstone::*, engine::*}`
- Produces:
  - `quarry_ingest::catalog::{IngestReport, CatalogStatus, IndexCatalog}`
  - `quarry_ingest::watcher::FolderWatcher`

- [ ] **Step 1: Create `catalog.rs` and `watcher.rs` with end-to-end incremental update & compaction tests**

Create `crates/quarry-ingest/src/catalog.rs`:
```rust
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ignore::WalkBuilder;
use quarry_core::engine::{SearchIndex, SearchResponse};
use quarry_core::segment::{DocumentInput, SegmentBuilder, SegmentReader};
use quarry_core::tombstone::TombstoneBitmap;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::extract::{extract_path, is_supported_extension, ExtractOutcome, ExtractedDoc, SkipReason};
use crate::mmap::MmapSource;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestData {
    pub generation: u64,
    pub watched_roots: Vec<String>,
    pub active_segments: Vec<String>,
    pub doc_map: HashMap<String, DocEntry>,
    pub skipped_counts: HashMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocEntry {
    pub segment_id: String,
    pub doc_id: u32,
    pub modified_unix: u64,
    pub byte_size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IngestReport {
    pub indexed_files: u32,
    pub removed_files: u32,
    pub skipped: HashMap<String, u32>,
    pub compacted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogStatus {
    pub generation: u64,
    pub watched_roots: Vec<String>,
    pub active_segments: usize,
    pub live_documents: usize,
    pub skipped_counts: HashMap<String, u32>,
}

pub struct IndexCatalog {
    index_dir: PathBuf,
    manifest: ManifestData,
    search_index: SearchIndex,
    tombstones: HashMap<String, TombstoneBitmap>,
}

impl IndexCatalog {
    pub fn open_or_create(index_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(index_dir)?;
        clean_stale_temps(index_dir)?;

        let manifest_path = index_dir.join("manifest.json");
        let mut manifest: ManifestData = if manifest_path.exists() {
            let bytes = std::fs::read(&manifest_path)?;
            serde_json::from_slice(&bytes).unwrap_or_default()
        } else {
            ManifestData::default()
        };

        let mut catalog = Self {
            index_dir: index_dir.to_path_buf(),
            manifest: ManifestData::default(),
            search_index: SearchIndex::new(),
            tombstones: HashMap::new(),
        };

        // Verify all segments via CRC32 on open; drop corrupt segments cleanly
        let mut valid_segments = Vec::new();
        for seg_id in &manifest.active_segments {
            let seg_path = index_dir.join(format!("{seg_id}.qseg"));
            let del_path = index_dir.join(format!("{seg_id}.del"));
            if !seg_path.exists() {
                continue;
            }
            if let Ok(mmap) = MmapSource::open(&seg_path) {
                if let Ok(reader) = SegmentReader::open(Arc::new(mmap)) {
                    let bm = if del_path.exists() {
                        std::fs::read(&del_path)
                            .ok()
                            .and_then(|b| TombstoneBitmap::from_bytes(&b).ok())
                            .unwrap_or_default()
                    } else {
                        TombstoneBitmap::new()
                    };
                    catalog.tombstones.insert(seg_id.clone(), bm.clone());
                    catalog.search_index.add_segment(seg_id.clone(), reader, bm);
                    valid_segments.push(seg_id.clone());
                }
            }
        }
        manifest
            .doc_map
            .retain(|_, entry| valid_segments.contains(&entry.segment_id));
        manifest.active_segments = valid_segments;
        catalog.manifest = manifest;
        catalog.save_manifest()?;
        Ok(catalog)
    }

    pub fn status(&self) -> CatalogStatus {
        CatalogStatus {
            generation: self.manifest.generation,
            watched_roots: self.manifest.watched_roots.clone(),
            active_segments: self.manifest.active_segments.len(),
            live_documents: self.manifest.doc_map.len(),
            skipped_counts: self.manifest.skipped_counts.clone(),
        }
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<SearchResponse> {
        Ok(self.search_index.search(query, limit)?)
    }

    pub fn ingest_directory(&mut self, root: &Path) -> Result<IngestReport> {
        let norm_root = root.to_string_lossy().replace('\\', "/");
        if !self.manifest.watched_roots.contains(&norm_root) {
            self.manifest.watched_roots.push(norm_root);
        }

        let mut candidate_paths = Vec::new();
        let walker = WalkBuilder::new(root)
            .hidden(true)
            .git_ignore(true)
            .git_global(true)
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                !matches!(name.as_ref(), "node_modules" | "target" | ".git" | "dist")
            })
            .build();

        for dent in walker.flatten() {
            if dent.file_type().is_some_and(|ft| ft.is_file()) {
                let p = dent.into_path();
                if p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(is_supported_extension)
                {
                    candidate_paths.push(p);
                }
            }
        }

        self.apply_paths_batch(&candidate_paths)
    }

    pub fn apply_paths_batch(&mut self, paths: &[PathBuf]) -> Result<IngestReport> {
        let mut report = IngestReport::default();
        let mut to_extract = Vec::new();

        for p in paths {
            let key = p.to_string_lossy().replace('\\', "/");
            if !p.exists() {
                if self.mark_path_deleted(&key)? {
                    report.removed_files += 1;
                }
                continue;
            }
            if let Ok(meta) = std::fs::metadata(p) {
                let mod_unix = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                let size = meta.len();
                if let Some(existing) = self.manifest.doc_map.get(&key) {
                    if existing.modified_unix == mod_unix && existing.byte_size == size {
                        continue;
                    }
                }
            }
            to_extract.push(p.clone());
        }

        let outcomes: Vec<(PathBuf, ExtractOutcome)> = to_extract
            .par_iter()
            .map(|p| (p.clone(), extract_path(p)))
            .collect();

        let mut docs_ready: Vec<ExtractedDoc> = Vec::new();
        let mut locked_retry: Vec<PathBuf> = Vec::new();

        for (p, outcome) in outcomes {
            match outcome {
                ExtractOutcome::Indexed(doc) => docs_ready.push(doc),
                ExtractOutcome::Skipped(SkipReason::Locked) => locked_retry.push(p),
                ExtractOutcome::Skipped(reason) => {
                    *report.skipped.entry(format!("{reason:?}")).or_insert(0) += 1;
                }
            }
        }

        if !locked_retry.is_empty() {
            std::thread::sleep(Duration::from_millis(3000));
            for p in locked_retry {
                match extract_path(&p) {
                    ExtractOutcome::Indexed(doc) => docs_ready.push(doc),
                    ExtractOutcome::Skipped(reason) => {
                        *report.skipped.entry(format!("{reason:?}")).or_insert(0) += 1;
                    }
                }
            }
        }

        for (k, v) in &report.skipped {
            *self.manifest.skipped_counts.entry(k.clone()).or_insert(0) += *v;
        }

        if !docs_ready.is_empty() {
            let mut builder = SegmentBuilder::new();
            let seg_id = format!("seg-{:06}", self.manifest.generation + 1);
            let mut pending_entries = Vec::new();

            for doc in docs_ready {
                let _ = self.mark_path_deleted(&doc.path_str)?;
                let key = doc.path_str.clone();
                let mod_unix = doc.modified_unix;
                let byte_size = doc.byte_size;
                let doc_id = builder.add_document(DocumentInput {
                    external_id: key.clone(),
                    path: doc.path_str,
                    ext: doc.ext,
                    modified_unix: mod_unix,
                    byte_size,
                    page_breaks: doc.page_breaks,
                    text: doc.text,
                });
                pending_entries.push((
                    key,
                    DocEntry {
                        segment_id: seg_id.clone(),
                        doc_id,
                        modified_unix: mod_unix,
                        byte_size,
                    },
                ));
                report.indexed_files += 1;
            }

            self.write_and_mount_segment(&seg_id, &builder)?;
            for (k, entry) in pending_entries {
                self.manifest.doc_map.insert(k, entry);
            }
            self.manifest.active_segments.push(seg_id);
        }

        if report.indexed_files > 0 || report.removed_files > 0 {
            self.manifest.generation += 1;
            report.compacted = self.compact_if_needed()?;
            self.save_manifest()?;
        }

        Ok(report)
    }

    fn mark_path_deleted(&mut self, key: &str) -> Result<bool> {
        let Some(old) = self.manifest.doc_map.remove(key) else {
            return Ok(false);
        };
        let bm = self.tombstones.entry(old.segment_id.clone()).or_default();
        bm.mark_deleted(old.doc_id);
        let del_bytes = bm.to_bytes();
        atomic_write(&self.index_dir.join(format!("{}.del", old.segment_id)), &del_bytes)?;
        self.remount_all()?;
        Ok(true)
    }

    fn write_and_mount_segment(&mut self, seg_id: &str, builder: &SegmentBuilder) -> Result<()> {
        let raw = builder.build_bytes();
        let seg_path = self.index_dir.join(format!("{seg_id}.qseg"));
        atomic_write(&seg_path, &raw)?;
        let mmap = MmapSource::open(&seg_path)?;
        let reader = SegmentReader::open(Arc::new(mmap))?;
        let bm = TombstoneBitmap::new();
        self.tombstones.insert(seg_id.to_string(), bm.clone());
        self.search_index.add_segment(seg_id.to_string(), reader, bm);
        Ok(())
    }

    fn compact_if_needed(&mut self) -> Result<bool> {
        let mut total_docs = 0_u32;
        let mut deleted_docs = 0_u32;
        for seg_id in &self.manifest.active_segments {
            let seg_path = self.index_dir.join(format!("{seg_id}.qseg"));
            if let Ok(mmap) = MmapSource::open(&seg_path) {
                if let Ok(r) = SegmentReader::open(Arc::new(mmap)) {
                    total_docs += r.stats().doc_count;
                }
            }
            if let Some(bm) = self.tombstones.get(seg_id) {
                deleted_docs += bm.deleted_count();
            }
        }

        let high_del_ratio = total_docs > 0 && (deleted_docs as f32 / total_docs as f32) > 0.25;
        if self.manifest.active_segments.len() < 8 && !high_del_ratio {
            return Ok(false);
        }

        let mut merged_builder = SegmentBuilder::new();
        let merged_id = format!("seg-{:06}-merged", self.manifest.generation + 1);
        let mut new_doc_map = HashMap::new();

        for seg_id in &self.manifest.active_segments {
            let seg_path = self.index_dir.join(format!("{seg_id}.qseg"));
            let mmap = MmapSource::open(&seg_path)?;
            let reader = SegmentReader::open(Arc::new(mmap))?;
            let bm = self.tombstones.get(seg_id);
            for doc in reader.all_documents(bm)? {
                let key = doc.external_id.clone();
                let mod_unix = doc.modified_unix;
                let byte_size = doc.byte_size;
                let new_id = merged_builder.add_document(doc);
                new_doc_map.insert(
                    key,
                    DocEntry {
                        segment_id: merged_id.clone(),
                        doc_id: new_id,
                        modified_unix: mod_unix,
                        byte_size,
                    },
                );
            }
        }

        let old_segments = std::mem::take(&mut self.manifest.active_segments);
        self.tombstones.clear();
        self.search_index.clear_segments();

        if !merged_builder.is_empty() {
            self.write_and_mount_segment(&merged_id, &merged_builder)?;
            self.manifest.active_segments.push(merged_id);
        }
        self.manifest.doc_map = new_doc_map;
        self.manifest.generation += 1;
        self.save_manifest()?;

        for old_id in old_segments {
            let _ = std::fs::remove_file(self.index_dir.join(format!("{old_id}.qseg")));
            let _ = std::fs::remove_file(self.index_dir.join(format!("{old_id}.del")));
        }
        Ok(true)
    }

    fn remount_all(&mut self) -> Result<()> {
        self.search_index.clear_segments();
        for seg_id in &self.manifest.active_segments {
            let seg_path = self.index_dir.join(format!("{seg_id}.qseg"));
            let mmap = MmapSource::open(&seg_path)?;
            let reader = SegmentReader::open(Arc::new(mmap))?;
            let bm = self.tombstones.get(seg_id).cloned().unwrap_or_default();
            self.search_index.add_segment(seg_id.clone(), reader, bm);
        }
        Ok(())
    }

    fn save_manifest(&self) -> Result<()> {
        let raw = serde_json::to_vec_pretty(&self.manifest)?;
        atomic_write(&self.index_dir.join("manifest.json"), &raw)
    }
}

fn atomic_write(target: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = target.with_extension("qtmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, target)?;
    Ok(())
}

fn clean_stale_temps(dir: &Path) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("qtmp") {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_updates_deletes_and_compacts_cleanly() {
        let ws_dir = tempfile::tempdir().expect("ws");
        let idx_dir = tempfile::tempdir().expect("idx");

        let f1 = ws_dir.path().join("notes.md");
        let f2 = ws_dir.path().join("lib.rs");
        std::fs::write(&f1, "Algoritma pencarian biner sangat cepat").expect("w1");
        std::fs::write(&f2, "pub fn verifyTokenSignature() {}").expect("w2");

        let mut cat = IndexCatalog::open_or_create(idx_dir.path()).expect("open");
        let rep = cat.ingest_directory(ws_dir.path()).expect("ingest");
        assert_eq!(rep.indexed_files, 2);

        let r1 = cat.search("signature", 10).expect("s1");
        assert_eq!(r1.hits.len(), 1);

        // Modify notes.md and delete lib.rs -> triggers >25% deleted compaction
        std::fs::write(&f1, "Algoritma pencarian indeks terbalik baru").expect("w1_new");
        std::fs::remove_file(&f2).expect("rm f2");

        let rep2 = cat
            .apply_paths_batch(&[f1.clone(), f2.clone()])
            .expect("batch");
        assert_eq!(rep2.indexed_files, 1);
        assert_eq!(rep2.removed_files, 1);
        assert!(rep2.compacted);

        assert!(cat.search("signature", 10).expect("gone").hits.is_empty());
        assert_eq!(cat.search("terbalik", 10).expect("updated").hits.len(), 1);
    }
}
```

Create `crates/quarry-ingest/src/watcher.rs`:
```rust
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::catalog::IndexCatalog;
use crate::error::Result;

pub struct FolderWatcher {
    _watcher: RecommendedWatcher,
}

impl FolderWatcher {
    pub fn start(roots: &[PathBuf], catalog: Arc<Mutex<IndexCatalog>>) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<PathBuf>();

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(event) = res {
                for path in event.paths {
                    let _ = tx.send(path);
                }
            }
        })?;

        for root in roots {
            if Path::new(root).exists() {
                watcher.watch(root, RecursiveMode::Recursive)?;
            }
        }

        thread::spawn(move || {
            let debounce = Duration::from_millis(500);
            let mut pending: HashSet<PathBuf> = HashSet::new();
            let mut last_event: Option<Instant> = None;

            loop {
                let timeout = match last_event {
                    Some(t) => debounce.saturating_sub(t.elapsed()),
                    None => Duration::from_secs(3600),
                };

                match rx.recv_timeout(timeout) {
                    Ok(path) => {
                        pending.insert(path);
                        last_event = Some(Instant::now());
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if !pending.is_empty() {
                            let batch: Vec<PathBuf> = pending.drain().collect();
                            last_event = None;
                            if let Ok(mut guard) = catalog.lock() {
                                let _ = guard.apply_paths_batch(&batch);
                            }
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });

        Ok(Self { _watcher: watcher })
    }
}
```

Update `crates/quarry-ingest/src/lib.rs`:
```rust
pub mod catalog;
pub mod error;
pub mod extract;
pub mod mmap;
pub mod watcher;
```

- [ ] **Step 2: Run `cargo test` and `clippy` on `quarry-ingest`, then commit**

Run:
```powershell
cargo test -p quarry-ingest
cargo clippy -p quarry-ingest --all-targets -- -D warnings
git add crates/quarry-ingest
git commit -m "feat(ingest): implement IndexCatalog, mmap mounting, compaction, and 500ms FolderWatcher"
```
Expected: All unit & integration tests pass, `0` clippy warnings.

---

### Task 3: Deterministic 10,000-Document Benchmark Runner (`quarry-bench`)

**Files:**
- Modify: `Cargo.toml`
- Create: `crates/quarry-bench/Cargo.toml`
- Create: `crates/quarry-bench/src/main.rs`

**Interfaces:**
- Consumes: `quarry_ingest::catalog::IndexCatalog`, `quarry_core::segment::SegmentReader`
- Produces: CLI binary `quarry-bench` writing `BENCHMARK_REPORT.md` and asserting `p99 < 15.0` ms.

- [ ] **Step 1: Add `crates/quarry-bench` to workspace and implement seeded 10,000-doc benchmark**

Update `members` in root `Cargo.toml`:
```toml
members = [
    "crates/quarry-core",
    "crates/quarry-ingest",
    "crates/quarry-bench",
]
```

Create `crates/quarry-bench/Cargo.toml`:
```toml
[package]
name = "quarry-bench"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
quarry-core.workspace = true
quarry-ingest.workspace = true
tempfile = "3.14"
```

Create `crates/quarry-bench/src/main.rs`:
```rust
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use quarry_core::segment::SegmentReader;
use quarry_ingest::catalog::IndexCatalog;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn pick<'a>(&mut self, slice: &'a [&'a str]) -> &'a str {
        let idx = (self.next_u64() as usize) % slice.len();
        slice[idx]
    }
}

const TOPICS: &[&str] = &[
    "termodinamika", "entropi", "kuantum", "gravitasi", "algoritma", "kompilator",
    "konkurensi", "memori", "enkripsi", "autentikasi", "jaringan", "protokol",
    "basisdata", "indeks", "kompresi", "vektor", "matriks", "turunan", "integral",
];

const CODE_IDENTS: &[&str] = &[
    "handleUserLogin", "verifyJwtSignature", "computeBm25Score", "flushSegmentBuffer",
    "parseQueryTokens", "hitung_pajak_tahunan", "validasi_input_pengguna", "sinkronisasi_data",
];

const PROSE_WORDS: &[&str] = &[
    "sistem", "analisis", "performa", "tinggi", "struktur", "dokumen", "halaman",
    "catatan", "semester", "praktikum", "pengujian", "arsitektur", "modul", "proses",
    "optimasi", "latensi", "rendah", "keamanan", "validasi", "distribusi", "hukum", "kedua",
];

fn generate_corpus(root: &Path, doc_count: usize) -> std::io::Result<u64> {
    let mut rng = SplitMix64(0x5155_4152_5259_2026);
    let folders = ["kuliah/fisika", "kuliah/informatika", "projects/backend", "notes/riset"];
    let exts = ["md", "txt", "rs", "py"];
    for f in folders {
        fs::create_dir_all(root.join(f))?;
    }

    let mut total_bytes = 0_u64;
    for i in 0..doc_count {
        let folder = folders[i % folders.len()];
        let ext = exts[i % exts.len()];
        let file_path = root.join(folder).join(format!("doc_{i:05}.{ext}"));

        let mut body = String::with_capacity(900);
        if ext == "rs" || ext == "py" {
            body.push_str("// Auto-generated source module\n");
            for _ in 0..18 {
                body.push_str("fn ");
                body.push_str(rng.pick(CODE_IDENTS));
                body.push_str("() { /* ");
                body.push_str(rng.pick(TOPICS));
                body.push(' ');
                body.push_str(rng.pick(PROSE_WORDS));
                body.push_str(" */ }\n");
            }
        } else {
            for _ in 0..90 {
                let roll = rng.next_u64() % 5;
                if roll == 0 {
                    body.push_str(rng.pick(TOPICS));
                } else {
                    body.push_str(rng.pick(PROSE_WORDS));
                }
                body.push(' ');
            }
            if i % 97 == 0 {
                body.push_str("rumus hukum termodinamika kedua selalu menaikkan entropi ");
            }
        }

        total_bytes += body.len() as u64;
        fs::write(file_path, body)?;
    }
    Ok(total_bytes)
}

fn percentile_ms(sorted_us: &[u64], pct: f64) -> f64 {
    if sorted_us.is_empty() {
        return 0.0;
    }
    let idx = ((sorted_us.len() as f64 - 1.0) * pct).round() as usize;
    sorted_us[idx.min(sorted_us.len() - 1)] as f64 / 1000.0
}

fn dir_size_bytes(dir: &Path) -> std::io::Result<u64> {
    let mut sum = 0_u64;
    for entry in fs::read_dir(dir)? {
        let meta = entry?.metadata()?;
        if meta.is_file() {
            sum += meta.len();
        }
    }
    Ok(sum)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let doc_count = 10_000_usize;
    let corpus_dir = tempfile::tempdir()?;
    let index_dir = tempfile::tempdir()?;

    println!("Generating {doc_count} deterministic documents...");
    let raw_bytes = generate_corpus(corpus_dir.path(), doc_count)?;

    println!("Indexing corpus with quarry-ingest...");
    let t_ingest = Instant::now();
    let mut catalog = IndexCatalog::open_or_create(index_dir.path())?;
    let report = catalog.ingest_directory(corpus_dir.path())?;
    let ingest_secs = t_ingest.elapsed().as_secs_f64();
    assert_eq!(report.indexed_files as usize, doc_count);

    let index_bytes = dir_size_bytes(index_dir.path())?;

    let queries = [
        "termodinamika entropi",
        r#""hukum termodinamika kedua""#,
        "termodnamika ext:md",
        "verifyJwtSignature path:projects",
        "algoritma konkurensi -kuantum",
    ];

    for i in 0..100 {
        let _ = catalog.search(queries[i % queries.len()], 15)?;
    }

    let mut latencies_us = Vec::with_capacity(500);
    for i in 0..500 {
        let q = queries[i % queries.len()];
        let t0 = Instant::now();
        let res = catalog.search(q, 15)?;
        latencies_us.push(t0.elapsed().as_micros() as u64);
        assert!(!res.hits.is_empty(), "expected hits for query: {q}");
    }
    latencies_us.sort_unstable();

    let p50 = percentile_ms(&latencies_us, 0.50);
    let p95 = percentile_ms(&latencies_us, 0.95);
    let p99 = percentile_ms(&latencies_us, 0.99);

    // Verify crash-truncation protection on actual generated .qseg
    let first_qseg = fs::read_dir(index_dir.path())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("qseg"))
        .ok_or("missing .qseg file")?;
    let seg_bytes = fs::read(&first_qseg)?;
    let truncated = seg_bytes[..seg_bytes.len() - 7].to_vec();
    let crash_rejected = SegmentReader::open(Arc::new(truncated)).is_err();
    assert!(crash_rejected, "CRC32 check must reject truncated segment");

    let docs_per_sec = doc_count as f64 / ingest_secs;
    let raw_mib = raw_bytes as f64 / (1024.0 * 1024.0);
    let idx_mib = index_bytes as f64 / (1024.0 * 1024.0);
    let mib_per_sec = raw_mib / ingest_secs;

    let md = format!(
        "# Quarry v1.0 — Official 10,000-Document Benchmark Report\n\n\
         | Metric | Measured Value |\n\
         |---|---|\n\
         | **Corpus Size** | `{doc_count}` documents (`{raw_mib:.2} MiB` raw UTF-8 text & code) |\n\
         | **Indexing Time** | `{ingest_secs:.2} s` (`{docs_per_sec:.0} docs/sec`, `{mib_per_sec:.2} MiB/sec`) |\n\
         | **Index Footprint (`.qseg`)** | `{idx_mib:.2} MiB` (`{:.1}%` of raw corpus including LZ4 snippet store) |\n\
         | **Query Latency `p50`** | `{p50:.2} ms` |\n\
         | **Query Latency `p95`** | `{p95:.2} ms` |\n\
         | **Query Latency `p99`** | `{p99:.2} ms` (Target: `< 15.00 ms`) |\n\
         | **CRC32 Crash-Truncation Guard** | `Verified (Corrupt tail rejected)` |\n",
        (idx_mib / raw_mib) * 100.0
    );

    fs::write("BENCHMARK_REPORT.md", &md)?;
    println!("{md}");
    assert!(p99 < 15.0, "p99 latency {p99:.2} ms exceeded 15.0 ms target");
    Ok(())
}
```

- [ ] **Step 2: Run full workspace tests, `clippy`, and execute the release 10,000-doc benchmark, then commit**

Run:
```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run --release -p quarry-bench
git add Cargo.toml Cargo.lock crates/quarry-bench BENCHMARK_REPORT.md
git commit -m "feat(bench): add deterministic 10,000-document benchmark suite and report"
```
Expected: `quarry-bench` exits `0`, prints `p99 < 15.0 ms`, writes `BENCHMARK_REPORT.md`, and commits cleanly.
