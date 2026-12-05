export interface HighlightSpan {
  start: number;
  end: number;
}

export interface ScoreBreakdown {
  bm25_base: number;
  proximity_bonus: number;
  fuzzy_multiplier: number;
  final_score: number;
}

export interface SearchHit {
  external_id: string;
  path: string;
  ext: string;
  page_or_line: number;
  is_page: boolean;
  score: number;
  breakdown: ScoreBreakdown;
  snippet: string;
  highlights: HighlightSpan[];
}

export interface TokenExpansion {
  raw_term: string;
  matched_term: string;
  edit_distance: number;
  trigram_candidates_checked: number;
  doc_freq: number;
}

export interface QueryAst {
  terms: string[];
  phrases: string[][];
  excluded: string[];
  ext_filter: string | null;
  path_filter: string | null;
}

export interface QueryExplain {
  parse_us: number;
  lookup_us: number;
  scoring_us: number;
  snippet_us: number;
  total_us: number;
  ast: QueryAst;
  expansions: TokenExpansion[];
  active_segments: number;
  total_docs: number;
  deleted_docs: number;
  total_index_bytes: number;
  total_postings_bytes: number;
}

export interface SearchResponse {
  hits: SearchHit[];
  explain: QueryExplain;
}

export interface CatalogStatus {
  generation: number;
  watched_roots: string[];
  active_segments: number;
  live_documents: number;
  skipped_counts: Record<string, number>;
}
