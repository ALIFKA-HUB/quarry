use serde::{Deserialize, Serialize};

use crate::tokenizer::tokenize;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryAst {
    pub terms: Vec<String>,
    pub phrases: Vec<Vec<String>>,
    pub excluded: Vec<String>,
    pub ext_filter: Option<String>,
    pub path_filter: Option<String>,
}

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
        } else if token.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("ext:")) {
            let ext = &token[4..];
            let clean = ext.trim_start_matches('.').to_lowercase();
            if !clean.is_empty() {
                ast.ext_filter = Some(clean);
            }
        } else if token
            .get(..5)
            .is_some_and(|p| p.eq_ignore_ascii_case("path:"))
        {
            let path = &token[5..];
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_phrases_filters_negations_and_terms() {
        let ast = parse_query(r#"termodnamika "hukum kedua" -draft ext:PDF path:Kuliah/Fisika"#);
        assert_eq!(ast.terms, vec!["termodnamika"]);
        assert_eq!(
            ast.phrases,
            vec![vec!["hukum".to_string(), "kedua".to_string()]]
        );
        assert_eq!(ast.excluded, vec!["draft"]);
        assert_eq!(ast.ext_filter.as_deref(), Some("pdf"));
        assert_eq!(ast.path_filter.as_deref(), Some("kuliah/fisika"));
    }

    #[test]
    fn handles_empty_queries_bare_operators_and_case_insensitive_prefixes() {
        assert_eq!(parse_query("   "), QueryAst::default());
        assert_eq!(parse_query(r#"- ext: path: """#), QueryAst::default());
        let ast = parse_query(r#"EXT:.Rs PATH:Src\Core "unclosed phrase"#);
        assert_eq!(ast.ext_filter.as_deref(), Some("rs"));
        assert_eq!(ast.path_filter.as_deref(), Some("src/core"));
        assert_eq!(
            ast.phrases,
            vec![vec!["unclosed".to_string(), "phrase".to_string()]]
        );
    }
}
