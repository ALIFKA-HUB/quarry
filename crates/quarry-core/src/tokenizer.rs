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
    if tokens.len() >= MAX_TOKENS_PER_DOC {
        return;
    }
    let raw = full_text[start..end].trim_matches('_');
    if raw.is_empty() {
        return;
    }
    let trim_lead =
        full_text[start..end].len() - full_text[start..end].trim_start_matches('_').len();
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

    #[test]
    fn enforces_max_tokens_and_handles_empty_or_underscore_only_inputs() {
        assert!(tokenize("", false).is_empty());
        assert!(tokenize("___ ___", true).is_empty());

        let big = "a ".repeat(MAX_TOKENS_PER_DOC + 500);
        let tokens = tokenize(&big, false);
        assert_eq!(tokens.len(), MAX_TOKENS_PER_DOC);

        let acronym = tokenize("HTTPServer2", true);
        let words: Vec<&str> = acronym.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(words, vec!["httpserver2", "http", "server2"]);
    }
}
