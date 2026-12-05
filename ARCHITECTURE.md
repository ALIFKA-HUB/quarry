# Arsitektur Teknis — Quarry

Dokumen ini merangkum arsitektur perangkat lunak, batas antar-modul (*crate boundaries*), tata letak penyimpanan biner `.qseg`, serta algoritma pencarian pada **Quarry**. Spesifikasi lengkap tingkat byte tersedia di [docs/superpowers/specs/2026-12-05-quarry-design.md](./docs/superpowers/specs/2026-12-05-quarry-design.md).

---

## 1. Filosofi Desain Sistem

1. **Satu Mesin Inti, Dua Target Kompilasi:** `quarry-core` tidak menyentuh sistem operasi, *thread*, maupun *filesystem* secara langsung. Seluruh pembacaan segmen bekerja di atas abstraksi `ByteSource` (`&[u8]`), sehingga kode yang sama berjalan di atas *memory-mapped file* (`memmap2::Mmap`) pada Windows Desktop dan di atas memori linear pada WebAssembly (`wasm32-unknown-unknown`).
2. **Segmen Permanen (*Immutable Segments*):** Alih-alih mengubah isi file indeks di tengah jalan yang rawan korup saat mati listrik, setiap gelombang dokumen ditulis menjadi file `.qseg` permanen lengkap dengan segel `CRC32` di bagian penutup (*footer*).
3. **Transparansi Algoritma:** Setiap kueri menghasilkan `QueryExplain` sehingga antarmuka pengguna dapat memperlihatkan pecahan token, kandidat *trigram*, jarak edit Levenshtein, komponen skor BM25, dan statistik segmen secara langsung.

---

## 2. Peta Modul (Cargo Workspace + Shared UI)

```text
quarry/
├── Cargo.toml                  # Definisi Cargo Workspace & versi dependensi terpusat
├── crates/
│   ├── quarry-core/            # Mesin indeks biner, tokenizer, VarInt, trigram, BM25
│   ├── quarry-ingest/          # Crawler paralel, ekstraktor PDF/.docx, mmap, watcher, merger
│   ├── quarry-wasm/            # Antarmuka WebAssembly (wasm-bindgen) untuk browser
│   └── quarry-bench/           # Generator 10.000 dokumen deterministik & pengukur performa
├── ui/                         # Antarmuka pengguna bersama (TypeScript + Vite)
└── apps/
    └── quarry-desktop/         # Aplikasi Tauri v2 (System Tray, Alt+Space, Windows IPC)
```

### Ketergantungan Antar-Crate

```mermaid
flowchart TD
    DESKTOP["apps/quarry-desktop (Tauri v2)"] --> INGEST["crates/quarry-ingest"]
    DESKTOP --> CORE["crates/quarry-core"]
    DESKTOP --> UI["ui/ (Shared Frontend)"]
    BENCH["crates/quarry-bench"] --> INGEST
    BENCH --> CORE
    INGEST --> CORE
    WASM["crates/quarry-wasm"] --> CORE
    UI -. "Wasm Mode" .-> WASM
```

---

## 3. Alur Data & Komponen Utama

### 3.1 Pipeline Indexing (`quarry-ingest` -> `quarry-core`)
1. **Directory Walker (`ignore`):** Menelusuri folder pilihan secara paralel menggunakan *worker threads* sambil mematuhi `.gitignore`, melewati folder sampah (`node_modules`, `target`, `.git`), serta menolak file `> 50 MiB` atau file biner mentah.
2. **Format Extractors:**
   - File teks/kode dibaca sebagai UTF-8 (menolak file ber-*null-byte* pada `8 KB` pertama).
   - File `.pdf` diekstrak per halaman agar nomor halaman asli tercatat di metadata dokumen.
   - File `.docx` dibuka sebagai arsip ZIP untuk mengekstrak teks paragraf `<w:t>` dari `word/document.xml`.
3. **Code-Aware Tokenizer:** Mengubah huruf menjadi kecil, memecah batas kata umum, serta memecah `camelCase` dan `snake_case` menjadi sub-token berurutan sambil mempertahankan token utuh di posisi awal.
4. **Segment Writer (`.qseg`):**
   - Menulis **Header 64-byte** (`b"QSEG"`, versi, jumlah dokumen, total kata, dan 4 offset bagian utama).
   - Menyimpan metadata dan teks dokumen terkompresi `lz4_flex` di **DocStore**.
   - Menyusun **TermDict** terurut abjad untuk pencarian biner cepat.
   - Memadatkan daftar dokumen dan urutan posisi kata dengan **Delta + VarInt Encoding** di bagian **Postings**.
   - Membangun peta potongan 3-huruf di **TrigramIndex** untuk kandidat koreksi salah ketik.
   - Menutup file dengan **Footer 12-byte** berisi panjang data dan checksum `CRC32`, lalu mengganti nama dari `.qtmp` menjadi `.qseg` secara atomik.

### 3.2 Pembaruan Langsung & Compaction (`.del` + `manifest.json`)
- Perubahan file dipantau oleh `notify` dengan jendela *debounce* `500 ms`.
- Saat sebuah file diedit atau dihapus, ID dokumen lamanya ditandai pada bitmap `.del` milik segmen lama, lalu versi barunya masuk ke segmen `.qseg` baru.
- Ketika segmen aktif mencapai `>= 8` atau rasio dokumen terhapus melampaui `25%`, *background compactor* menggabungkan segmen-segmen tersebut menjadi satu segmen baru yang bersih.

### 3.3 Pipeline Pencarian (`QueryEngine`)
1. **Query Parser:** Mengurai input menjadi kata biasa, frasa tanda kutip (`"..."`), kata yang dikecualikan (`-kata`), serta filter `ext:` dan `path:`.
2. **Term & Fuzzy Lookup:** Mencari kata di `TermDict` tiap segmen aktif. Jika kata tidak ditemukan (atau hasil `< 3` dokumen) dan panjang kata `>= 4`, mesin mengambil kandidat dari `TrigramIndex` (kemiripan Jaccard `>= 0.30`) dan menyaringnya dengan jarak Damerau-Levenshtein (`<= 1` untuk 4-6 huruf, `<= 2` untuk `>= 7` huruf).
3. **Positional Filtering & BM25 Scoring:** Membuang dokumen bertanda `.del` atau yang melanggar filter/`"frasa"`, lalu menghitung nilai **Okapi BM25** (`k1 = 1.2`, `b = 0.75`) + **Proximity Boost** ($\frac{0.35}{1 + \text{gap}}$) dikali faktor penalti *fuzzy*.
4. **On-the-Fly Snippet Highlighting:** Hanya `<= 20` dokumen skor tertinggi yang didekompresi dari `DocStore` untuk diambil cuplikan kalimat terbaik beserta rentang stabilo kata kunci.
