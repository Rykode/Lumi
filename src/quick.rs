//! More answers for the search row. `answers` are the ones whose shape says what they are (a date sum, a
//! percentage, a number in another base, a colour, `:fire`) and go above the apps; `tail` are the ones that start
//! with a word an app could be called (`uuid`, `g cats`, `upper`) and go under them, like commands.

use crate::instant::{civil, days_from, row, show_digits, show_number, weekday};
use crate::launcher::catalog::Entry;

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// The local date as days since 1970-01-01.
fn today() -> i64 {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    days_from(i64::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay))
}

pub fn answers(text: &str) -> Vec<Entry> {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    out.extend(date_rows(&lower, today()));
    if out.is_empty() {
        out.extend(percent_rows(&lower));
    }
    if out.is_empty() {
        out.extend(base_rows(&lower));
    }
    if out.is_empty() {
        out.extend(colour_rows(&lower));
    }
    if out.is_empty() {
        out.extend(emoji_rows(&lower));
    }
    if out.is_empty() {
        out.extend(ask_rows(text.trim()));
    }
    if out.is_empty() {
        out.extend(snippet_rows(text.trim(), &crate::clipboard::pinned_texts()));
    }
    out
}

pub fn tail(text: &str) -> Vec<Entry> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    out.extend(web_rows(trimmed));
    out.extend(tool_rows(trimmed));
    out
}

// ---- Dates ------------------------------------------------------------------------------------

fn month_of(word: &str) -> Option<u32> {
    let w = word.trim_end_matches(['.', ',']);
    if w.len() < 3 {
        return None;
    }
    let found = MONTHS.iter().position(|m| w.starts_with(m) && (w.len() == 3 || "january february march april may june july august september october november december sept".split(' ').any(|full| full == w)))?;
    Some(found as u32 + 1)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    let next = if month == 12 { days_from(year + 1, 1, 1) } else { days_from(year, month + 1, 1) };
    (next - days_from(year, month, 1)) as u32
}

/// A date at the front of `words`, and how many words it took. A date with no year is its next coming.
fn parse_date(words: &[&str], today: i64) -> Option<(i64, usize)> {
    let first = *words.first()?;
    match first {
        "today" | "now" => return Some((today, 1)),
        "tomorrow" => return Some((today + 1, 1)),
        "yesterday" => return Some((today - 1, 1)),
        "christmas" => return Some((coming(12, 25, today), 1)),
        "halloween" => return Some((coming(10, 31, today), 1)),
        "valentines" | "valentine" => return Some((coming(2, 14, today), 1)),
        "newyear" | "newyears" => return Some((coming(1, 1, today), 1)),
        _ => {}
    }
    let mut iso = first.split('-');
    if let (Some(y), Some(m), Some(d), None) = (iso.next(), iso.next(), iso.next(), iso.next())
        && y.len() == 4
        && let (Ok(y), Ok(m), Ok(d)) = (y.parse::<i64>(), m.parse::<u32>(), d.parse::<u32>())
    {
        return (1..=12).contains(&m).then(|| (1..=days_in_month(y, m)).contains(&d)).filter(|&ok| ok).map(|_| (days_from(y, m, d), 1));
    }
    let number = |w: &str| w.trim_end_matches([',', '.']).trim_end_matches("st").trim_end_matches("nd").trim_end_matches("rd").trim_end_matches("th").parse::<u32>().ok();
    let year = |w: Option<&&str>| w.and_then(|w| w.trim_end_matches(',').parse::<i64>().ok()).filter(|y| (1900..=2200).contains(y));
    // "dec 25" and "december 25 2027"
    if let Some(m) = month_of(first)
        && let Some(d) = words.get(1).and_then(|w| number(w))
    {
        return build(m, d, year(words.get(2)), today).map(|(day, y)| (day, 2 + usize::from(y)));
    }
    // "25 dec" and "25 december 2027"
    if let Some(d) = number(first)
        && let Some(m) = words.get(1).and_then(|w| month_of(w))
    {
        return build(m, d, year(words.get(2)), today).map(|(day, y)| (day, 2 + usize::from(y)));
    }
    None
}

fn coming(month: u32, day: u32, today: i64) -> i64 {
    let (year, _, _) = civil(today);
    let this = days_from(year, month, day);
    if this >= today { this } else { days_from(year + 1, month, day) }
}

/// The day, and whether the year was given.
fn build(month: u32, day: u32, year: Option<i64>, today: i64) -> Option<(i64, bool)> {
    match year {
        Some(y) => (1..=days_in_month(y, month)).contains(&day).then(|| (days_from(y, month, day), true)),
        None => {
            let (this, _, _) = civil(today);
            let valid = |y: i64| (1..=days_in_month(y, month)).contains(&day);
            let first = if valid(this) { days_from(this, month, day) } else { return None };
            let day_out = if first >= today { first } else if valid(this + 1) { days_from(this + 1, month, day) } else { return None };
            Some((day_out, false))
        }
    }
}

