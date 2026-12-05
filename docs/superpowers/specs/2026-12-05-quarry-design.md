# Quarry — Spesifikasi Desain & Arsitektur (v1.0)

- **Tanggal:** 2026-12-05
- **Status:** Draft Menunggu Persetujuan Akhir (*User Review Gate*)
- **Target Platform:** Windows Desktop (Tauri v2 + Native Rust) & Browser Live Demo (WebAssembly di GitHub Pages)
- **Repositori:** `https://github.com/ALIFKA-HUB/quarry`

---

## 1. Ringkasan Eksekutif & Tujuan Proyek

**Quarry** adalah mesin pencari dokumen dan kode lokal (*local full-text search engine*) berkecepatan tinggi yang dirakit dari nol menggunakan **Rust**. Pengguna dapat mencari kata, kalimat persis, maupun kata yang salah ketik (*typo*) di dalam puluhan ribu dokumen (`.txt`, Markdown, kode sumber, `.pdf` berbasis teks, dan `.docx`) dalam waktu kurang dari `15 ms` melalui jendela pintas global (`Alt + Space`), serta melihat bedah cara kerja internal indeks secara transparan lewat panel **Under the Hood Index Visualizer**.

Tujuan utama proyek ini adalah menjadi karya portofolio *systems engineering* dengan biaya infrastruktur **Rp 0**:
1. **Aplikasi Desktop Windows Ringan:** Berjalan senyap di *System Tray* dengan konsumsi RAM *idle* rendah berkat pembacaan segmen indeks berbasis *memory-mapped file* (`mmap`).
2. **Live Web Playground Gratis (WebAssembly):** Mesin inti yang sama persis dikompilasi ke `wasm32-unknown-unknown` dan di-*deploy* statis ke GitHub Pages agar perekrut/penguji dapat mencoba kecepatan pencarian dan visualisasi indeks langsung dari browser tanpa memasang aplikasi.
3. **Bukti Performa Terukur:** Dilengkapi generator otomatis 10.000 dokumen dan pengukur performa (`quarry-bench`) dengan pengujian ketahanan korup (*CRC32 crash-truncation check*).

---

## 2. Batas Cakupan Versi 1.0 (Scope & Non-Goals)

### Termasuk dalam Versi 1.0 (In-Scope)
- Mesin indeks terbalik (*positional inverted index*) buatan sendiri dalam format segmen biner permanen (`.qseg`).
- Kompresi daftar kemunculan kata menggunakan **Delta + VarInt Encoding** dan kompresi teks cuplikan dengan **LZ4** (`lz4_flex` murni Rust).
- Ekstraksi teks untuk:
  - File teks & kode sumber UTF-8 (`.txt`, `.md`, `.rs`, `.py`, `.js`, `.ts`, `.html`, `.css`, `.json`, `.toml`, `.yaml`, `.csv`, `.c`, `.cpp`, `.java`, `.go`).
  - Dokumen PDF berlapis teks (`.pdf`) lengkap dengan pelacakan nomor halaman.
  - Dokumen Microsoft Word modern (`.docx`) melalui ekstraksi arsip ZIP `word/document.xml`.
- Sintaks kueri: kata kunci bebas, frasa urutan persis (`"..."`), pengecualian (`-kata`), filter ekstensi (`ext:pdf`), filter jalur folder (`path:kuliah`), serta toleransi salah ketik (*Trigram + Levenshtein*).
- Pemeringkatan relevansi **Okapi BM25 + Proximity Boost** beserta cuplikan teks berstabilo (*snippet highlighting*).
- Pemindaian paralel multi-thread yang mematuhi `.gitignore` dan pemantauan perubahan file otomatis (*file watcher* dengan *debounce* `500 ms`).
- Panel **Under the Hood Index Visualizer** untuk menampilkan token, kandidat *fuzzy*, rincian skor BM25, dan statistik segmen biner.
- Paket pengujian unit, integrasi, simulasi file korup, serta benchmark 10.000 dokumen.

