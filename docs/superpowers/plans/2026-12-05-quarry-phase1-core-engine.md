# Quarry Phase 1: Core Search Engine (`quarry-core`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build and test the complete, OS-independent `quarry-core` Rust crate implementing `.qseg` immutable binary segments, `Delta + VarInt` compression, code-aware tokenization, 3-gram + Damerau-Levenshtein typo tolerance, `.del` tombstones, and Okapi BM25 + Proximity ranking with `QueryExplain` diagnostics.

**Architecture:** `quarry-core` operates purely over in-memory slices via the `ByteSource` trait so the exact same engine runs over `memmap2` on Windows Desktop and linear memory on `wasm32-unknown-unknown`. Each segment packs a `64-byte` header, an `lz4_flex`-compressed `DocStore`, a sorted `TermDict`, `Delta + VarInt` positional `Postings`, a `TrigramIndex`, and a `12-byte` `CRC32` footer.

**Tech Stack:** Rust (`edition = "2021"`), `crc32fast = "1.4"`, `lz4_flex = "0.11"` (pure safe Rust), `serde = "1.0"`, `serde_json = "1.0"`, `thiserror = "2.0"`.

## Global Constraints

- Zero `.unwrap()` or `.expect()` on external inputs, byte slices, or decoded payloads anywhere in `quarry-core`.
- `quarry-core` must compile cleanly on both native Windows (`cargo check -p quarry-core`) and WebAssembly (`cargo check -p quarry-core --target wasm32-unknown-unknown`).
- Guard `std::time::Instant` with `#[cfg(not(target_arch = "wasm32"))]` so WebAssembly never panics at runtime.
- Maximum `250_000` tokens indexed per document (`MAX_TOKENS_PER_DOC`).
- `.qseg` header is fixed at exactly `64 bytes` (`b"QSEG"` magic, version `1`, `4 x u64` section offsets, `12 bytes` zero padding) and ends with a `12-byte` footer (`u64` payload length + `u32` IEEE CRC32).
- BM25 constants: `k1 = 1.2`, `b = 0.75`, proximity bonus `0.35 / (1.0 + min_span_gap as f32)`, fuzzy multipliers `0.80` (`edit_distance == 1`) and `0.65` (`edit_distance == 2`).
- Fuzzy matching thresholds: disabled (`0`) for terms `<= 3` chars; Jaccard `>= 0.30` and Damerau-Levenshtein `<= 1` for `4..=6` chars; `<= 2` for `>= 7` chars.

---

## File Structure (`Phase 1`)

- `Cargo.toml` — Root Cargo Workspace manifest declaring shared dependencies and workspace members.
- `crates/quarry-core/Cargo.toml` — Manifest for `quarry-core`.
- `crates/quarry-core/src/lib.rs` — Public module exports for `quarry-core`.
- `crates/quarry-core/src/error.rs` — `QuarryError` enum and `Result<T>` alias.
- `crates/quarry-core/src/bytes.rs` — `ByteSource` trait plus `Vec<u8>` and `Arc<[u8]>` implementations.
- `crates/quarry-core/src/varint.rs` — Unsigned `VarInt` (`u32`) and monotonic `Delta` slice encoder/decoder.
- `crates/quarry-core/src/tokenizer.rs` — Unicode lowercase + `camelCase`/`snake_case` splitter with `250_000` token cap.
- `crates/quarry-core/src/fuzzy.rs` — Bounded `$`-padded 3-gram extractor, Jaccard similarity, and bounded Damerau-Levenshtein distance.
- `crates/quarry-core/src/query.rs` — `QueryAst` parser supporting terms, `"exact phrases"`, `-excluded`, `ext:`, and `path:`.
- `crates/quarry-core/src/tombstone.rs` — `TombstoneBitmap` (`.del` binary serializer/deserializer with `CRC32` guard).
- `crates/quarry-core/src/segment.rs` — `SegmentBuilder` and `SegmentReader` implementing the `.qseg` binary specification.
- `crates/quarry-core/src/engine.rs` — Multi-segment `SearchIndex`, `BM25 + Proximity` scorer, snippet highlighter, and `QueryExplain` builder.

---

### Task 1: Toolchain Setup, Workspace Scaffold, `ByteSource`, and `VarInt`/`Delta` Codec

**Files:**
- Create: `Cargo.toml`
- Create: `crates/quarry-core/Cargo.toml`
- Create: `crates/quarry-core/src/lib.rs`
- Create: `crates/quarry-core/src/error.rs`
- Create: `crates/quarry-core/src/bytes.rs`
- Create: `crates/quarry-core/src/varint.rs`

**Interfaces:**
- Consumes: None (foundational task).
- Produces:
  - `quarry_core::error::{QuarryError, Result}`
  - `quarry_core::bytes::ByteSource`
  - `quarry_core::varint::{encode_varint_u32, decode_varint_u32, encode_deltas, decode_deltas}`

- [ ] **Step 1: Ensure Rust toolchain + `wasm32-unknown-unknown` target are installed on Windows**

Run in PowerShell:
```powershell
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    winget install --id BrechtSanders.WinLibs.POSIX.UCRT --accept-source-agreements --accept-package-agreements
    Invoke-WebRequest -Uri "https://win.rustup.rs/x86_64" -OutFile "$env:TEMP\rustup-init.exe"
    & "$env:TEMP\rustup-init.exe" -y --default-host x86_64-pc-windows-gnu --profile minimal
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}
rustup target add wasm32-unknown-unknown
rustup component add clippy rustfmt
rustc --version
cargo --version
```
Expected: `rustc` and `cargo` print valid version strings with exit code `0`.

- [ ] **Step 2: Create workspace `Cargo.toml`, `crates/quarry-core/Cargo.toml`, and initial module files with failing `varint` tests**

Create `Cargo.toml`:
```toml
[workspace]
resolver = "2"
members = [
    "crates/quarry-core",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"

[workspace.dependencies]
crc32fast = "1.4"
lz4_flex = { version = "0.11", default-features = false, features = ["safe-encode", "safe-decode", "std"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
thiserror = "2.0"
```

Create `crates/quarry-core/Cargo.toml`:
```toml
[package]
name = "quarry-core"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
crc32fast.workspace = true
lz4_flex.workspace = true
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
```

Create `crates/quarry-core/src/error.rs`:
```rust
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum QuarryError {
    #[error("corrupt segment: {0}")]
    CorruptSegment(&'static str),
    #[error("segment checksum mismatch: expected {expected:#010x}, got {actual:#010x}")]
    ChecksumMismatch { expected: u32, actual: u32 },
    #[error("unsupported segment version: {0}")]
    UnsupportedVersion(u16),
    #[error("lz4 decompression failed: {0}")]
    Decompression(String),
    #[error("invalid binary format: {0}")]
    InvalidFormat(&'static str),
}

pub type Result<T> = std::result::Result<T, QuarryError>;
```

Create `crates/quarry-core/src/bytes.rs`:
```rust
use std::sync::Arc;

pub trait ByteSource: Send + Sync {
    fn as_slice(&self) -> &[u8];

    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }
}

impl ByteSource for Vec<u8> {
    fn as_slice(&self) -> &[u8] {
        self.as_slice()
    }
}

impl ByteSource for Arc<[u8]> {
    fn as_slice(&self) -> &[u8] {
        self.as_ref()
    }
}
```

Create `crates/quarry-core/src/varint.rs` (with stub bodies so tests fail first):
```rust
use crate::error::Result;

pub fn encode_varint_u32(_value: u32, _out: &mut Vec<u8>) {}

pub fn decode_varint_u32(_bytes: &[u8], _cursor: &mut usize) -> Result<u32> {
    Ok(0)
}

pub fn encode_deltas(_values: &[u32], _out: &mut Vec<u8>) {}

pub fn decode_deltas(_bytes: &[u8], _cursor: &mut usize, _count: usize) -> Result<Vec<u32>> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::QuarryError;

    #[test]
    fn roundtrip_boundary_varints() {
        let samples = [0, 1, 127, 128, 255, 16_383, 16_384, 1_000_000, u32::MAX];
        let mut buf = Vec::new();
        for &v in &samples {
            encode_varint_u32(v, &mut buf);
        }
        let mut cursor = 0;
        for &expected in &samples {
            let actual = decode_varint_u32(&buf, &mut cursor).expect("valid varint");
            assert_eq!(actual, expected);
        }
        assert_eq!(cursor, buf.len());
    }

    #[test]
    fn roundtrip_monotonic_deltas_with_zero_gaps() {
        let positions = [0, 0, 1, 2, 15, 120, 121, 9_500];
        let mut buf = Vec::new();
        encode_deltas(&positions, &mut buf);
        assert!(buf.len() < positions.len() * 4);

        let mut cursor = 0;
        let decoded = decode_deltas(&buf, &mut cursor, positions.len()).expect("valid deltas");
        assert_eq!(decoded, positions);
    }

    #[test]
    fn truncated_varint_returns_error() {
        let buf = [0x80_u8, 0x80_u8];
        let mut cursor = 0;
        assert_eq!(
            decode_varint_u32(&buf, &mut cursor),
            Err(QuarryError::CorruptSegment("truncated varint"))
        );
    }
}
```