fn show_date(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{} {d} {} {y}", &DAYS[weekday(day) as usize][..3], capital(MONTHS[m as usize - 1]))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

fn plural(n: i64, unit: &str) -> String {
    format!("{n} {unit}{}", if n.abs() == 1 { "" } else { "s" })
}

/// Moves a date by whole months, keeping the day when the month has it and the last day when not.
fn add_months(day: i64, months: i64) -> i64 {
    let (y, m, d) = civil(day);
    let index = y * 12 + i64::from(m) - 1 + months;
    let (ny, nm) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
    days_from(ny, nm, d.min(days_in_month(ny, nm)))
}

fn shift(day: i64, amount: i64, unit: &str) -> Option<i64> {
    Some(match unit.trim_end_matches('s') {
        "day" | "d" => day + amount,
        "week" | "w" | "wk" => day + 7 * amount,
        "month" | "mo" => add_months(day, amount),
        "year" | "y" | "yr" => add_months(day, 12 * amount),
        _ => return None,
    })
}

fn date_rows(text: &str, today: i64) -> Vec<Entry> {
    // Glue like "+90" or "today+90" comes apart so the words can be read one by one.
    let spaced = text.replace('+', " + ").replace(" - ", " ‐ ").replace('?', "");
    let mut words: Vec<&str> = spaced.split_whitespace().collect();
    while matches!(words.first(), Some(&("what" | "whats" | "what's" | "how" | "many" | "is" | "the" | "date" | "will" | "be"))) && words.len() > 2 {
        words.remove(0);
    }
    let copy = |title: String, payload: &str, detail: String| vec![row("calc", title, payload, &format!("{detail} \u{b7} Enter copies"))];
    // days until a date
    if let Some(at) = words.iter().position(|w| matches!(*w, "until" | "till" | "to" | "before")) {
        let heading = &words[..at];
        if (heading == ["days"] || heading == ["day"] || heading.is_empty() || heading == ["days", "left"] || heading == ["countdown"]) && let Some((day, used)) = parse_date(&words[at + 1..], today) && at + 1 + used == words.len() {
            let n = day - today;
            return copy(plural(n, "day"), &n.to_string(), show_date(day));
        }
    }
    // "days between a and b"
    if words.first() == Some(&"days") && words.get(1) == Some(&"between") {
        let rest = &words[2..];
        if let Some((a, used)) = parse_date(rest, today)
            && rest.get(used) == Some(&"and")
            && let Some((b, used_b)) = parse_date(&rest[used + 1..], today)
            && used + 1 + used_b == rest.len()
        {
            let n = (b - a).abs();
            return copy(plural(n, "day"), &n.to_string(), format!("{} to {}", show_date(a.min(b)), show_date(a.max(b))));
        }
    }
    // "what day is <date>"
    if matches!(words.first(), Some(&("day" | "weekday"))) {
        let rest = if words.get(1) == Some(&"is") || words.get(1) == Some(&"of") { &words[2..] } else { &words[1..] };
        if let Some((day, used)) = parse_date(rest, today)
            && used == rest.len()
        {
            return copy(DAYS[weekday(day) as usize].to_string(), DAYS[weekday(day) as usize], show_date(day));
        }
    }
    // "in 90 days", "3 weeks ago", "2 weeks from tomorrow"
    // An amount past a few thousand years is not a date, and would overflow the sums.
    let amount_unit = |a: &str, u: &str| Some((a.parse::<i64>().ok().filter(|n| n.abs() <= 100_000)?, u.to_string()));
    if words.len() == 3 && words[0] == "in" && let Some((n, u)) = amount_unit(words[1], words[2]) && let Some(day) = shift(today, n, &u) {
        return copy(show_date(day), &show_date(day), format!("{} from today", plural(n, u.trim_end_matches('s'))));
    }
    if words.len() == 3 && words[2] == "ago" && let Some((n, u)) = amount_unit(words[0], words[1]) && let Some(day) = shift(today, -n, &u) {
        return copy(show_date(day), &show_date(day), format!("{} ago", plural(n, u.trim_end_matches('s'))));
    }
    if words.len() >= 4 && words[2] == "from" && let Some((n, u)) = amount_unit(words[0], words[1]) && let Some((base, used)) = parse_date(&words[3..], today) && 3 + used == words.len() && let Some(day) = shift(base, n, &u) {
        return copy(show_date(day), &show_date(day), format!("{} from {}", plural(n, u.trim_end_matches('s')), show_date(base)));
    }
    // "<date> + 90 days", "today - 2 weeks"
    if let Some((base, used)) = parse_date(&words, today)
        && words.len() == used + 3
        && let Some(sign) = match words[used] {
            "+" => Some(1),
            "‐" | "-" => Some(-1),
            _ => None,
        }
        && let Some((n, u)) = amount_unit(words[used + 1], words[used + 2])
        && let Some(day) = shift(base, sign * n, &u)
    {
        return copy(show_date(day), &show_date(day), format!("{} {} {}", show_date(base), if sign > 0 { "plus" } else { "minus" }, plural(n, u.trim_end_matches('s'))));
    }
    Vec::new()
}

// ---- Percentages, tips and splitting ----------------------------------------------------------

fn number(word: &str) -> Option<f64> {
    word.trim_start_matches('$').replace(',', "").parse::<f64>().ok().filter(|v| v.is_finite())
}

fn percent(word: &str) -> Option<f64> {
    word.strip_suffix('%').and_then(number)
}

fn money(v: f64) -> String {
    format!("{v:.2}")
}

fn percent_rows(text: &str) -> Vec<Entry> {
    let spaced = text.replace('?', "");
    let mut words: Vec<&str> = spaced.split_whitespace().collect();
    while matches!(words.first(), Some(&("what" | "whats" | "what's" | "is" | "how" | "much"))) && words.len() > 2 {
        words.remove(0);
    }
    let copy = |title: String, payload: &str, detail: &str| vec![row("calc", title, payload, &format!("{detail} \u{b7} Enter copies"))];
    // 20% of 85
    if words.len() == 3 && words[1] == "of" && let (Some(p), Some(v)) = (percent(words[0]), number(words[2])) {
        let r = v * p / 100.0;
        return copy(show_digits(r, 8), &show_digits(r, 8), &format!("{}% of {}", show_number(p), show_number(v)));
    }
    // 17 is what % of 85, 17 of 85 as a percent
    if words.len() >= 5 && words[1] == "is" && words[2] == "what" && matches!(words[3], "%" | "percent") && words[4] == "of" && let (Some(a), Some(b)) = (words.first().and_then(|w| number(w)), words.get(5).and_then(|w| number(w))) && b != 0.0 {
        let r = a / b * 100.0;
        return copy(format!("{}%", show_digits(r, 6)), &format!("{}%", show_digits(r, 6)), &format!("{} of {}", show_number(a), show_number(b)));
    }
    // 20% off 85
    if words.len() == 3 && words[1] == "off" && let (Some(p), Some(v)) = (percent(words[0]), number(words[2])) {
        let r = v * (1.0 - p / 100.0);
        return copy(money(r), &money(r), &format!("{} off {}, saves {}", words[0], show_number(v), money(v - r)));
    }
    // tip 18% 64, tip 64 18%, tip 64; with "split 4" or "by 4"
    if words.first() == Some(&"tip") || words.first() == Some(&"split") {
        return tip_rows(&words);
    }
    Vec::new()
}

fn tip_rows(words: &[&str]) -> Vec<Entry> {
    let mut bill = None;
    let mut tip = None;
    let mut people = None;
    let mut i = 1;
    while i < words.len() {
        let w = words[i];
        if let Some(p) = percent(w) {
            tip = Some(p);
        } else if matches!(w, "by" | "split" | "among" | "between" | "for") && let Some(n) = words.get(i + 1).and_then(|n| n.parse::<u32>().ok()) {
            people = Some(n);
            i += 1;
        } else if matches!(w, "tip") && let Some(p) = words.get(i + 1).and_then(|p| percent(p).or_else(|| number(p))) {
            tip = Some(p);
            i += 1;
        } else if let Some(v) = number(w) {
            if bill.is_none() {
                bill = Some(v);
            } else if people.is_none() && words[0] == "split" && v.fract() == 0.0 {
                people = Some(v as u32);
            } else {
                return Vec::new();
            }
        } else if !matches!(w, "ways" | "people" | "on" | "at" | "ea") {
            return Vec::new();
        }
        i += 1;
    }
    let Some(bill) = bill else { return Vec::new() };
    if people == Some(0) || people.is_some_and(|n| n > 1000) {
        return Vec::new();
    }
    let one = |p: f64| {
        let tip_amount = bill * p / 100.0;
        let total = bill + tip_amount;
        let (title, detail) = match people {
            Some(n) => (format!("{} each", money(total / f64::from(n))), format!("{}% tip, total {}, {n} ways", show_number(p), money(total))),
            None => (format!("Total {}", money(total)), format!("{}% tip is {}", show_number(p), money(tip_amount))),
        };
        let copy_text = match people {
            Some(n) => money(total / f64::from(n)),
            None => money(total),
        };
        row("calc", title, &copy_text, &format!("{detail} \u{b7} Enter copies"))
    };
    if words[0] == "split" && tip.is_none() {
        return match people {
            Some(n) => vec![row("calc", format!("{} each", money(bill / f64::from(n))), &money(bill / f64::from(n)), &format!("{} split {n} ways \u{b7} Enter copies", money(bill)))],
            None => Vec::new(),
        };
    }
    match tip {
        Some(p) => vec![one(p)],
        None => [15.0, 18.0, 20.0].into_iter().map(one).collect(),
    }
}

// ---- Number bases -----------------------------------------------------------------------------

fn base_named(word: &str) -> Option<u32> {
    Some(match word {
        "hex" | "hexadecimal" => 16,
        "dec" | "decimal" => 10,
        "bin" | "binary" => 2,
        "oct" | "octal" => 8,
        _ => return None,
    })
}

fn base_rows(text: &str) -> Vec<Entry> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (num, from, join, to) = match words[..] {
        [n, j, t] => (n, None, j, t),
        [n, f, j, t] => (n, base_named(f), j, t),
        _ => return Vec::new(),
    };
    if !matches!(join, "in" | "to" | "as" | "into" | "=") {
        return Vec::new();
    }
    let Some(to) = base_named(to) else { return Vec::new() };
    let (digits, radix) = match (num.get(..2), from) {
        (Some("0x"), _) => (&num[2..], 16),
        (Some("0b"), _) => (&num[2..], 2),
        (Some("0o"), _) => (&num[2..], 8),
        (_, Some(f)) => (num, f),
        _ => (num, 10),
    };
    let digits = digits.replace('_', "");
    let Ok(v) = u128::from_str_radix(&digits, radix) else { return Vec::new() };
    let (text, was) = match to {
        16 => (format!("0x{v:X}"), format!("{} in decimal", v)),
        2 => (format!("0b{v:b}"), format!("{} in decimal", v)),
        8 => (format!("0o{v:o}"), format!("{} in decimal", v)),
        _ => (v.to_string(), format!("{num} read as base {radix}")),
    };
    vec![row("calc", text.clone(), &text, &format!("{was} \u{b7} Enter copies"))]
}

