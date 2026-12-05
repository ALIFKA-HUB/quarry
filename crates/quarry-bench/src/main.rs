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
    "termodinamika",
    "entropi",
    "kuantum",
    "gravitasi",
    "algoritma",
    "kompilator",
    "konkurensi",
    "memori",
    "enkripsi",
    "autentikasi",
    "jaringan",
    "protokol",
    "basisdata",
    "indeks",
    "kompresi",
    "vektor",
    "matriks",
    "turunan",
    "integral",
];

const CODE_IDENTS: &[&str] = &[
    "handleUserLogin",
    "verifyJwtSignature",
    "computeBm25Score",
    "flushSegmentBuffer",
    "parseQueryTokens",
    "hitung_pajak_tahunan",
    "validasi_input_pengguna",
    "sinkronisasi_data",
];

const PROSE_WORDS: &[&str] = &[
    "sistem",
    "analisis",
    "performa",
    "tinggi",
    "struktur",
    "dokumen",
    "halaman",
    "catatan",
    "semester",
    "praktikum",
    "pengujian",
    "arsitektur",
    "modul",
    "proses",
    "optimasi",
    "latensi",
    "rendah",
    "keamanan",
    "validasi",
    "distribusi",
    "hukum",
    "kedua",
];

fn generate_corpus(root: &Path, doc_count: usize) -> std::io::Result<u64> {
    let mut rng = SplitMix64(0x5155_4152_5259_2026);
    let folders = [
        "kuliah/fisika",
        "kuliah/informatika",
        "projects/backend",
        "notes/riset",
    ];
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_small_corpus_and_computes_percentiles() {
        let dir = tempfile::tempdir().expect("tempdir");
        let idx_dir = tempfile::tempdir().expect("idx");
        let bytes = generate_corpus(dir.path(), 40).expect("gen");
        assert!(bytes > 0);
        let mut cat = IndexCatalog::open_or_create(idx_dir.path()).expect("open");
        let rep = cat.ingest_directory(dir.path()).expect("ingest");
        assert_eq!(rep.indexed_files, 40);
        assert!((percentile_ms(&[100, 200, 300, 400], 0.50) - 0.3).abs() < 1e-6);
        assert_eq!(percentile_ms(&[], 0.50), 0.0);
    }
}
