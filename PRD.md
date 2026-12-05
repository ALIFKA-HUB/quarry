# Product Requirements Document (PRD) — Quarry v1.0

- **Nama Produk:** Quarry
- **Tagline:** High-Performance Local Document & Code Search Engine in Rust
- **Versi Target:** `1.0.0`
- **Biaya Infrastruktur:** Rp 0 (100% pemrosesan lokal di perangkat pengguna & hosting statis GitHub Pages untuk demo WebAssembly)
- **Platform Utama:** Windows 10/11 (64-bit) Desktop & Modern Web Browser (WebAssembly)

---

## 1. Latar Belakang & Masalah

Pelajar, peneliti, dan *software engineer* menyimpan ribuan file materi kuliah (`.pdf`, `.docx`), catatan (`.md`, `.txt`), dan proyek kode sumber di laptop mereka. Pencarian bawaan sistem operasi memiliki tiga kelemahan utama:
1. **Lambat untuk pencarian isi dokumen:** Membutuhkan waktu beberapa detik hingga menit ketika menembus isi ribuan PDF dan folder kode.
2. **Tidak tahan salah ketik (*typo-intolerant*):** Salah satu huruf membuat dokumen gagal ditemukan.
3. **Kotak hitam (*opaque*):** Tidak menjelaskan mengapa suatu dokumen muncul di urutan teratas, serta sering ikut memindai folder sampah seperti `node_modules` atau `target/`.

**Quarry** menyelesaikan masalah tersebut dengan mesin indeks terbalik (*positional inverted index*) buatan sendiri dalam Rust yang berjalan ringan di *System Tray*, merespons kueri di bawah `15 ms`, dan menyediakan panel **Under the Hood Index Visualizer** yang memperlihatkan cara kerja internal mesin pencari secara langsung.

---

## 2. Target Pengguna (User Personas)

1. **Power User / Pelajar & Developer (Pengguna Harian di Windows):**
   - Membutuhkan pintasan keyboard instan (`Alt + Space`) untuk menemukan rumus di PDF materi, catatan rapat di `.docx`/`.md`, atau fungsi di repositori kode tanpa berpindah jendela secara manual.
2. **Technical Recruiter & Senior Systems Engineer (Penilai Portofolio di Web/GitHub):**
   - Ingin menguji kualitas *engineering* langsung melalui browser dalam waktu `< 30 detik` (tanpa mengunduh installer), melihat struktur segmen biner, rincian skor BM25, kompresi *VarInt*, dan membaca hasil benchmark yang dapat direproduksi.

---

## 3. Kebutuhan Fungsional (Functional Requirements)

| ID | Fitur | Deskripsi Kebutuhan | Prioritas |
|---|---|---|---|
| **FR-01** | **Workspace Folder Selection** | Pengguna dapat memilih satu atau beberapa folder lokal untuk dipindai dan dipantau. | Must-Have |
| **FR-02** | **Smart Ignore Filter** | Pemindai wajib menghormati aturan `.gitignore` serta otomatis melewati `node_modules`, `target`, `.git`, file biner, dan file berukuran `> 50 MiB`. | Must-Have |
| **FR-03** | **Multi-Format Text Extraction** | Mengekstrak teks bersih dari file teks/kode UTF-8, dokumen `.pdf` berlapis teks (beserta nomor halaman), dan dokumen `.docx`. | Must-Have |
| **FR-04** | **Custom Binary Segment Index** | Menyimpan indeks dalam format biner `.qseg` buatan sendiri dengan kompresi `Delta + VarInt`, teks cuplikan terkompresi `LZ4`, dan segel `CRC32`. | Must-Have |
| **FR-05** | **Natural, Phrase & Filtered Query** | Mendukung kata kunci bebas, kalimat urutan persis (`"..."`), pengecualian (`-kata`), filter ekstensi (`ext:pdf`), dan filter jalur (`path:kuliah`). | Must-Have |
| **FR-06** | **Typo-Tolerant Search** | Mengoreksi kata salah ketik secara otomatis menggunakan indeks *trigram* 3-karakter dan jarak edit Damerau-Levenshtein (`<= 1` untuk panjang 4-6, `<= 2` untuk panjang `>= 7`). | Must-Have |
| **FR-07** | **BM25 + Proximity Ranking** | Mengurutkan hasil berdasarkan rumus Okapi BM25 (`k1 = 1.2`, `b = 0.75`) ditambah bonus kedekatan posisi kata (*proximity boost*). | Must-Have |
| **FR-08** | **Snippet Highlighting** | Menampilkan cuplikan teks relevan lengkap dengan penanda kata kunci yang cocok serta nomor halaman/baris. | Must-Have |
| **FR-09** | **Live File Watcher & Compaction** | Memperbarui indeks secara otomatis saat file ditambah/diubah/dihapus (*debounce* `500 ms`) menggunakan penanda `.del` dan penggabungan segmen latar belakang (`>= 8` segmen atau `> 25%` terhapus). | Must-Have |
| **FR-10** | **Global Hotkey & System Tray** | Aplikasi Desktop berjalan di *System Tray* Windows, muncul/sembunyi dengan `Alt + Space`, serta dapat membuka file (`Enter`) atau foldernya (`Ctrl + Enter`). | Must-Have |
| **FR-11** | **Under the Hood Index Visualizer** | Menampilkan rincian waktu eksekusi mikrodetik, token hasil pecahan, kandidat *fuzzy*, komponen skor BM25, dan statistik segmen `.qseg`. | Must-Have |
| **FR-12** | **WebAssembly Live Playground** | Menyediakan demo interaktif di browser (GitHub Pages) memakai mesin `quarry-core` yang sama dengan korpus contoh bawaan dan fitur *drag-and-drop* file lokal pengunjung. | Must-Have |

