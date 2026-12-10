fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn word_start(prev: char, c: char) -> bool {
    matches!(prev, ' ' | '_' | '-' | '.' | '\\' | '/') || (prev.is_lowercase() && c.is_uppercase())
}

/// How well `query` matches `candidate` as a case-insensitive subsequence, or `None` if it does not.
/// Higher is better.
pub fn score(query: &str, candidate: &str) -> Option<i32> {
    if query.len() <= MAX_FAST && query.is_ascii() && candidate.is_ascii() {
        score_ascii(query.as_bytes(), candidate.as_bytes())
    } else {
        score_general(query, candidate)
    }
}

/// Queries up to this long take the path that allocates nothing.
const MAX_FAST: usize = 32;

fn points(at: &[usize], word_start: impl Fn(usize) -> bool) -> i32 {
    let mut total = 0;
    for (n, &i) in at.iter().enumerate() {
        if i == 0 {
            total += 16;
        } else if word_start(i) {
            total += 6;
        }
        if n > 0 {
            let gap = (i - at[n - 1] - 1) as i32;
            total += if gap == 0 { 10 } else { -gap.min(10) };
        }
    }
    total
}

/// The same scoring for plain ASCII text, which is what most names are, without allocating: this runs on
/// millions of file names.
fn score_ascii(query: &[u8], candidate: &[u8]) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    // Forward to the earliest end of a match, then backward to pull its start in tight.
    let mut next = 0;
    let mut end = None;
    for (i, c) in candidate.iter().enumerate() {
        if c.eq_ignore_ascii_case(&query[next]) {
            next += 1;
            if next == query.len() {
                end = Some(i);
                break;
            }
        }
    }
    let end = end?;
    let mut at = [0usize; MAX_FAST];
    let mut want = query.len();
    for i in (0..=end).rev() {
        if want > 0 && candidate[i].eq_ignore_ascii_case(&query[want - 1]) {
            want -= 1;
            at[want] = i;
        }
    }
    let word_start = |i: usize| {
        let (prev, c) = (candidate[i - 1], candidate[i]);
        matches!(prev, b' ' | b'_' | b'-' | b'.' | b'\\' | b'/') || (prev.is_ascii_lowercase() && c.is_ascii_uppercase())
    };
    Some(points(&at[..query.len()], word_start))
}

fn score_general(query: &str, candidate: &str) -> Option<i32> {
    let q: Vec<char> = query.chars().map(lower).collect();
    if q.is_empty() {
        return Some(0);
    }
    let c: Vec<char> = candidate.chars().collect();
    let low: Vec<char> = c.iter().map(|&ch| lower(ch)).collect();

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
    Some(points(&at, |i| word_start(c[i - 1], c[i])))
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn the_ascii_path_scores_like_the_general_one() {
        use super::{score_ascii, score_general};
        for (q, c) in [("chr", "chrome"), ("vs", "Visual Studio"), ("note", "n_o_t_e"), ("NOTE", "Notepad++"), ("a", ""), ("", "x"), ("zx", "chrome"), ("rep", "Quarterly.Report-final_v2.docx"), ("ab", "xaxxbx"), ("fb", "FooBar"), ("c", "C:\\dir\\c.txt")] {
            assert_eq!(score_ascii(q.as_bytes(), c.as_bytes()), score_general(q, c), "{q:?} in {c:?}");
        }
    }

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