// ---- Colours ----------------------------------------------------------------------------------

fn colour_rows(text: &str) -> Vec<Entry> {
    let Some((r, g, b)) = parse_colour(text) else { return Vec::new() };
    let (h, s, l) = to_hsl(r, g, b);
    let hex = format!("#{r:02X}{g:02X}{b:02X}");
    let swatch = |title: String, name: &str| {
        let payload = format!("{title}\u{2}{r:02X}{g:02X}{b:02X}");
        row("swatch", title, &payload, &format!("{name} \u{b7} Enter copies"))
    };
    vec![swatch(hex, "Hex"), swatch(format!("rgb({r}, {g}, {b})"), "RGB"), swatch(format!("hsl({h}, {s}%, {l}%)"), "HSL")]
}

fn parse_colour(text: &str) -> Option<(u8, u8, u8)> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let full = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
            6 => hex.to_string(),
            _ => return None,
        };
        let v = u32::from_str_radix(&full, 16).ok()?;
        return Some(((v >> 16) as u8, (v >> 8) as u8, v as u8));
    }
    let function = |name: &str| -> Option<Vec<f64>> {
        let inner = t.strip_prefix(name)?.trim_start();
        let inner = inner.strip_prefix('(').map_or(inner, |i| i.trim_end_matches(')'));
        let nums: Vec<f64> = inner.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()).map(|p| p.trim_end_matches('%').trim_end_matches("deg").parse::<f64>()).collect::<Result<_, _>>().ok()?;
        (nums.len() == 3).then_some(nums)
    };
    if let Some(v) = function("rgb") {
        return v.iter().all(|c| (0.0..=255.0).contains(c)).then(|| (v[0] as u8, v[1] as u8, v[2] as u8));
    }
    if let Some(v) = function("hsl") {
        return ((0.0..=360.0).contains(&v[0]) && (0.0..=100.0).contains(&v[1]) && (0.0..=100.0).contains(&v[2])).then(|| from_hsl(v[0], v[1] / 100.0, v[2] / 100.0));
    }
    None
}

