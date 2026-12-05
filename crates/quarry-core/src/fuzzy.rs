pub fn max_fuzzy_distance(term_char_len: usize) -> u8 {
    match term_char_len {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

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
    for (j, slot) in dp.iter_mut().enumerate().take(n + 1) {
        *slot = j;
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

    #[test]
    fn enforces_fuzzy_length_thresholds_and_empty_trigrams() {
        assert_eq!(max_fuzzy_distance(0), 0);
        assert_eq!(max_fuzzy_distance(3), 0);
        assert_eq!(max_fuzzy_distance(4), 1);
        assert_eq!(max_fuzzy_distance(6), 1);
        assert_eq!(max_fuzzy_distance(7), 2);
        assert!(extract_trigrams("").is_empty());
        assert_eq!(trigram_jaccard(&[], &extract_trigrams("abc")), 0.0);
        assert_eq!(damerau_levenshtein_bounded("", "", 0), Some(0));
    }
}
