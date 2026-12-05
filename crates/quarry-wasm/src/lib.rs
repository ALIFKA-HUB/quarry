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

pub fn parse_browser_files_json(docs_json: &str) -> Result<Vec<DocumentInput>, String> {
    let parsed: Vec<BrowserFileInput> =
        serde_json::from_str(docs_json).map_err(|e| format!("invalid json: {e}"))?;
    Ok(parsed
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
        .collect())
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
        let inputs = parse_browser_files_json(docs_json).map_err(|e| JsValue::from_str(&e))?;
        self.mount_docs(inputs).map_err(|e| JsValue::from_str(&e))
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Result<String, JsValue> {
        #[cfg(target_arch = "wasm32")]
        let res = self
            .index
            .search_with_clock(query, limit, wasm_now_us)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        #[cfg(not(target_arch = "wasm32"))]
        let res = self
            .index
            .search(query, limit)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        serde_json::to_string(&res).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn get_document_text(&self, external_id: &str) -> Result<String, JsValue> {
        self.index
            .get_document_text(external_id)
            .map_err(|e| JsValue::from_str(&e.to_string()))
            .map(|opt| opt.unwrap_or_default())
    }
}

impl WasmQuarryEngine {
    fn mount_docs(&mut self, docs: Vec<DocumentInput>) -> Result<u32, String> {
        if docs.is_empty() {
            return Ok(0);
        }
        let mut deduped: Vec<DocumentInput> = Vec::with_capacity(docs.len());
        for doc in docs {
            if let Some(existing) = deduped
                .iter_mut()
                .find(|d| d.external_id == doc.external_id)
            {
                *existing = doc;
            } else {
                deduped.push(doc);
            }
        }
        for doc in &deduped {
            self.index
                .mark_deleted_by_external_id(&doc.external_id)
                .map_err(|e| e.to_string())?;
        }
        let mounted_count = deduped.len() as u32;
        let mut builder = SegmentBuilder::new();
        for doc in deduped {
            builder.add_document(doc);
        }
        let raw = builder.build_bytes();
        let reader = SegmentReader::open(Arc::new(raw)).map_err(|e| e.to_string())?;
        let seg_id = format!("wasm-seg-{}", self.next_seg);
        self.next_seg += 1;
        self.index
            .add_segment(seg_id, reader, TombstoneBitmap::new());
        Ok(mounted_count)
    }
}

#[cfg(target_arch = "wasm32")]
fn wasm_now_us() -> u64 {
    let global = js_sys::global();
    if let Ok(perf) = js_sys::Reflect::get(&global, &JsValue::from_str("performance")) {
        if let Ok(now_val) = js_sys::Reflect::get(&perf, &JsValue::from_str("now")) {
            if let Some(now_fn) = now_val.dyn_ref::<js_sys::Function>() {
                if let Ok(ms_val) = now_fn.call0(&perf) {
                    if let Some(ms) = ms_val.as_f64() {
                        return (ms * 1000.0).max(0.0) as u64;
                    }
                }
            }
        }
    }
    (js_sys::Date::now() * 1000.0).max(0.0) as u64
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
        let doc = engine
            .get_document_text("projects/quarry/src/auth.rs")
            .expect("doc text");
        assert!(doc.contains("handleUserLogin"));
    }

    #[test]
    fn parses_browser_json_and_mounts_additional_docs() {
        assert!(parse_browser_files_json("{not json").is_err());
        let mut engine = WasmQuarryEngine::new();
        let added = engine
            .add_documents_json(
                r#"[{"path":"dropped/notes.md","ext":"md","text":"Quarry wasm drag drop test"}]"#,
            )
            .expect("add docs");
        assert_eq!(added, 1);
        let res = engine.search_json("drag drop", 5).expect("search dropped");
        assert!(res.contains("dropped/notes.md"));

        // Re-uploading the same external_id tombstones the stale segment entry
        let updated = engine
            .add_documents_json(
                r#"[{"path":"dropped/notes.md","ext":"md","text":"Quarry replacement content"}]"#,
            )
            .expect("replace doc");
        assert_eq!(updated, 1);
        let stale = engine.search_json("drag drop", 5).expect("stale check");
        assert!(!stale.contains("dropped/notes.md"));
        let fresh = engine
            .search_json("replacement", 5)
            .expect("fresh check");
        assert!(fresh.contains("dropped/notes.md"));
        assert!(fresh.contains(r#""deleted_docs":1"#));
    }
}