fn to_hsl(r: u8, g: u8, b: u8) -> (u32, u32, u32) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-9 {
        return (0, 0, (l * 100.0).round() as u32);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    ((h.round() as u32) % 360, (s * 100.0).round() as u32, (l * 100.0).round() as u32)
}

fn from_hsl(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

// ---- Emoji ------------------------------------------------------------------------------------

/// Names that find each emoji; the first is its own.
const EMOJI: &[(&str, &str)] = &[
    ("smile happy grin", "😄"), ("joy laugh lol", "😂"), ("heart love", "❤️"), ("fire hot lit", "🔥"), ("thumbsup like yes ok", "👍"),
    ("thumbsdown dislike no", "👎"), ("tada party celebrate", "🎉"), ("clap applause", "👏"), ("pray thanks please", "🙏"), ("eyes look", "👀"),
    ("thinking hmm", "🤔"), ("cry sad tear", "😢"), ("sob", "😭"), ("wink", "😉"), ("cool sunglasses", "😎"), ("kiss", "😘"),
    ("blush shy", "😊"), ("angry mad", "😠"), ("scream shock", "😱"), ("sleep tired zzz", "😴"), ("sweat nervous", "😅"), ("rofl", "🤣"),
    ("skull dead", "💀"), ("ghost", "👻"), ("poop", "💩"), ("robot", "🤖"), ("alien", "👽"), ("sparkles shine", "✨"), ("star", "⭐"),
    ("rocket launch ship", "🚀"), ("hundred perfect", "💯"), ("check done tick", "✅"), ("cross wrong x", "❌"), ("warning caution", "⚠️"),
    ("question", "❓"), ("exclamation", "❗"), ("bulb idea", "💡"), ("bell notify", "🔔"), ("lock secure", "🔒"), ("key", "🔑"),
    ("mail email letter", "✉️"), ("phone mobile", "📱"), ("laptop computer", "💻"), ("keyboard", "⌨️"), ("camera photo", "📷"),
    ("music note", "🎵"), ("headphones", "🎧"), ("movie film", "🎬"), ("game controller", "🎮"), ("book read", "📖"), ("pencil write", "✏️"),
    ("memo note", "📝"), ("calendar date", "📅"), ("clock time", "🕒"), ("hourglass wait", "⏳"), ("money cash dollar", "💰"),
    ("gift present", "🎁"), ("cake birthday", "🎂"), ("pizza", "🍕"), ("burger", "🍔"), ("fries", "🍟"), ("coffee", "☕"), ("beer", "🍺"),
    ("wine", "🍷"), ("apple", "🍎"), ("banana", "🍌"), ("strawberry", "🍓"), ("avocado", "🥑"), ("cookie", "🍪"), ("icecream", "🍦"),
    ("dog puppy", "🐶"), ("cat kitten", "🐱"), ("mouse", "🐭"), ("fox", "🦊"), ("bear", "🐻"), ("panda", "🐼"), ("unicorn", "🦄"),
    ("bee", "🐝"), ("butterfly", "🦋"), ("turtle", "🐢"), ("snake", "🐍"), ("dragon", "🐉"), ("whale", "🐳"), ("octopus", "🐙"),
    ("sun sunny", "☀️"), ("moon night", "🌙"), ("cloud", "☁️"), ("rain umbrella", "☔"), ("snow snowflake", "❄️"), ("rainbow", "🌈"),
    ("lightning bolt zap", "⚡"), ("earth world globe", "🌍"), ("tree", "🌳"), ("flower", "🌸"), ("rose", "🌹"), ("cactus", "🌵"),
    ("car", "🚗"), ("bus", "🚌"), ("plane airplane flight", "✈️"), ("train", "🚆"), ("bike bicycle", "🚲"), ("house home", "🏠"),
    ("muscle strong flex", "💪"), ("wave hello hi", "👋"), ("ok_hand okay", "👌"), ("victory peace", "✌️"), ("fist punch", "👊"),
    ("point_right right", "👉"), ("point_left left", "👈"), ("point_up up", "👆"), ("point_down down", "👇"), ("handshake deal", "🤝"),
    ("brain smart", "🧠"), ("tongue silly", "😛"), ("shrug", "🤷"), ("facepalm", "🤦"), ("salute", "🫡"), ("hug", "🤗"), ("nerd", "🤓"),
    ("clown", "🤡"), ("devil", "😈"), ("angel", "😇"), ("sick", "🤒"), ("party_face", "🥳"), ("pleading", "🥺"), ("melting", "🫠"),
    ("arrow_right", "➡️"), ("arrow_left", "⬅️"), ("arrow_up", "⬆️"), ("arrow_down", "⬇️"), ("plus", "➕"), ("minus", "➖"), ("infinity", "♾️"),
    ("trophy win", "🏆"), ("medal", "🏅"), ("crown king queen", "👑"), ("gem diamond", "💎"), ("ring", "💍"), ("flag", "🚩"),
    ("football soccer", "⚽"), ("basketball", "🏀"), ("tennis", "🎾"), ("dart target", "🎯"), ("dice", "🎲"), ("puzzle", "🧩"),
    ("tools wrench", "🔧"), ("hammer", "🔨"), ("gear settings", "⚙️"), ("magnet", "🧲"), ("bug", "🐛"), ("package box", "📦"),
    ("link chain", "🔗"), ("paperclip", "📎"), ("pushpin pin", "📌"), ("scissors cut", "✂️"), ("trash bin", "🗑️"), ("folder", "📁"),
    ("chart graph", "📈"), ("battery", "🔋"), ("plug", "🔌"), ("satellite", "📡"), ("microphone mic", "🎤"), ("speaker volume", "🔊"),
    ("mute", "🔇"), ("zzz", "💤"), ("boom explosion", "💥"), ("dizzy", "💫"), ("drop water", "💧"), ("sweat_drops", "💦"),
];

fn emoji_rows(text: &str) -> Vec<Entry> {
    let Some(query) = text.strip_prefix(':') else { return Vec::new() };
    let query = query.trim().trim_end_matches(':');
    if query.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, &str, &str)> = EMOJI
        .iter()
        .filter_map(|(names, emoji)| {
            let first = names.split(' ').next().unwrap_or("");
            let rank = if first == query { 0 } else if first.starts_with(query) { 1 } else if names.split(' ').any(|n| n.starts_with(query)) { 2 } else { return None };
            Some((rank, first, *emoji))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().take(crate::dashboard::LAUNCH_ROWS).map(|(_, name, emoji)| row("emoji", name.replace('_', " "), emoji, "Enter copies")).collect()
}

// ---- Asking Claude ----------------------------------------------------------------------------

/// `? why is the sky blue`: Enter sends it in a chat of its own and shows the answer there as it is written.
fn ask_rows(text: &str) -> Vec<Entry> {
    let Some(question) = text.strip_prefix('?') else { return Vec::new() };
    let question = question.trim();
    if question.chars().count() < 2 {
        return Vec::new();
    }
    vec![row("ask", format!("Ask Claude: {}", first_line(question)), question, "Enter sends it to a chat")]
}

// ---- Snippets ---------------------------------------------------------------------------------

/// A pinned text that starts with `;name ` is a snippet called `name`; what follows the name is what gets pasted.
fn snippet_parts(text: &str) -> (Option<String>, &str) {
    if let Some(rest) = text.strip_prefix(';') {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end > 0 && end < 20 {
            return (Some(rest[..end].to_lowercase()), rest[end..].trim_start());
        }
    }
    (None, text)
}

/// `;` lists the pinned texts, `;addr` the ones named that (or, unnamed, containing it); Enter pastes one.
fn snippet_rows(text: &str, pinned: &[String]) -> Vec<Entry> {
    let Some(query) = text.strip_prefix(';') else { return Vec::new() };
    let query = query.trim().to_lowercase();
    let mut found: Vec<(u8, String, String)> = Vec::new();
    for snippet in pinned {
        let (name, body) = snippet_parts(snippet);
        if body.trim().is_empty() {
            continue;
        }
        let rank = match &name {
            Some(n) if query.is_empty() || *n == query => 0,
            Some(n) if n.starts_with(&query) => 1,
            _ if query.is_empty() => 2,
            _ if body.to_lowercase().contains(&query) => 3,
            _ => continue,
        };
        let title = match &name {
            Some(n) => format!(";{n}  {}", first_line(body)),
            None => first_line(body),
        };
        found.push((rank, title, body.to_string()));
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().take(crate::dashboard::LAUNCH_ROWS).map(|(_, title, body)| row("snippet", title, &body, "Enter pastes it")).collect()
}

// ---- Web shortcuts ----------------------------------------------------------------------------

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn web_rows(text: &str) -> Vec<Entry> {
    let Some((word, rest)) = text.split_once(char::is_whitespace) else { return Vec::new() };
    let rest = rest.trim();
    if rest.is_empty() {
        return Vec::new();
    }
    let (site, url) = match word.to_lowercase().as_str() {
        "g" | "google" => ("Google", format!("https://www.google.com/search?q={}", encode(rest))),
        "yt" | "youtube" => ("YouTube", format!("https://www.youtube.com/results?search_query={}", encode(rest))),
        "gh" | "github" => ("GitHub", format!("https://github.com/search?q={}", encode(rest))),
        "w" | "wiki" => ("Wikipedia", format!("https://en.wikipedia.org/w/index.php?search={}", encode(rest))),
        "maps" | "map" => ("Maps", format!("https://www.google.com/maps/search/{}", encode(rest))),
        "ddg" => ("DuckDuckGo", format!("https://duckduckgo.com/?q={}", encode(rest))),
        "so" => ("Stack Overflow", format!("https://stackoverflow.com/search?q={}", encode(rest))),
        "amazon" => ("Amazon", format!("https://www.amazon.com/s?k={}", encode(rest))),
        _ => return Vec::new(),
    };
    vec![row("url", format!("Search {site} for {rest}"), &url, "Enter opens")]
}

// ---- Text tools -------------------------------------------------------------------------------

/// Fills `buf` from the system's random source.
pub fn random_bytes(buf: &mut [u8]) -> bool {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG).is_ok() }
}

fn uuid() -> Option<String> {
    let mut b = [0u8; 16];
    if !random_bytes(&mut b) {
        return None;
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Some(format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]))
}

