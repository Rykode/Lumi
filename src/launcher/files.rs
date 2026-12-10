//! A list of the names of every file and folder on the fixed drives, built by walking them without
//! administrator rights, so the launcher can search files anywhere. Names live in one big string and
//! the folder each sits in is a number, which keeps millions of entries small.

use std::path::{Path, PathBuf};

use super::catalog::{Entry, Kind};
use super::fuzzy;

/// The most entries kept; a walk stops there.
pub const CAP: usize = 3_000_000;
const NO_PARENT: u32 = u32::MAX;
const MAGIC: &[u8; 8] = b"LUMIIDX1";
/// Folders that are never entered: build output, caches and the system's own.
const SKIPPED: [&str; 5] = ["node_modules", ".git", "target", "$recycle.bin", "system volume information"];

#[derive(Default)]
pub struct Index {
    names: String,
    /// Where name `i` ends in `names`; it starts where the one before ends.
    ends: Vec<u32>,
    parents: Vec<u32>,
    dirs: Vec<bool>,
    capped: bool,
}

impl Index {
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Whether the walk stopped at the cap.
    #[allow(dead_code)]
    pub fn capped(&self) -> bool {
        self.capped
    }

    pub fn name(&self, i: usize) -> &str {
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        &self.names[start..self.ends[i] as usize]
    }

    #[allow(dead_code)]
    pub fn is_dir(&self, i: usize) -> bool {
        self.dirs[i]
    }

    fn push(&mut self, name: &str, parent: u32, dir: bool) -> u32 {
        self.names.push_str(name);
        self.ends.push(self.names.len() as u32);
        self.parents.push(parent);
        self.dirs.push(dir);
        (self.ends.len() - 1) as u32
    }

    /// The full path of item `i`.
    pub fn path(&self, i: usize) -> String {
        let mut parts = vec![self.name(i)];
        let mut at = self.parents[i];
        while at != NO_PARENT {
            parts.push(self.name(at as usize));
            at = self.parents[at as usize];
        }
        parts.reverse();
        let mut path = parts[0].trim_end_matches('\\').to_string();
        for part in &parts[1..] {
            path.push('\\');
            path.push_str(part);
        }
        if parts.len() == 1 {
            path.push('\\');
        }
        path
    }

    pub fn entry(&self, i: usize) -> Entry {
        Entry { name: self.name(i).to_string(), target: self.path(i), kind: Kind::File }
    }

    /// The best `limit` items for `query` as `(score, index)`, best first. Roots are not offered.
    #[cfg(test)]
    pub fn search(&self, query: &str, limit: usize) -> Vec<(i32, usize)> {
        self.search_until(query, limit, &|| false).unwrap_or_default()
    }

    /// The same, checking `stale` now and then: `None` if it said so, because a newer search replaced this one.
    pub fn search_until(&self, query: &str, limit: usize, stale: &dyn Fn() -> bool) -> Option<Vec<(i32, usize)>> {
        let query = query.trim();
        if query.is_empty() || limit == 0 {
            return Some(Vec::new());
        }
        let ascii: Option<Vec<u8>> = query.is_ascii().then(|| query.bytes().map(|b| b.to_ascii_lowercase()).collect());
        let mut best: Vec<(i32, usize)> = Vec::new();
        for i in 0..self.len() {
            if i % 16_384 == 0 && stale() {
                return None;
            }
            if self.parents[i] == NO_PARENT {
                continue;
            }
            let name = self.name(i);
            // Most names fail this cheap check, so the real scoring runs on few. It only judges plain ASCII
            // names, where it agrees with the scorer.
            if let Some(q) = &ascii
                && name.is_ascii()
                && !has_subsequence(q, name.as_bytes())
            {
                continue;
            }
            let Some(score) = fuzzy::score(query, name) else {
                continue;
            };
            // Folders are a little less likely to be what is wanted than a file of the same name.
            let score = score - i32::from(self.dirs[i]) * 2;
            if best.len() < limit || score > best[best.len() - 1].0 {
                let at = best.iter().position(|b| b.0 < score).unwrap_or(best.len());
                best.insert(at, (score, i));
                best.truncate(limit);
            }
        }
        Some(best)
    }
}

/// Whether `query` (already lower case) is a subsequence of `name`, ignoring ASCII case.
fn has_subsequence(query: &[u8], name: &[u8]) -> bool {
    let mut next = 0;
    for &b in name {
        if next < query.len() && b.to_ascii_lowercase() == query[next] {
            next += 1;
        }
    }
    next == query.len()
}

fn skipped(name: &str, depth: usize) -> bool {
    let lower = name.to_lowercase();
    SKIPPED.contains(&lower.as_str()) || (depth == 1 && lower == "windows")
}

