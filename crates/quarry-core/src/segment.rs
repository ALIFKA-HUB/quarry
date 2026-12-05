use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::bytes::ByteSource;
use crate::error::{QuarryError, Result};
use crate::fuzzy::{
    damerau_levenshtein_bounded, extract_trigrams, max_fuzzy_distance, trigram_jaccard,
};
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

            let ext_bytes = truncate_utf8_bytes(&doc.ext, u16::MAX as usize);
            let path_bytes = truncate_utf8_bytes(&doc.path, u16::MAX as usize);
            let ext_id_bytes = truncate_utf8_bytes(&doc.external_id, u16::MAX as usize);
            let mut meta_bin = Vec::with_capacity(
                24 + ext_bytes.len()
                    + path_bytes.len()
                    + ext_id_bytes.len()
                    + doc.page_breaks.len() * 8,
            );
            meta_bin.extend_from_slice(&token_len.to_le_bytes());
            meta_bin.extend_from_slice(&doc.modified_unix.to_le_bytes());
            meta_bin.extend_from_slice(&doc.byte_size.to_le_bytes());
            meta_bin.extend_from_slice(&(ext_bytes.len() as u16).to_le_bytes());
            meta_bin.extend_from_slice(ext_bytes);
            meta_bin.extend_from_slice(&(path_bytes.len() as u16).to_le_bytes());
            meta_bin.extend_from_slice(path_bytes);
            meta_bin.extend_from_slice(&(ext_id_bytes.len() as u16).to_le_bytes());
            meta_bin.extend_from_slice(ext_id_bytes);
            meta_bin.extend_from_slice(&(doc.page_breaks.len() as u32).to_le_bytes());
            for &(off, page) in &doc.page_breaks {
                meta_bin.extend_from_slice(&off.to_le_bytes());
                meta_bin.extend_from_slice(&page.to_le_bytes());
            }
            let compressed_text = lz4_flex::compress_prepend_size(doc.text.as_bytes());

            let mut record = Vec::with_capacity(8 + meta_bin.len() + compressed_text.len());
            record.extend_from_slice(&(meta_bin.len() as u32).to_le_bytes());
            record.extend_from_slice(&meta_bin);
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
            return Err(QuarryError::CorruptSegment(
                "file shorter than header+footer",
            ));
        }
        if &bytes[0..4] != SEG_MAGIC {
            return Err(QuarryError::CorruptSegment("bad magic header"));
        }
        let version = read_u16(bytes, 4)?;
        if version != SEG_VERSION {
            return Err(QuarryError::UnsupportedVersion(version));
        }

        let footer_start = bytes.len() - FOOTER_LEN;
        let recorded_len = u64_to_usize(read_u64(bytes, footer_start)?)?;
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
        let doc_store_off = u64_to_usize(read_u64(bytes, 20)?)?;
        let term_dict_off = u64_to_usize(read_u64(bytes, 28)?)?;
        let postings_off = u64_to_usize(read_u64(bytes, 36)?)?;
        let trigram_off = u64_to_usize(read_u64(bytes, 44)?)?;

        if !(HEADER_LEN <= doc_store_off
            && doc_store_off <= term_dict_off
            && term_dict_off <= postings_off
            && postings_off <= trigram_off
            && trigram_off <= footer_start)
        {
            return Err(QuarryError::CorruptSegment("section offsets out of bounds"));
        }

        let doc_table_end = (doc_count as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(8))
            .and_then(|n| doc_store_off.checked_add(n))
            .ok_or(QuarryError::CorruptSegment("doc table overflow"))?;
        if doc_table_end > term_dict_off {
            return Err(QuarryError::CorruptSegment("doc table out of bounds"));
        }

        if term_dict_off + 4 > postings_off {
            return Err(QuarryError::CorruptSegment("term dict header out of bounds"));
        }
        let unique_terms = read_u32(bytes, term_dict_off)?;
        let term_table_end = (unique_terms as usize)
            .checked_mul(8)
            .and_then(|n| term_dict_off.checked_add(4)?.checked_add(n))
            .ok_or(QuarryError::CorruptSegment("term table overflow"))?;
        if term_table_end > postings_off {
            return Err(QuarryError::CorruptSegment("term table out of bounds"));
        }

        if trigram_off + 4 > footer_start {
            return Err(QuarryError::CorruptSegment(
                "trigram header out of bounds",
            ));
        }
        let tri_count = read_u32(bytes, trigram_off)? as usize;
        let tri_table_end = tri_count
            .checked_mul(11)
            .and_then(|n| trigram_off.checked_add(4)?.checked_add(n))
            .ok_or(QuarryError::CorruptSegment("trigram table overflow"))?;
        if tri_table_end > footer_start {
            return Err(QuarryError::CorruptSegment("trigram table out of bounds"));
        }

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

    pub fn doc_filter_info(&self, doc_id: u32) -> Result<(u32, &str, &str)> {
        let (meta_slice, _) = self.doc_record_slices(doc_id)?;
        let token_len = read_u32(meta_slice, 0)?;
        let mut cursor = 20_usize;
        let ext = read_len_prefixed_str(meta_slice, &mut cursor)?;
        let path = read_len_prefixed_str(meta_slice, &mut cursor)?;
        Ok((token_len, ext, path))
    }

    pub fn doc_meta(&self, doc_id: u32) -> Result<StoredDocMeta> {
        let (meta_slice, _) = self.doc_record_slices(doc_id)?;
        let token_len = read_u32(meta_slice, 0)?;
        let modified_unix = read_u64(meta_slice, 4)?;
        let byte_size = read_u64(meta_slice, 12)?;
        let mut cursor = 20_usize;
        let ext = read_len_prefixed_str(meta_slice, &mut cursor)?.to_string();
        let path = read_len_prefixed_str(meta_slice, &mut cursor)?.to_string();
        let external_id = read_len_prefixed_str(meta_slice, &mut cursor)?.to_string();
        let pb_len = read_u32(meta_slice, cursor)? as usize;
        cursor += 4;
        let pb_bytes = pb_len
            .checked_mul(8)
            .and_then(|n| cursor.checked_add(n))
            .ok_or(QuarryError::CorruptSegment("page_breaks overflow"))?;
        if pb_bytes > meta_slice.len() {
            return Err(QuarryError::CorruptSegment("page_breaks out of bounds"));
        }
        let mut page_breaks = Vec::with_capacity(pb_len.min(4096));
        for i in 0..pb_len {
            let off = read_u32(meta_slice, cursor + i * 8)?;
            let page = read_u32(meta_slice, cursor + i * 8 + 4)?;
            page_breaks.push((off, page));
        }
        Ok(StoredDocMeta {
            external_id,
            path,
            ext,
            modified_unix,
            byte_size,
            token_len,
            page_breaks,
        })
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
        let slot0 = self
            .doc_store_off
            .checked_add((doc_id as usize).saturating_mul(8))
            .ok_or(QuarryError::CorruptSegment("doc slot overflow"))?;
        let slot1 = self
            .doc_store_off
            .checked_add((doc_id as usize + 1).saturating_mul(8))
            .ok_or(QuarryError::CorruptSegment("doc slot overflow"))?;
        let rec_start = self
            .doc_store_off
            .checked_add(u64_to_usize(read_u64(bytes, slot0)?)?)
            .ok_or(QuarryError::CorruptSegment("doc offset overflow"))?;
        let rec_end = self
            .doc_store_off
            .checked_add(u64_to_usize(read_u64(bytes, slot1)?)?)
            .ok_or(QuarryError::CorruptSegment("doc offset overflow"))?;
        if rec_end > self.term_dict_off || rec_start.checked_add(8).is_none_or(|v| v > rec_end) {
            return Err(QuarryError::CorruptSegment("doc record out of bounds"));
        }
        let meta_len = read_u32(bytes, rec_start)? as usize;
        let meta_start = rec_start + 4;
        let meta_end = meta_start
            .checked_add(meta_len)
            .ok_or(QuarryError::CorruptSegment("doc meta length overflow"))?;
        if meta_end.checked_add(4).is_none_or(|v| v > rec_end) {
            return Err(QuarryError::CorruptSegment("doc meta length overflow"));
        }
        let text_len = read_u32(bytes, meta_end)? as usize;
        let text_start = meta_end + 4;
        let text_end = text_start
            .checked_add(text_len)
            .ok_or(QuarryError::CorruptSegment("doc text length overflow"))?;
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
        let slot = self.term_dict_off + 4 + (idx as usize) * 8;
        let rel_off = u64_to_usize(read_u64(bytes, slot)?)?;
        let mut cursor = self
            .term_dict_off
            .checked_add(rel_off)
            .ok_or(QuarryError::CorruptSegment("term offset overflow"))?;
        if cursor > self.postings_off {
            return Err(QuarryError::CorruptSegment("term entry out of bounds"));
        }
        let str_len = decode_varint_u32(bytes, &mut cursor)? as usize;
        let term_end = cursor
            .checked_add(str_len)
            .and_then(|v| v.checked_add(8))
            .ok_or(QuarryError::CorruptSegment("term entry overflow"))?;
        if term_end > self.postings_off {
            return Err(QuarryError::CorruptSegment("term entry out of bounds"));
        }
        let term_str = std::str::from_utf8(&bytes[cursor..cursor + str_len])
            .map_err(|_| QuarryError::CorruptSegment("non-utf8 term"))?;
        let p_off = read_u64(bytes, cursor + str_len)?;
        Ok((term_str, p_off))
    }

    pub fn postings(&self, target: &str) -> Result<Vec<Posting>> {
        self.postings_with_options(target, true)
    }

    pub fn postings_without_positions(&self, target: &str) -> Result<Vec<Posting>> {
        self.postings_with_options(target, false)
    }

    fn postings_with_options(&self, target: &str, include_positions: bool) -> Result<Vec<Posting>> {
        let Some(p_off) = self.lookup_term_offset(target)? else {
            return Ok(Vec::new());
        };
        let bytes = self.source.as_slice();
        let mut cursor = self
            .postings_off
            .checked_add(u64_to_usize(p_off)?)
            .ok_or(QuarryError::CorruptSegment("postings offset overflow"))?;
        if cursor >= self.trigram_off {
            return Err(QuarryError::CorruptSegment("postings offset out of bounds"));
        }
        let posting_slice = &bytes[..self.trigram_off];
        let df = decode_varint_u32(posting_slice, &mut cursor)? as usize;
        let doc_ids = decode_deltas(posting_slice, &mut cursor, df)?;
        let mut out = Vec::with_capacity(df.min(4096));
        for doc_id in doc_ids {
            let tf = decode_varint_u32(posting_slice, &mut cursor)?;
            let positions = if include_positions {
                decode_deltas(posting_slice, &mut cursor, tf as usize)?
            } else {
                skip_varints(posting_slice, &mut cursor, tf as usize)?;
                Vec::new()
            };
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
        let char_len = query_term.chars().count();
        let max_d = max_fuzzy_distance(char_len);
        if max_d == 0 {
            return Ok((Vec::new(), 0));
        }
        let min_jaccard_pct = if char_len <= 6 { 25 } else { 30 };
        let min_jaccard = min_jaccard_pct as f32 / 100.0;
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

        let mut checked = 0_usize;
        let mut matches = Vec::new();
        let mut idx = 0_usize;
        while idx < candidate_ids.len() {
            let term_id = candidate_ids[idx];
            let mut end = idx + 1;
            while end < candidate_ids.len() && candidate_ids[end] == term_id {
                end += 1;
            }
            let shared = end - idx;
            checked += 1;
            idx = end;

            // Since |A ∪ B| >= |A|, Jaccard = |A ∩ B| / |A ∪ B| <= shared / |q_tris|.
            if shared * 100 < q_tris.len() * min_jaccard_pct {
                continue;
            }

            let (cand_term, _) = self.term_entry_at(term_id)?;
            let c_tris = extract_trigrams(cand_term);
            if trigram_jaccard(&q_tris, &c_tris) < min_jaccard {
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
                    let rel_off = u64_to_usize(read_u64(bytes, row + 3)?)?;
                    let mut cursor = self
                        .trigram_off
                        .checked_add(rel_off)
                        .ok_or(QuarryError::CorruptSegment("trigram offset overflow"))?;
                    if cursor >= self.payload_end {
                        return Err(QuarryError::CorruptSegment(
                            "trigram list offset out of bounds",
                        ));
                    }
                    let tri_slice = &bytes[..self.payload_end];
                    let len = decode_varint_u32(tri_slice, &mut cursor)? as usize;
                    let ids = decode_deltas(tri_slice, &mut cursor, len)?;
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

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &[u8] {
    if s.len() <= max_bytes {
        return s.as_bytes();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s.as_bytes()[..end]
}

fn read_len_prefixed_str<'a>(bytes: &'a [u8], cursor: &mut usize) -> Result<&'a str> {
    let len = read_u16(bytes, *cursor)? as usize;
    *cursor += 2;
    let end = cursor
        .checked_add(len)
        .ok_or(QuarryError::CorruptSegment("meta string overflow"))?;
    let slice = bytes
        .get(*cursor..end)
        .ok_or(QuarryError::CorruptSegment("meta string out of bounds"))?;
    *cursor = end;
    std::str::from_utf8(slice).map_err(|_| QuarryError::CorruptSegment("invalid utf8 meta string"))
}

fn skip_varints(bytes: &[u8], cursor: &mut usize, count: usize) -> Result<()> {
    for _ in 0..count {
        let _ = decode_varint_u32(bytes, cursor)?;
    }
    Ok(())
}

fn u64_to_usize(v: u64) -> Result<usize> {
    usize::try_from(v).map_err(|_| QuarryError::CorruptSegment("offset exceeds platform usize"))
}

fn read_u16(bytes: &[u8], off: usize) -> Result<u16> {
    let end = off
        .checked_add(2)
        .ok_or(QuarryError::CorruptSegment("offset overflow u16"))?;
    let slice = bytes
        .get(off..end)
        .ok_or(QuarryError::CorruptSegment("unexpected eof u16"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], off: usize) -> Result<u32> {
    let end = off
        .checked_add(4)
        .ok_or(QuarryError::CorruptSegment("offset overflow u32"))?;
    let slice = bytes
        .get(off..end)
        .ok_or(QuarryError::CorruptSegment("unexpected eof u32"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], off: usize) -> Result<u64> {
    let end = off
        .checked_add(8)
        .ok_or(QuarryError::CorruptSegment("offset overflow u64"))?;
    let slice = bytes
        .get(off..end)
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

        // Crash simulation: truncate 1..=32 trailing bytes
        for cut in 1..=32 {
            let truncated = raw[..raw.len() - cut].to_vec();
            assert!(SegmentReader::open(Arc::new(truncated)).is_err());
        }
    }

    #[test]
    fn empty_segment_and_bitflip_and_out_of_range_doc_handled_cleanly() {
        let empty = SegmentBuilder::new();
        assert!(empty.is_empty());
        let raw_empty = empty.build_bytes();
        let reader = SegmentReader::open(Arc::new(raw_empty)).expect("empty .qseg valid");
        assert_eq!(reader.stats().doc_count, 0);
        assert!(reader.postings("anything").expect("empty").is_empty());
        assert!(reader
            .fuzzy_candidates("anything")
            .expect("empty fuzzy")
            .0
            .is_empty());
        assert!(reader.doc_meta(0).is_err());

        // Bit flip anywhere in a populated segment fails CRC32
        let mut b = SegmentBuilder::new();
        b.add_document(DocumentInput {
            external_id: "d".into(),
            path: "a.txt".into(),
            ext: "txt".into(),
            modified_unix: 1,
            byte_size: 5,
            page_breaks: vec![],
            text: "hello".into(),
        });
        let mut raw = b.build_bytes();
        raw[10] ^= 0x01;
        assert!(matches!(
            SegmentReader::open(Arc::new(raw)),
            Err(QuarryError::ChecksumMismatch { .. })
        ));
    }
}