### Di Luar Versi 1.0 (Out-of-Scope / Non-Goals)
- **OCR (*Optical Character Recognition*):** Pembacaan tulisan dari foto atau PDF hasil scan gambar murni tidak disertakan di v1.0 agar ukuran aplikasi tetap ramping dan kecepatan *indexing* tetap tinggi.
- **Pencarian Pola Regex Penuh:** Kueri menggunakan kata, frasa, filter, dan *fuzzy*; mesin *regex finite-automata* lintas dokumen ditunda ke versi berikutnya.
- **Sinkronisasi Cloud / Peer-to-Peer:** Seluruh indeks disimpan dan diproses 100% lokal di perangkat masing-masing.
- **Fitur Pembersih / Peta Penyimpanan SSD (*Disk Cleaner*):** Fokus v1.0 murni pada kualitas dan kedalaman mesin pencari.

---

## 3. Arsitektur Workspace & Pembagian Modul

Proyek dikelola sebagai **Cargo Workspace** yang dipadukan dengan satu paket UI bersama:

```text
quarry/
├── Cargo.toml                  # Konfigurasi Cargo Workspace
├── crates/
│   ├── quarry-core/            # Otak mesin pencari murni Rust (kompatibel Native & Wasm)
│   ├── quarry-ingest/          # Crawler paralel, ekstraktor PDF/.docx, mmap, watcher, merger
│   ├── quarry-wasm/            # Pengikat wasm-bindgen untuk Live Web Demo di browser
│   └── quarry-bench/           # Generator 10.000 dokumen uji & runner benchmark resmi
├── ui/                         # Antarmuka Web bersama (TypeScript + Vite) untuk Tauri & Wasm Demo
└── apps/
    └── quarry-desktop/         # Aplikasi Tauri v2 (System Tray, Alt+Space, jembatan IPC Rust)
```

### Aliran Data Utama

```mermaid
flowchart LR
    subgraph Input["Sumber Dokumen"]
        FS["Folder Pilihan User (.txt, kode, .pdf, .docx)"]
        DEMO["Dokumen Contoh / Drag-Drop Browser"]
    end

    subgraph Ingest["quarry-ingest (Desktop)"]
        WALK["Parallel Walker + .gitignore"]
        EXT["Extractor + Watcher (500ms Debounce)"]
        MMAP["memmap2 Reader + Background Merger"]
    end

    subgraph Core["quarry-core (100% Pure Rust)"]
        TOK["Code & Text Tokenizer"]
        SEG["Binary Segment (.qseg) + VarInt + LZ4"]
        QRY["Query Parser + Trigram Fuzzy + BM25"]
    end

    subgraph UI["ui/ (Shared Frontend)"]
        SEARCH["Quick Search Bar (Alt+Space)"]
        VIS["Under the Hood Index Visualizer"]
    end

    FS --> WALK --> EXT --> TOK
    DEMO --> TOK
    TOK --> SEG
    SEG --> MMAP --> QRY
    SEG --> QRY
    QRY --> SEARCH
    QRY --> VIS
```

### Kontrak Antarmuka UI Bersama (`SearchBackend`)
Agar kode tampilan di `ui/` tidak ditulis dua kali, frontend berkomunikasi melalui antarmuka abstrak:
- **`TauriBackend`:** Memanggil perintah IPC Tauri (`invoke("search", ...)`), mendukung buka file langsung di Windows Explorer dan pengaturan folder pantauan.
- **`WasmBackend`:** Memanggil fungsi `quarry-wasm` langsung di memori browser menggunakan korpus bawaan dan file yang di-*drop* pengguna ke halaman web.

---

## 4. Desain Detail `quarry-core`

### 4.1 Abstraksi Pembaca Byte (`ByteSource`)
Agar `quarry-core` bebas ketergantungan sistem operasi namun tetap mendukung *zero-copy* lewat `mmap` di Windows:

```rust
pub trait ByteSource: Send + Sync {
    fn as_slice(&self) -> &[u8];
    fn len(&self) -> usize {
        self.as_slice().len()
    }
}
```
- Di `quarry-wasm` dan unit test: diimplementasikan oleh `Vec<u8>` / `Arc<[u8]>`.
- Di `quarry-ingest`: diimplementasikan oleh pembungkus `memmap2::Mmap` sehingga sistem operasi Windows hanya memuat halaman (`4 KB` *pages*) yang sedang diakses.