/// Walks `roots` and lists what is under them, stopping at `cap` entries. Folders that cannot be read are passed over.
pub fn walk(roots: &[PathBuf], cap: usize) -> Index {
    let mut index = Index::default();
    for root in roots {
        if index.len() >= cap {
            break;
        }
        if !root.is_dir() {
            continue;
        }
        let top = index.push(&root.to_string_lossy(), NO_PARENT, true);
        let mut stack: Vec<(PathBuf, u32, usize)> = vec![(root.clone(), top, 1)];
        while let Some((dir, id, depth)) = stack.pop() {
            let Ok(read) = std::fs::read_dir(&dir) else {
                continue;
            };
            for item in read.flatten() {
                if index.len() >= cap {
                    index.capped = true;
                    return index;
                }
                let Ok(kind) = item.file_type() else {
                    continue;
                };
                if kind.is_symlink() {
                    continue;
                }
                let name = item.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if kind.is_dir() {
                    if skipped(name, depth) {
                        continue;
                    }
                    let child = index.push(name, id, true);
                    stack.push((item.path(), child, depth + 1));
                } else {
                    index.push(name, id, false);
                }
            }
        }
    }
    index
}

/// The fixed drives, such as `C:\`.
pub fn roots() -> Vec<PathBuf> {
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| format!("{}:\\", (b'A' + bit) as char))
        .filter(|root| unsafe { GetDriveTypeW(&windows::core::HSTRING::from(root.as_str())) } == DRIVE_FIXED)
        .map(PathBuf::from)
        .collect()
}

pub fn save_to(index: &Index, path: &Path) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(16 + index.names.len() + index.len() * 9);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(index.len() as u32).to_le_bytes());
    out.extend_from_slice(&(index.names.len() as u32).to_le_bytes());
    out.push(u8::from(index.capped));
    for end in &index.ends {
        out.extend_from_slice(&end.to_le_bytes());
    }
    for parent in &index.parents {
        out.extend_from_slice(&parent.to_le_bytes());
    }
    out.extend(index.dirs.iter().map(|&d| u8::from(d)));
    out.extend_from_slice(index.names.as_bytes());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, out)
}

/// An index read back from `path`, or `None` if the file is missing, damaged or from another version.
pub fn load_from(path: &Path) -> Option<Index> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 17 || &data[..8] != MAGIC {
        return None;
    }
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let (count, names_len) = (word(8) as usize, word(12) as usize);
    let capped = data[16] != 0;
    let body = 17;
    if count > CAP || data.len() != body + count * 9 + names_len {
        return None;
    }
    let ends: Vec<u32> = (0..count).map(|i| word(body + i * 4)).collect();
    let parents: Vec<u32> = (0..count).map(|i| word(body + count * 4 + i * 4)).collect();
    let dirs: Vec<bool> = data[body + count * 8..body + count * 9].iter().map(|&b| b != 0).collect();
    let names = String::from_utf8(data[body + count * 9..].to_vec()).ok()?;
    let sound = ends.windows(2).all(|w| w[0] <= w[1])
        && ends.last().is_none_or(|&e| e as usize == names_len)
        && ends.iter().all(|&e| names.is_char_boundary(e as usize))
        && parents.iter().enumerate().all(|(i, &p)| p == NO_PARENT || (p as usize) < i);
    sound.then_some(Index { names, ends, parents, dirs, capped })
}

fn file() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("files.idx"))
}

pub fn save(index: &Index) {
    if cfg!(test) {
        return;
    }
    if let Some(path) = file() {
        let _ = save_to(index, &path);
    }
}

