use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ignore::gitignore::Gitignore;
use ignore::WalkBuilder;
use quarry_core::engine::{SearchIndex, SearchResponse};
use quarry_core::segment::{DocumentInput, SegmentBuilder, SegmentReader};
use quarry_core::tombstone::TombstoneBitmap;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::extract::{
    extract_path, is_supported_extension, ExtractOutcome, ExtractedDoc, SkipReason,
};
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

    pub fn get_document_text(&self, external_id: &str) -> Result<Option<String>> {
        Ok(self.search_index.get_document_text(external_id)?)
    }

    pub fn ingest_directory(&mut self, root: &Path) -> Result<IngestReport> {
        let norm_root = normalize_path_str(root);
        if !self
            .manifest
            .watched_roots
            .iter()
            .any(|r| path_eq(r, &norm_root))
        {
            self.manifest.watched_roots.push(norm_root.clone());
        }

        let mut candidate_paths = Vec::new();
        let walker = WalkBuilder::new(root)
            .hidden(true)
            .git_ignore(true)
            .git_global(true)
            .require_git(false)
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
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

        // Catch files under `root` that were deleted while offline
        for known_key in self.manifest.doc_map.keys() {
            if path_starts_with_dir(known_key, &norm_root) && !Path::new(known_key).exists() {
                candidate_paths.push(PathBuf::from(known_key));
            }
        }

        self.apply_paths_internal(&candidate_paths, false)
    }

    pub fn apply_paths_batch(&mut self, paths: &[PathBuf]) -> Result<IngestReport> {
        self.apply_paths_internal(paths, true)
    }

    fn apply_paths_internal(
        &mut self,
        paths: &[PathBuf],
        apply_ignore_rules: bool,
    ) -> Result<IngestReport> {
        let mut report = IngestReport::default();
        let mut to_extract = Vec::new();
        let mut dirty_segments: HashSet<String> = HashSet::new();
        let mut gitignore_cache: HashMap<PathBuf, Option<Gitignore>> = HashMap::new();

        for p in paths {
            let key = normalize_path_str(p);
            if !p.exists() {
                if self.mark_path_deleted_deferred(&key, &mut dirty_segments) {
                    report.removed_files += 1;
                } else {
                    let child_keys: Vec<String> = self
                        .manifest
                        .doc_map
                        .keys()
                        .filter(|k| path_starts_with_dir(k, &key))
                        .cloned()
                        .collect();
                    for ck in child_keys {
                        if self.mark_path_deleted_deferred(&ck, &mut dirty_segments) {
                            report.removed_files += 1;
                        }
                    }
                }
                continue;
            }
            if apply_ignore_rules {
                if p.is_dir() {
                    continue;
                }
                if is_ignored_relative_path(p, &self.manifest.watched_roots)
                    || is_gitignored_cached(p, &self.manifest.watched_roots, &mut gitignore_cache)
                {
                    continue;
                }
                if !p
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(is_supported_extension)
                {
                    continue;
                }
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
                let key = normalize_path_str(Path::new(&doc.path_str));
                let _ = self.mark_path_deleted_deferred(&key, &mut dirty_segments);
                let mod_unix = doc.modified_unix;
                let byte_size = doc.byte_size;
                let doc_id = builder.add_document(DocumentInput {
                    external_id: key.clone(),
                    path: key.clone(),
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

            self.flush_dirty_tombstones(&dirty_segments)?;
            self.write_and_mount_segment(&seg_id, &builder)?;
            for (k, entry) in pending_entries {
                self.manifest.doc_map.insert(k, entry);
            }
            self.manifest.active_segments.push(seg_id);
        } else if !dirty_segments.is_empty() {
            self.flush_dirty_tombstones(&dirty_segments)?;
        }

        if report.indexed_files > 0 || report.removed_files > 0 {
            self.manifest.generation += 1;
            report.compacted = self.compact_if_needed()?;
            self.save_manifest()?;
        }

        Ok(report)
    }

    fn mark_path_deleted_deferred(
        &mut self,
        key: &str,
        dirty_segments: &mut HashSet<String>,
    ) -> bool {
        let Some(old) = self.manifest.doc_map.remove(key) else {
            return false;
        };
        let bm = self.tombstones.entry(old.segment_id.clone()).or_default();
        bm.mark_deleted(old.doc_id);
        dirty_segments.insert(old.segment_id);
        true
    }

    fn flush_dirty_tombstones(&mut self, dirty_segments: &HashSet<String>) -> Result<()> {
        if dirty_segments.is_empty() {
            return Ok(());
        }
        for seg_id in dirty_segments {
            if let Some(bm) = self.tombstones.get(seg_id) {
                let del_bytes = bm.to_bytes();
                atomic_write(&self.index_dir.join(format!("{seg_id}.del")), &del_bytes)?;
            }
        }
        self.remount_all()?;
        Ok(())
    }

    fn write_and_mount_segment(&mut self, seg_id: &str, builder: &SegmentBuilder) -> Result<()> {
        let raw = builder.build_bytes();
        let seg_path = self.index_dir.join(format!("{seg_id}.qseg"));
        atomic_write(&seg_path, &raw)?;
        let mmap = MmapSource::open(&seg_path)?;
        let reader = SegmentReader::open(Arc::new(mmap))?;
        let bm = TombstoneBitmap::new();
        self.tombstones.insert(seg_id.to_string(), bm.clone());
        self.search_index
            .add_segment(seg_id.to_string(), reader, bm);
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

fn normalize_path_str(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let stripped = raw.strip_prefix("//?/").unwrap_or(&raw);
    stripped.trim_end_matches('/').to_string()
}

fn path_eq(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    {
        a.eq_ignore_ascii_case(b)
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn path_starts_with_dir(path: &str, dir: &str) -> bool {
    if dir.is_empty() || path.len() <= dir.len() {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.get(dir.len()) != Some(&b'/') {
        return false;
    }
    path_eq(&path[..dir.len()], dir)
}

fn is_ignored_relative_path(path: &Path, watched_roots: &[String]) -> bool {
    let norm = normalize_path_str(path);
    let best_root = watched_roots
        .iter()
        .filter(|r| path_starts_with_dir(&norm, r))
        .max_by_key(|r| r.len());

    let rel = if let Some(root) = best_root {
        &norm[root.len() + 1..]
    } else {
        norm.as_str()
    };

    rel.split('/').any(|comp| {
        matches!(comp, "node_modules" | "target" | ".git" | "dist")
            || (best_root.is_some() && comp.starts_with('.'))
    })
}

fn is_gitignored_cached(
    path: &Path,
    watched_roots: &[String],
    cache: &mut HashMap<PathBuf, Option<Gitignore>>,
) -> bool {
    let norm = normalize_path_str(path);
    let best_root = watched_roots
        .iter()
        .filter(|r| path_starts_with_dir(&norm, r))
        .max_by_key(|r| r.len())
        .map(PathBuf::from);

    let Some(mut cur) = path.parent().map(Path::to_path_buf) else {
        return false;
    };
    let is_dir = path.is_dir();

    loop {
        let gi_opt = cache.entry(cur.clone()).or_insert_with(|| {
            let gi_path = cur.join(".gitignore");
            if gi_path.exists() {
                let (gi, _) = Gitignore::new(&gi_path);
                Some(gi)
            } else {
                None
            }
        });
        if let Some(gi) = gi_opt {
            let matched = gi.matched_path_or_any_parents(path, is_dir);
            if matched.is_ignore() {
                return true;
            }
            if matched.is_whitelist() {
                return false;
            }
        }
        if let Some(ref root) = best_root {
            if path_eq(&normalize_path_str(&cur), &normalize_path_str(root)) {
                break;
            }
        } else {
            break;
        }
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent.to_path_buf();
    }
    false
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

    #[test]
    fn respects_ignores_recovers_corrupt_qseg_and_compacts_at_eight_segments() {
        let ws_dir = tempfile::tempdir().expect("ws");
        let idx_dir = tempfile::tempdir().expect("idx");

        // Ignored folders & .gitignore rules
        std::fs::create_dir_all(ws_dir.path().join("node_modules/pkg")).expect("nm");
        std::fs::write(
            ws_dir.path().join("node_modules/pkg/junk.js"),
            "secretJunkToken",
        )
        .expect("nm file");
        std::fs::write(ws_dir.path().join(".gitignore"), "ignored_by_git.txt\n").expect("gi");
        std::fs::write(
            ws_dir.path().join("ignored_by_git.txt"),
            "hiddenIgnoredKeyword",
        )
        .expect("gi file");
        // Put a .git marker so `ignore` crate activates local .gitignore rules cleanly
        std::fs::create_dir_all(ws_dir.path().join(".git")).expect("gitdir");

        // Stale .qtmp file should be cleaned on open
        std::fs::write(idx_dir.path().join("stale.qtmp"), b"partial").expect("qtmp");

        let mut cat = IndexCatalog::open_or_create(idx_dir.path()).expect("open");
        assert!(!idx_dir.path().join("stale.qtmp").exists());

        // Create 8 separate batches -> 8th triggers segment compaction
        for i in 0..8 {
            let p = ws_dir.path().join(format!("doc_{i}.txt"));
            std::fs::write(&p, format!("Dokumen ke {i} berisi kata unik{i}")).expect("w");
            let rep = cat.ingest_directory(ws_dir.path()).expect("ingest");
            if i == 7 {
                assert!(rep.compacted);
            }
        }
        assert_eq!(cat.status().active_segments, 1);
        assert!(cat
            .search("secretJunkToken", 10)
            .expect("s")
            .hits
            .is_empty());
        assert!(cat
            .search("hiddenIgnoredKeyword", 10)
            .expect("s")
            .hits
            .is_empty());

        // Corrupt the single segment on disk and reopen -> drops corrupt segment without panicking
        let seg_name = format!("{}.qseg", cat.manifest.active_segments[0]);
        drop(cat);
        let seg_path = idx_dir.path().join(seg_name);
        let mut bytes = std::fs::read(&seg_path).expect("read seg");
        bytes.truncate(bytes.len() - 5);
        std::fs::write(&seg_path, bytes).expect("corrupt write");

        let recovered = IndexCatalog::open_or_create(idx_dir.path()).expect("reopen safely");
        assert_eq!(recovered.status().active_segments, 0);
        assert_eq!(recovered.status().live_documents, 0);
    }

    #[test]
    fn batch_watch_filters_ignored_paths_directories_and_retries_locked_file() {
        let ws_dir = tempfile::tempdir().expect("ws");
        let idx_dir = tempfile::tempdir().expect("idx");
        std::fs::write(ws_dir.path().join(".gitignore"), "ignored_watch.md\n").expect("gi");

        let mut cat = IndexCatalog::open_or_create(idx_dir.path()).expect("open");
        cat.ingest_directory(ws_dir.path()).expect("initial ingest");

        let nm_dir = ws_dir.path().join("node_modules/pkg");
        std::fs::create_dir_all(&nm_dir).expect("nm");
        let nm_file = nm_dir.join("index.js");
        std::fs::write(&nm_file, "secretWatchNodeModules").expect("nm js");

        let gi_file = ws_dir.path().join("ignored_watch.md");
        std::fs::write(&gi_file, "secretWatchGitIgnored").expect("gi md");

        let sub_dir = ws_dir.path().join("subdir");
        std::fs::create_dir_all(&sub_dir).expect("sub");
        let valid_file = sub_dir.join("note.md");
        std::fs::write(&valid_file, "validWatchedContent").expect("valid");

        // Directory event, ignored node_modules, and .gitignore file must NOT be indexed or marked corrupted
        let rep = cat
            .apply_paths_batch(&[sub_dir.clone(), nm_file, gi_file, valid_file.clone()])
            .expect("batch");
        assert_eq!(rep.indexed_files, 1);
        assert!(cat.status().skipped_counts.is_empty());
        assert!(cat
            .search("secretWatchNodeModules", 5)
            .expect("s")
            .hits
            .is_empty());
        assert!(cat
            .search("secretWatchGitIgnored", 5)
            .expect("s")
            .hits
            .is_empty());
        assert_eq!(
            cat.search("validWatchedContent", 5).expect("s").hits.len(),
            1
        );

        // Removing parent directory cleans indexed children
        std::fs::remove_dir_all(&sub_dir).expect("rm sub");
        let rep_rm = cat.apply_paths_batch(&[sub_dir]).expect("rm dir");
        assert_eq!(rep_rm.removed_files, 1);
        assert!(cat
            .search("validWatchedContent", 5)
            .expect("gone")
            .hits
            .is_empty());

        // Windows 3000ms lock-retry recovery test
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let locked = ws_dir.path().join("retried.txt");
            std::fs::write(&locked, "recoveredAfterLockRelease").expect("write locked");
            let handle = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&locked)
                .expect("exclusive lock");
            let releaser = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                drop(handle);
            });
            let rep_lock = cat.apply_paths_batch(&[locked]).expect("lock retry batch");
            releaser.join().expect("join");
            assert_eq!(rep_lock.indexed_files, 1);
            assert_eq!(
                cat.search("recoveredAfterLockRelease", 5)
                    .expect("found")
                    .hits
                    .len(),
                1
            );
        }
    }
}