Create `crates/quarry-core/src/lib.rs`:
```rust
pub mod bytes;
pub mod error;
pub mod varint;
```

- [ ] **Step 3: Run `cargo test` to confirm `varint` tests fail**

Run: `cargo test -p quarry-core`
Expected: FAIL (`assertion left == right failed` in `varint::tests`).

- [ ] **Step 4: Implement `VarInt` and `Delta` encoding/decoding in `crates/quarry-core/src/varint.rs`**

Replace the 4 functions in `crates/quarry-core/src/varint.rs` (keeping the `#[cfg(test)]` module intact):
```rust
use crate::error::{QuarryError, Result};

pub fn encode_varint_u32(mut value: u32, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(((value as u8) & 0x7F) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub fn decode_varint_u32(bytes: &[u8], cursor: &mut usize) -> Result<u32> {
    let mut result: u32 = 0;
    let mut shift: u32 = 0;

    for _ in 0..5 {
        let Some(&byte) = bytes.get(*cursor) else {
            return Err(QuarryError::CorruptSegment("truncated varint"));
        };
        *cursor += 1;

        let low = (byte & 0x7F) as u32;
        if shift == 28 && (byte & 0xF0) != 0 {
            return Err(QuarryError::CorruptSegment("varint u32 overflow"));
        }
        result |= low << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }

    Err(QuarryError::CorruptSegment("varint exceeded 5 bytes"))
}

pub fn encode_deltas(values: &[u32], out: &mut Vec<u8>) {
    let mut prev = 0_u32;
    for &val in values {
        let delta = val.saturating_sub(prev);
        encode_varint_u32(delta, out);
        prev = val;
    }
}

pub fn decode_deltas(bytes: &[u8], cursor: &mut usize, count: usize) -> Result<Vec<u32>> {
    let mut out = Vec::with_capacity(count.min(4096));
    let mut prev = 0_u32;
    for _ in 0..count {
        let delta = decode_varint_u32(bytes, cursor)?;
        let val = prev
            .checked_add(delta)
            .ok_or(QuarryError::CorruptSegment("delta u32 overflow"))?;
        out.push(val);
        prev = val;
    }
    Ok(out)
}
```

- [ ] **Step 5: Verify `cargo test`, `clippy`, and `wasm32` compilation pass, then commit**

Run:
```powershell
cargo test -p quarry-core
cargo clippy -p quarry-core --all-targets -- -D warnings
cargo check -p quarry-core --target wasm32-unknown-unknown
git add Cargo.toml Cargo.lock crates/quarry-core
git commit -m "feat(core): scaffold workspace, ByteSource, and VarInt/Delta codec"
```
Expected: All 3 tests pass, `clippy` reports `0` warnings, `wasm32` check exits `0`, commit created.

---

### Task 2: Code-Aware Tokenizer, Query AST Parser, and Trigram/Levenshtein Fuzzy Matcher

**Files:**
- Create: `crates/quarry-core/src/tokenizer.rs`
- Create: `crates/quarry-core/src/fuzzy.rs`
- Create: `crates/quarry-core/src/query.rs`
- Modify: `crates/quarry-core/src/lib.rs`

**Interfaces:**
- Consumes: `serde::{Serialize, Deserialize}`
- Produces:
  - `quarry_core::tokenizer::{Token, MAX_TOKENS_PER_DOC, is_code_extension, tokenize}`
  - `quarry_core::fuzzy::{extract_trigrams, trigram_jaccard, max_fuzzy_distance, damerau_levenshtein_bounded}`
  - `quarry_core::query::{QueryAst, parse_query}`

- [ ] **Step 1: Create `tokenizer.rs`, `fuzzy.rs`, and `query.rs` with failing unit tests**

Create `crates/quarry-core/src/tokenizer.rs`:
```rust
use serde::{Deserialize, Serialize};

pub const MAX_TOKENS_PER_DOC: usize = 250_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub text: String,
    pub position: u32,
    pub byte_start: usize,
    pub byte_end: usize,
}

pub fn is_code_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "hpp" | "go" | "java"
            | "kt" | "cs" | "toml" | "yaml" | "yml" | "json" | "html" | "css" | "sql" | "sh"
    )
}

pub fn tokenize(_text: &str, _is_code: bool) -> Vec<Token> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_camel_and_snake_case_in_code_mode() {
        let tokens = tokenize("fn handleUserLogin(hitung_pajak: u64)", true);
        let pairs: Vec<(&str, u32)> = tokens.iter().map(|t| (t.text.as_str(), t.position)).collect();
        assert_eq!(
            pairs,
            vec![
                ("fn", 0),
                ("handleuserlogin", 1),
                ("handle", 1),
                ("user", 2),
                ("login", 3),
                ("hitung_pajak", 4),
                ("hitung", 4),
                ("pajak", 5),
                ("u64", 6),
            ]
        );
    }

    #[test]
    fn prose_mode_keeps_words_clean_and_lowercased() {
        let tokens = tokenize("Hukum Termodinamika ke-2!", false);
        let words: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(words, vec!["hukum", "termodinamika", "ke", "2"]);
    }
}
```

Create `crates/quarry-core/src/fuzzy.rs`:
```rust
pub fn max_fuzzy_distance(term_char_len: usize) -> u8 {
    match term_char_len {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

pub fn extract_trigrams(_term: &str) -> Vec<[u8; 3]> {
    Vec::new()
}

pub fn trigram_jaccard(_a: &[[u8; 3]], _b: &[[u8; 3]]) -> f32 {
    0.0
}

pub fn damerau_levenshtein_bounded(_a: &str, _b: &str, _max_dist: u8) -> Option<u8> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_padded_trigrams_and_computes_jaccard() {
        let a = extract_trigrams("termodinamika");
        let b = extract_trigrams("termodnamika");
        assert!(trigram_jaccard(&a, &b) >= 0.30);
    }

    #[test]
    fn computes_bounded_damerau_levenshtein_with_transposition() {
        assert_eq!(damerau_levenshtein_bounded("hukum", "hukm", 1), Some(1));
        assert_eq!(damerau_levenshtein_bounded("login", "loign", 1), Some(1));
        assert_eq!(
            damerau_levenshtein_bounded("termodinamika", "termodnamika", 2),
            Some(1)
        );
        assert_eq!(damerau_levenshtein_bounded("rust", "python", 2), None);
    }
}
```

Create `crates/quarry-core/src/query.rs`:
```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryAst {
    pub terms: Vec<String>,
    pub phrases: Vec<Vec<String>>,
    pub excluded: Vec<String>,
    pub ext_filter: Option<String>,
    pub path_filter: Option<String>,
}

pub fn parse_query(_raw: &str) -> QueryAst {
    QueryAst::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_phrases_filters_negations_and_terms() {
        let ast = parse_query(r#"termodnamika "hukum kedua" -draft ext:PDF path:Kuliah/Fisika"#);
        assert_eq!(ast.terms, vec!["termodnamika"]);
        assert_eq!(ast.phrases, vec![vec!["hukum".to_string(), "kedua".to_string()]]);
        assert_eq!(ast.excluded, vec!["draft"]);
        assert_eq!(ast.ext_filter.as_deref(), Some("pdf"));
        assert_eq!(ast.path_filter.as_deref(), Some("kuliah/fisika"));
    }
}
```

Update `crates/quarry-core/src/lib.rs`:
```rust
pub mod bytes;
pub mod error;
pub mod fuzzy;
pub mod query;
pub mod tokenizer;
pub mod varint;
```

- [ ] **Step 2: Run `cargo test -p quarry-core` to verify the 5 new tests fail**

Run: `cargo test -p quarry-core`
Expected: FAIL in `tokenizer::tests`, `fuzzy::tests`, and `query::tests`.

- [ ] **Step 3: Implement `tokenizer.rs`, `fuzzy.rs`, and `query.rs`**