fn password(len: usize) -> Option<String> {
    const SETS: [&str; 4] = ["abcdefghijkmnopqrstuvwxyz", "ABCDEFGHJKLMNPQRSTUVWXYZ", "23456789", "!@#$%^&*-_+="];
    let all: Vec<char> = SETS.iter().flat_map(|s| s.chars()).collect();
    // One of each kind first, then the rest from everything, then shuffled; the draws avoid modulo bias.
    let pick = |n: usize| -> Option<usize> {
        loop {
            let mut b = [0u8; 4];
            if !random_bytes(&mut b) {
                return None;
            }
            let v = u32::from_le_bytes(b) as usize;
            if v < (u32::MAX as usize / n) * n {
                return Some(v % n);
            }
        }
    };
    let mut chars: Vec<char> = Vec::new();
    for s in SETS.iter().take(len.min(4)) {
        chars.push(s.chars().nth(pick(s.len())?).unwrap_or('a'));
    }
    while chars.len() < len {
        chars.push(all[pick(all.len())?]);
    }
    for i in (1..chars.len()).rev() {
        chars.swap(i, pick(i + 1)?);
    }
    Some(chars.into_iter().collect())
}

pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend((data.len() as u64 * 8).to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0].iter().flat_map(|v| v.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                out.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = text.trim().bytes().filter(|b| *b != b'=' && !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || clean.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::new();
    for c in clean.chunks(4) {
        let mut n = 0u32;
        for (k, b) in c.iter().enumerate() {
            let v = B64.iter().position(|x| x == b)? as u32;
            n |= v << (18 - 6 * k);
        }
        out.extend([(n >> 16) as u8, (n >> 8) as u8, n as u8].into_iter().take(c.len() - 1));
    }
    Some(out)
}

/// The newest text copied, for tools that work on "what I copied".
fn clipboard_text() -> Option<String> {
    (0..20).find_map(crate::clipboard::text_of)
}

fn first_line(s: &str) -> String {
    let line = s.lines().next().unwrap_or("");
    let line: String = line.chars().take(120).collect();
    if s.lines().nth(1).is_some() || s.chars().count() > 120 { format!("{line}\u{2026}") } else { line }
}

fn title_case(s: &str) -> String {
    s.split(' ').map(capital).collect::<Vec<_>>().join(" ")
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn tool_rows(text: &str) -> Vec<Entry> {
    let (word, rest) = text.split_once(char::is_whitespace).map_or((text, ""), |(w, r)| (w, r.trim()));
    let lower = word.to_lowercase();
    let copy = |title: String, payload: &str, detail: &str| vec![row("calc", first_line(&title), payload, &format!("{detail} \u{b7} Enter copies"))];
    match lower.as_str() {
        "uuid" | "guid" if rest.is_empty() => {
            let Some(id) = uuid() else { return Vec::new() };
            copy(id.clone(), &id, "New UUID")
        }
        "password" | "pass" | "pw" => {
            let len = if rest.is_empty() { 16 } else { match rest.parse::<usize>() { Ok(n) if (4..=128).contains(&n) => n, _ => return Vec::new() } };
            let Some(p) = password(len) else { return Vec::new() };
            vec![row("secret", p.clone(), &p, &format!("New {len}-character password \u{b7} Enter copies"))]
        }
        "base64" | "b64" if !rest.is_empty() => copy(base64_encode(rest.as_bytes()), &base64_encode(rest.as_bytes()), "Base64"),
        "base64d" | "unbase64" | "b64d" if !rest.is_empty() => match base64_decode(rest).and_then(|b| String::from_utf8(b).ok()) {
            Some(s) => copy(s.clone(), &s, "Decoded base64"),
            None => Vec::new(),
        },
        "md5" if !rest.is_empty() => copy(md5_hex(rest.as_bytes()), &md5_hex(rest.as_bytes()), "MD5"),
        "sha256" | "sha" if !rest.is_empty() => {
            let mut h = crate::sha256::Sha256::default();
            h.update(rest.as_bytes());
            let hex = crate::sha256::hex(&h.finish());
            copy(hex.clone(), &hex, "SHA-256")
        }
        "urlencode" if !rest.is_empty() => copy(encode(rest).replace('+', "%20"), &encode(rest).replace('+', "%20"), "URL encoded"),
        "upper" | "lower" | "title" | "trim" | "slug" | "reverse" | "count" | "words" => {
            let (source, from) = if rest.is_empty() { (clipboard_text().unwrap_or_default(), "your clipboard") } else { (rest.to_string(), "what you typed") };
            if source.trim().is_empty() {
                return Vec::new();
            }
            let result = match lower.as_str() {
                "upper" => source.to_uppercase(),
                "lower" => source.to_lowercase(),
                "title" => title_case(&source.to_lowercase()),
                "trim" => source.split_whitespace().collect::<Vec<_>>().join(" "),
                "slug" => slug(&source),
                "reverse" => source.chars().rev().collect(),
                _ => {
                    let counts = format!("{} words, {} characters, {} lines", source.split_whitespace().count(), source.chars().count(), source.lines().count());
                    return vec![row("calc", counts.clone(), &counts, &format!("of {from} \u{b7} Enter copies"))];
                }
            };
            copy(result.clone(), &result, &format!("{lower} of {from}"))
        }
        "lorem" => {
            let n = if rest.is_empty() { 30 } else { match rest.parse::<usize>() { Ok(n) if (1..=500).contains(&n) => n, _ => return Vec::new() } };
            const WORDS: &str = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua enim ad minim veniam quis nostrud exercitation ullamco laboris nisi aliquip ex ea commodo consequat";
            let words: Vec<&str> = WORDS.split(' ').cycle().take(n).collect();
            let mut s = words.join(" ");
            s = capital(&s) + ".";
            copy(s.clone(), &s, &format!("{n} words of filler"))
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(rows: Vec<Entry>) -> Vec<String> {
        rows.into_iter().map(|r| r.name).collect()
    }

    fn on(text: &str, day: i64) -> Vec<String> {
        titles(date_rows(text, day))
    }

    #[test]
    fn dates_count_shift_and_name_days() {
        let t = days_from(2026, 12, 11);
        assert_eq!(on("days until dec 25", t), ["14 days"]);
        assert_eq!(on("how many days until 2027-01-01", t), ["21 days"]);
        assert_eq!(on("days until christmas", t), ["14 days"]);
        assert_eq!(on("days to dec 11", t), ["0 days"]);
        assert_eq!(on("today + 90 days", t), ["Thu 11 Mar 2027"]);
        assert_eq!(on("today+2 weeks", t), ["Fri 25 Dec 2026"]);
        assert_eq!(on("2026-01-31 + 1 month", t), ["Sat 28 Feb 2026"]);
        assert_eq!(on("in 3 weeks", t), ["Fri 1 Jan 2027"]);
        assert_eq!(on("10 days ago", t), ["Tue 1 Dec 2026"]);
        assert_eq!(on("what day is 2027-03-14", t), ["Sunday"]);
        assert_eq!(on("what day is dec 25 2026", t), ["Friday"]);
        assert_eq!(on("days between dec 25 and jan 1 2027", t), ["7 days"]);
        assert_eq!(on("2 weeks from tomorrow", t), ["Sat 26 Dec 2026"]);
        for no in ["days until", "days until foo", "5 days", "what day is 2026-13-40", "dec 25", "git", "today"] {
            assert!(on(no, t).is_empty(), "{no}");
        }
    }

    #[test]
    fn percentages_tips_and_splits() {
        let p = |t: &str| titles(percent_rows(t));
        assert_eq!(p("20% of 85"), ["17"]);
        assert_eq!(p("what is 15% of 200"), ["30"]);
        assert_eq!(p("17 is what % of 85"), ["20%"]);
        assert_eq!(p("20% off 85"), ["68.00"]);
        assert_eq!(p("tip 18% 64"), ["Total 75.52"]);
        assert_eq!(p("tip 64"), ["Total 73.60", "Total 75.52", "Total 76.80"]);
        assert_eq!(p("split 120 by 4"), ["30.00 each"]);
        assert_eq!(p("split 120 4"), ["30.00 each"]);
        assert_eq!(p("split 120 by 4 tip 15%"), ["34.50 each"]);
        for no in ["tip", "split 10 by 0", "split", "of 5", "20% of", "tip abc"] {
            assert!(p(no).is_empty(), "{no}");
        }
    }

    #[test]
    fn numbers_change_base_and_colours_read_every_way() {
        let b = |t: &str| titles(base_rows(t));
        assert_eq!(b("255 in hex"), ["0xFF"]);
        assert_eq!(b("0xff in dec"), ["255"]);
        assert_eq!(b("10 to bin"), ["0b1010"]);
        assert_eq!(b("ff hex to dec"), ["255"]);
        assert_eq!(b("0b1010 to hex"), ["0xA"]);
        assert!(b("hello in hex").is_empty() && b("12 in feet").is_empty());
        assert_eq!(parse_colour("#ff8800"), Some((255, 136, 0)));
        assert_eq!(parse_colour("#f80"), Some((255, 136, 0)));
        assert_eq!(parse_colour("rgb(255, 136, 0)"), Some((255, 136, 0)));
        assert_eq!(parse_colour("rgb 255 136 0"), Some((255, 136, 0)));
        assert_eq!(parse_colour("hsl(32, 100%, 50%)"), Some((255, 136, 0)));
        assert_eq!(titles(colour_rows("#ff8800")), ["#FF8800", "rgb(255, 136, 0)", "hsl(32, 100%, 50%)"]);
        assert!(parse_colour("#ggg").is_none() && parse_colour("ff8800").is_none() && parse_colour("rgb(300,0,0)").is_none());
    }

    #[test]
    fn snippets_are_found_by_name_or_by_what_they_say() {
        let pinned = vec!["; addr no name".to_string(), ";addr 12 Main Street\nTown".to_string(), "call me on 555".to_string(), ";sig Best,\nRyko".to_string()];
        let t = |q: &str| titles(snippet_rows(q, &pinned));
        assert_eq!(t(";addr"), [";addr  12 Main Street\u{2026}", "; addr no name"], "the named one leads, then what mentions it");
        assert_eq!(snippet_rows(";addr", &pinned)[0].target.split('\u{1}').nth(1), Some("12 Main Street\nTown"));
        assert_eq!(t(";sig").len(), 1);
        assert_eq!(t(";").len(), 4, "every pinned text");
        assert_eq!(t(";555"), ["call me on 555"]);
        assert!(t(";zzz").is_empty() && t("addr").is_empty());
        assert_eq!(snippet_parts(";x y"), (Some("x".to_string()), "y"));
        assert_eq!(snippet_parts("plain"), (None, "plain"));
    }

    #[test]
    fn a_question_mark_asks_claude() {
        assert_eq!(titles(ask_rows("? why is the sky blue")), ["Ask Claude: why is the sky blue"]);
        assert_eq!(ask_rows("?why")[0].target.split('\u{1}').nth(1), Some("why"));
        assert!(ask_rows("?").is_empty() && ask_rows("? ").is_empty() && ask_rows("why?").is_empty());
    }

    #[test]
    fn emoji_are_found_by_name_and_web_and_text_tools_answer() {
        assert_eq!(titles(emoji_rows(":fire"))[0], "fire");
        assert!(titles(emoji_rows(":thumb")).len() >= 2);
        assert!(emoji_rows(":").is_empty() && emoji_rows("fire").is_empty());
        assert_eq!(web_rows("g rust lang")[0].name, "Search Google for rust lang");
        assert!(web_rows("g").is_empty() && web_rows("git status").is_empty());
        assert_eq!(encode("a b&c"), "a+b%26c");
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_decode("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(base64_decode("aGVsbG8").as_deref(), Some(&b"hello"[..]));
        assert!(base64_decode("!!!").is_none());
        assert_eq!(titles(tool_rows("title hello big world")), ["Hello Big World"]);
        assert_eq!(titles(tool_rows("slug Hello, World!")), ["hello-world"]);
        assert_eq!(titles(tool_rows("count one two")), ["2 words, 7 characters, 1 lines"]);
        let id = uuid().unwrap();
        assert_eq!((id.len(), id.matches('-').count(), &id[14..15]), (36, 4, "4"));
        let p = password(20).unwrap();
        assert_eq!(p.chars().count(), 20);
        assert!(p.chars().any(|c| c.is_ascii_digit()) && p.chars().any(|c| c.is_ascii_uppercase()) && p.chars().any(|c| c.is_ascii_lowercase()));
        assert_ne!(password(20), password(20));
        assert!(tool_rows("password 3").is_empty() && tool_rows("uuid x").is_empty());
    }
}
