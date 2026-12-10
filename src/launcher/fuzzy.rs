fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn word_start(prev: char, c: char) -> bool {
    matches!(prev, ' ' | '_' | '-' | '.' | '\\' | '/') || (prev.is_lowercase() && c.is_uppercase())
}

/// How well `query` matches `candidate` as a case-insensitive subsequence, or `None` if it does not.
/// Higher is better.
pub fn score(query: &str, candidate: &str) -> Option<i32> {
    let q: Vec<char> = query.chars().map(lower).collect();
    if q.is_empty() {
        return Some(0);
    }
    let c: Vec<char> = candidate.chars().collect();
    let low: Vec<char> = c.iter().map(|&ch| lower(ch)).collect();

    // Forward to the earliest end of a match, then backward to pull its start in tight.
    let mut next = 0;
    let mut end = None;
    for (i, &ch) in low.iter().enumerate() {
        if ch == q[next] {
            next += 1;
            if next == q.len() {
                end = Some(i);
                break;
            }
        }
    }
    let end = end?;
    let mut at = vec![0usize; q.len()];
    let mut want = q.len();
    for i in (0..=end).rev() {
        if want > 0 && low[i] == q[want - 1] {
            want -= 1;
            at[want] = i;
        }
    }

    let mut total = 0;
    for (n, &i) in at.iter().enumerate() {
        if i == 0 {
            total += 16;
        } else if word_start(c[i - 1], c[i]) {
            total += 6;
        }
        if n > 0 {
            let gap = (i - at[n - 1] - 1) as i32;
            total += if gap == 0 { 10 } else { -gap.min(10) };
        }
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn subsequence_required() {
        assert_eq!(score("zx", "chrome"), None);
    }

    #[test]
    fn case_insensitive() {
        assert!(score("CHR", "chrome").is_some());
    }

    #[test]
    fn prefix_beats_scattered() {
        assert!(score("chr", "chrome") > score("chr", "a_c_h_r"));
    }

    #[test]
    fn word_start_beats_middle() {
        assert!(score("vs", "Visual Studio") > score("vs", "canvas"));
    }

    #[test]
    fn consecutive_beats_gaps() {
        assert!(score("note", "notepad") > score("note", "n_o_t_e"));
    }

    #[test]
    fn unicode_ok() {
        assert!(score("ünï", "Ünïcode").is_some());
        assert!(score("ß", "Straße").is_some());
    }

    #[test]
    fn empty_query_matches_all() {
        assert_eq!(score("", "x"), Some(0));
    }
}