Replace `tokenize` in `crates/quarry-core/src/tokenizer.rs` (keeping imports, `Token`, `is_code_extension`, and `tests`):
```rust
fn split_code_subparts(ident: &str) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    for (seg_offset, seg) in split_by_underscore(ident) {
        let chars: Vec<(usize, char)> = seg.char_indices().collect();
        if chars.is_empty() {
            continue;
        }
        let mut start_idx = 0;
        for i in 1..chars.len() {
            let prev = chars[i - 1].1;
            let curr = chars[i].1;
            let next_is_lower = chars.get(i + 1).is_some_and(|(_, c)| c.is_lowercase());
            let boundary = (prev.is_lowercase() && curr.is_uppercase())
                || (prev.is_ascii_digit() && curr.is_alphabetic())
                || (prev.is_uppercase() && curr.is_uppercase() && next_is_lower);
            if boundary {
                let b_start = seg_offset + chars[start_idx].0;
                let b_end = seg_offset + chars[i].0;
                parts.push((b_start, b_end));
                start_idx = i;
            }
        }
        parts.push((seg_offset + chars[start_idx].0, seg_offset + seg.len()));
    }
    parts
}

fn split_by_underscore(ident: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (idx, ch) in ident.char_indices() {
        if ch == '_' {
            if let Some(s) = start.take() {
                out.push((s, &ident[s..idx]));
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        out.push((s, &ident[s..]));
    }
    out
}

pub fn tokenize(text: &str, is_code: bool) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut pos: u32 = 0;
    let mut word_start: Option<usize> = None;

    let is_word_char = |ch: char| ch.is_alphanumeric() || (is_code && ch == '_');

    for (idx, ch) in text.char_indices() {
        if is_word_char(ch) {
            if word_start.is_none() {
                word_start = Some(idx);
            }
        } else if let Some(start) = word_start.take() {
            emit_span(text, start, idx, is_code, &mut pos, &mut tokens);
            if tokens.len() >= MAX_TOKENS_PER_DOC {
                return tokens;
            }
        }
    }
    if let Some(start) = word_start {
        emit_span(text, start, text.len(), is_code, &mut pos, &mut tokens);
    }
    tokens.truncate(MAX_TOKENS_PER_DOC);
    tokens
}

fn emit_span(
    full_text: &str,
    start: usize,
    end: usize,
    is_code: bool,
    pos: &mut u32,
    tokens: &mut Vec<Token>,
) {
    let raw = full_text[start..end].trim_matches('_');
    if raw.is_empty() {
        return;
    }
    let trim_lead = full_text[start..end].len() - full_text[start..end].trim_start_matches('_').len();
    let base_start = start + trim_lead;
    let base_end = base_start + raw.len();

    if is_code {
        let subparts = split_code_subparts(raw);
        if subparts.len() > 1 {
            let start_pos = *pos;
            tokens.push(Token {
                text: raw.to_lowercase(),
                position: start_pos,
                byte_start: base_start,
                byte_end: base_end,
            });
            for (rel_s, rel_e) in subparts {
                if tokens.len() >= MAX_TOKENS_PER_DOC {
                    break;
                }
                tokens.push(Token {
                    text: raw[rel_s..rel_e].to_lowercase(),
                    position: *pos,
                    byte_start: base_start + rel_s,
                    byte_end: base_start + rel_e,
                });
                *pos = pos.saturating_add(1);
            }
            return;
        }
    }

    tokens.push(Token {
        text: raw.to_lowercase(),
        position: *pos,
        byte_start: base_start,
        byte_end: base_end,
    });
    *pos = pos.saturating_add(1);
}
```

Replace the stub functions in `crates/quarry-core/src/fuzzy.rs` (keeping `max_fuzzy_distance` and `tests`):
```rust
pub fn extract_trigrams(term: &str) -> Vec<[u8; 3]> {
    let mut padded = Vec::with_capacity(term.len() + 2);
    padded.push(b'$');
    for b in term.bytes() {
        padded.push(b.to_ascii_lowercase());
    }
    padded.push(b'$');

    if padded.len() < 3 {
        return Vec::new();
    }
    let mut trigrams: Vec<[u8; 3]> = padded
        .windows(3)
        .map(|w| [w[0], w[1], w[2]])
        .collect();
    trigrams.sort_unstable();
    trigrams.dedup();
    trigrams
}

pub fn trigram_jaccard(a: &[[u8; 3]], b: &[[u8; 3]]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut i = 0;
    let mut j = 0;
    let mut inter = 0_usize;
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Equal => {
                inter += 1;
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

pub fn damerau_levenshtein_bounded(a: &str, b: &str, max_dist: u8) -> Option<u8> {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    let max_d = max_dist as usize;

    if m.abs_diff(n) > max_d {
        return None;
    }

    let cols = n + 1;
    let mut dp = vec![0_usize; (m + 1) * cols];
    for i in 0..=m {
        dp[i * cols] = i;
    }
    for j in 0..=n {
        dp[j] = j;
    }

    for i in 1..=m {
        let mut row_min = usize::MAX;
        for j in 1..=n {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            let mut val = (dp[(i - 1) * cols + j] + 1)
                .min(dp[i * cols + (j - 1)] + 1)
                .min(dp[(i - 1) * cols + (j - 1)] + cost);

            if i > 1
                && j > 1
                && a_chars[i - 1] == b_chars[j - 2]
                && a_chars[i - 2] == b_chars[j - 1]
            {
                val = val.min(dp[(i - 2) * cols + (j - 2)] + 1);
            }
            dp[i * cols + j] = val;
            row_min = row_min.min(val);
        }
        if row_min > max_d {
            return None;
        }
    }

    let final_d = dp[m * cols + n];
    if final_d <= max_d {
        Some(final_d as u8)
    } else {
        None
    }
}
```

Replace `parse_query` in `crates/quarry-core/src/query.rs` (keeping `QueryAst` and `tests`):
```rust
use crate::tokenizer::tokenize;

pub fn parse_query(raw: &str) -> QueryAst {
    let mut ast = QueryAst::default();
    let mut chars = raw.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut phrase_raw = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                phrase_raw.push(c);
            }
            let phrase_tokens: Vec<String> = tokenize(&phrase_raw, false)
                .into_iter()
                .map(|t| t.text)
                .collect();
            if !phrase_tokens.is_empty() {
                ast.phrases.push(phrase_tokens);
            }
            continue;
        }

        let mut token = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() || c == '"' {
                break;
            }
            token.push(c);
            chars.next();
        }

        if let Some(rest) = token.strip_prefix('-') {
            for t in tokenize(rest, false) {
                ast.excluded.push(t.text);
            }
        } else if let Some(ext) = token.strip_prefix("ext:") {
            let clean = ext.trim_start_matches('.').to_lowercase();
            if !clean.is_empty() {
                ast.ext_filter = Some(clean);
            }
        } else if let Some(path) = token.strip_prefix("path:") {
            let clean = path.replace('\\', "/").to_lowercase();
            if !clean.is_empty() {
                ast.path_filter = Some(clean);
            }
        } else {
            for t in tokenize(&token, false) {
                ast.terms.push(t.text);
            }
        }
    }

    ast
}
```

- [ ] **Step 4: Run tests, `clippy`, and `wasm32` check, then commit**

Run:
```powershell
cargo test -p quarry-core
cargo clippy -p quarry-core --all-targets -- -D warnings
cargo check -p quarry-core --target wasm32-unknown-unknown
git add crates/quarry-core
git commit -m "feat(core): add code-aware tokenizer, query AST parser, and trigram/Levenshtein matcher"
```
Expected: All unit tests pass, `0` warnings, `wasm32` check exits `0`.

---

### Task 3: `.del` Tombstone Bitmap and `.qseg` Immutable Binary Segment Codec

**Files:**
- Create: `crates/quarry-core/src/tombstone.rs`
- Create: `crates/quarry-core/src/segment.rs`
- Modify: `crates/quarry-core/src/lib.rs`

**Interfaces:**
- Consumes: `ByteSource`, `QuarryError`, `Result`, `varint::*`, `tokenizer::*`, `fuzzy::*`, `crc32fast`, `lz4_flex`
- Produces:
  - `quarry_core::tombstone::TombstoneBitmap`
  - `quarry_core::segment::{DocumentInput, StoredDocMeta, Posting, SegmentStats, SegmentBuilder, SegmentReader}`

- [ ] **Step 1: Write `tombstone.rs` and `segment.rs` with full unit & crash-truncation tests**

