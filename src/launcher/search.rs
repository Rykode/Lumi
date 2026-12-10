use super::catalog::{Entry, Kind};
use super::fuzzy::score;

const APP_BONUS: i32 = 40;
pub const RECENT_BONUS: i32 = 30;

/// How much a recent launch lifts a result: the newest most, none once it is past the bonus.
pub fn recent_lift(recents: &[String], target: &str) -> i32 {
    recents.iter().position(|r| r == target).map_or(0, |i| (RECENT_BONUS - i as i32).max(0))
}

/// The best `limit` entries for `query`: fuzzy score on the name, apps above files, recent launches lifted.
#[cfg(test)]
pub fn search(entries: &[Entry], recents: &[String], query: &str, limit: usize) -> Vec<Entry> {
    scored(entries, recents, query, limit).into_iter().map(|(_, e)| e).collect()
}

/// The same with each entry's score, best first, so results from other places can be merged by it.
pub fn scored(entries: &[Entry], recents: &[String], query: &str, limit: usize) -> Vec<(i32, Entry)> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, &Entry)> = entries
        .iter()
        .filter_map(|e| {
            let base = score(query, &e.name)?;
            let app = if e.kind == Kind::App { APP_BONUS } else { 0 };
            Some((base + app + recent_lift(recents, &e.target), e))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.chars().count().cmp(&b.1.name.chars().count())).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().take(limit).map(|(score, e)| (score, e.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::super::catalog::Kind;
    use super::*;

    fn entry(name: &str, target: &str, kind: Kind) -> Entry {
        Entry { name: name.into(), target: target.into(), kind }
    }

    #[test]
    fn empty_query_returns_nothing() {
        let all = [entry("Notepad", "n", Kind::App)];
        assert!(search(&all, &[], "", 6).is_empty());
        assert!(search(&all, &[], "   ", 6).is_empty());
    }

    #[test]
    fn app_ranks_above_file_with_same_name() {
        let all = [entry("notes", "f", Kind::File), entry("notes", "a", Kind::App)];
        assert_eq!(search(&all, &[], "notes", 6)[0].target, "a");
    }

    #[test]
    fn recent_item_wins_a_close_tie() {
        let all = [entry("alpha1", "t1", Kind::App), entry("alpha2", "t2", Kind::App)];
        let recents = vec!["t2".to_string()];
        assert_eq!(search(&all, &recents, "alpha", 6)[0].target, "t2");
    }

    #[test]
    fn limit_is_respected() {
        let all: Vec<Entry> = (0..10).map(|i| entry(&format!("app{i}"), &format!("t{i}"), Kind::App)).collect();
        assert_eq!(search(&all, &[], "app", 4).len(), 4);
    }

    #[test]
    fn no_match_returns_empty() {
        let all = [entry("Notepad", "n", Kind::App)];
        assert!(search(&all, &[], "zzz", 6).is_empty());
    }
}