---

## 4. Kebutuhan Non-Fungsional (Non-Functional Requirements)

- **NFR-01 (Latensi Pencarian):** Persentil ke-99 (`p99`) waktu eksekusi kueri pada korpus 10.000 dokumen wajib `< 15 ms` pada perangkat laptop standar (RAM 16 GB, SSD NVMe).
- **NFR-02 (Efisiensi Memori):** Konsumsi RAM *idle* mesin pembaca indeks di Desktop wajib `< 50 MiB` dengan memanfaatkan pembacaan `mmap` (`memmap2`).
- **NFR-03 (Ketahanan Crash & Anti-Panic):** Nol penggunaan `.unwrap()`/`.expect()` pada pembacaan file eksternal; file terkunci, terenkripsi, atau segmen `.qseg` terpotong saat mati mendadak wajib ditangani tanpa *crash*.
- **NFR-04 (Ukuran Aplikasi Ramping):** Installer/binary rilis aplikasi Desktop Tauri v2 berukuran `< 15 MiB` (memanfaatkan WebView2 bawaan Windows 10/11).
- **NFR-05 (Reprodusibilitas Benchmark):** `quarry-bench` wajib menggunakan generator ber-*seed* tetap sehingga angka kecepatan dapat diverifikasi ulang secara identik di mesin lain.

---

## 5. Kriteria Penerimaan Rilis v1.0 (Definition of Done)

1. Seluruh unit test, integration test, dan simulasi potongan file korup lulus (`cargo test --workspace` menghasilkan `0` kegagalan).
2. Pemeriksaan statis Rust lulus tanpa peringatan (`cargo clippy --workspace --all-targets -- -D warnings`).
3. Paket `quarry-wasm` dan antarmuka `ui/` berhasil di-*build* menjadi situs statis siap tayang di GitHub Pages.
4. Aplikasi `quarry-desktop` berhasil di-*build* di Windows, menampilkan ikon *System Tray*, merespons `Alt + Space`, mengindeks folder nyata (`.txt`, `.md`, `.rs`, `.pdf`, `.docx`), dan membuka hasil pencarian.
5. `quarry-bench` menghasilkan `BENCHMARK_REPORT.md` untuk 10.000 dokumen dengan `p99 < 15 ms`.

---

## 6. Di Luar Cakupan v1.0 & Peta Jalan v2.0

- **Ditunda ke v1.1:** Pencarian ekspresi reguler (*regex*) lintas indeks dan pratinjau dokumen penuh di panel samping.
- **Ditunda ke v2.0:** Ekstraksi OCR opsional untuk gambar/PDF hasil pindaian kamera, serta analisis visual pemakaian ruang penyimpanan SSD (*disk treemap*).