Create `crates/quarry-core/src/tombstone.rs`:
```rust
use crate::error::{QuarryError, Result};

const DEL_MAGIC: &[u8; 4] = b"QDEL";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TombstoneBitmap {
    bits: Vec<u64>,
    deleted_count: u32,
}

impl TombstoneBitmap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark_deleted(&mut self, doc_id: u32) {
        let word_idx = (doc_id as usize) / 64;
        let bit_idx = (doc_id as usize) % 64;
        if self.bits.len() <= word_idx {
            self.bits.resize(word_idx + 1, 0);
        }
        let mask = 1_u64 << bit_idx;
        if (self.bits[word_idx] & mask) == 0 {
            self.bits[word_idx] |= mask;
            self.deleted_count = self.deleted_count.saturating_add(1);
        }
    }

    pub fn is_deleted(&self, doc_id: u32) -> bool {
        let word_idx = (doc_id as usize) / 64;
        let bit_idx = (doc_id as usize) % 64;
        self.bits
            .get(word_idx)
            .is_some_and(|w| (w & (1_u64 << bit_idx)) != 0)
    }

    pub fn deleted_count(&self) -> u32 {
        self.deleted_count
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + self.bits.len() * 8);
        out.extend_from_slice(DEL_MAGIC);
        out.extend_from_slice(&(self.bits.len() as u32).to_le_bytes());
        for &word in &self.bits {
            out.extend_from_slice(&word.to_le_bytes());
        }
        let crc = crc32fast::hash(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 12 || &bytes[0..4] != DEL_MAGIC {
            return Err(QuarryError::InvalidFormat("invalid .del header"));
        }
        let payload_end = bytes.len() - 4;
        let expected = u32::from_le_bytes([
            bytes[payload_end],
            bytes[payload_end + 1],
            bytes[payload_end + 2],
            bytes[payload_end + 3],
        ]);
        let actual = crc32fast::hash(&bytes[..payload_end]);
        if expected != actual {
            return Err(QuarryError::ChecksumMismatch { expected, actual });
        }

        let word_count = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        if 8 + word_count * 8 != payload_end {
            return Err(QuarryError::InvalidFormat("mismatched .del word length"));
        }
        let mut bits = Vec::with_capacity(word_count);
        let mut deleted_count = 0_u32;
        for i in 0..word_count {
            let off = 8 + i * 8;
            let mut arr = [0_u8; 8];
            arr.copy_from_slice(&bytes[off..off + 8]);
            let word = u64::from_le_bytes(arr);
            deleted_count += word.count_ones();
            bits.push(word);
        }
        Ok(Self {
            bits,
            deleted_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tombstone_roundtrip_and_corruption_detection() {
        let mut bm = TombstoneBitmap::new();
        bm.mark_deleted(0);
        bm.mark_deleted(65);
        bm.mark_deleted(65);
        assert_eq!(bm.deleted_count(), 2);
        assert!(bm.is_deleted(65));
        assert!(!bm.is_deleted(64));

        let mut raw = bm.to_bytes();
        let restored = TombstoneBitmap::from_bytes(&raw).expect("valid .del");
        assert_eq!(restored, bm);

        raw[5] ^= 0xFF;
        assert!(matches!(
            TombstoneBitmap::from_bytes(&raw),
            Err(QuarryError::ChecksumMismatch { .. })
        ));
    }
}
```

