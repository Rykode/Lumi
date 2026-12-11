//! The Tasks page's list: things to do, ticked off, with a time on some. Kept in `%APPDATA%\Lumi\tasks.txt`.
//! Open tasks come first (the ones with a time by that time), done ones after.

use std::cell::{Cell, RefCell};

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: u64,
    pub text: String,
    pub done: bool,
    /// When it is due, in unix seconds.
    pub due: Option<u64>,
    /// Whether the island has already said it is due.
    pub told: bool,
}

thread_local! {
    static LIST: RefCell<Option<Vec<Task>>> = const { RefCell::new(None) };
    static SCROLL: Cell<usize> = const { Cell::new(0) };
}

const MAX_TASKS: usize = 200;
const MAX_CHARS: usize = 200;

fn path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("tasks.txt"))
}

fn text_of(list: &[Task]) -> String {
    list.iter().map(|t| format!("{}\t{}\t{}\t{}\t{}\n", t.id, u8::from(t.done), t.due.unwrap_or(0), u8::from(t.told), t.text)).collect()
}

fn parse(text: &str) -> Vec<Task> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(5, '\t');
            let (id, done, due, told, text) = (p.next()?, p.next()?, p.next()?, p.next()?, p.next()?);
            Some(Task { id: id.parse().ok()?, done: done == "1", due: due.parse().ok().filter(|d| *d > 0), told: told == "1", text: text.to_string() })
        })
        .collect()
}

fn with<R>(f: impl FnOnce(&mut Vec<Task>) -> R) -> R {
    LIST.with(|l| {
        let mut l = l.borrow_mut();
        let list = l.get_or_insert_with(|| path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(t.trim_start_matches('\u{feff}'))).unwrap_or_default());
        f(list)
    })
}

fn save(list: &[Task]) {
    if let Some(p) = path() {
        crate::atomic::write(&p, &text_of(list));
    }
}

fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control()).take(MAX_CHARS).collect::<String>().trim().to_string()
}

/// Adds what was typed. A time at its end ("buy milk tomorrow 9am", "call dad in 2h") becomes the due time.
pub fn add(text: &str, now: u64, local_offset_min: i32) -> bool {
    let text = clean(text);
    if text.is_empty() {
        return false;
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let (what, due) = match crate::schedule::split_when(&words, false, now, local_offset_min) {
        Some((at, rest, _)) if !rest.is_empty() => (rest, Some(at)),
        _ => (text, None),
    };
    with(|list| {
        if list.len() >= MAX_TASKS {
            return false;
        }
        let id = list.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        list.push(Task { id, text: what, done: false, due, told: false });
        save(list);
        true
    })
}

/// The tasks in the order shown.
pub fn ordered() -> Vec<Task> {
    with(|list| {
        let mut shown = list.clone();
        shown.sort_by_key(|t| (t.done, t.due.unwrap_or(u64::MAX), t.id));
        shown
    })
}

pub fn done_count() -> usize {
    with(|list| list.iter().filter(|t| t.done).count())
}

pub fn toggle(id: u64) {
    with(|list| {
        if let Some(t) = list.iter_mut().find(|t| t.id == id) {
            t.done = !t.done;
            // One that is ticked off and then reopened tells again when its time comes.
            if !t.done {
                t.told = false;
            } else {
                crate::mascot::cheer();
            }
        }
        save(list);
    });
}

pub fn remove(id: u64) {
    with(|list| {
        list.retain(|t| t.id != id);
        save(list);
    });
}

pub fn clear_done() {
    with(|list| {
        list.retain(|t| !t.done);
        save(list);
    });
    SCROLL.set(0);
}

/// Open tasks whose time has come and that have not been told yet; each is marked told.
pub fn due_now(now: u64) -> Vec<Task> {
    with(|list| {
        let mut out = Vec::new();
        for t in list.iter_mut().filter(|t| !t.done && !t.told && t.due.is_some_and(|d| d <= now)) {
            t.told = true;
            out.push(t.clone());
        }
        if !out.is_empty() {
            save(list);
        }
        out
    })
}

/// The first row on show, held inside the list after rows have gone.
pub fn first_row(count: usize, shown: usize) -> usize {
    SCROLL.get().min(count.saturating_sub(shown))
}

pub fn scroll_by(rows: i32, count: usize, shown: usize) -> bool {
    let now = (first_row(count, shown) as i32 + rows).clamp(0, count.saturating_sub(shown) as i32) as usize;
    SCROLL.replace(now) != now
}

/// How a due time reads on a row: "Today 5:00 PM", "Tomorrow 9:00 AM", "Mon 14 Dec".
pub fn due_text(due: u64, now: u64, local_offset_min: i32) -> String {
    let off = i64::from(local_offset_min) * 60;
    let (day, today) = ((due as i64 + off).div_euclid(86_400), (now as i64 + off).div_euclid(86_400));
    let minutes = ((due as i64 + off).rem_euclid(86_400) / 60) as i32;
    let clock = crate::instant::show_clock(minutes, true);
    match day - today {
        0 => format!("Today {clock}"),
        1 => format!("Tomorrow {clock}"),
        -1 => format!("Yesterday {clock}"),
        _ => {
            let (_, m, d) = crate::instant::civil(day);
            format!("{} {d} {}", ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][crate::instant::weekday(day) as usize], ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn tasks_keep_their_time_order_and_survive_a_restart() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi_tasks_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // SAFETY: tests that touch APPDATA hold the lock.
        unsafe { std::env::set_var("APPDATA", &dir) };
        LIST.with(|l| *l.borrow_mut() = Some(Vec::new()));
        assert!(add("buy milk", NOW, 0));
        assert!(add("call dad in 2 hours", NOW, 0));
        assert!(add("file taxes tomorrow at 9am", NOW, 0));
        assert!(!add("   ", NOW, 0));
        let names: Vec<String> = ordered().into_iter().map(|t| t.text).collect();
        assert_eq!(names, ["call dad", "file taxes", "buy milk"], "the ones with a time come first, soonest first");
        assert_eq!(ordered()[0].due, Some(NOW + 7200));
        let milk = ordered()[2].id;
        toggle(milk);
        assert_eq!((ordered().iter().filter(|t| !t.done).count(), done_count(), ordered().last().map(|t| t.text.clone())), (2, 1, Some("buy milk".to_string())));
        assert!(due_now(NOW + 60).is_empty());
        assert_eq!(due_now(NOW + 8000).len(), 1);
        assert!(due_now(NOW + 9000).is_empty(), "told once");
        LIST.with(|l| *l.borrow_mut() = None);
        assert_eq!(ordered().len(), 3, "kept in the file");
        clear_done();
        assert_eq!(ordered().len(), 2);
        let first = ordered()[0].id;
        remove(first);
        assert_eq!(ordered().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn due_times_read_as_today_tomorrow_or_a_date() {
        assert_eq!(due_text(NOW + 3600, NOW, 0), format!("Today {}", crate::instant::show_clock((((NOW + 3600) % 86_400) / 60) as i32, true)));
        assert!(due_text(NOW + 86_400, NOW, 0).starts_with("Tomorrow "));
        assert!(due_text(NOW + 5 * 86_400, NOW, 0).contains(' '));
        assert_eq!(first_row(10, 4), 0);
    }
}