### 4.2 Aturan Tokenizer (`Tokenizer`)
1. Mengubah huruf kapital menjadi huruf kecil (*Unicode case-folding* sederhana + pemetaan ASCII cepat).
2. Memecah teks berdasarkan batas non-alfanumerik, namun **khusus file kode sumber** ikut memecah *identifier* gabungan secara deterministik:
   - `camelCase` / `PascalCase`: `handleUserLogin` menghasilkan sub-token berurutan `handle` (`pos = p`), `user` (`pos = p + 1`), `login` (`pos = p + 2`) agar pencarian frasa `"user login"` tetap cocok, serta bentuk utuh `handleuserlogin` pada posisi awal `p` (`position_delta = 0`).
   - `snake_case`: `hitung_pajak_bulanan` menghasilkan sub-token berurutan `hitung`, `pajak`, `bulanan` serta bentuk utuh `hitung_pajak_bulanan` pada posisi awal.
   - Penanda posisi byte untuk stabilo cuplikan (*snippet highlighting*) dihitung ulang hanya pada `<= 20` dokumen teratas saat hasil dikembalikan, sehingga daftar *postings* di disk tetap ramping tanpa perlu menyimpan offset byte tiap kata.
3. Batas keamanan per dokumen: maksimal `250_000` token per dokumen agar file log raksasa tidak memonopoli satu segmen.

### 4.3 Tata Letak Byte Segmen Biner (`.qseg`)
Setiap segmen adalah file biner *little-endian* yang tidak pernah diubah setelah selesai ditulis (*immutable*):

| Bagian | Ukuran / Tipe | Keterangan |
|---|---|---|
| **Magic Header** | `4 bytes` (`b"QSEG"`) | Penanda identitas file segmen Quarry |
| **Format Version** | `u16` (`1`) | Versi tata letak biner |
| **Flags** | `u16` | Cadangan bit konfigurasi segmen (`0` di v1.0) |
| **Doc Count** | `u32` | Jumlah dokumen di dalam segmen ini |
| **Total Tokens** | `u64` | Total seluruh kata di segmen (untuk rata-rata panjang dokumen BM25) |
| **Section Offsets** | `4 x u64` (`32 bytes`) | Offset byte awal untuk: (1) `DocStore`, (2) `TermDict`, (3) `Postings`, (4) `TrigramIndex` |
| **Padding Header** | `12 bytes` | Cadangan byte `0x00` untuk menggenapkan panjang header tepat `64 bytes` (`4 + 2 + 2 + 4 + 8 + 32 + 12 = 64`) |
| **1. DocStore** | Variabel | Tabel offset dokumen + metadata (`doc_id`, `path`, `ext`, `modified_unix`, `byte_size`, `token_len`, batas halaman PDF) + teks terkompresi `lz4_flex` untuk pembuatan cuplikan stabilo cepat |
| **2. TermDict** | Variabel | Daftar kata unik terurut leksikografis dalam blok isi 64 kata (*prefix-compressed*) + indeks kata pertama tiap blok agar pencarian biner (*binary search*) sangat cepat |
| **3. Postings** | Variabel | Untuk setiap kata: `doc_freq (VarInt)`, diikuti deretan `doc_id_delta (VarInt)`, `term_freq (VarInt)`, dan daftar `position_delta (VarInt)` |
| **4. TrigramIndex** | Variabel | Memetakan potongan 3 karakter (`[u8; 3]` dengan batas kata `$ka`, `kat`, `ata`, `ta$`) ke daftar `term_id (Delta + VarInt)` untuk kandidat koreksi *typo* |
| **Footer** | `12 bytes` | Panjang file sebelum footer (`u64`) + `CRC32` IEEE checksum (`u32`) atas seluruh byte dari offset `0` hingga sebelum footer |

### 4.4 Penghapusan & Penggabungan Segmen (`manifest.json` + `.del`)
- **`manifest.json`:** Mencatat daftar segmen aktif, nomor generasi (`generation: u64`), serta peta `path_hash -> (segment_id, local_doc_id)` untuk mendeteksi file yang diperbarui. Setiap perubahan pada `manifest.json` ditulis ke `manifest.json.qtmp` lalu di-*rename* secara atomik.
- **File `.del` (*Tombstone Bitmap*):** Saat sebuah file diubah atau dihapus, `local_doc_id` lamanya ditandai `1` pada bitmap `.del` milik segmen lama, dan isi terbaru ditulis ke segmen baru.
- **Kebijakan *Background Compaction*:** Berjalan otomatis di *worker thread* ketika jumlah segmen aktif mencapai `>= 8` **atau** total dokumen bertanda terhapus melampaui `25%` dari total dokumen indeks. Segmen-segmen digabung menjadi satu segmen baru dengan membuang dokumen bertanda `.del`.