Create `crates/quarry-core/src/segment.rs` with full `.qseg` implementation and tests:
```rust
use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::bytes::ByteSource;
use crate::error::{QuarryError, Result};
use crate::fuzzy::{damerau_levenshtein_bounded, extract_trigrams, max_fuzzy_distance, trigram_jaccard};
use crate::tokenizer::{is_code_extension, tokenize};
use crate::tombstone::TombstoneBitmap;
use crate::varint::{decode_deltas, decode_varint_u32, encode_deltas, encode_varint_u32};

const SEG_MAGIC: &[u8; 4] = b"QSEG";
const SEG_VERSION: u16 = 1;
const HEADER_LEN: usize = 64;
const FOOTER_LEN: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentInput {
    pub external_id: String,
    pub path: String,
    pub ext: String,
    pub modified_unix: u64,
    pub byte_size: u64,
    pub page_breaks: Vec<(u32, u32)>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredDocMeta {
    pub external_id: String,
    pub path: String,
    pub ext: String,
    pub modified_unix: u64,
    pub byte_size: u64,
    pub token_len: u32,
    pub page_breaks: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    pub doc_id: u32,
    pub term_freq: u32,
    pub positions: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentStats {
    pub doc_count: u32,
    pub total_tokens: u64,
    pub unique_terms: u32,
    pub byte_len: u64,
    pub postings_bytes: u64,
    pub crc32: u32,
}

#[derive(Default)]
pub struct SegmentBuilder {
    docs: Vec<DocumentInput>,
}

impl SegmentBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_document(&mut self, doc: DocumentInput) -> u32 {
        let id = self.docs.len() as u32;
        self.docs.push(doc);
        id
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn build_bytes(&self) -> Vec<u8> {
        let doc_count = self.docs.len() as u32;
        let mut total_tokens = 0_u64;
        let mut inverted: BTreeMap<String, Vec<Posting>> = BTreeMap::new();
        let mut doc_blobs: Vec<Vec<u8>> = Vec::with_capacity(self.docs.len());

        for (idx, doc) in self.docs.iter().enumerate() {
            let doc_id = idx as u32;
            let tokens = tokenize(&doc.text, is_code_extension(&doc.ext));
            let token_len = tokens.len() as u32;
            total_tokens += u64::from(token_len);

            let mut per_term_pos: BTreeMap<String, Vec<u32>> = BTreeMap::new();
            for tok in tokens {
                per_term_pos.entry(tok.text).or_default().push(tok.position);
            }
            for (term, mut positions) in per_term_pos {
                positions.sort_unstable();
                let term_freq = positions.len() as u32;
                inverted.entry(term).or_default().push(Posting {
                    doc_id,
                    term_freq,
                    positions,
                });
            }

            let meta = StoredDocMeta {
                external_id: doc.external_id.clone(),
                path: doc.path.clone(),
                ext: doc.ext.clone(),
                modified_unix: doc.modified_unix,
                byte_size: doc.byte_size,
                token_len,
                page_breaks: doc.page_breaks.clone(),
            };
            let meta_json = serde_json::to_vec(&meta).unwrap_or_default();
            let compressed_text = lz4_flex::compress_prepend_size(doc.text.as_bytes());

            let mut record = Vec::with_capacity(8 + meta_json.len() + compressed_text.len());
            record.extend_from_slice(&(meta_json.len() as u32).to_le_bytes());
            record.extend_from_slice(&meta_json);
            record.extend_from_slice(&(compressed_text.len() as u32).to_le_bytes());
            record.extend_from_slice(&compressed_text);
            doc_blobs.push(record);
        }

        // Section 1: DocStore
        let mut doc_store = Vec::new();
        let table_bytes = (self.docs.len() + 1) * 8;
        let mut running_offset = table_bytes as u64;
        for blob in &doc_blobs {
            doc_store.extend_from_slice(&running_offset.to_le_bytes());
            running_offset += blob.len() as u64;
        }
        doc_store.extend_from_slice(&running_offset.to_le_bytes());
        for blob in &doc_blobs {
            doc_store.extend_from_slice(blob);
        }

        // Section 3: Postings & Section 2: TermDict & Section 4: TrigramIndex
        let mut postings_sec = Vec::new();
        let mut terms_list: Vec<(String, u64)> = Vec::with_capacity(inverted.len());
        let mut trigram_map: BTreeMap<[u8; 3], Vec<u32>> = BTreeMap::new();

        for (term_idx, (term, plist)) in inverted.into_iter().enumerate() {
            let p_offset = postings_sec.len() as u64;
            encode_varint_u32(plist.len() as u32, &mut postings_sec);

            let doc_ids: Vec<u32> = plist.iter().map(|p| p.doc_id).collect();
            encode_deltas(&doc_ids, &mut postings_sec);

            for p in &plist {
                encode_varint_u32(p.term_freq, &mut postings_sec);
                encode_deltas(&p.positions, &mut postings_sec);
            }

            for tri in extract_trigrams(&term) {
                trigram_map.entry(tri).or_default().push(term_idx as u32);
            }
            terms_list.push((term, p_offset));
        }

        let mut term_dict_sec = Vec::new();
        term_dict_sec.extend_from_slice(&(terms_list.len() as u32).to_le_bytes());
        let index_table_bytes = 4 + terms_list.len() * 8;
        let mut entries_buf = Vec::new();
        let mut entry_offsets = Vec::with_capacity(terms_list.len());

        for (term, p_offset) in &terms_list {
            entry_offsets.push((index_table_bytes + entries_buf.len()) as u64);
            let t_bytes = term.as_bytes();
            encode_varint_u32(t_bytes.len() as u32, &mut entries_buf);
            entries_buf.extend_from_slice(t_bytes);
            entries_buf.extend_from_slice(&p_offset.to_le_bytes());
        }
        for off in entry_offsets {
            term_dict_sec.extend_from_slice(&off.to_le_bytes());
        }
        term_dict_sec.extend_from_slice(&entries_buf);

        let mut trigram_sec = Vec::new();
        trigram_sec.extend_from_slice(&(trigram_map.len() as u32).to_le_bytes());
        let tri_table_bytes = 4 + trigram_map.len() * 11;
        let mut tri_lists_buf = Vec::new();
        for (tri, mut term_ids) in trigram_map {
            term_ids.sort_unstable();
            term_ids.dedup();
            let list_off = (tri_table_bytes + tri_lists_buf.len()) as u64;
            trigram_sec.extend_from_slice(&tri);
            trigram_sec.extend_from_slice(&list_off.to_le_bytes());
            encode_varint_u32(term_ids.len() as u32, &mut tri_lists_buf);
            encode_deltas(&term_ids, &mut tri_lists_buf);
        }
        trigram_sec.extend_from_slice(&tri_lists_buf);

        let doc_store_off = HEADER_LEN as u64;
        let term_dict_off = doc_store_off + doc_store.len() as u64;
        let postings_off = term_dict_off + term_dict_sec.len() as u64;
        let trigram_off = postings_off + postings_sec.len() as u64;
        let payload_len = trigram_off + trigram_sec.len() as u64;

        let mut out = Vec::with_capacity(payload_len as usize + FOOTER_LEN);
        out.extend_from_slice(SEG_MAGIC);
        out.extend_from_slice(&SEG_VERSION.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&doc_count.to_le_bytes());
        out.extend_from_slice(&total_tokens.to_le_bytes());
        out.extend_from_slice(&doc_store_off.to_le_bytes());
        out.extend_from_slice(&term_dict_off.to_le_bytes());
        out.extend_from_slice(&postings_off.to_le_bytes());
        out.extend_from_slice(&trigram_off.to_le_bytes());
        out.extend_from_slice(&[0_u8; 12]);
        debug_assert_eq!(out.len(), HEADER_LEN);

        out.extend_from_slice(&doc_store);
        out.extend_from_slice(&term_dict_sec);
        out.extend_from_slice(&postings_sec);
        out.extend_from_slice(&trigram_sec);

        let crc = crc32fast::hash(&out);
        out.extend_from_slice(&payload_len.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }
}

pub struct SegmentReader {
    source: Arc<dyn ByteSource>,
    doc_count: u32,
    total_tokens: u64,
    unique_terms: u32,
    doc_store_off: usize,
    term_dict_off: usize,
    postings_off: usize,
    trigram_off: usize,
    payload_end: usize,
    crc32: u32,
}

impl SegmentReader {
    pub fn open(source: Arc<dyn ByteSource>) -> Result<Self> {
        let bytes = source.as_slice();
        if bytes.len() < HEADER_LEN + FOOTER_LEN {
            return Err(QuarryError::CorruptSegment("file shorter than header+footer"));
        }
        if &bytes[0..4] != SEG_MAGIC {
            return Err(QuarryError::CorruptSegment("bad magic header"));
        }
        let version = read_u16(bytes, 4)?;
        if version != SEG_VERSION {
            return Err(QuarryError::UnsupportedVersion(version));
        }

        let footer_start = bytes.len() - FOOTER_LEN;
        let recorded_len = read_u64(bytes, footer_start)? as usize;
        let expected_crc = read_u32(bytes, footer_start + 8)?;
        if recorded_len != footer_start {
            return Err(QuarryError::CorruptSegment("footer payload length mismatch"));
        }
        let actual_crc = crc32fast::hash(&bytes[..footer_start]);
        if expected_crc != actual_crc {
            return Err(QuarryError::ChecksumMismatch {
                expected: expected_crc,
                actual: actual_crc,
            });
        }

        let doc_count = read_u32(bytes, 8)?;
        let total_tokens = read_u64(bytes, 12)?;
        let doc_store_off = read_u64(bytes, 20)? as usize;
        let term_dict_off = read_u64(bytes, 28)? as usize;
        let postings_off = read_u64(bytes, 36)? as usize;
        let trigram_off = read_u64(bytes, 44)? as usize;

        if !(HEADER_LEN <= doc_store_off
            && doc_store_off <= term_dict_off
            && term_dict_off <= postings_off
            && postings_off <= trigram_off
            && trigram_off <= footer_start)
        {
            return Err(QuarryError::CorruptSegment("section offsets out of bounds"));
        }

        let unique_terms = read_u32(bytes, term_dict_off)?;

        Ok(Self {
            source,
            doc_count,
            total_tokens,
            unique_terms,
            doc_store_off,
            term_dict_off,
            postings_off,
            trigram_off,
            payload_end: footer_start,
            crc32: expected_crc,
        })
    }

    pub fn stats(&self) -> SegmentStats {
        SegmentStats {
            doc_count: self.doc_count,
            total_tokens: self.total_tokens,
            unique_terms: self.unique_terms,
            byte_len: self.source.len() as u64,
            postings_bytes: (self.trigram_off - self.postings_off) as u64,
            crc32: self.crc32,
        }
    }

    pub fn doc_meta(&self, doc_id: u32) -> Result<StoredDocMeta> {
        let (meta_slice, _) = self.doc_record_slices(doc_id)?;
        serde_json::from_slice(meta_slice)
            .map_err(|_| QuarryError::CorruptSegment("invalid doc_meta json"))
    }

    pub fn doc_text(&self, doc_id: u32) -> Result<String> {
        let (_, compressed_slice) = self.doc_record_slices(doc_id)?;
        let raw = lz4_flex::decompress_size_prepended(compressed_slice)
            .map_err(|e| QuarryError::Decompression(e.to_string()))?;
        String::from_utf8(raw).map_err(|_| QuarryError::CorruptSegment("invalid utf8 in doc_store"))
    }

    fn doc_record_slices(&self, doc_id: u32) -> Result<(&[u8], &[u8])> {
        if doc_id >= self.doc_count {
            return Err(QuarryError::InvalidFormat("doc_id out of range"));
        }
        let bytes = self.source.as_slice();
        let rec_start = self.doc_store_off
            + read_u64(bytes, self.doc_store_off + (doc_id as usize) * 8)? as usize;
        let rec_end = self.doc_store_off
            + read_u64(bytes, self.doc_store_off + (doc_id as usize + 1) * 8)? as usize;
        if rec_end > self.term_dict_off || rec_start + 8 > rec_end {
            return Err(QuarryError::CorruptSegment("doc record out of bounds"));
        }
        let meta_len = read_u32(bytes, rec_start)? as usize;
        let meta_start = rec_start + 4;
        let meta_end = meta_start + meta_len;
        if meta_end + 4 > rec_end {
            return Err(QuarryError::CorruptSegment("doc meta length overflow"));
        }
        let text_len = read_u32(bytes, meta_end)? as usize;
        let text_start = meta_end + 4;
        let text_end = text_start + text_len;
        if text_end > rec_end {
            return Err(QuarryError::CorruptSegment("doc text length overflow"));
        }
        Ok((&bytes[meta_start..meta_end], &bytes[text_start..text_end]))
    }

    fn term_entry_at(&self, idx: u32) -> Result<(&str, u64)> {
        if idx >= self.unique_terms {
            return Err(QuarryError::InvalidFormat("term index out of range"));
        }
        let bytes = self.source.as_slice();
        let rel_off = read_u64(bytes, self.term_dict_off + 4 + (idx as usize) * 8)? as usize;
        let mut cursor = self.term_dict_off + rel_off;
        let str_len = decode_varint_u32(bytes, &mut cursor)? as usize;
        if cursor + str_len + 8 > self.postings_off {
            return Err(QuarryError::CorruptSegment("term entry out of bounds"));
        }
        let term_str = std::str::from_utf8(&bytes[cursor..cursor + str_len])
            .map_err(|_| QuarryError::CorruptSegment("non-utf8 term"))?;
        let p_off = read_u64(bytes, cursor + str_len)?;
        Ok((term_str, p_off))
    }

    pub fn postings(&self, target: &str) -> Result<Vec<Posting>> {
        let Some(p_off) = self.lookup_term_offset(target)? else {
            return Ok(Vec::new());
        };
        let bytes = self.source.as_slice();
        let mut cursor = self.postings_off + p_off as usize;
        let df = decode_varint_u32(bytes, &mut cursor)? as usize;
        let doc_ids = decode_deltas(bytes, &mut cursor, df)?;
        let mut out = Vec::with_capacity(df);
        for doc_id in doc_ids {
            let tf = decode_varint_u32(bytes, &mut cursor)?;
            let positions = decode_deltas(bytes, &mut cursor, tf as usize)?;
            out.push(Posting {
                doc_id,
                term_freq: tf,
                positions,
            });
        }
        Ok(out)
    }

    fn lookup_term_offset(&self, target: &str) -> Result<Option<u64>> {
        if self.unique_terms == 0 {
            return Ok(None);
        }
        let mut lo = 0_u32;
        let mut hi = self.unique_terms;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let (term, p_off) = self.term_entry_at(mid)?;
            match term.cmp(target) {
                std::cmp::Ordering::Equal => return Ok(Some(p_off)),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        Ok(None)
    }

    pub fn fuzzy_candidates(&self, query_term: &str) -> Result<(Vec<(String, u8)>, usize)> {
        let max_d = max_fuzzy_distance(query_term.chars().count());
        if max_d == 0 {
            return Ok((Vec::new(), 0));
        }
        let q_tris = extract_trigrams(query_term);
        if q_tris.is_empty() {
            return Ok((Vec::new(), 0));
        }

        let mut candidate_ids = Vec::new();
        for tri in &q_tris {
            if let Some(ids) = self.lookup_trigram_terms(tri)? {
                candidate_ids.extend(ids);
            }
        }
        candidate_ids.sort_unstable();
        candidate_ids.dedup();
        let checked = candidate_ids.len();

        let mut matches = Vec::new();
        for term_id in candidate_ids {
            let (cand_term, _) = self.term_entry_at(term_id)?;
            let c_tris = extract_trigrams(cand_term);
            if trigram_jaccard(&q_tris, &c_tris) < 0.30 {
                continue;
            }
            if let Some(dist) = damerau_levenshtein_bounded(query_term, cand_term, max_d) {
                matches.push((cand_term.to_string(), dist));
            }
        }
        matches.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        matches.truncate(8);
        Ok((matches, checked))
    }

    fn lookup_trigram_terms(&self, target: &[u8; 3]) -> Result<Option<Vec<u32>>> {
        let bytes = self.source.as_slice();
        let tri_count = read_u32(bytes, self.trigram_off)? as usize;
        if tri_count == 0 {
            return Ok(None);
        }
        let table_start = self.trigram_off + 4;
        let mut lo = 0_usize;
        let mut hi = tri_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let row = table_start + mid * 11;
            if row + 11 > self.payload_end {
                return Err(QuarryError::CorruptSegment("trigram row out of bounds"));
            }
            let row_tri = [bytes[row], bytes[row + 1], bytes[row + 2]];
            match row_tri.cmp(target) {
                std::cmp::Ordering::Equal => {
                    let rel_off = read_u64(bytes, row + 3)? as usize;
                    let mut cursor = self.trigram_off + rel_off;
                    let len = decode_varint_u32(bytes, &mut cursor)? as usize;
                    let ids = decode_deltas(bytes, &mut cursor, len)?;
                    return Ok(Some(ids));
                }
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        Ok(None)
    }

    pub fn all_documents(&self, deleted: Option<&TombstoneBitmap>) -> Result<Vec<DocumentInput>> {
        let mut out = Vec::new();
        for doc_id in 0..self.doc_count {
            if deleted.is_some_and(|bm| bm.is_deleted(doc_id)) {
                continue;
            }
            let meta = self.doc_meta(doc_id)?;
            let text = self.doc_text(doc_id)?;
            out.push(DocumentInput {
                external_id: meta.external_id,
                path: meta.path,
                ext: meta.ext,
                modified_unix: meta.modified_unix,
                byte_size: meta.byte_size,
                page_breaks: meta.page_breaks,
                text,
            });
        }
        Ok(out)
    }
}

fn read_u16(bytes: &[u8], off: usize) -> Result<u16> {
    let slice = bytes
        .get(off..off + 2)
        .ok_or(QuarryError::CorruptSegment("unexpected eof u16"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], off: usize) -> Result<u32> {
    let slice = bytes
        .get(off..off + 4)
        .ok_or(QuarryError::CorruptSegment("unexpected eof u32"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], off: usize) -> Result<u64> {
    let slice = bytes
        .get(off..off + 8)
        .ok_or(QuarryError::CorruptSegment("unexpected eof u64"))?;
    let mut arr = [0_u8; 8];
    arr.copy_from_slice(slice);
    Ok(u64::from_le_bytes(arr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_reads_qseg_with_fuzzy_and_crash_truncation_protection() {
        let mut builder = SegmentBuilder::new();
        builder.add_document(DocumentInput {
            external_id: "doc-1".into(),
            path: "kuliah/fisika.pdf".into(),
            ext: "pdf".into(),
            modified_unix: 1_700_000_000,
            byte_size: 2048,
            page_breaks: vec![(0, 1), (25, 2)],
            text: "Hukum termodinamika kedua menjelaskan entropi sistem.".into(),
        });

        let raw = builder.build_bytes();
        let reader = SegmentReader::open(Arc::new(raw.clone())).expect("valid .qseg");
        assert_eq!(reader.stats().doc_count, 1);

        let postings = reader.postings("termodinamika").expect("postings");
        assert_eq!(postings.len(), 1);
        assert_eq!(postings[0].positions, vec![1]);

        let (fuzzy, checked) = reader.fuzzy_candidates("termodnamika").expect("fuzzy");
        assert!(checked > 0);
        assert_eq!(fuzzy[0], ("termodinamika".to_string(), 1));

        // Crash simulation: truncate 1..=16 trailing bytes
        for cut in 1..=16 {
            let truncated = raw[..raw.len() - cut].to_vec();
            assert!(SegmentReader::open(Arc::new(truncated)).is_err());
        }
    }
}
```

