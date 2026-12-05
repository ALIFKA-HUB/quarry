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

struct ResolvedTerm {
    query_idx: usize,
    edit_dist: u8,
    postings: Vec<(usize, Posting)>,
    doc_freq: u32,
}

#[derive(Default)]
struct DocScoreAcc {
    bm25_base: f32,
    max_dist: u8,
    pos_groups: Vec<Vec<u32>>,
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

struct ClockTimer {
    now_us: Option<fn() -> u64>,
    start_us: u64,
    #[cfg(not(target_arch = "wasm32"))]
    started: Option<std::time::Instant>,
}

impl ClockTimer {
    fn start(now_us: Option<fn() -> u64>) -> Self {
        if let Some(f) = now_us {
            Self {
                now_us: Some(f),
                start_us: f(),
                #[cfg(not(target_arch = "wasm32"))]
                started: None,
            }
        } else {
            Self {
                now_us: None,
                start_us: 0,
                #[cfg(not(target_arch = "wasm32"))]
                started: Some(std::time::Instant::now()),
            }
        }
    }

    fn elapsed_us(&self) -> u64 {
        if let Some(f) = self.now_us {
            return f().saturating_sub(self.start_us);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.started.map_or(0, |s| s.elapsed().as_micros() as u64)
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

    pub fn get_document_text(&self, external_id: &str) -> Result<Option<String>> {
        for seg in self.segments.iter().rev() {
            let count = seg.reader.stats().doc_count;
            for doc_id in 0..count {
                if seg.tombstones.is_deleted(doc_id) {
                    continue;
                }
                let meta = seg.reader.doc_meta(doc_id)?;
                if meta.external_id == external_id {
                    return Ok(Some(seg.reader.doc_text(doc_id)?));
                }
            }
        }
        Ok(None)
    }

    pub fn mark_deleted_by_external_id(&mut self, external_id: &str) -> Result<u32> {
        let mut newly_deleted = 0_u32;
        for seg in &mut self.segments {
            let count = seg.reader.stats().doc_count;
            for doc_id in 0..count {
                if seg.tombstones.is_deleted(doc_id) {
                    continue;
                }
                if seg.reader.doc_meta(doc_id)?.external_id == external_id {
                    seg.tombstones.mark_deleted(doc_id);
                    newly_deleted = newly_deleted.saturating_add(1);
                }
            }
        }
        Ok(newly_deleted)
    }

    pub fn search(&self, raw_query: &str, limit: usize) -> Result<SearchResponse> {
        self.search_internal(raw_query, limit, None)
    }

    pub fn search_with_clock(
        &self,
        raw_query: &str,
        limit: usize,
        now_us: fn() -> u64,
    ) -> Result<SearchResponse> {
        self.search_internal(raw_query, limit, Some(now_us))
    }

    fn search_internal(
        &self,
        raw_query: &str,
        limit: usize,
        now_us: Option<fn() -> u64>,
    ) -> Result<SearchResponse> {
        let total_timer = ClockTimer::start(now_us);
        let t_parse = ClockTimer::start(now_us);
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
            if ast.ext_filter.is_some() || ast.path_filter.is_some() {
                return self.browse_filtered(
                    ast,
                    limit,
                    now_us,
                    total_timer,
                    parse_us,
                    total_docs,
                    deleted_docs,
                    total_index_bytes,
                    total_postings_bytes,
                );
            }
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
        let t_lookup = ClockTimer::start(now_us);
        let mut expansions = Vec::new();
        let mut resolved_terms: Vec<ResolvedTerm> = Vec::new();
        let mut highlight_terms: HashSet<String> = HashSet::new();
        let need_positions = ast.terms.len() > 1;
        let mut has_fuzzy_expansion = false;

        for (q_idx, q_term) in ast.terms.iter().enumerate() {
            let mut exact_hits = Vec::new();
            for (s_idx, seg) in self.segments.iter().enumerate() {
                let plist = if need_positions {
                    seg.reader.postings(q_term)?
                } else {
                    seg.reader.postings_without_positions(q_term)?
                };
                for p in plist {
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
                resolved_terms.push(ResolvedTerm {
                    query_idx: q_idx,
                    edit_dist: 0,
                    postings: exact_hits,
                    doc_freq: exact_df,
                });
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

                let mut live_added = 0_usize;
                for (cand, dist) in sorted_cands {
                    if live_added >= 3 {
                        break;
                    }
                    let mut f_hits = Vec::new();
                    for (s_idx, seg) in self.segments.iter().enumerate() {
                        let plist = if need_positions {
                            seg.reader.postings(&cand)?
                        } else {
                            seg.reader.postings_without_positions(&cand)?
                        };
                        for p in plist {
                            if !seg.tombstones.is_deleted(p.doc_id) {
                                f_hits.push((s_idx, p));
                            }
                        }
                    }
                    let df = f_hits.len() as u32;
                    if df > 0 {
                        live_added += 1;
                        has_fuzzy_expansion = true;
                        highlight_terms.insert(cand.clone());
                        expansions.push(TokenExpansion {
                            raw_term: q_term.clone(),
                            matched_term: cand,
                            edit_distance: dist,
                            trigram_candidates_checked: checked_sum,
                            doc_freq: df,
                        });
                        resolved_terms.push(ResolvedTerm {
                            query_idx: q_idx,
                            edit_dist: dist,
                            postings: f_hits,
                            doc_freq: df,
                        });
                    }
                }
            }
        }

        // Excluded docs
        let mut excluded_docs: HashSet<(usize, u32)> = HashSet::new();
        for ex in &ast.excluded {
            for (s_idx, seg) in self.segments.iter().enumerate() {
                for p in seg.reader.postings_without_positions(ex)? {
                    excluded_docs.insert((s_idx, p.doc_id));
                }
            }
        }
        let lookup_us = t_lookup.elapsed_us();

        // Scoring
        let t_score = ClockTimer::start(now_us);
        let mut doc_scores: HashMap<(usize, u32), DocScoreAcc> = HashMap::new();
        let mut seen_per_qterm: HashSet<(usize, usize, u32)> = if has_fuzzy_expansion {
            HashSet::new()
        } else {
            HashSet::with_capacity(0)
        };

        for resolved in &resolved_terms {
            let n = live_docs as f32;
            let df_f = resolved.doc_freq as f32;
            let idf = ((n - df_f + 0.5) / (df_f + 0.5) + 1.0).ln();

            for (s_idx, p) in &resolved.postings {
                let doc_key = (*s_idx, p.doc_id);
                if !excluded_docs.is_empty() && excluded_docs.contains(&doc_key) {
                    continue;
                }
                if has_fuzzy_expansion
                    && !seen_per_qterm.insert((resolved.query_idx, *s_idx, p.doc_id))
                {
                    continue;
                }
                let (token_len, ext, path) =
                    self.segments[*s_idx].reader.doc_filter_info(p.doc_id)?;
                if !passes_filters(ext, path, &ast) {
                    continue;
                }
                let dl = (token_len as f32).max(1.0);
                let tf = p.term_freq as f32;
                let norm_tf = (tf * (BM25_K1 + 1.0))
                    / (tf + BM25_K1 * (1.0 - BM25_B + BM25_B * (dl / avgdl)));
                let contrib = idf * norm_tf;

                let entry = doc_scores.entry(doc_key).or_default();
                entry.bm25_base += contrib;
                entry.max_dist = entry.max_dist.max(resolved.edit_dist);
                if need_positions {
                    entry.pos_groups.push(p.positions.clone());
                }
            }
        }

        // Phrase verification & phrase-only queries
        for (phrase_idx, phrase) in ast.phrases.iter().enumerate() {
            for w in phrase {
                highlight_terms.insert(w.clone());
            }
            let phrase_matches = self.eval_phrase(phrase, &excluded_docs, &ast)?;
            if ast.terms.is_empty() && phrase_idx == 0 {
                for key in &phrase_matches {
                    doc_scores.entry(*key).or_insert_with(|| DocScoreAcc {
                        bm25_base: 2.0,
                        ..Default::default()
                    });
                }
            } else {
                doc_scores.retain(|k, acc| {
                    if phrase_matches.contains(k) {
                        acc.bm25_base += 1.5;
                        true
                    } else {
                        false
                    }
                });
            }
        }

        let mut ranked: Vec<((usize, u32), ScoreBreakdown)> = doc_scores
            .into_iter()
            .map(|(key, acc)| {
                let prox = compute_proximity_bonus(&acc.pos_groups);
                let fuzzy_multiplier = match acc.max_dist {
                    0 => 1.0,
                    1 => 0.80,
                    _ => 0.65,
                };
                let final_score = (acc.bm25_base + prox) * fuzzy_multiplier;
                (
                    key,
                    ScoreBreakdown {
                        bm25_base: acc.bm25_base,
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
                .then_with(|| a.0.cmp(&b.0))
        });
        ranked.truncate(limit.min(20));
        let scoring_us = t_score.elapsed_us();

        // Snippet extraction on top hits only
        let t_snip = ClockTimer::start(now_us);
        let mut hits = Vec::with_capacity(ranked.len());
        for ((s_idx, doc_id), breakdown) in ranked {
            let reader = &self.segments[s_idx].reader;
            let meta = reader.doc_meta(doc_id)?;
            let full_text = reader.doc_text(doc_id)?;
            let (snippet, highlights, match_byte_off) = build_snippet(
                &full_text,
                is_code_extension(&meta.ext),
                &highlight_terms,
                &ast.phrases,
            );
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

    #[allow(clippy::too_many_arguments)]
    fn browse_filtered(
        &self,
        ast: QueryAst,
        limit: usize,
        now_us: Option<fn() -> u64>,
        total_timer: ClockTimer,
        parse_us: u64,
        total_docs: u32,
        deleted_docs: u32,
        total_index_bytes: u64,
        total_postings_bytes: u64,
    ) -> Result<SearchResponse> {
        let t_lookup = ClockTimer::start(now_us);
        let mut excluded_docs: HashSet<(usize, u32)> = HashSet::new();
        for ex in &ast.excluded {
            for (s_idx, seg) in self.segments.iter().enumerate() {
                for p in seg.reader.postings_without_positions(ex)? {
                    excluded_docs.insert((s_idx, p.doc_id));
                }
            }
        }
        let lookup_us = t_lookup.elapsed_us();

        let t_score = ClockTimer::start(now_us);
        let mut matched: Vec<(u64, usize, u32)> = Vec::new();
        for (s_idx, seg) in self.segments.iter().enumerate() {
            let count = seg.reader.stats().doc_count;
            for doc_id in 0..count {
                if seg.tombstones.is_deleted(doc_id)
                    || (!excluded_docs.is_empty() && excluded_docs.contains(&(s_idx, doc_id)))
                {
                    continue;
                }
                let (_, ext, path) = seg.reader.doc_filter_info(doc_id)?;
                if passes_filters(ext, path, &ast) {
                    let meta = seg.reader.doc_meta(doc_id)?;
                    matched.push((meta.modified_unix, s_idx, doc_id));
                }
            }
        }
        matched.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
        matched.truncate(limit.min(20));
        let scoring_us = t_score.elapsed_us();

        let t_snip = ClockTimer::start(now_us);
        let empty_terms = HashSet::new();
        let mut hits = Vec::with_capacity(matched.len());
        for (_, s_idx, doc_id) in matched {
            let reader = &self.segments[s_idx].reader;
            let meta = reader.doc_meta(doc_id)?;
            let full_text = reader.doc_text(doc_id)?;
            let (snippet, highlights, _) =
                build_snippet(&full_text, is_code_extension(&meta.ext), &empty_terms, &[]);
            let (page_or_line, is_page) = if let Some(&(_, p)) = meta.page_breaks.first() {
                (p, true)
            } else {
                (1, false)
            };
            let breakdown = ScoreBreakdown {
                bm25_base: 1.0,
                proximity_bonus: 0.0,
                fuzzy_multiplier: 1.0,
                final_score: 1.0,
            };
            hits.push(SearchHit {
                external_id: meta.external_id,
                path: meta.path,
                ext: meta.ext,
                page_or_line,
                is_page,
                score: 1.0,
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
                expansions: Vec::new(),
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
            let smallest_idx = term_lists
                .iter()
                .enumerate()
                .min_by_key(|(_, m)| m.len())
                .map_or(0, |(idx, _)| idx);
            for &doc_id in term_lists[smallest_idx].keys() {
                if seg.tombstones.is_deleted(doc_id)
                    || (!excluded.is_empty() && excluded.contains(&(s_idx, doc_id)))
                {
                    continue;
                }
                if !(0..term_lists.len())
                    .all(|k| k == smallest_idx || term_lists[k].contains_key(&doc_id))
                {
                    continue;
                }
                let (_, ext, path) = seg.reader.doc_filter_info(doc_id)?;
                if !passes_filters(ext, path, ast) {
                    continue;
                }
                let first_positions = &term_lists[0][&doc_id];
                let matched = first_positions.iter().any(|&start_pos| {
                    (1..term_lists.len()).all(|offset| {
                        term_lists[offset].get(&doc_id).is_some_and(|pos_vec| {
                            pos_vec.binary_search(&(start_pos + offset as u32)).is_ok()
                        })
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

fn contains_path_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len()).any(|win| {
        win.iter().zip(n.iter()).all(|(&a, &b)| {
            let a_norm = if a == b'\\' {
                b'/'
            } else {
                a.to_ascii_lowercase()
            };
            a_norm == b
        })
    })
}

fn passes_filters(ext: &str, path: &str, ast: &QueryAst) -> bool {
    if let Some(req_ext) = &ast.ext_filter {
        if !ext.eq_ignore_ascii_case(req_ext) {
            return false;
        }
    }
    if let Some(req_path) = &ast.path_filter {
        if !contains_path_ignore_case(path, req_path) {
            return false;
        }
    }
    true
}

fn min_pair_gap(a: &[u32], b: &[u32]) -> u32 {
    let mut i = 0;
    let mut j = 0;
    let mut best = u32::MAX;
    while i < a.len() && j < b.len() {
        let gap = a[i].abs_diff(b[j]).saturating_sub(1);
        best = best.min(gap);
        if best == 0 {
            return 0;
        }
        if a[i] < b[j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    best
}

fn compute_proximity_bonus(groups: &[Vec<u32>]) -> f32 {
    if groups.len() < 2 {
        return 0.0;
    }
    let mut min_gap = u32::MAX;
    for i in 0..groups.len() {
        for j in (i + 1)..groups.len() {
            min_gap = min_gap.min(min_pair_gap(&groups[i], &groups[j]));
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
    phrases: &[Vec<String>],
) -> (String, Vec<HighlightSpan>, usize) {
    if text.is_empty() {
        return (String::new(), Vec::new(), 0);
    }
    let tokens = tokenize(text, is_code);
    let matched_tokens: Vec<_> = tokens
        .iter()
        .filter(|t| highlight_terms.contains(&t.text))
        .collect();

    let phrase_anchor = phrases.iter().find_map(|phrase| {
        if phrase.is_empty() {
            return None;
        }
        if phrase.len() == 1 {
            return tokens
                .iter()
                .find(|t| t.text == phrase[0])
                .map(|t| t.byte_start);
        }
        // Match consecutive token positions matching phrase[0..]
        for (i, tok) in tokens.iter().enumerate() {
            if tok.text != phrase[0] {
                continue;
            }
            let base_pos = tok.position;
            let mut matched = true;
            let mut scan = i + 1;
            for (offset, expected) in phrase.iter().enumerate().skip(1) {
                let target_pos = base_pos + offset as u32;
                while scan < tokens.len() && tokens[scan].position < target_pos {
                    scan += 1;
                }
                let mut found_at_pos = false;
                let mut probe = scan;
                while probe < tokens.len() && tokens[probe].position == target_pos {
                    if &tokens[probe].text == expected {
                        found_at_pos = true;
                        break;
                    }
                    probe += 1;
                }
                if !found_at_pos {
                    matched = false;
                    break;
                }
            }
            if matched {
                return Some(tok.byte_start);
            }
        }
        None
    });

    let anchor_byte = phrase_anchor.unwrap_or_else(|| {
        if matched_tokens.len() <= 1 || highlight_terms.len() <= 1 {
            return matched_tokens.first().map_or(0, |t| t.byte_start);
        }
        // Pick the earliest 160-byte window covering the highest number of distinct matched terms
        let mut best_distinct = 0_usize;
        let mut best_anchor = matched_tokens[0].byte_start;
        let mut right = 0_usize;
        for (left, left_tok) in matched_tokens.iter().enumerate() {
            while right < matched_tokens.len()
                && matched_tokens[right].byte_start <= left_tok.byte_start + 160
            {
                right += 1;
            }
            let distinct = matched_tokens[left..right]
                .iter()
                .map(|t| t.text.as_str())
                .collect::<HashSet<_>>()
                .len();
            if distinct > best_distinct {
                best_distinct = distinct;
                best_anchor = left_tok.byte_start;
                if best_distinct >= highlight_terms.len() {
                    break;
                }
            }
        }
        best_anchor
    });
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
            text: "Bab 1.\n\nRumus hukum termodinamika kedua menyatakan entropi selalu naik."
                .into(),
        });
        b.add_document(DocumentInput {
            external_id: "2".into(),
            path: "catatan/acak.md".into(),
            ext: "md".into(),
            modified_unix: 100,
            byte_size: 500,
            page_breaks: vec![],
            text: "Hukum perdata membahas aturan, sedangkan di fisika ada istilah termodinamika."
                .into(),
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
        let phrase_res = index
            .search(r#""hukum termodinamika""#, 10)
            .expect("phrase");
        assert_eq!(phrase_res.hits.len(), 1);
        assert_eq!(phrase_res.hits[0].external_id, "1");
    }

    #[test]
    fn handles_multi_phrase_exclusions_filters_short_words_and_tombstones() {
        let mut b = SegmentBuilder::new();
        b.add_document(DocumentInput {
            external_id: "d1".into(),
            path: "kuliah/fisika/catatan.md".into(),
            ext: "md".into(),
            modified_unix: 1,
            byte_size: 100,
            page_breaks: vec![],
            text: "Hukum kedua tentang entropi alam.".into(),
        });
        b.add_document(DocumentInput {
            external_id: "d2".into(),
            path: "kuliah/fisika/draft.md".into(),
            ext: "md".into(),
            modified_unix: 1,
            byte_size: 100,
            page_breaks: vec![],
            text: "Draft entropi alam semesta.".into(),
        });
        let raw = b.build_bytes();
        let reader = SegmentReader::open(Arc::new(raw)).expect("open");
        let mut bm = TombstoneBitmap::new();
        bm.mark_deleted(0);

        let mut idx = SearchIndex::new();
        idx.add_segment("s0".into(), reader, bm);

        // Tombstoned d1 must not return; d2 excluded by -draft
        assert!(idx.search("entropi -draft", 10).expect("q").hits.is_empty());
        assert!(idx.search("", 10).expect("empty").hits.is_empty());

        // Un-tombstoned index checks multi-phrase AND semantics + short <= 3 char no-fuzzy rule
        let reader2 = SegmentReader::open(Arc::new({
            let mut b2 = SegmentBuilder::new();
            b2.add_document(DocumentInput {
                external_id: "d1".into(),
                path: "kuliah/fisika/catatan.md".into(),
                ext: "md".into(),
                modified_unix: 1,
                byte_size: 100,
                page_breaks: vec![],
                text: "Hukum kedua tentang entropi alam.".into(),
            });
            b2.add_document(DocumentInput {
                external_id: "d2".into(),
                path: "kuliah/fisika/draft.md".into(),
                ext: "md".into(),
                modified_unix: 1,
                byte_size: 100,
                page_breaks: vec![],
                text: "Entropi alam saja tanpa hukum.".into(),
            });
            b2.build_bytes()
        }))
        .expect("open2");
        let mut idx2 = SearchIndex::new();
        idx2.add_segment("s1".into(), reader2, TombstoneBitmap::new());

        // Multi-phrase: first phrase matches 0 docs, second matches both -> overall 0 hits
        let no_match = idx2
            .search(r#""kalimat hilang" "entropi alam""#, 10)
            .expect("multi phrase");
        assert!(no_match.hits.is_empty());

        // Both phrases match d1 only
        let both_match = idx2
            .search(r#""hukum kedua" "entropi alam" ext:md path:fisika"#, 10)
            .expect("both");
        assert_eq!(both_match.hits.len(), 1);
        assert_eq!(both_match.hits[0].external_id, "d1");

        // Short word <= 3 chars ("ala") must NOT fuzzy-match "alam"
        let short_no_fuzzy = idx2.search("ala", 10).expect("short");
        assert!(short_no_fuzzy.hits.is_empty());

        assert_eq!(
            idx2.get_document_text("d1").expect("doc text"),
            Some("Hukum kedua tentang entropi alam.".to_string())
        );
    }

    #[test]
    fn anchors_phrase_snippet_on_actual_page_and_skips_dead_fuzzy_candidates() {
        let mut b = SegmentBuilder::new();
        let p1 = "Hukum adalah aturan tertulis dalam masyarakat luas.\n".to_string();
        let padding = "kata pengisi tambahan ".repeat(12);
        let p14_offset = p1.len() + padding.len();
        let full = format!("{p1}{padding}Hukum termodinamika menjelaskan entropi.");
        b.add_document(DocumentInput {
            external_id: "pdf1".into(),
            path: "kuliah/fisika.pdf".into(),
            ext: "pdf".into(),
            modified_unix: 10,
            byte_size: full.len() as u64,
            page_breaks: vec![(0, 1), (p14_offset as u32, 14)],
            text: full,
        });
        // Add 3 tombstoned fuzzy candidates + 1 live fuzzy candidate for "entropi"
        b.add_document(DocumentInput {
            external_id: "dead1".into(),
            path: "a.txt".into(),
            ext: "txt".into(),
            modified_unix: 10,
            byte_size: 10,
            page_breaks: vec![],
            text: "antropi".into(),
        });
        b.add_document(DocumentInput {
            external_id: "dead2".into(),
            path: "b.txt".into(),
            ext: "txt".into(),
            modified_unix: 10,
            byte_size: 10,
            page_breaks: vec![],
            text: "bntropi".into(),
        });
        b.add_document(DocumentInput {
            external_id: "dead3".into(),
            path: "c.txt".into(),
            ext: "txt".into(),
            modified_unix: 10,
            byte_size: 10,
            page_breaks: vec![],
            text: "cntropi".into(),
        });

        let raw = b.build_bytes();
        let reader = SegmentReader::open(Arc::new(raw)).expect("open");
        let mut bm = TombstoneBitmap::new();
        bm.mark_deleted(1);
        bm.mark_deleted(2);
        bm.mark_deleted(3);

        let mut idx = SearchIndex::new();
        idx.add_segment("s0".into(), reader, bm);

        let phrase_res = idx
            .search(r#""hukum termodinamika""#, 10)
            .expect("phrase search");
        assert_eq!(phrase_res.hits.len(), 1);
        assert_eq!(phrase_res.hits[0].page_or_line, 14);
        assert!(phrase_res.hits[0].snippet.contains("termodinamika"));

        // Fuzzy query "entropis" -> even with dead candidates, live "entropi" is found
        let fuzzy_res = idx.search("entropis", 10).expect("fuzzy");
        assert_eq!(fuzzy_res.hits.len(), 1);
        assert_eq!(fuzzy_res.hits[0].external_id, "pdf1");

        // Clock callback populates timing breakdown
        static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        fn fake_clock() -> u64 {
            TICK.fetch_add(10, std::sync::atomic::Ordering::Relaxed)
        }
        let timed = idx
            .search_with_clock("termodinamika", 5, fake_clock)
            .expect("clocked");
        assert!(timed.explain.total_us > 0);
        assert!(timed.explain.lookup_us > 0);

        // Filter-only queries (e.g. `ext:pdf` or `path:kuliah`) return matching live documents
        let filter_only = idx.search("ext:pdf -bntropi", 10).expect("filter only");
        assert_eq!(filter_only.hits.len(), 1);
        assert_eq!(filter_only.hits[0].external_id, "pdf1");
    }
}
