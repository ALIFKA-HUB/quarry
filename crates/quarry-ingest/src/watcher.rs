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

        let mut watcher =
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res {
                    if matches!(event.kind, notify::EventKind::Access(_)) {
                        return;
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounces_and_indexes_newly_written_file() {
        let ws_dir = tempfile::tempdir().expect("ws");
        let idx_dir = tempfile::tempdir().expect("idx");
        let catalog = Arc::new(Mutex::new(
            IndexCatalog::open_or_create(idx_dir.path()).expect("open"),
        ));

        let _watcher = FolderWatcher::start(&[ws_dir.path().to_path_buf()], Arc::clone(&catalog))
            .expect("start watcher");

        std::fs::write(
            ws_dir.path().join("live_watch.md"),
            "Pemantauan perubahan file otomatis debounce",
        )
        .expect("write");

        let mut found = false;
        for _ in 0..30 {
            thread::sleep(Duration::from_millis(100));
            if let Ok(guard) = catalog.lock() {
                if !guard.search("debounce", 5).expect("search").hits.is_empty() {
                    found = true;
                    break;
                }
            }
        }
        assert!(found, "FolderWatcher should index file within 3s");
    }
}