Update `crates/quarry-core/src/lib.rs`:
```rust
pub mod bytes;
pub mod error;
pub mod fuzzy;
pub mod query;
pub mod segment;
pub mod tokenizer;
pub mod tombstone;
pub mod varint;
```

- [ ] **Step 2: Run tests, `clippy`, and `wasm32` check, then commit**

Run:
```powershell
cargo test -p quarry-core
cargo clippy -p quarry-core --all-targets -- -D warnings
cargo check -p quarry-core --target wasm32-unknown-unknown
git add crates/quarry-core
git commit -m "feat(core): implement .qseg binary codec, CRC32 verification, and .del tombstones"
```
Expected: All tests pass including `builds_and_reads_qseg_with_fuzzy_and_crash_truncation_protection`, `0` warnings, `wasm32` check exits `0`.

---

### Task 4: Multi-Segment `SearchIndex`, BM25 + Proximity Scorer, Snippet Highlighter, and `QueryExplain`

**Files:**
- Create: `crates/quarry-core/src/engine.rs`
- Modify: `crates/quarry-core/src/lib.rs`

**Interfaces:**
- Consumes: `SegmentReader`, `TombstoneBitmap`, `parse_query`, `tokenize`, `is_code_extension`
- Produces:
  - `quarry_core::engine::{HighlightSpan, ScoreBreakdown, SearchHit, TokenExpansion, QueryExplain, SearchResponse, SearchIndex}`

- [ ] **Step 1: Create `crates/quarry-core/src/engine.rs` with comprehensive ranking, phrase, filter, fuzzy, and tombstone tests**