pub fn load() -> Option<Index> {
    if cfg!(test) {
        return None;
    }
    load_from(&file()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, files: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("lumi-idx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in files {
            let path = root.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        root
    }

    fn names(index: &Index) -> Vec<String> {
        (0..index.len()).map(|i| index.name(i).to_string()).collect()
    }

    #[test]
    fn walk_finds_files_and_folders() {
        let root = tree("find", &["a.txt", "sub\\b.txt"]);
        let index = walk(std::slice::from_ref(&root), CAP);
        let found = names(&index);
        for want in ["a.txt", "sub", "b.txt"] {
            assert!(found.iter().any(|n| n == want), "{want} in {found:?}");
        }
        let b = (0..index.len()).find(|&i| index.name(i) == "b.txt").unwrap();
        assert_eq!(index.path(b), root.join("sub").join("b.txt").to_string_lossy());
        assert!(index.is_dir((0..index.len()).find(|&i| index.name(i) == "sub").unwrap()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn walk_skips_node_modules_and_git() {
        let root = tree("skip", &["keep.txt", "node_modules\\dep\\x.js", ".git\\config", "proj\\target\\debug\\y.rs", "proj\\src\\main.rs"]);
        let found = names(&walk(std::slice::from_ref(&root), CAP));
        assert!(found.contains(&"keep.txt".to_string()) && found.contains(&"main.rs".to_string()));
        for gone in ["x.js", "config", "y.rs", "node_modules", ".git", "target"] {
            assert!(!found.contains(&gone.to_string()), "{gone} should be skipped");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn walk_respects_cap() {
        let files: Vec<String> = (0..20).map(|i| format!("f{i}.txt")).collect();
        let refs: Vec<&str> = files.iter().map(String::as_str).collect();
        let root = tree("cap", &refs);
        let index = walk(std::slice::from_ref(&root), 5);
        assert_eq!(index.len(), 5);
        assert!(index.capped());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn walk_skips_unreadable_without_panic() {
        let root = tree("gone", &["a.txt"]);
        let missing = std::env::temp_dir().join("lumi-idx-no-such-folder");
        let index = walk(&[missing, root.clone()], CAP);
        assert!(names(&index).contains(&"a.txt".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn save_load_round_trips() {
        let root = tree("save", &["a.txt", "sub\\b.txt"]);
        let index = walk(std::slice::from_ref(&root), CAP);
        let file = root.join("out.idx");
        save_to(&index, &file).unwrap();
        let back = load_from(&file).expect("reads back");
        assert_eq!(names(&back), names(&index));
        assert_eq!(back.path(back.len() - 1), index.path(index.len() - 1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn load_rejects_garbage() {
        let root = tree("bad", &["x.bin"]);
        assert!(load_from(&root.join("x.bin")).is_none());
        assert!(load_from(&root.join("missing.idx")).is_none());
        let mut real = Vec::new();
        real.extend_from_slice(MAGIC);
        real.extend_from_slice(&[255; 40]);
        std::fs::write(root.join("junk.idx"), real).unwrap();
        assert!(load_from(&root.join("junk.idx")).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_finds_by_fuzzy_name_and_builds_the_path() {
        let root = tree("search", &["Quarterly Report.docx", "sub\\notes.txt", "sub\\Résumé.pdf"]);
        let index = walk(std::slice::from_ref(&root), CAP);
        let hits = index.search("qrep", 5);
        assert_eq!(index.name(hits[0].1), "Quarterly Report.docx");
        assert!(index.search("zzzz", 5).is_empty());
        assert!(index.search("", 5).is_empty());
        assert_eq!(index.search("résu", 5).len(), 1, "non-ASCII queries work");
        let notes = index.search("notes", 1)[0].1;
        assert_eq!(index.entry(notes).target, root.join("sub").join("notes.txt").to_string_lossy());
        assert_eq!(index.entry(notes).kind, Kind::File);
        assert!(index.search("t", 2).len() <= 2, "limit respected");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `cargo test --release walk_report -- --ignored --nocapture`: a real walk of this machine, and what a search costs.
    #[test]
    #[ignore]
    fn walk_report() {
        let started = std::time::Instant::now();
        for root in roots() {
            let t = std::time::Instant::now();
            let index = walk(std::slice::from_ref(&root), CAP);
            println!("{}: {} entries, capped {}, {:?}, names {} MB", root.display(), index.len(), index.capped(), t.elapsed(), index.names.len() / 1_000_000);
        }
        let t = std::time::Instant::now();
        let all = walk(&roots(), CAP);
        println!("all: {} entries, capped {}, {:?}", all.len(), all.capped(), t.elapsed());
        for q in ["e", "re", "report", "xqzv", "Quarterly Report"] {
            let t = std::time::Instant::now();
            let hits = all.search(q, 6);
            println!("search {q:?}: {} hits in {:?}", hits.len(), t.elapsed());
        }
        println!("total {:?}", started.elapsed());
    }

    #[test]
    #[ignore]
    fn search_cost_at_three_million() {
        let mut index = Index::default();
        let root = index.push("C:\\", NO_PARENT, true);
        for i in 0..3_000_000u32 {
            index.push(&format!("file-{i}-report_{}.txt", i % 977), root, false);
        }
        for q in ["e", "re", "report", "xqzv"] {
            let t = std::time::Instant::now();
            let hits = index.search(q, 6);
            println!("search {q:?}: {} hits in {:?}", hits.len(), t.elapsed());
        }
    }

    #[test]
    fn a_non_ascii_name_is_found_by_an_ascii_query() {
        let root = tree("accent", &["\u{130}stanbul.txt", "plain.txt"]);
        let index = walk(std::slice::from_ref(&root), CAP);
        let hits = index.search("istanbul", 5);
        assert_eq!(hits.len(), 1, "the cheap pre-check must not drop what the scorer accepts");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stale_search_stops() {
        let root = tree("stale", &["alpha.txt"]);
        let index = walk(std::slice::from_ref(&root), CAP);
        assert!(index.search_until("a", 5, &|| true).is_none());
        assert!(index.search_until("a", 5, &|| false).is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn roots_lists_at_least_the_system_drive() {
        assert!(!roots().is_empty());
    }
}