### 4.5 Sintaks Kueri, Toleransi Typo & Rumus Skor BM25
- **Parser Kueri (`QueryAst`):**
  - `Terms(Vec<String>)`: Kata kunci pencocokan wajib/relevan.
  - `Phrases(Vec<Vec<String>>)`: Kata di dalam tanda kutip `"..."` yang wajib muncul berurutan (`pos[i+1] - pos[i] == 1`).
  - `Excluded(Vec<String>)`: Kata diawali tanda minus (`-draft`) yang membuang dokumen terkait dari hasil.
  - `ExtFilter(Option<String>)` & `PathFilter(Option<String>)`: Penyaring cepat untuk `ext:pdf` dan `path:semester3`.
- **Aturan *Fuzzy Matching* (Anti-Typo):**
  - Aktif otomatis bila sebuah kata kueri memiliki kemunculan `0` di kamus (atau kurang dari `3` hasil).
  - Panjang kata `<= 3` huruf: hanya pencocokan persis atau awalan (*prefix*), tanpa *fuzzy* agar tidak memunculkan hasil sampah.
  - Panjang kata `4..=6` huruf: kandidat dari `TrigramIndex` dengan kemiripan Jaccard `>= 0.30` dan jarak edit Damerau-Levenshtein `<= 1`.
  - Panjang kata `>= 7` huruf: kemiripan Jaccard `>= 0.30` dan jarak edit `<= 2`.
- **Rumus Skor Relevansi:**
  Menggunakan **Okapi BM25** dengan konstanta standar `k1 = 1.2` dan `b = 0.75`:
  $$\text{BM25}(D, Q) = \sum_{t \in Q} \text{IDF}(t) \cdot \frac{f(t, D) \cdot (k_1 + 1)}{f(t, D) + k_1 \cdot \left(1 - b + b \cdot \frac{|D|}{\text{avgdl}}\right)}$$
  Ditambah dua faktor penguat kualitas:
  1. **Proximity Boost:** Jika `>= 2` kata kueri ditemukan di dokumen yang sama, skor ditambah $\frac{0.35}{1 + \text{min\_span\_gap}}$ di mana `min_span_gap` adalah selisih posisi terdekat antar kata kueri.
  2. **Fuzzy Penalty:** Kata hasil koreksi *typo* dikalikan faktor `0.80` (jarak edit 1) atau `0.65` (jarak edit 2) agar kecocokan kata persis selalu unggul di peringkat atas.

### 4.6 Struktur Data `QueryExplain` (Untuk Panel Index Visualizer)
Setiap pencarian mengembalikan daftar `SearchHit` sekaligus objek `QueryExplain`:
- Waktu eksekusi per tahap dalam mikrodetik (`parse_us`, `lookup_us`, `scoring_us`, `snippet_us`).
- Daftar token hasil *tokenizer* beserta ekspansi *fuzzy* (kata asli, kata terkoreksi, jarak edit, jumlah kandidat *trigram* yang diperiksa).
- Rincian komponen nilai per dokumen teratas (`bm25_base`, `proximity_bonus`, `fuzzy_multiplier`, `final_score`).
- Ringkasan kondisi segmen aktif (jumlah segmen, ukuran byte di disk, rasio kompresi *postings*, persentase *tombstone*).

---

## 5. Penanganan Edge Cases & Kegagalan di Windows

Seluruh kode di `quarry-core` dan `quarry-ingest` **dilarang menggunakan `.unwrap()` atau `.expect()` pada input eksternal maupun operasi file**:

| Skenario Masalah | Perilaku Sistem yang Dijamin |
|---|---|
| **File sedang dibuka eksklusif di aplikasi lain** (*Windows Sharing Violation* `os error 32`) | Membuka file dengan `FILE_SHARE_READ \| FILE_SHARE_WRITE \| FILE_SHARE_DELETE`; jika tetap terkunci, masukkan ke antrean coba ulang 1 kali setelah `3000 ms`. Jika masih terkunci, catat di diagnostik sebagai `SkippedLocked` tanpa menghentikan proses lain. |
| **PDF ber-password, rusak, atau hasil scan gambar tanpa teks** | Ekstraktor menangkap error / mendeteksi `0` karakter teks bersih, mencatat status `SkippedEncrypted`, `SkippedCorrupted`, atau `SkippedEmptyText` di ringkasan folder, lalu lanjut ke file berikutnya. |
| **File raksasa atau file biner samaran** | File dengan ukuran `> 50 MiB` (`52_428_800` byte) atau memiliki *null byte* (`0x00`) dalam `8 KB` pertama (untuk file teks/kode) langsung dilewati (`SkippedBinaryOrOversized`). |
| **Banjir perubahan file serentak** (misal `git switch` atau ekstrak arsip besar) | `notify` watcher menampung event ke dalam *deduplicated map* dengan jeda tenang (*debounce*) `500 ms` sebelum membuat satu gelombang segmen baru. |
| **Mati listrik / aplikasi dimatikan paksa saat menulis indeks** | File `.qtmp` yang belum di-*rename* dibersihkan saat *startup*; setiap file `.qseg` diverifikasi segel `CRC32` di footer sebelum didaftarkan ke pembaca. Segmen yang gagal cek `CRC32` ditolak dan ditandai untuk diindeks ulang. |
| **Jalur folder panjang di Windows (`> 260` karakter)** | Menormalisasi path di Windows secara aman dan menangani kegagalan izin akses (`PermissionDenied`) per-file tanpa membatalkan pemindaian induk folder. |

---

## 6. Strategi Verifikasi, Pengujian & Benchmark (`verification-before-completion`)

Tidak ada klaim penyelesaian fitur tanpa bukti eksekusi perintah pengujian nyata dengan *exit code* `0`:

1. **Unit & Property Tests (`cargo test -p quarry-core`):**
   - Uji kompresi bolak-balik (*roundtrip*) `VarInt` dan `Delta` pada ribuan deret angka acak & batas maksimum `u32`.
   - Uji *tokenizer* pada campuran bahasa Indonesia, Inggris, simbol Unicode, `camelCase`, dan `snake_case`.
   - Uji akurasi frasa `"..."` (memastikan urutan terbalik `"b a"` tidak cocok untuk `"a b"`), filter `ext:`/`path:`, dan negasi `-kata`.
   - Uji koreksi *typo* jarak edit 1 dan 2 serta batas kata pendek (`<= 3` huruf).
   - **Crash Simulation Test:** Memotong paksa 1 hingga 32 byte terakhir dari file `.qseg` valid dan memastikan `SegmentReader::open` mengembalikan `Err(CorruptSegment)` secara bersih tanpa *panic*.

2. **Integration Tests (`cargo test -p quarry-ingest`):**
   - Mengindeks folder sementara berisi contoh nyata `.txt`, `.md`, `.rs`, `.pdf`, dan `.docx`.
   - Mengubah dan menghapus file di folder tersebut, lalu memverifikasi hasil pencarian langsung memperbarui isi baru dan menghilangkan isi lama melalui mekanisme `.del` + *compaction*.

3. **Build & Wasm Verification:**
   - Memastikan `cargo clippy --workspace --all-targets -- -D warnings` bersih `0` peringatan.
   - Memastikan `quarry-wasm` berhasil dikompilasi ke target `wasm32-unknown-unknown` dan diuji pada paket UI `ui/`.

4. **Benchmark Portofolio 10.000 Dokumen (`cargo run --release -p quarry-bench`):**
   - Menghasilkan secara deterministik (dengan *seed* tetap agar hasil dapat direproduksi siapa saja) **10.000 dokumen** campuran catatan teknis, artikel, dan kode sumber.
   - Mengukur dan menghasilkan laporan `BENCHMARK_REPORT.md` berisi:
     - Kecepatan *indexing* (dokumen/detik & MiB/detik).
     - Latensi kueri `p50`, `p95`, dan `p99` untuk kueri kata tunggal, multi-kata BM25, frasa `"..."`, dan kueri *typo* (target desain: `p99 < 15 ms` pada korpus 10.000 dokumen).
     - Ukuran file `.qseg` dibanding ukuran teks mentah serta pemakaian memori puncak.