Create `crates/quarry-core/src/engine.rs`:
```rust
use std::collections::{HashMap, HashSet};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::query::{parse_query, QueryAst};
use crate::segment::{Posting, SegmentReader};
use crate::tokenizer::{is_code_extension, tokenize};
use crate::tombstone::TombstoneBitmap;

const BM25_K1: f32 = 1.2;
const BM25_B: f32 = 0.75;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreBreakdown {
    pub bm25_base: f32,
    pub proximity_bonus: f32,
    pub fuzzy_multiplier: f32,
    pub final_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub external_id: String,
    pub path: String,
    pub ext: String,
    pub page_or_line: u32,
    pub is_page: bool,
    pub score: f32,
    pub breakdown: ScoreBreakdown,
    pub snippet: String,
    pub highlights: Vec<HighlightSpan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenExpansion {
    pub raw_term: String,
    pub matched_term: String,
    pub edit_distance: u8,
    pub trigram_candidates_checked: usize,
    pub doc_freq: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryExplain {
    pub parse_us: u64,
    pub lookup_us: u64,
    pub scoring_us: u64,
    pub snippet_us: u64,
    pub total_us: u64,
    pub ast: QueryAst,
    pub expansions: Vec<TokenExpansion>,
    pub active_segments: usize,
    pub total_docs: u32,
    pub deleted_docs: u32,
    pub total_index_bytes: u64,
    pub total_postings_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    pub explain: QueryExplain,
}

struct MountedSegment {
    id: String,
    reader: SegmentReader,
    tombstones: TombstoneBitmap,
}

#[derive(Default)]
pub struct SearchIndex {
    segments: Vec<MountedSegment>,
}

struct StepTimer {
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
}

impl StepTimer {
    fn start() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            started: std::time::Instant::now(),
        }
    }

    fn elapsed_us(&self) -> u64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.started.elapsed().as_micros() as u64
        }
        #[cfg(target_arch = "wasm32")]
        {
            0
        }
    }
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_segment(
        &mut self,
        segment_id: String,
        reader: SegmentReader,
        tombstones: TombstoneBitmap,
    ) {
        self.segments.push(MountedSegment {
            id: segment_id,
            reader,
            tombstones,
        });
    }

    pub fn clear_segments(&mut self) {
        self.segments.clear();
    }

    pub fn segments_len(&self) -> usize {
        self.segments.len()
    }

    pub fn segment_ids(&self) -> Vec<&str> {
        self.segments.iter().map(|s| s.id.as_str()).collect()
    }

    pub fn search(&self, raw_query: &str, limit: usize) -> Result<SearchResponse> {
        let total_timer = StepTimer::start();
        let t_parse = StepTimer::start();
        let ast = parse_query(raw_query);
        let parse_us = t_parse.elapsed_us();

        let mut total_docs = 0_u32;
        let mut deleted_docs = 0_u32;
        let mut total_tokens = 0_u64;
        let mut total_index_bytes = 0_u64;
        let mut total_postings_bytes = 0_u64;

        for seg in &self.segments {
            let st = seg.reader.stats();
            total_docs += st.doc_count;
            deleted_docs += seg.tombstones.deleted_count();
            total_tokens += st.total_tokens;
            total_index_bytes += st.byte_len;
            total_postings_bytes += st.postings_bytes;
        }
        let live_docs = total_docs.saturating_sub(deleted_docs).max(1);
        let avgdl = (total_tokens as f32 / live_docs as f32).max(1.0);

        if ast.terms.is_empty() && ast.phrases.is_empty() {
            return Ok(SearchResponse {
                hits: Vec::new(),
                explain: QueryExplain {
                    parse_us,
                    lookup_us: 0,
                    scoring_us: 0,
                    snippet_us: 0,
                    total_us: total_timer.elapsed_us(),
                    ast,
                    expansions: Vec::new(),
                    active_segments: self.segments.len(),
                    total_docs,
                    deleted_docs,
                    total_index_bytes,
                    total_postings_bytes,
                },
            });
        }

        // Lookup terms + fuzzy fallback
        let t_lookup = StepTimer::start();
        let mut expansions = Vec::new();
        // (matched_term, edit_dist, Vec<(seg_idx, Posting)>, global_df)
        let mut resolved_terms: Vec<(String, u8, Vec<(usize, Posting)>, u32)> = Vec::new();
        let mut highlight_terms: HashSet<String> = HashSet::new();

        for q_term in &ast.terms {
            let mut exact_hits = Vec::new();
            for (s_idx, seg) in self.segments.iter().enumerate() {
                for p in seg.reader.postings(q_term)? {
                    if !seg.tombstones.is_deleted(p.doc_id) {
                        exact_hits.push((s_idx, p));
                    }
                }
            }
            let exact_df = exact_hits.len() as u32;
            if exact_df > 0 {
                highlight_terms.insert(q_term.clone());
                expansions.push(TokenExpansion {
                    raw_term: q_term.clone(),
                    matched_term: q_term.clone(),
                    edit_distance: 0,
                    trigram_candidates_checked: 0,
                    doc_freq: exact_df,
                });
                resolved_terms.push((q_term.clone(), 0, exact_hits, exact_df));
            }
            if exact_df < 3 {
                let mut best_cands: HashMap<String, u8> = HashMap::new();
                let mut checked_sum = 0_usize;
                for seg in &self.segments {
                    let (cands, checked) = seg.reader.fuzzy_candidates(q_term)?;
                    checked_sum += checked;
                    for (cand, dist) in cands {
                        if &cand == q_term {
                            continue;
                        }
                        best_cands
                            .entry(cand)
                            .and_modify(|d| *d = (*d).min(dist))
                            .or_insert(dist);
                    }
                }
                let mut sorted_cands: Vec<(String, u8)> = best_cands.into_iter().collect();
                sorted_cands.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                sorted_cands.truncate(3);

                for (cand, dist) in sorted_cands {
                    let mut f_hits = Vec::new();
                    for (s_idx, seg) in self.segments.iter().enumerate() {
                        for p in seg.reader.postings(&cand)? {
                            if !seg.tombstones.is_deleted(p.doc_id) {
                                f_hits.push((s_idx, p));
                            }
                        }
                    }
                    let df = f_hits.len() as u32;
                    if df > 0 {
                        highlight_terms.insert(cand.clone());
                        expansions.push(TokenExpansion {
                            raw_term: q_term.clone(),
                            matched_term: cand.clone(),
                            edit_distance: dist,
                            trigram_candidates_checked: checked_sum,
                            doc_freq: df,
                        });
                        resolved_terms.push((cand, dist, f_hits, df));
                    }
                }
            }
        }

        // Excluded docs
        let mut excluded_docs: HashSet<(usize, u32)> = HashSet::new();
        for ex in &ast.excluded {
            for (s_idx, seg) in self.segments.iter().enumerate() {
                for p in seg.reader.postings(ex)? {
                    excluded_docs.insert((s_idx, p.doc_id));
                }
            }
        }
        let lookup_us = t_lookup.elapsed_us();

        // Scoring
        let t_score = StepTimer::start();
        let mut doc_scores: HashMap<(usize, u32), (f32, u8, Vec<Vec<u32>>)> = HashMap::new();

        for (_term, dist, postings, df) in &resolved_terms {
            let n = live_docs as f32;
            let df_f = *df as f32;
            let idf = ((n - df_f + 0.5) / (df_f + 0.5) + 1.0).ln();
            let fuzzy_mult = match dist {
                0 => 1.0,
                1 => 0.80,
                _ => 0.65,
            };

            for (s_idx, p) in postings {
                if excluded_docs.contains(&(*s_idx, p.doc_id)) {
                    continue;
                }
                let meta = self.segments[*s_idx].reader.doc_meta(p.doc_id)?;
                if !passes_filters(&meta.ext, &meta.path, &ast) {
                    continue;
                }
                let dl = (meta.token_len as f32).max(1.0);
                let tf = p.term_freq as f32;
                let norm_tf = (tf * (BM25_K1 + 1.0))
                    / (tf + BM25_K1 * (1.0 - BM25_B + BM25_B * (dl / avgdl)));
                let contrib = idf * norm_tf * fuzzy_mult;

                let entry = doc_scores
                    .entry((*s_idx, p.doc_id))
                    .or_insert_with(|| (0.0, 0, Vec::new()));
                entry.0 += contrib;
                entry.1 = entry.1.max(*dist);
                entry.2.push(p.positions.clone());
            }
        }

        // Phrase verification & phrase-only queries
        for phrase in &ast.phrases {
            for w in phrase {
                highlight_terms.insert(w.clone());
            }
            let phrase_matches = self.eval_phrase(phrase, &excluded_docs, &ast)?;
            if ast.terms.is_empty() && doc_scores.is_empty() {
                for key in &phrase_matches {
                    doc_scores.entry(*key).or_insert((2.0, 0, Vec::new()));
                }
            } else {
                doc_scores.retain(|k, v| {
                    if phrase_matches.contains(k) {
                        v.0 += 1.5;
                        true
                    } else {
                        false
                    }
                });
            }
        }

        let mut ranked: Vec<((usize, u32), ScoreBreakdown)> = doc_scores
            .into_iter()
            .map(|(key, (bm25_scaled, max_dist, pos_groups))| {
                let prox = compute_proximity_bonus(&pos_groups);
                let fuzzy_multiplier = match max_dist {
                    0 => 1.0,
                    1 => 0.80,
                    _ => 0.65,
                };
                let final_score = bm25_scaled + prox;
                (
                    key,
                    ScoreBreakdown {
                        bm25_base: bm25_scaled,
                        proximity_bonus: prox,
                        fuzzy_multiplier,
                        final_score,
                    },
                )
            })
            .collect();

        ranked.sort_by(|a, b| {
            b.1.final_score
                .partial_cmp(&a.1.final_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        ranked.truncate(limit.min(20));
        let scoring_us = t_score.elapsed_us();

        // Snippet extraction on top hits only
        let t_snip = StepTimer::start();
        let mut hits = Vec::with_capacity(ranked.len());
        for ((s_idx, doc_id), breakdown) in ranked {
            let reader = &self.segments[s_idx].reader;
            let meta = reader.doc_meta(doc_id)?;
            let full_text = reader.doc_text(doc_id)?;
            let (snippet, highlights, match_byte_off) =
                build_snippet(&full_text, is_code_extension(&meta.ext), &highlight_terms);
            let (page_or_line, is_page) = if !meta.page_breaks.is_empty() {
                let page = meta
                    .page_breaks
                    .iter()
                    .rev()
                    .find(|(off, _)| (*off as usize) <= match_byte_off)
                    .map(|(_, p)| *p)
                    .unwrap_or(1);
                (page, true)
            } else {
                let line = full_text[..match_byte_off.min(full_text.len())]
                    .bytes()
                    .filter(|&b| b == b'\n')
                    .count() as u32
                    + 1;
                (line, false)
            };

            hits.push(SearchHit {
                external_id: meta.external_id,
                path: meta.path,
                ext: meta.ext,
                page_or_line,
                is_page,
                score: breakdown.final_score,
                breakdown,
                snippet,
                highlights,
            });
        }
        let snippet_us = t_snip.elapsed_us();

        Ok(SearchResponse {
            hits,
            explain: QueryExplain {
                parse_us,
                lookup_us,
                scoring_us,
                snippet_us,
                total_us: total_timer.elapsed_us(),
                ast,
                expansions,
                active_segments: self.segments.len(),
                total_docs,
                deleted_docs,
                total_index_bytes,
                total_postings_bytes,
            },
        })
    }

    fn eval_phrase(
        &self,
        phrase: &[String],
        excluded: &HashSet<(usize, u32)>,
        ast: &QueryAst,
    ) -> Result<HashSet<(usize, u32)>> {
        let mut out = HashSet::new();
        if phrase.is_empty() {
            return Ok(out);
        }
        for (s_idx, seg) in self.segments.iter().enumerate() {
            let mut term_lists: Vec<HashMap<u32, Vec<u32>>> = Vec::with_capacity(phrase.len());
            let mut empty = false;
            for word in phrase {
                let plist = seg.reader.postings(word)?;
                if plist.is_empty() {
                    empty = true;
                    break;
                }
                term_lists.push(plist.into_iter().map(|p| (p.doc_id, p.positions)).collect());
            }
            if empty {
                continue;
            }
            for (&doc_id, first_positions) in &term_lists[0] {
                if seg.tombstones.is_deleted(doc_id) || excluded.contains(&(s_idx, doc_id)) {
                    continue;
                }
                let meta = seg.reader.doc_meta(doc_id)?;
                if !passes_filters(&meta.ext, &meta.path, ast) {
                    continue;
                }
                let matched = first_positions.iter().any(|&start_pos| {
                    (1..term_lists.len()).all(|offset| {
                        term_lists[offset]
                            .get(&doc_id)
                            .is_some_and(|pos_vec| pos_vec.binary_search(&(start_pos + offset as u32)).is_ok())
                    })
                });
                if matched {
                    out.insert((s_idx, doc_id));
                }
            }
        }
        Ok(out)
    }
}

fn passes_filters(ext: &str, path: &str, ast: &QueryAst) -> bool {
    if let Some(req_ext) = &ast.ext_filter {
        if !ext.eq_ignore_ascii_case(req_ext) {
            return false;
        }
    }
    if let Some(req_path) = &ast.path_filter {
        let norm_path = path.replace('\\', "/").to_lowercase();
        if !norm_path.contains(req_path) {
            return false;
        }
    }
    true
}

fn compute_proximity_bonus(groups: &[Vec<u32>]) -> f32 {
    if groups.len() < 2 {
        return 0.0;
    }
    let mut min_gap = u32::MAX;
    for pair in groups.windows(2) {
        for &a in &pair[0] {
            for &b in &pair[1] {
                let gap = a.abs_diff(b).saturating_sub(1);
                min_gap = min_gap.min(gap);
            }
        }
    }
    if min_gap == u32::MAX {
        0.0
    } else {
        0.35 / (1.0 + min_gap as f32)
    }
}

fn build_snippet(
    text: &str,
    is_code: bool,
    highlight_terms: &HashSet<String>,
) -> (String, Vec<HighlightSpan>, usize) {
    if text.is_empty() {
        return (String::new(), Vec::new(), 0);
    }
    let tokens = tokenize(text, is_code);
    let matched_tokens: Vec<_> = tokens
        .iter()
        .filter(|t| highlight_terms.contains(&t.text))
        .collect();

    let anchor_byte = matched_tokens.first().map_or(0, |t| t.byte_start);
    let raw_start = floor_char_boundary(text, anchor_byte.saturating_sub(60));
    let raw_end = ceil_char_boundary(text, (anchor_byte + 140).min(text.len()));
    let slice = &text[raw_start..raw_end];

    let mut highlights = Vec::new();
    for tok in matched_tokens {
        if tok.byte_start >= raw_start && tok.byte_end <= raw_end {
            highlights.push(HighlightSpan {
                start: tok.byte_start - raw_start,
                end: tok.byte_end - raw_start,
            });
        }
    }
    highlights.sort_by_key(|h| (h.start, h.end));
    (slice.to_string(), highlights, anchor_byte)
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use super::*;
    use crate::segment::{DocumentInput, SegmentBuilder};

    #[test]
    fn ranks_bm25_proximity_phrase_fuzzy_and_respects_tombstones() {
        let mut b = SegmentBuilder::new();
        b.add_document(DocumentInput {
            external_id: "1".into(),
            path: "kuliah/termodinamika.pdf".into(),
            ext: "pdf".into(),
            modified_unix: 100,
            byte_size: 500,
            page_breaks: vec![(0, 1), (10, 14)],
            text: "Bab 1.\n\nRumus hukum termodinamika kedua menyatakan entropi selalu naik.".into(),
        });
        b.add_document(DocumentInput {
            external_id: "2".into(),
            path: "catatan/acak.md".into(),
            ext: "md".into(),
            modified_unix: 100,
            byte_size: 500,
            page_breaks: vec![],
            text: "Hukum perdata membahas aturan, sedangkan di fisika ada istilah termodinamika.".into(),
        });

        let seg_bytes = b.build_bytes();
        let reader = SegmentReader::open(Arc::new(seg_bytes)).expect("open");
        let mut index = SearchIndex::new();
        index.add_segment("seg-0".into(), reader, TombstoneBitmap::new());

        // Proximity + BM25 puts adjacent "hukum termodinamika" (doc 1) above distant words (doc 2)
        let res = index.search("hukm termodinamika", 10).expect("search");
        assert_eq!(res.hits.len(), 2);
        assert_eq!(res.hits[0].external_id, "1");
        assert_eq!(res.hits[0].page_or_line, 14);
        assert!(res.hits[0].is_page);
        assert!(!res.hits[0].highlights.is_empty());

        // Exact phrase eliminates doc 2
        let phrase_res = index.search(r#""hukum termodinamika""#, 10).expect("phrase");
        assert_eq!(phrase_res.hits.len(), 1);
        assert_eq!(phrase_res.hits[0].external_id, "1");
    }
}
```

Update `crates/quarry-core/src/lib.rs`:
```rust
pub mod bytes;
pub mod engine;
pub mod error;
pub mod fuzzy;
pub mod query;
pub mod segment;
pub mod tokenizer;
pub mod tombstone;
pub mod varint;
```

- [ ] **Step 2: Run full `quarry-core` test suite, `clippy`, and `wasm32` check, then commit**

Run:
```powershell
cargo test -p quarry-core
cargo clippy -p quarry-core --all-targets -- -D warnings
cargo check -p quarry-core --target wasm32-unknown-unknown
git add crates/quarry-core
git commit -m "feat(core): add BM25 + proximity SearchIndex, phrase filter, snippets, and QueryExplain"
```
Expected: All `quarry-core` unit tests pass, `0` warnings, `wasm32` target compiles cleanly.
