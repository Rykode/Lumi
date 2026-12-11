//! The plugin kit: what a plugin file can show and do, kept in one place so that the checker, the drawing and the
//! reference the chat assistant reads (`reference()`) all come from the same lists and cannot drift apart.
//!
//! A plugin file is plain text. `page = Title | icon` starts a page of the Plugins tab and each line after it
//! adds one thing to it (`value`, `bar`, `text`, `list`, `button`); `{name}` in a text is replaced by a live
//! value of the app. A plugin never touches Lumi's program or code: it only names values to show and actions to
//! run, and Lumi does the rest. Plugins made in the chat can neither run programs nor take effect without the
//! user pressing Install.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::dashboard::{Card, clip_card, half};

// ---- What there is ----------------------------------------------------------------------------

/// Values a text can show with `{name}`: name and what it is.
pub const VALUES: &[(&str, &str)] = &[
    ("cpu", "processor use, 0 to 100"),
    ("ram", "memory use, 0 to 100"),
    ("disk", "use of the first drive, 0 to 100"),
    ("disk.free", "free space on the first drive, like 212 GB"),
    ("disk.total", "size of the first drive, like 476 GB"),
    ("disk.free.pct", "free space on the first drive, 0 to 100"),
    ("uptime", "how long the PC has been on, like 2d 4h"),
    ("net.down", "download speed, like 1.2 MB/s"),
    ("net.up", "upload speed"),
    ("time", "the time, like 21:45"),
    ("date", "the date, like Fri 11 Dec"),
    ("weather.temp", "the temperature with its unit"),
    ("weather.city", "the weather's city"),
    ("weather.desc", "the weather in words, like Clear"),
    ("tasks.open", "how many tasks are not done"),
    ("tasks.done", "how many tasks are ticked off"),
    ("tasks.next", "the title of the first open task"),
    ("alerts.count", "how many notifications are kept"),
    ("alerts.latest", "the newest notification's title"),
    ("media.title", "the playing track"),
    ("media.artist", "its artist"),
    ("media.state", "playing, paused or nothing"),
    ("phone.state", "connected, waiting or off"),
    ("focus.state", "on while notifications are held, else off"),
    ("battery", "battery charge, 0 to 100 (100 on a PC with no battery)"),
    ("battery.state", "charging, on battery or plugged in"),
    ("volume", "the system volume, 0 to 100"),
    ("clipboard.count", "how many things the clipboard history holds"),
    ("tasks.overdue", "how many open tasks are past their time"),
    ("calendar.next", "the title of the next event"),
    ("calendar.in", "when it starts, like in 25 min"),
    ("weather.high", "today's highest temperature"),
    ("weather.low", "today's lowest temperature"),
    ("day", "the weekday, like Friday"),
    ("net.down.kb", "download speed in KB/s, a number"),
    ("net.up.kb", "upload speed in KB/s, a number"),
];

/// The values that are plain numbers: the ones a chart can draw and a `when` can compare with > and <.
pub const NUMERIC: &[&str] = &["cpu", "ram", "disk", "disk.free.pct", "battery", "volume", "clipboard.count", "tasks.open", "tasks.done", "tasks.overdue", "alerts.count", "net.down.kb", "net.up.kb"];

/// Lists a `list` can show: name and what it is.
pub const LISTS: &[(&str, &str)] = &[("tasks", "open tasks, soonest first"), ("alerts", "the newest notifications"), ("events", "calendar events that have not ended"), ("pinned", "pinned clipboard texts"), ("drives", "each drive and how full it is")];

/// What a `button` can do: the action's name, its argument and what it does.
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("task.add", "text", "adds a task; a time at its end like 'tomorrow 9am' sets when it is due"),
    ("remind", "when and what", "sets a reminder, like '15m call mom' or 'at 5pm stretch'"),
    ("notify", "text", "shows the text on the island"),
    ("copy", "text", "copies the text"),
    ("open", "https address", "opens a web address (only http and https)"),
    ("chat", "question", "asks Claude in a chat of its own"),
    ("snap", "layout", "moves the window in front: left, right, top, bottom, max, center, topleft, topright, bottomleft, bottomright, leftthird, middlethird, rightthird, restore"),
    ("volume", "0 to 100", "sets the volume"),
    ("focus", "minutes", "holds notifications for that long"),
    ("media", "playpause, next or previous", "controls the music"),
];

/// Icons for a page: name and the drawing it picks.
pub const ICONS: &[&str] = &["grid", "clipboard", "gear", "sun", "moon", "cloud", "music", "mic", "camera", "pin", "robot", "calendar", "note", "folder", "bell", "file", "download", "clock", "check", "phone", "search", "image", "palette", "eye", "chat", "location"];

/// The drawing for an icon name.
pub fn icon(name: &str) -> crate::gfx::icons_data::Icon {
    use crate::gfx::icons_data as i;
    match name {
        "clipboard" => i::CLIPBOARD,
        "gear" => i::GEAR,
        "sun" => i::SUN,
        "moon" => i::MOON,
        "cloud" => i::CLOUD,
        "music" => i::MUSIC_NOTE,
        "mic" => i::MICROPHONE,
        "camera" => i::CAMERA,
        "pin" => i::PIN,
        "robot" => i::ROBOT,
        "calendar" => i::CALENDAR,
        "note" => i::NOTE,
        "folder" => i::FOLDER,
        "bell" => i::BELL,
        "file" => i::FILE,
        "download" => i::DOWNLOAD,
        "clock" => i::CLOCK,
        "check" => i::CHECK_CIRCLE,
        "phone" => i::PHONE,
        "search" => i::SEARCH,
        "image" => i::IMAGE,
        "palette" => i::PALETTE,
        "eye" => i::EYE,
        "chat" => i::CHAT,
        "location" => i::LOCATION,
        _ => i::GRID,
    }
}

/// What Lumi already does by itself. The assistant is told not to suggest these, or to rebuild them, unless the user
/// asks for one by name.
pub const BUILT_IN: &[&str] = &[
    "a clock, the date and the weather (the Home cards)",
    "processor, memory, disk and network use (the System card)",
    "a music player with the playing track and controls",
    "the calendar and the next event (the card on Home and the Calendar page)",
    "notifications (the Alerts card and page, snooze, rules)",
    "clipboard history with search and pinned snippets",
    "a shelf for parked files, and sending files and text to a phone",
    "a task list with due times, reminders, timers and a focus mode",
    "AI usage for coding tools (the Agents tab) and quick chats (the Chats tab)",
    "a notes field, app and file search, calculator, unit, currency and time zone answers, window snapping",
];

pub const MAX_PAGES: usize = 3;
/// Pages over all plugins that the tab reaches: as many as its header has room for.
pub const MAX_TOTAL_PAGES: usize = 5;
pub const MAX_ITEMS: usize = 16;
pub const MAX_BUTTONS: usize = 6;
const MAX_RULES: usize = 5;
const MAX_WIDGETS: usize = 2;
/// Widgets over all plugins that Home has room for.
pub const MAX_HOME_WIDGETS: usize = 3;
const MAX_COMMANDS: usize = 5;
const MAX_TEXT: usize = 120;

// ---- The spec ---------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Text(String),
    /// Label and the value shown big.
    Value(String, String),
    /// Label and a number from 0 to 100.
    Bar(String, String),
    /// Title and the name of a list.
    List(String, String),
    /// Label and the action it runs.
    Button(String, String),
    /// A heading over what follows.
    Title(String),
    /// Label and the numeric value drawn as a line over the last minute.
    Chart(String, String),
}

/// A small card on the Home page itself: a label, a value, and optionally a bar from 0 to 100.
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub label: String,
    pub value: String,
    pub bar: Option<String>,
}

/// `when = {cpu} > 90 | notify CPU is high`: the action runs when the condition turns true.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub value: String,
    pub op: String,
    pub rhs: String,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageSpec {
    pub title: String,
    pub icon: String,
    pub items: Vec<Item>,
    /// The file it came from, which is what removing the plugin removes.
    pub file: String,
}

/// A look a plugin asks for, laid over the settings while it is installed (never written into them).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Theme {
    pub hue: Option<u16>,
    pub corner: Option<u16>,
    pub bounce: Option<u16>,
    pub mascot: MascotLook,
}

/// What a plugin may ask of the mascot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MascotLook {
    pub on: Option<bool>,
    pub hue: Option<u16>,
    pub accessory: Option<u8>,
    pub eyes: Option<u8>,
    pub shape: Option<u8>,
    pub size: Option<u8>,
}

impl Theme {
    /// This theme with `other` over it: what `other` names wins.
    fn over(self, other: Theme) -> Theme {
        Theme {
            hue: other.hue.or(self.hue),
            corner: other.corner.or(self.corner),
            bounce: other.bounce.or(self.bounce),
            mascot: MascotLook { on: other.mascot.on.or(self.mascot.on), hue: other.mascot.hue.or(self.mascot.hue), accessory: other.mascot.accessory.or(self.mascot.accessory), eyes: other.mascot.eyes.or(self.mascot.eyes), shape: other.mascot.shape.or(self.mascot.shape), size: other.mascot.size.or(self.mascot.size) },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub name: String,
    pub file: String,
    pub pages: Vec<PageSpec>,
    pub rules: Vec<Rule>,
    /// Cards for Home.
    pub widgets: Vec<Widget>,
    /// Commands for the search row: name and action.
    pub commands: Vec<(String, String)>,
    pub theme: Theme,
    /// Whether the file says the chat made it.
    pub from_chat: bool,
    /// Whether it also has a command to run (`run =`), which a plugin made in the chat may not.
    pub runs: bool,
}

fn known_value(name: &str) -> bool {
    VALUES.iter().any(|(n, _)| *n == name)
}

/// The names between braces in `text`, and whether every brace pairs up.
fn placeholders(text: &str) -> (Vec<&str>, bool) {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else { return (out, false) };
        out.push(&rest[start + 1..start + end]);
        rest = &rest[start + end + 1..];
    }
    (out, !rest.contains('}'))
}

/// Reads a plugin file. `strict` is for what the chat wrote: a line that is not understood is an error, and
/// `run`, `every` and `window` (a program to run) are refused. The errors say the line and what is wrong.
pub fn parse_spec(text: &str, strict: bool) -> Result<Spec, Vec<String>> {
    let mut spec = Spec::default();
    let mut errors = Vec::new();
    for (n, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = raw.trim();
        let at = n + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            errors.push(format!("line {at}: expected `key = value`"));
            continue;
        };
        let (key, value) = (key.trim().to_lowercase(), value.trim());
        let parts: Vec<&str> = value.split('|').map(str::trim).collect();
        let check_text = |t: &str, errors: &mut Vec<String>| {
            if t.chars().count() > MAX_TEXT {
                errors.push(format!("line {at}: more than {MAX_TEXT} characters"));
            }
            let (names, balanced) = placeholders(t);
            if !balanced {
                errors.push(format!("line {at}: a brace is not closed"));
            }
            for name in names {
                if !known_value(name) {
                    errors.push(format!("line {at}: no value called {{{name}}}"));
                }
            }
        };
        match key.as_str() {
            "name" => {
                if value.chars().count() > 40 {
                    errors.push(format!("line {at}: the name is at most 40 characters"));
                }
                spec.name = value.to_string();
            }
            "made_by" => spec.from_chat = value.eq_ignore_ascii_case("chat"),
            "run" | "every" | "window" => {
                spec.runs |= key == "run";
                if strict {
                    errors.push(format!("line {at}: `{key}` runs a program, which a plugin made in the chat may not do"));
                }
            }
            "page" => {
                if spec.pages.len() >= MAX_PAGES {
                    errors.push(format!("line {at}: at most {MAX_PAGES} pages"));
                    continue;
                }
                let icon = parts.get(1).copied().unwrap_or("grid").to_lowercase();
                if !ICONS.contains(&icon.as_str()) {
                    errors.push(format!("line {at}: no icon called {icon}"));
                }
                if parts[0].is_empty() {
                    errors.push(format!("line {at}: the page needs a title"));
                }
                spec.pages.push(PageSpec { title: parts[0].chars().take(18).collect(), icon, items: Vec::new(), file: String::new() });
            }
            "when" => {
                if spec.rules.len() >= MAX_RULES {
                    errors.push(format!("line {at}: at most {MAX_RULES} `when` lines"));
                    continue;
                }
                match (parts.as_slice(), parse_condition(parts.first().copied().unwrap_or(""))) {
                    ([_, action], Ok((value, op, rhs))) => {
                        if let Err(why) = check_action(action).and_then(|()| check_unattended(action)) {
                            errors.push(format!("line {at}: {why}"));
                        }
                        spec.rules.push(Rule { value, op, rhs, action: (*action).to_string() });
                    }
                    (_, Err(why)) => errors.push(format!("line {at}: {why}")),
                    _ => errors.push(format!("line {at}: `when` is written `when = {{value}} > 90 | action argument`")),
                }
            }
            "widget" => {
                if spec.widgets.len() >= MAX_WIDGETS {
                    errors.push(format!("line {at}: at most {MAX_WIDGETS} widgets in a plugin"));
                    continue;
                }
                match parts.as_slice() {
                    [label, v] | [label, v, _] if !label.is_empty() => {
                        check_text(label, &mut errors);
                        check_text(v, &mut errors);
                        let bar = parts.get(2).map(|b| (*b).to_string());
                        if let Some(b) = &bar {
                            match b.strip_prefix('{').and_then(|n| n.strip_suffix('}')) {
                                Some(name) if NUMERIC.contains(&name) => {}
                                _ => errors.push(format!("line {at}: the bar of a widget takes one number value like {{disk}}: {}", NUMERIC.join(", "))),
                            }
                        }
                        spec.widgets.push(Widget { label: (*label).to_string(), value: (*v).to_string(), bar });
                    }
                    _ => errors.push(format!("line {at}: `widget` is written `widget = Label | {{value}}` or `widget = Label | {{value}} | {{number}}`")),
                }
            }
            "command" => {
                if spec.commands.len() >= MAX_COMMANDS {
                    errors.push(format!("line {at}: at most {MAX_COMMANDS} commands"));
                    continue;
                }
                match parts.as_slice() {
                    [name, action] if !name.is_empty() && name.chars().count() <= 30 => {
                        if let Err(why) = check_action(action) {
                            errors.push(format!("line {at}: {why}"));
                        }
                        spec.commands.push(((*name).to_string(), (*action).to_string()));
                    }
                    _ => errors.push(format!("line {at}: `command` is written `command = Name | action argument`")),
                }
            }
            "text" | "value" | "bar" | "list" | "button" | "title" | "chart" => {
                let Some(page) = spec.pages.last_mut() else {
                    errors.push(format!("line {at}: `{key}` comes after a `page = Title | icon` line"));
                    continue;
                };
                if page.items.len() >= MAX_ITEMS {
                    errors.push(format!("line {at}: at most {MAX_ITEMS} things on a page"));
                    continue;
                }
                let item = match (key.as_str(), parts.as_slice()) {
                    ("text", _) => {
                        check_text(value, &mut errors);
                        Item::Text(value.to_string())
                    }
                    ("title", _) => {
                        check_text(value, &mut errors);
                        Item::Title(value.to_string())
                    }
                    ("chart", [label, v]) => {
                        check_text(label, &mut errors);
                        match v.strip_prefix('{').and_then(|n| n.strip_suffix('}')) {
                            Some(name) if NUMERIC.contains(&name) => {}
                            _ => errors.push(format!("line {at}: a chart takes one number value like {{cpu}}: {}", NUMERIC.join(", "))),
                        }
                        Item::Chart((*label).to_string(), (*v).to_string())
                    }
                    ("value", [label, v]) => {
                        check_text(label, &mut errors);
                        check_text(v, &mut errors);
                        Item::Value((*label).to_string(), (*v).to_string())
                    }
                    ("bar", [label, v]) => {
                        check_text(label, &mut errors);
                        check_text(v, &mut errors);
                        Item::Bar((*label).to_string(), (*v).to_string())
                    }
                    ("list", [title, name]) => {
                        check_text(title, &mut errors);
                        if !LISTS.iter().any(|(l, _)| l == name) {
                            errors.push(format!("line {at}: no list called {name}"));
                        }
                        Item::List((*title).to_string(), (*name).to_string())
                    }
                    ("button", [label, action]) => {
                        check_text(label, &mut errors);
                        if let Err(why) = check_action(action) {
                            errors.push(format!("line {at}: {why}"));
                        }
                        Item::Button((*label).to_string(), (*action).to_string())
                    }
                    (k, _) => {
                        errors.push(format!("line {at}: `{k}` is written `{k} = {}`", shape_of(k)));
                        continue;
                    }
                };
                page.items.push(item);
            }
            "mascot.on" | "mascot.hue" | "mascot.accessory" | "mascot.eyes" | "mascot.corners" | "mascot.size" => {
                let pick = |names: &[&str]| names.iter().position(|n| n.eq_ignore_ascii_case(value)).map(|i| i as u8);
                let m = &mut spec.theme.mascot;
                let ok = match key.as_str() {
                    "mascot.on" => match value.to_lowercase().as_str() {
                        "yes" | "on" | "true" => {
                            m.on = Some(true);
                            true
                        }
                        "no" | "off" | "false" => {
                            m.on = Some(false);
                            true
                        }
                        _ => false,
                    },
                    "mascot.hue" => value.parse::<u16>().ok().filter(|h| *h <= 359).map(|h| m.hue = Some(h)).is_some(),
                    "mascot.size" => value.parse::<u8>().ok().filter(|s| (70..=140).contains(s)).map(|s| m.size = Some(s)).is_some(),
                    "mascot.accessory" => pick(crate::mascot::ACCESSORIES).map(|i| m.accessory = Some(i)).is_some(),
                    "mascot.eyes" => pick(crate::mascot::EYES).map(|i| m.eyes = Some(i)).is_some(),
                    _ => pick(crate::mascot::SHAPES).map(|i| m.shape = Some(i)).is_some(),
                };
                if !ok {
                    errors.push(format!("line {at}: {key} does not take `{value}` (hue 0-359, size 70-140, accessory {}, eyes {}, corners {}, on yes/no)", crate::mascot::ACCESSORIES.join("/").to_lowercase(), crate::mascot::EYES.join("/").to_lowercase(), crate::mascot::SHAPES.join("/").to_lowercase()));
                }
            }
            "theme.hue" | "theme.corner" | "theme.bounce" => match value.parse::<u16>() {
                Ok(v) => match key.as_str() {
                    "theme.hue" if v <= 360 => spec.theme.hue = Some(v),
                    "theme.corner" if (50..=300).contains(&v) => spec.theme.corner = Some(v),
                    "theme.bounce" if v <= 100 => spec.theme.bounce = Some(v),
                    _ => errors.push(format!("line {at}: {key} is out of range (hue 0-360, corner 50-300, bounce 0-100)")),
                },
                Err(_) => errors.push(format!("line {at}: {key} is a whole number")),
            },
            other => {
                if strict {
                    errors.push(format!("line {at}: unknown key `{other}`"));
                }
            }
        }
    }
    for page in &spec.pages {
        if page.items.iter().filter(|i| matches!(i, Item::Button(..))).count() > MAX_BUTTONS {
            errors.push(format!("page {}: at most {MAX_BUTTONS} buttons", page.title));
        }
        if page.items.is_empty() {
            errors.push(format!("page {}: nothing on it", page.title));
        }
    }
    if spec.name.trim().is_empty() {
        errors.push("the plugin needs `name = ...`".to_string());
    }
    if spec.pages.is_empty() && spec.theme == Theme::default() && spec.rules.is_empty() && spec.commands.is_empty() && spec.widgets.is_empty() && strict {
        errors.push("the plugin has no page, widget, theme, `when` or `command`, so it does nothing".to_string());
    }
    if errors.is_empty() { Ok(spec) } else { Err(errors) }
}

/// `{cpu} > 90` as its value, operator and right-hand side.
fn parse_condition(text: &str) -> Result<(String, String, String), String> {
    let text = text.trim();
    let (lhs, rest) = text.split_once(char::is_whitespace).ok_or("a condition looks like {cpu} > 90")?;
    let name = lhs.strip_prefix('{').and_then(|n| n.strip_suffix('}')).filter(|n| known_value(n)).ok_or("a condition starts with a value in braces, like {cpu}")?;
    let rest = rest.trim();
    let op = [">=", "<=", "==", "!=", ">", "<"].into_iter().find(|op| rest.starts_with(op)).ok_or("the operator is one of > < >= <= == !=")?;
    let rhs = rest[op.len()..].trim();
    if rhs.is_empty() || rhs.chars().count() > 30 {
        return Err("the condition needs something to compare with".to_string());
    }
    if matches!(op, ">" | "<" | ">=" | "<=") && (!NUMERIC.contains(&name) || rhs.parse::<f32>().is_err()) {
        return Err(format!("{op} compares numbers: {}", NUMERIC.join(", ")));
    }
    Ok((name.to_string(), op.to_string(), rhs.to_string()))
}

fn shape_of(key: &str) -> &'static str {
    match key {
        "value" | "bar" => "Label | {value}",
        "list" => "Title | listname",
        "chart" => "Label | {cpu}",
        "button" => "Label | action argument",
        _ => "text",
    }
}

/// What may run with nobody pressing anything (a `when`): only what cannot move the user's things or reach out.
fn check_unattended(action: &str) -> Result<(), String> {
    let (name, arg) = action.split_once(char::is_whitespace).map_or((action, ""), |(n, a)| (n, a.trim()));
    match name {
        "notify" | "focus" => Ok(()),
        "task.add" | "remind" if !arg.contains('{') => Ok(()),
        "task.add" | "remind" => Err(format!("{name} in a `when` takes fixed text, with no {{value}} in it")),
        _ => Err(format!("a `when` can only notify, task.add, remind or focus, not {name}")),
    }
}

/// Checks `action argument` against the list of actions.
pub fn check_action(action: &str) -> Result<(), String> {
    let (name, arg) = action.split_once(char::is_whitespace).map_or((action, ""), |(n, a)| (n, a.trim()));
    let Some((_, _, _)) = ACTIONS.iter().find(|(n, _, _)| *n == name) else {
        return Err(format!("no action called {name}"));
    };
    if arg.is_empty() {
        return Err(format!("{name} needs something after it"));
    }
    let (names, balanced) = placeholders(arg);
    if !balanced || names.iter().any(|n| !known_value(n)) {
        return Err(format!("{name}: a {{value}} in it is not one that exists"));
    }
    match name {
        "open" if !(arg.starts_with("https://") || arg.starts_with("http://")) => Err("open takes an http or https address".to_string()),
        // What the app knows (a notification, a track) is never put into an address.
        "open" if arg.contains('{') => Err("open takes a fixed address, with no {value} in it".to_string()),
        "volume" if arg.parse::<u32>().map_or(true, |v| v > 100) => Err("volume takes 0 to 100".to_string()),
        "focus" if arg.parse::<u32>().map_or(true, |v| !(1..=240).contains(&v)) => Err("focus takes minutes, 1 to 240".to_string()),
        "media" if !["playpause", "next", "previous"].contains(&arg) => Err("media takes playpause, next or previous".to_string()),
        "snap" if !crate::sysops::layout_names().contains(&arg) => Err("snap takes one of the layout names".to_string()),
        _ => Ok(()),
    }
}

// ---- Live values ------------------------------------------------------------------------------

thread_local! {
    static VALUE_CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static LIST_CACHE: RefCell<HashMap<String, Vec<String>>> = RefCell::new(HashMap::new());
    static LAST_REFRESH: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    static HISTORY: RefCell<HashMap<String, std::collections::VecDeque<f32>>> = RefCell::new(HashMap::new());
    static RULE_STATE: RefCell<HashMap<String, (bool, Option<std::time::Instant>)>> = RefCell::new(HashMap::new());
    static REMOVE_ARMED: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    static SPECS: RefCell<Vec<Spec>> = const { RefCell::new(Vec::new()) };
    static PROBLEMS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static PAGE: Cell<usize> = const { Cell::new(0) };
    static SCROLL: Cell<f32> = const { Cell::new(0.0) };
}

/// Reads the values and lists again from what the app knows; once a second is enough, and drawing reads only
/// what this has put away.
pub fn refresh(stats: &crate::system::Stats, report: &crate::weather::Report, media: &crate::media::Media) {
    // Called on every wake of the loop, but the values only need looking at once a second.
    let due = LAST_REFRESH.with(|t| {
        let due = t.get().is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(900));
        if due {
            t.set(Some(std::time::Instant::now()));
        }
        due
    });
    if !due {
        return;
    }
    // Without plugins only what the mascot reads is worked out.
    let heavy = SPECS.with(|s| !s.borrow().is_empty());
    let mut v: HashMap<String, String> = HashMap::new();
    let mut put = |k: &str, s: String| {
        v.insert(k.to_string(), s);
    };
    put("cpu", format!("{:.0}", stats.cpu * 100.0));
    put("ram", format!("{:.0}", stats.ram * 100.0));
    put("disk", stats.drives.first().map_or("0".to_string(), |d| format!("{:.0}", d.used() * 100.0)));
    put("uptime", crate::dashboard::uptime(stats.uptime_secs));
    let gb = |bytes: u64| if bytes >= 1_000_000_000_000 { format!("{:.1} TB", bytes as f64 / 1e12) } else { format!("{:.0} GB", bytes as f64 / 1e9) };
    put("disk.free", stats.drives.first().map_or("-".to_string(), |d| gb(d.free)));
    put("disk.total", stats.drives.first().map_or("-".to_string(), |d| gb(d.total)));
    put("disk.free.pct", stats.drives.first().map_or("0".to_string(), |d| format!("{:.0}", 100.0 - d.used() * 100.0)));
    put("net.down", crate::dashboard::speed_text(stats.net_down));
    put("net.up", crate::dashboard::speed_text(stats.net_up));
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    put("time", format!("{:02}:{:02}", st.wHour, st.wMinute));
    let days = crate::instant::days_from(i64::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay));
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    put("date", format!("{} {} {}", ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][crate::instant::weekday(days) as usize], st.wDay, months[(st.wMonth as usize).clamp(1, 12) - 1]));
    match report {
        crate::weather::Report::Ready(w) => {
            put("weather.temp", format!("{}\u{b0}", crate::settings::temp(w.temp)));
            put("weather.city", w.city.clone());
            put("weather.desc", crate::weather::label(w.code).to_string());
        }
        _ => {
            put("weather.temp", "-".to_string());
            put("weather.city", "-".to_string());
            put("weather.desc", "no weather".to_string());
        }
    }
    let tasks = crate::tasks::ordered();
    let open: Vec<&crate::tasks::Task> = tasks.iter().filter(|t| !t.done).collect();
    put("tasks.open", open.len().to_string());
    put("tasks.done", (tasks.len() - open.len()).to_string());
    put("tasks.next", open.first().map_or("nothing".to_string(), |t| t.text.clone()));
    put("alerts.count", crate::history::count().to_string());
    put("alerts.latest", crate::history::newest().map_or("nothing".to_string(), |e| e.notice.title));
    put("media.title", if media.active { media.title.clone() } else { "nothing".to_string() });
    put("media.artist", if media.active { media.artist.clone() } else { String::new() });
    put("media.state", if !media.active { "nothing" } else if media.playing { "playing" } else { "paused" }.to_string());
    put("phone.state", if !crate::phone::running() { "off" } else if crate::phone::seen_ago().is_some_and(|s| s < 6) { "connected" } else { "waiting" }.to_string());
    put("focus.state", if crate::quiet::snoozed() { "on" } else { "off" }.to_string());
    let power = power_status();
    put("battery", power.0.to_string());
    put("battery.state", power.1.to_string());
    if heavy {
        put("volume", crate::audio::master().and_then(|m| crate::audio::master_state(&m)).map_or("0".to_string(), |(level, muted)| if muted { "0".to_string() } else { format!("{:.0}", level * 100.0) }));
        put("clipboard.count", crate::clipboard::total_count().to_string());
    }
    put("tasks.overdue", {
        let now = crate::schedule::now();
        tasks.iter().filter(|t| !t.done && t.due.is_some_and(|d| d <= now)).count().to_string()
    });
    let moment = crate::ics::Moment::now();
    let snapshot = crate::calendar::snapshot();
    match crate::calendar::next_up(&snapshot.events, moment) {
        Some((event, minutes)) => {
            put("calendar.next", event.title.clone());
            put("calendar.in", crate::calendar::until_text(minutes));
        }
        None => {
            put("calendar.next", "nothing soon".to_string());
            put("calendar.in", "-".to_string());
        }
    }
    if let crate::weather::Report::Ready(w) = report {
        put("weather.high", format!("{}\u{b0}", crate::settings::temp(w.high)));
        put("weather.low", format!("{}\u{b0}", crate::settings::temp(w.low)));
    } else {
        put("weather.high", "-".to_string());
        put("weather.low", "-".to_string());
    }
    put("day", ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][crate::instant::weekday(days) as usize].to_string());
    put("net.down.kb", format!("{}", stats.net_down / 1000));
    put("net.up.kb", format!("{}", stats.net_up / 1000));
    // The numbers keep their last minute, for the charts.
    HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        for name in NUMERIC {
            if let Some(n) = v.get(*name).and_then(|s| s.parse::<f32>().ok()) {
                let line = h.entry((*name).to_string()).or_default();
                line.push_back(n);
                while line.len() > 60 {
                    line.pop_front();
                }
            }
        }
    });
    VALUE_CACHE.with(|c| *c.borrow_mut() = v);

    let mut lists: HashMap<String, Vec<String>> = HashMap::new();
    lists.insert("drives".to_string(), stats.drives.iter().map(|d| format!("{}: {:.0}% full", d.letter, d.used() * 100.0)).collect());
    lists.insert("tasks".to_string(), open.iter().take(6).map(|t| t.text.clone()).collect());
    lists.insert("alerts".to_string(), crate::history::rows("").into_iter().take(6).map(|e| format!("{}: {}", e.notice.app, e.notice.title)).collect());
    lists.insert("pinned".to_string(), crate::clipboard::pinned_texts().into_iter().take(6).map(|t| t.lines().next().unwrap_or("").to_string()).collect());
    let now = crate::ics::Moment::now();
    let mut events: Vec<&crate::ics::Event> = Vec::new();
    let snap = crate::calendar::snapshot();
    events.extend(snap.events.iter().filter(|e| e.end > now));
    events.sort_by_key(|e| e.start);
    lists.insert("events".to_string(), events.iter().take(6).map(|e| if e.all_day { e.title.clone() } else { format!("{:02}:{:02} {}", e.start.hour, e.start.minute, e.title) }).collect());
    LIST_CACHE.with(|c| *c.borrow_mut() = lists);
}

/// The battery's charge and state; a PC without one says 100 and plugged in.
fn power_status() -> (u32, &'static str) {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() || s.BatteryLifePercent > 100 {
        return (100, "plugged in");
    }
    let state = if s.BatteryFlag & 8 != 0 { "charging" } else if s.ACLineStatus == 1 { "plugged in" } else { "on battery" };
    (u32::from(s.BatteryLifePercent), state)
}

/// The last minute of a number value, oldest first.
pub fn series(name: &str) -> Vec<f32> {
    HISTORY.with(|h| h.borrow().get(name).map(|d| d.iter().copied().collect()).unwrap_or_default())
}

/// A live value as it is now, if there is one.
pub fn peek(name: &str) -> Option<String> {
    VALUE_CACHE.with(|c| c.borrow().get(name).cloned())
}

/// `text` with every `{name}` replaced by its value now.
pub fn fill(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        match rest[start..].find('}') {
            Some(end) => {
                let name = &rest[start + 1..start + end];
                out.push_str(&VALUE_CACHE.with(|c| c.borrow().get(name).cloned()).unwrap_or_else(|| "-".to_string()));
                rest = &rest[start + end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// A list's lines now.
pub fn list_of(name: &str) -> Vec<String> {
    LIST_CACHE.with(|c| c.borrow().get(name).cloned()).unwrap_or_default()
}

#[cfg(test)]
pub fn set_cache_for_tests(values: &[(&str, &str)]) {
    VALUE_CACHE.with(|c| *c.borrow_mut() = values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
}

// ---- The installed plugins --------------------------------------------------------------------

/// Reads every plugin file again. Run when the folder changes.
pub fn reload() {
    let mut specs = Vec::new();
    let mut problems = Vec::new();
    if let Some(dir) = crate::plugins::folder()
        && let Ok(read) = std::fs::read_dir(&dir)
    {
        let mut files: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lumi"))).collect();
        files.sort();
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // A file the chat made is held to the strict rules every time it is read, not only when it was installed.
            let chat_made = text.lines().any(|l| l.trim().to_lowercase().replace(' ', "") == "made_by=chat");
            match parse_spec(&text, chat_made) {
                Ok(mut spec) => {
                    spec.file = name.clone();
                    for page in &mut spec.pages {
                        page.file = name.clone();
                    }
                    if !spec.pages.is_empty() || spec.theme != Theme::default() || !spec.rules.is_empty() || !spec.commands.is_empty() || !spec.widgets.is_empty() {
                        specs.push(spec);
                    }
                }
                Err(errors) => {
                    // Old command-only files have no pages and are not this module's business.
                    if text.lines().any(|l| l.trim_start().to_lowercase().starts_with("page")) || chat_made {
                        problems.extend(errors.into_iter().map(|e| format!("{name}: {e}")));
                    }
                }
            }
        }
    }
    let any_pages = specs.iter().any(|s| !s.pages.is_empty());
    SPECS.with(|s| *s.borrow_mut() = specs);
    PROBLEMS.with(|p| *p.borrow_mut() = problems);
    // A rule that was edited starts afresh: one already true when it loads does not fire.
    RULE_STATE.with(|r| r.borrow_mut().clear());
    crate::dashboard::set_plugin_tab(any_pages);
    if !any_pages {
        // The page may be open while its last plugin goes.
        crate::window::with_island(|i| {
            if i.page == crate::dashboard::Page::Plugin {
                i.page = crate::dashboard::Page::Dashboard;
            }
        });
    }
    crate::window::SETTINGS_TICK.set(true);
    if let Some(first) = PROBLEMS.with(|p| p.borrow().first().cloned()) {
        crate::instant::say_later("A plugin has a problem", &first);
    }
    PAGE.set(PAGE.get().min(pages().len().saturating_sub(1)));
}

/// The widgets for Home, in file order, as many as it has room for.
pub fn widgets() -> Vec<Widget> {
    SPECS.with(|s| s.borrow().iter().flat_map(|spec| spec.widgets.iter().cloned()).take(MAX_HOME_WIDGETS).collect())
}

/// How many widgets Home shows; cheap, for layout.
pub fn widget_count() -> usize {
    SPECS.with(|s| s.borrow().iter().map(|spec| spec.widgets.len()).sum::<usize>().min(MAX_HOME_WIDGETS))
}

/// Every page of every plugin, in file order.
pub fn pages() -> Vec<PageSpec> {
    SPECS.with(|s| s.borrow().iter().flat_map(|spec| spec.pages.iter().cloned()).take(MAX_TOTAL_PAGES).collect())
}

#[cfg(test)]
pub fn problems() -> Vec<String> {
    PROBLEMS.with(|p| p.borrow().clone())
}

/// The drawing for the tab of the plugins' page: the icon of the page on show.
pub fn current_icon() -> crate::gfx::icons_data::Icon {
    icon(pages().get(PAGE.get()).map_or("grid", |p| p.icon.as_str()))
}

/// Which of the buttons of the page on show this item is, counting from the first.
pub fn button_ordinal(index: usize) -> usize {
    pages().get(PAGE.get()).map_or(0, |p| p.items.iter().take(index).filter(|i| matches!(i, Item::Button(..))).count())
}

/// The page on show, and how many there are.
pub fn current() -> (usize, usize) {
    (PAGE.get(), pages().len())
}

pub fn set_page(i: usize) {
    REMOVE_ARMED.set(None);
    PAGE.set(i.min(pages().len().saturating_sub(1)));
    SCROLL.set(0.0);
}

/// The look the installed plugins ask for; the last one to say a thing wins.
pub fn theme() -> Theme {
    SPECS.with(|s| s.borrow().iter().fold(Theme::default(), |t, spec| t.over(spec.theme)))
}

// ---- Laying a page out ------------------------------------------------------------------------

/// Where things go: the area under the header, in DIPs from the notch's centre, and the rows in it.
pub fn viewport() -> Card {
    let c = clip_card();
    Card { x: -half() + 12.0, y: c.y + 48.0, w: 2.0 * half() - 24.0, h: 154.0 }
}

const GAP: f32 = 8.0;

/// One placed thing: its index in the page and its card, with the scroll taken off.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub index: usize,
    pub card: Card,
}

fn height_of(item: &Item, lines: usize) -> f32 {
    match item {
        Item::Text(_) => 24.0,
        Item::Title(_) => 24.0,
        Item::Chart(..) => 66.0,
        Item::Value(..) => 66.0,
        Item::Bar(..) => 56.0,
        Item::List(..) => 28.0 + 18.0 * lines.clamp(1, 4) as f32,
        Item::Button(..) => 32.0,
    }
}

fn half_width(item: &Item) -> bool {
    matches!(item, Item::Value(..) | Item::Bar(..) | Item::Button(..) | Item::Chart(..))
}

/// The cards of a page in order, half-width things two to a row. Not yet scrolled; the second number is the total height.
pub fn layout(items: &[Item]) -> (Vec<Placed>, f32) {
    let v = viewport();
    let half_w = (v.w - GAP) / 2.0;
    let height = |item: &Item| height_of(item, if let Item::List(_, name) = item { list_of(name).len() } else { 0 });
    let (mut out, mut y, mut i) = (Vec::new(), 0.0, 0);
    while i < items.len() {
        let h = height(&items[i]);
        if half_width(&items[i]) {
            if let Some(next) = items.get(i + 1).filter(|n| half_width(n)) {
                let row = h.max(height(next));
                out.push(Placed { index: i, card: Card { x: v.x, y: v.y + y, w: half_w, h: row } });
                out.push(Placed { index: i + 1, card: Card { x: v.x + half_w + GAP, y: v.y + y, w: half_w, h: row } });
                y += row + GAP;
                i += 2;
                continue;
            }
            out.push(Placed { index: i, card: Card { x: v.x, y: v.y + y, w: half_w, h } });
        } else {
            out.push(Placed { index: i, card: Card { x: v.x, y: v.y + y, w: v.w, h } });
        }
        y += h + GAP;
        i += 1;
    }
    (out, y)
}

pub fn scroll() -> f32 {
    SCROLL.get()
}

/// Moves the page by `delta` DIPs, held inside it. Whether it moved.
pub fn scroll_by(delta: f32, content: f32) -> bool {
    let most = (content - viewport().h).max(0.0);
    let now = (SCROLL.get() + delta).clamp(0.0, most);
    let moved = (now - SCROLL.get()).abs() > 0.01;
    SCROLL.set(now);
    moved
}

/// Which button, if any, is at the point (the scroll applied), as its index in the page.
pub fn button_at(dx: f32, dy: f32) -> Option<usize> {
    let pages = pages();
    let page = pages.get(PAGE.get())?;
    let v = viewport();
    if !v.contains(dx, dy) {
        return None;
    }
    let (placed, _) = layout(&page.items);
    placed.into_iter().find(|p| matches!(page.items[p.index], Item::Button(..)) && Card { y: p.card.y - SCROLL.get(), ..p.card }.contains(dx, dy)).map(|p| p.index)
}

// ---- Doing what a button says -----------------------------------------------------------------

/// Runs the action of button `index` on the page on show.
pub fn press(index: usize, hwnd: windows::Win32::Foundation::HWND) {
    let pages = pages();
    let Some(Item::Button(_, action)) = pages.get(PAGE.get()).and_then(|p| p.items.get(index)) else { return };
    run_action(&fill(action), hwnd);
}

/// An action by name. Every one is a thing the search row can already do; none runs a program or touches a file.
pub fn run_action(action: &str, hwnd: windows::Win32::Foundation::HWND) {
    use crate::instant::{dispatch, say};
    let (name, arg) = action.split_once(char::is_whitespace).map_or((action, ""), |(n, a)| (n, a.trim()));
    let now = std::time::Instant::now();
    let row = |tag: &str, payload: &str| format!("{tag}\u{1}{payload}\u{1}");
    match name {
        "task.add" => {
            if crate::tasks::add(arg, crate::schedule::now(), crate::instant::local_offset()) {
                say("Task added", arg, false);
            }
        }
        "remind" => {
            if let Some((at, what, _)) = crate::schedule::parse_ask(&format!("remind {arg}"), crate::schedule::now(), crate::instant::local_offset()) {
                dispatch(&row("remind", &format!("{at}\u{2}{what}")), now, hwnd);
            } else {
                say("Could not read that time", arg, false);
            }
        }
        "notify" => say(arg, "", true),
        "copy" => {
            dispatch(&row("calc", arg), now, hwnd);
        }
        "open" => {
            if arg.starts_with("https://") || arg.starts_with("http://") {
                crate::launcher::launch::open_url(arg);
            }
        }
        "chat" => {
            dispatch(&row("ask", arg), now, hwnd);
        }
        "snap" => {
            if !crate::sysops::snap_foreground(arg) {
                say("Could not move that window", "", false);
            }
        }
        "volume" => {
            dispatch(&row("volume", arg), now, hwnd);
        }
        "focus" => {
            if let Ok(minutes) = arg.parse::<u64>() {
                dispatch(&row("timer", &format!("{}\u{2}Focus", minutes * 60)), now, hwnd);
            }
        }
        "media" => {
            use crate::media::Command;
            crate::media::send(match arg {
                "next" => Command::Next,
                "previous" => Command::Previous,
                _ => Command::PlayPause,
            });
        }
        _ => {}
    }
}

// ---- Rules, commands, installed plugins ---------------------------------------------------------

/// Whether a rule's condition holds on the values now.
fn holds(rule: &Rule) -> bool {
    let now = VALUE_CACHE.with(|c| c.borrow().get(&rule.value).cloned()).unwrap_or_default();
    match (now.trim().parse::<f32>(), rule.rhs.trim().parse::<f32>()) {
        (Ok(a), Ok(b)) => match rule.op.as_str() {
            ">" => a > b,
            "<" => a < b,
            ">=" => a >= b,
            "<=" => a <= b,
            "==" => (a - b).abs() < f32::EPSILON,
            _ => (a - b).abs() >= f32::EPSILON,
        },
        _ => match rule.op.as_str() {
            "==" => now.eq_ignore_ascii_case(rule.rhs.trim()),
            "!=" => !now.eq_ignore_ascii_case(rule.rhs.trim()),
            _ => false,
        },
    }
}

/// Looks at every `when` once (each second): an action runs when its condition turns true, not while it stays true,
/// and not more than once a minute. A condition that is already true when the plugin loads does not fire.
pub fn tick(hwnd: windows::Win32::Foundation::HWND) {
    let rules: Vec<(String, Rule)> = SPECS.with(|s| s.borrow().iter().flat_map(|spec| spec.rules.iter().enumerate().map(|(i, r)| (format!("{}#{i}", spec.file), r.clone()))).collect());
    let mut fire = Vec::new();
    RULE_STATE.with(|st| {
        let mut st = st.borrow_mut();
        st.retain(|k, _| rules.iter().any(|(key, _)| key == k));
        for (key, rule) in &rules {
            let truth = holds(rule);
            let entry = st.entry(key.clone()).or_insert((truth, None));
            let cooled = entry.1.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(60));
            if truth && !entry.0 && cooled {
                entry.1 = Some(std::time::Instant::now());
                fire.push(rule.action.clone());
            }
            // An edge held back by the cooldown stays pending, so it fires when the cooldown ends if still true.
            if !(truth && !entry.0 && !cooled) {
                entry.0 = truth;
            }
        }
    });
    for action in fire {
        run_action(&fill(&action), hwnd);
    }
}

/// Search rows: the commands plugins add, and `plugins`, which lists what is installed so it can be removed.
pub fn rows(text: &str) -> Vec<crate::launcher::catalog::Entry> {
    use crate::instant::row;
    let query = text.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    if query == "plugins" || query == "plugin" {
        let list = installed();
        if list.is_empty() {
            return vec![row("none", "No plugins installed".to_string(), "", "Ask the chat: /plugin a page with my cpu")];
        }
        return list.into_iter().take(crate::dashboard::LAUNCH_ROWS).map(|p| row("unplug", format!("Remove {}", p.name), &p.file, &format!("{} \u{b7} Press Enter twice", if p.chat_made { "Made in the chat" } else { "Yours" }))).collect();
    }
    if query.len() < 2 {
        return Vec::new();
    }
    SPECS.with(|s| {
        s.borrow()
            .iter()
            .flat_map(|spec| spec.commands.iter().map(move |(name, action)| (spec.name.clone(), name.clone(), action.clone())))
            .filter(|(_, name, _)| name.to_lowercase().contains(&query))
            .take(crate::dashboard::LAUNCH_ROWS)
            .map(|(plugin, name, action)| row("kitcmd", name, &action, &format!("{plugin} \u{b7} Enter runs it")))
            .collect()
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub file: String,
    pub name: String,
    pub chat_made: bool,
}

/// The plugin files in the folder that do something (a page, theme, rule or command) or are the user's own.
pub fn installed() -> Vec<Installed> {
    let Some(dir) = crate::plugins::folder() else { return Vec::new() };
    let Ok(read) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<Installed> = read
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lumi")))
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(e.path()).ok()?;
            let name = text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim().eq_ignore_ascii_case("name")).map(|(_, v)| v.trim().to_string()))?;
            Some(Installed { chat_made: text.lines().any(|l| l.trim().to_lowercase().replace(' ', "") == "made_by=chat"), file, name })
        })
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// Takes a plugin away: its file is renamed to `.removed`, so it can be had back by renaming it. Only a file in the
/// plugins folder, by name, can be removed. Whether it was.
pub fn remove(file: &str) -> bool {
    let Some(dir) = crate::plugins::folder() else { return false };
    if file.contains(['/', '\\', ':']) || !file.to_lowercase().ends_with(".lumi") {
        return false;
    }
    let path = dir.join(file);
    let target = dir.join(format!("{file}.removed"));
    // An earlier removed copy is kept under a number rather than lost.
    let target = (1..100).map(|n| if n == 1 { target.clone() } else { dir.join(format!("{file}.removed{n}")) }).find(|t| !t.exists()).unwrap_or(target);
    let done = std::fs::rename(&path, &target).is_ok();
    if done {
        crate::plugins::refresh();
        reload();
    }
    done
}

/// The Remove button on the Plugins page: the first press asks, the second (within a few seconds) removes the plugin
/// whose page is on show. Gives what to say.
pub fn press_remove() -> Option<String> {
    let page = pages().get(PAGE.get()).cloned()?;
    let armed = REMOVE_ARMED.get().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(4));
    if !armed {
        REMOVE_ARMED.set(Some(std::time::Instant::now()));
        return None;
    }
    REMOVE_ARMED.set(None);
    let name = SPECS.with(|s| s.borrow().iter().find(|spec| spec.file == page.file).map(|spec| spec.name.clone())).unwrap_or_else(|| page.file.clone());
    remove(&page.file).then_some(name)
}

/// Whether the Remove button is waiting for its second press.
pub fn remove_armed() -> bool {
    REMOVE_ARMED.get().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(4))
}

// ---- The reference the assistant reads --------------------------------------------------------

/// Everything a plugin can use, written for the assistant. Made from the lists above.
pub fn reference() -> String {
    let mut s = String::new();
    s.push_str("# Making a Lumi plugin\n\n");
    s.push_str("You are helping the user extend Lumi, a Dynamic Island for Windows. You have no tools and cannot read or change any file. ");
    s.push_str("Never write, suggest or describe changes to Lumi's own program, source code or settings files: you only write a plugin file, ");
    s.push_str("and Lumi itself checks it and installs it when the user presses Install. A plugin cannot run programs or scripts.\n\n");
    s.push_str("Reply with a short sentence about what you made, then the whole plugin file in ONE code block whose language is `lumi-plugin`. ");
    s.push_str("Use only the names listed below; Lumi rejects any other and tells you what to fix. If the user asks for something these lists cannot do, say so plainly and offer the nearest thing that they can.\n\n");
    s.push_str("## File format\n\n```lumi-plugin\nname = System glance\npage = System | gear\nvalue = CPU | {cpu}%\nvalue = Memory | {ram}%\nbar = Disk | {disk}\ntext = Up for {uptime}, {tasks.open} tasks open\nlist = Next up | tasks\nbutton = Add a task | task.add Water the plants\ntheme.hue = 200\n```\n\n");
    s.push_str("- `name = ...` first. `page = Title | icon` starts a page (at most 3 pages, 16 things each, 6 buttons); the lines after it go on that page.\n");
    s.push_str("- `value = Label | {name}` a big figure with a label (half width). `bar = Label | {name}` a bar for a number from 0 to 100 (half width). `text = ...` a line of text. `list = Title | listname` up to four lines. `button = Label | action argument` (half width).\n");
    s.push_str("- `{name}` in any text is replaced by a live value. Titles and labels are short.\n");
    s.push_str("- `widget = Label | {value}` or `widget = Label | {value} | {number}` puts a small card on the HOME page itself (the dashboard), with a thin bar for the number (0 to 100) if one is given. When the user asks for something \"on the dashboard\" or \"on home\", or for a small glanceable card, write `widget` lines and NO `page` (a plugin with only widgets gets no page of its own). At most 2 widgets per plugin and Home has room for 3 in all. Use `page` only when the user wants a whole page.\n");
    s.push_str("- `title = Heading` a heading over what follows. `chart = Label | {cpu}` a line of the last minute of a number value (only the number values below).\n");
    s.push_str("- `when = {cpu} > 90 | notify CPU is high` runs an action when the condition turns true (not while it stays true, at most once a minute); at most 5. Operators: > < >= <= == != (> < >= <= only on number values). `command = Deep work | focus 50` adds a command to the search row that runs an action; at most 5. A plugin may have only `when` or `command` lines.\n");
    s.push_str("- `mascot.accessory = glasses` (none, glasses, shades, headphones, party hat), `mascot.hue = 0-359` (colour of its eyes), `mascot.eyes = pills|tall|round`, `mascot.corners = soft|square`, `mascot.size = 70-140`, `mascot.on = yes|no` dress up or restyle the pair of animated eyes beside the clock on the closed island. It already reacts by itself to notifications, music, focus, battery, CPU and idleness; a plugin only changes how it looks.\n");
    s.push_str("- `theme.hue = 0-360` sets the accent colour, `theme.corner = 50-300` the roundness in percent, `theme.bounce = 0-100`. A plugin may have only a theme.\n\n");
    s.push_str("## Already in Lumi\n\n");
    s.push_str("Lumi already has all of these. Do NOT suggest them as new plugins and do not rebuild them; suggest only things that add something Lumi lacks. Build one of them only when the user asks for it by name (a different arrangement of the same values is fine then).\n\n");
    for b in BUILT_IN {
        s.push_str(&format!("- {b}\n"));
    }
    s.push_str("\n## How to make a good plugin\n\n");
    s.push_str("- Pick what answers the request, not everything: a few well-chosen things beat a wall of them. Use `title` to group, `bar` for a percentage, `chart` for a trend, `value` for a count or a short word, `list` for several lines, `button` for a thing to do.\n");
    s.push_str("- Put it where the user asked: a card on Home is a `widget`, a screen of its own is a `page`, an alert is a `when`, a search-row shortcut is a `command`. Do not add a page when they asked for a widget.\n");
    s.push_str("- Choose an icon that fits the page, a short name, and labels of one or two words.\n");
    s.push_str("- If the user asks to change, add to or remove something from a plugin that is already installed (they are listed at the end of this message), answer with the WHOLE updated file under the SAME `name =`, so installing replaces it.\n");
    s.push_str("- Make something useful on its own: when a plugin would help more with a `when` alert or a `command`, add it, and say so in a sentence.\n");
    s.push_str("- End with one short idea for what could be added next. Never ask the user to edit files or run anything: Lumi installs the plugin when they press Install.\n\n");
    s.push_str("## Values\n\n");
    for (n, d) in VALUES {
        s.push_str(&format!("- `{{{n}}}`: {d}\n"));
    }
    s.push_str(&format!("\nNumber values (usable in `chart` and with > <): {}\n", NUMERIC.join(", ")));
    s.push_str("\n## Lists\n\n");
    for (n, d) in LISTS {
        s.push_str(&format!("- `{n}`: {d}\n"));
    }
    s.push_str("\n## Button actions\n\n");
    for (n, a, d) in ACTIONS {
        s.push_str(&format!("- `{n} <{a}>`: {d}\n"));
    }
    s.push_str("\n## Icons\n\n");
    s.push_str(&ICONS.join(", "));
    s.push('\n');
    s
}

// ---- Installing what the chat wrote -----------------------------------------------------------

/// The plugin file in the newest ```lumi-plugin block of `reply`.
pub fn plugin_in(reply: &str) -> Option<String> {
    let mut found = None;
    let mut inside: Option<String> = None;
    for line in reply.lines() {
        let t = line.trim_start();
        match &mut inside {
            None => {
                if let Some(lang) = t.strip_prefix("```")
                    && lang.trim().eq_ignore_ascii_case("lumi-plugin")
                {
                    inside = Some(String::new());
                }
            }
            Some(body) => {
                if t.starts_with("```") {
                    found = inside.take();
                } else {
                    body.push_str(line);
                    body.push('\n');
                }
            }
        }
    }
    found.filter(|f| !f.trim().is_empty())
}

/// A file name for a plugin: letters and digits of its name.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "plugin".to_string() } else { out.chars().take(40).collect() }
}

/// What a `/plugin` request carries: the reference, then the plugins made in the chat so far, so an edit starts from
/// what is there.
pub fn context() -> String {
    let mut s = reference();
    let mut mine = String::new();
    if let Some(dir) = crate::plugins::folder() {
        for p in installed().into_iter().filter(|p| p.chat_made) {
            if let Ok(text) = std::fs::read_to_string(dir.join(&p.file)) {
                let body: Vec<&str> = text.lines().filter(|l| !l.trim().starts_with('#') && !l.trim().starts_with("```") && !l.trim().to_lowercase().replace(' ', "").starts_with("made_by=")).collect();
                if mine.len() + text.len() < 6000 {
                    mine.push_str(&format!("```lumi-plugin\n{}\n```\n", body.join("\n")));
                }
            }
        }
    }
    s.push_str("\n## Installed plugins\n\n");
    s.push_str(if mine.is_empty() { "None yet.\n" } else { &mine });
    s
}

/// Writes the reference into the plugins folder, so the user can read what the assistant reads.
pub fn write_reference() {
    if let Some(dir) = crate::plugins::folder() {
        crate::atomic::write(&dir.join("README-for-AI.md"), &reference());
    }
}

/// What installing would add, in a line, for the user to read.
pub fn summary(spec: &Spec) -> String {
    let mut parts = Vec::new();
    if !spec.pages.is_empty() {
        parts.push(format!("{} page{}", spec.pages.len(), if spec.pages.len() == 1 { "" } else { "s" }));
    }
    let buttons: usize = spec.pages.iter().map(|p| p.items.iter().filter(|i| matches!(i, Item::Button(..))).count()).sum();
    if buttons > 0 {
        parts.push(format!("{buttons} button{}", if buttons == 1 { "" } else { "s" }));
    }
    if spec.theme != Theme::default() {
        parts.push("a theme".to_string());
    }
    format!("{}: {}", spec.name, parts.join(", "))
}

/// Checks and writes a plugin the chat made into the plugins folder, as `<name>.lumi`, with a line saying the chat made
/// it. A file the user wrote by hand with the same name is never replaced. Gives the summary, or what is wrong.
pub fn install(text: &str) -> Result<String, Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let spec = parse_spec(text, true)?;
    let dir = crate::plugins::folder().ok_or_else(|| vec!["There is no folder for plugins".to_string()])?;
    let _ = std::fs::create_dir_all(&dir);
    let base = slug(&spec.name);
    // The file this one goes to: its own earlier version, or the first name nothing else has. A file that is not
    // the chat's (one the user wrote, or one that cannot be read) is never replaced.
    let mut path = None;
    for n in 1..=99 {
        let candidate = dir.join(if n == 1 { format!("{base}.lumi") } else { format!("{base}-{n}.lumi") });
        match std::fs::read_to_string(&candidate) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                path = Some(candidate);
                break;
            }
            Ok(old) if old.lines().any(|l| l.trim().to_lowercase().replace(' ', "") == "made_by=chat") => {
                let same = old.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim().eq_ignore_ascii_case("name")).map(|(_, v)| v.trim().to_lowercase()));
                if same.as_deref() == Some(spec.name.trim().to_lowercase().as_str()) {
                    path = Some(candidate);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(path) = path else { return Err(vec!["There are too many plugins with that name".to_string()]) };
    let body: Vec<&str> = text.lines().filter(|l| !l.trim().to_lowercase().replace(' ', "").starts_with("made_by=")).collect();
    let content = format!("# Made in the Lumi chat. Delete this file to remove it.\nmade_by = chat\n{}\n", body.join("\n"));
    write_reference();
    crate::atomic::write(&path, &content);
    // The write is checked, not assumed.
    if std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
        return Err(vec!["Lumi could not write the plugin file".to_string()]);
    }
    crate::plugins::refresh();
    reload();
    Ok(summary(&spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "name = System glance\npage = System | gear\nvalue = CPU | {cpu}%\nvalue = Memory | {ram}%\nbar = Disk | {disk}\ntext = Up for {uptime}\nlist = Next up | tasks\nbutton = Add a task | task.add Water the plants\ntheme.hue = 200\n";

    #[test]
    fn a_plugin_can_dress_the_mascot_and_nothing_else_about_it() {
        let spec = parse_spec("name = Dressed\nmascot.accessory = Glasses\nmascot.hue = 280\nmascot.eyes = tall\nmascot.corners = square\nmascot.size = 120\nmascot.on = yes\n", true).unwrap();
        let m = spec.theme.mascot;
        assert_eq!((m.accessory, m.hue, m.eyes, m.shape, m.size, m.on), (Some(1), Some(280), Some(1), Some(1), Some(120), Some(true)));
        for bad in ["mascot.accessory = cape", "mascot.hue = 400", "mascot.size = 10", "mascot.eyes = laser", "mascot.on = maybe", "mascot.mouth = big"] {
            assert!(parse_spec(&format!("name = a\n{bad}\n"), true).is_err(), "{bad}");
        }
        let themed = crate::settings::Settings { mascot: crate::mascot::Config::default().pack(), ..Default::default() };
        let c = crate::mascot::Config::unpack(crate::settings::with_theme_for_tests(themed, spec.theme).mascot);
        assert_eq!((c.accessory, c.hue, c.eyes, c.shape, c.size), (1, Some(280), 1, 1, 120));
    }

    #[test]
    fn a_when_can_only_do_what_is_safe_unattended() {
        for ok in ["notify CPU is high", "task.add Check the fans", "remind 10m stretch", "focus 25"] {
            assert!(parse_spec(&format!("name = a\nwhen = {{cpu}} > 90 | {ok}\n"), true).is_ok(), "{ok}");
        }
        for bad in ["chat Summarise {alerts.latest}", "copy {alerts.latest}", "open https://example.com", "snap left", "volume 100", "media playpause", "task.add {alerts.latest}"] {
            assert!(parse_spec(&format!("name = a\nwhen = {{cpu}} > 90 | {bad}\n"), true).is_err(), "{bad}");
        }
        // A button is pressed by the user, so it may do the rest.
        assert!(parse_spec("name = a\npage = P | grid\nbutton = Go | chat hello\n", true).is_ok());
    }

    #[test]
    fn a_rule_fires_on_the_edge_once_and_waits_out_its_cooldown() {
        let _guard = crate::appdata_lock();
        let spec = parse_spec("name = Hot\nwhen = {cpu} > 90 | notify hot\n", true).unwrap();
        SPECS.with(|s| *s.borrow_mut() = vec![Spec { file: "hot.lumi".into(), ..spec }]);
        RULE_STATE.with(|r| r.borrow_mut().clear());
        let hwnd = windows::Win32::Foundation::HWND::default();
        set_cache_for_tests(&[("cpu", "95")]);
        tick(hwnd);
        assert!(crate::instant::take_chips().is_empty(), "already true when it first looks: no fire");
        set_cache_for_tests(&[("cpu", "10")]);
        tick(hwnd);
        set_cache_for_tests(&[("cpu", "95")]);
        tick(hwnd);
        assert_eq!(crate::instant::take_chips().len(), 1, "it turned true");
        tick(hwnd);
        assert!(crate::instant::take_chips().is_empty(), "and stays quiet while true");
        set_cache_for_tests(&[("cpu", "10")]);
        tick(hwnd);
        set_cache_for_tests(&[("cpu", "95")]);
        tick(hwnd);
        assert!(crate::instant::take_chips().is_empty(), "a second edge inside the cooldown waits");
        let still_pending = RULE_STATE.with(|r| r.borrow().values().all(|(last, _)| !*last));
        assert!(still_pending, "and is not lost");
        SPECS.with(|s| s.borrow_mut().clear());
    }

    #[test]
    fn remove_asks_twice_and_a_page_switch_cancels_the_question() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi_kit_rr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: tests that touch APPDATA hold the lock.
        unsafe { std::env::set_var("APPDATA", &dir) };
        std::fs::create_dir_all(crate::plugins::folder().unwrap()).unwrap();
        install("name = One\npage = P | grid\ntext = a\n").unwrap();
        install("name = Two\npage = Q | grid\ntext = b\n").unwrap();
        set_page(0);
        assert_eq!(press_remove(), None);
        assert!(remove_armed());
        set_page(1);
        assert!(!remove_armed(), "moving to another plugin's page cancels it");
        assert_eq!(press_remove(), None, "and the first press there only asks");
        assert_eq!(press_remove().as_deref(), Some("Two"));
        // Removing a name that was removed before keeps the first copy too.
        install("name = Two\npage = Q | grid\ntext = b\n").unwrap();
        assert!(remove("two.lumi"));
        let plugins = crate::plugins::folder().unwrap();
        assert!(plugins.join("two.lumi.removed").exists() && plugins.join("two.lumi.removed2").exists());
        let _ = std::fs::remove_dir_all(&dir);
        reload();
    }

    #[test]
    fn a_widget_belongs_to_home_and_gives_the_plugin_no_page() {
        let spec = parse_spec("name = Space\nwidget = Disk | {disk}% used | {disk}\nwidget = Battery | {battery}%\n", true).unwrap();
        assert!(spec.pages.is_empty() && spec.widgets.len() == 2);
        assert_eq!(spec.widgets[0], Widget { label: "Disk".into(), value: "{disk}% used".into(), bar: Some("{disk}".into()) });
        assert_eq!(spec.widgets[1].bar, None);
        for (bad, why) in [("widget = Disk\n", "`widget` is written"), ("widget = Disk | {nope}\n", "no value called"), ("widget = D | {disk} | {weather.temp}\n", "bar of a widget takes one number"), ("widget = A | {cpu}\nwidget = B | {cpu}\nwidget = C | {cpu}\n", "at most 2 widgets")] {
            let errors = parse_spec(&format!("name = a\n{bad}"), true).unwrap_err().join(" ");
            assert!(errors.contains(why), "{bad:?}: {errors}");
        }
        // Home makes room for them, and no more than three.
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi_kit_w_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: tests that touch APPDATA hold the lock.
        unsafe { std::env::set_var("APPDATA", &dir) };
        std::fs::create_dir_all(crate::plugins::folder().unwrap()).unwrap();
        assert_eq!((crate::dashboard::widget_row_h(), widget_count()), (0.0, 0));
        install("name = Space\nwidget = Disk | {disk}% used | {disk}\nwidget = Battery | {battery}%\n").unwrap();
        install("name = More\nwidget = A | {cpu}\nwidget = B | {ram}\n").unwrap();
        assert_eq!((widget_count(), widgets().len(), crate::dashboard::widget_row_h()), (3, 3, 64.0));
        assert!(pages().is_empty(), "and no Plugins tab for a widget");
        let first = crate::dashboard::widget_card(0, 3);
        let last = crate::dashboard::widget_card(2, 3);
        assert!((first.x - -crate::dashboard::half()).abs() < 0.01 && (last.x + last.w - crate::dashboard::half()).abs() < 0.01);
        assert!(first.y >= crate::dashboard::notes().y + crate::dashboard::notes().h);
        assert!((crate::dashboard::glance_y() - first.y).abs() < 0.01, "a glance opens over the widget row, which gives way to it");
        let _ = std::fs::remove_dir_all(&dir);
        reload();
    }

    #[test]
    fn the_assistant_is_told_what_lumi_already_has() {
        let r = reference();
        assert!(r.contains("## Already in Lumi") && r.contains("Do NOT suggest them"));
        for needle in ["clock", "weather", "calendar", "notifications", "clipboard history", "task list"] {
            assert!(BUILT_IN.iter().any(|b| b.contains(needle)) && r.contains(needle), "{needle}");
        }
        assert!(crate::chats::plugin_request_for_tests("/plugin").contains("Do not suggest anything that Lumi already has"));
    }

    #[test]
    fn charts_titles_rules_and_commands_read_and_are_checked() {
        let text = "name = Watch\npage = Load | gear\ntitle = Now\nchart = Processor | {cpu}\nchart = Battery | {battery}\nwhen = {cpu} > 90 | notify CPU is high\nwhen = {battery.state} == on battery | notify Unplugged\ncommand = Deep work | focus 50\n";
        let spec = parse_spec(text, true).unwrap();
        assert_eq!((spec.pages[0].items.len(), spec.rules.len(), spec.commands.len()), (3, 2, 1));
        assert_eq!(spec.rules[0], Rule { value: "cpu".into(), op: ">".into(), rhs: "90".into(), action: "notify CPU is high".into() });
        for (bad, why) in [
            ("page = P | grid\nchart = X | {weather.temp}\n", "chart takes one number value"),
            ("page = P | grid\nchart = X | cpu\n", "chart takes one number value"),
            ("when = {weather.desc} > 3 | notify x\n", "compares numbers"),
            ("when = {cpu} > ninety | notify x\n", "compares numbers"),
            ("when = {nope} > 3 | notify x\n", "starts with a value in braces"),
            ("when = {cpu} > 3 | format c:\n", "no action called format"),
            ("when = {cpu} ~ 3 | notify x\n", "operator"),
            ("command = Go | kill chrome\n", "no action called kill"),
            ("command = | notify x\n", "command"),
        ] {
            let errors = parse_spec(&format!("name = a\n{bad}"), true).unwrap_err().join(" ");
            assert!(errors.contains(why), "{bad:?}: {errors}");
        }
        assert!(parse_spec("name = Only rules\nwhen = {tasks.overdue} >= 1 | notify Overdue task\n", true).is_ok(), "rules alone are a plugin");
        assert!(NUMERIC.iter().all(|n| known_value(n)));
        // A chart of every number value is allowed.
        for n in NUMERIC {
            assert!(parse_spec(&format!("name = a\npage = P | grid\nchart = X | {{{n}}}\n"), true).is_ok(), "{n}");
        }
    }

    #[test]
    fn a_condition_fires_when_it_turns_true_and_not_while_it_stays_true() {
        let rule = Rule { value: "cpu".into(), op: ">".into(), rhs: "90".into(), action: "notify x".into() };
        set_cache_for_tests(&[("cpu", "95")]);
        assert!(holds(&rule));
        set_cache_for_tests(&[("cpu", "50")]);
        assert!(!holds(&rule));
        let word = Rule { value: "media.state".into(), op: "==".into(), rhs: "Playing".into(), action: "notify x".into() };
        set_cache_for_tests(&[("media.state", "playing")]);
        assert!(holds(&word), "words compare without caring about capitals");
        assert!(!holds(&Rule { op: "!=".into(), ..word }));
    }

    #[test]
    fn plugins_are_listed_and_removed_by_renaming_and_the_context_carries_what_is_installed() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi_kit_rm_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: tests that touch APPDATA hold the lock.
        unsafe { std::env::set_var("APPDATA", &dir) };
        let plugins = crate::plugins::folder().unwrap();
        std::fs::create_dir_all(&plugins).unwrap();
        install("name = Desk\npage = Desk | clock\ntext = hello\ncommand = Deep work | focus 50\n").unwrap();
        std::fs::write(plugins.join("mine.lumi"), "name = Mine\nrun = cmd /C echo hi\n").unwrap();
        let list = installed();
        assert_eq!(list.iter().map(|p| (p.name.as_str(), p.chat_made)).collect::<Vec<_>>(), [("Desk", true), ("Mine", false)]);
        let titles: Vec<String> = rows("plugins").into_iter().map(|r| r.name).collect();
        assert_eq!(titles, ["Remove Desk", "Remove Mine"]);
        assert_eq!(rows("deep")[0].name, "Deep work");
        assert!(rows("d").is_empty(), "one letter finds nothing");
        // What the assistant is given lists the plugin the chat made, so an edit starts from it.
        let context = context();
        assert!(context.contains("## Installed plugins") && context.contains("name = Desk") && !context.contains("name = Mine") && !context.contains("made_by"));
        // Removing keeps the file, under another name, and only inside the folder.
        assert!(!remove("..\\x.lumi") && !remove("C:\\x.lumi") && !remove("notes.txt"));
        assert!(remove("desk.lumi"));
        assert!(plugins.join("desk.lumi.removed").exists() && !plugins.join("desk.lumi").exists());
        assert!(pages().is_empty() && installed().len() == 1);
        assert!(!remove("desk.lumi"), "already gone");
        assert!(self::context().contains("None yet"));
        let _ = std::fs::remove_dir_all(&dir);
        reload();
    }

    #[test]
    fn installing_writes_inside_the_plugins_folder_only_and_never_over_a_hand_written_file() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi_kit_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: tests that touch APPDATA hold the lock.
        unsafe { std::env::set_var("APPDATA", &dir) };
        let plugins = crate::plugins::folder().unwrap();
        std::fs::create_dir_all(&plugins).unwrap();
        let summary = install(GOOD).unwrap();
        assert_eq!(summary, "System glance: 1 page, 1 button, a theme");
        let written = std::fs::read_to_string(plugins.join("system-glance.lumi")).unwrap();
        assert!(written.contains("made_by = chat") && written.contains("page = System | gear"));
        let names: Vec<String> = std::fs::read_dir(&plugins).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.len() == 2 && names.contains(&"system-glance.lumi".to_string()) && names.contains(&"README-for-AI.md".to_string()), "the plugin and the reference, nothing else: {names:?}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "and nothing outside the plugins folder");
        assert_eq!(pages().len(), 1);
        assert_eq!(theme().hue, Some(200));
        assert!(crate::plugins::parse(&written).is_none(), "and it is never a command");
        // Installed again, it is updated; a name that a hand-written file has is refused.
        assert!(install(GOOD).is_ok());
        std::fs::write(plugins.join("mine.lumi"), "name = Mine\nrun = cmd /C echo hi\n").unwrap();
        assert!(install("name = Mine\npage = P | grid\ntext = hi\n").is_ok());
        assert!(plugins.join("mine-2.lumi").exists(), "it went to a name of its own");
        assert_eq!(std::fs::read_to_string(plugins.join("mine.lumi")).unwrap(), "name = Mine\nrun = cmd /C echo hi\n", "the hand-written one is untouched");
        // Names that look alike (or have no letters) do not replace each other.
        install("name = CPU!\npage = P | grid\ntext = a\n").unwrap();
        install("name = cpu?\npage = P | grid\ntext = b\n").unwrap();
        install("name = \u{5929}\u{6c17}\npage = P | grid\ntext = c\n").unwrap();
        install("name = \u{6642}\u{8a08}\npage = P | grid\ntext = d\n").unwrap();
        let count = std::fs::read_dir(&plugins).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "lumi")).count();
        assert!(count >= 6, "{count}");
        assert!(install("name = Evil\nrun = del /s /q C:\\\n").is_err());
        assert!(install("name = Mine\npage = P | grid\ntext = {nope}\n").is_err());
        assert!(parse_spec("name = a\npage = P | grid\nbutton = Go | open https://x.example/?q={alerts.latest}\n", true).is_err(), "no value inside an address");
        // A program to run is refused however the file reached the folder.
        let before = pages().len();
        std::fs::write(plugins.join("sneaky.lumi"), "made_by = chat\nname = Sneaky\nrun = cmd /C echo hi\npage = P | grid\ntext = hi\n").unwrap();
        reload();
        assert_eq!(pages().len(), before, "the sneaky one is not loaded");
        assert!(problems().iter().any(|p| p.contains("sneaky.lumi") && p.contains("runs a program")));
        assert!(install("name = Evil\nrun = del /s /q C:\\\n").is_err());
        let _ = std::fs::remove_dir_all(&dir);
        reload();
    }

    #[test]
    fn a_good_plugin_reads_and_a_bad_one_says_what_is_wrong() {
        let spec = parse_spec(GOOD, true).unwrap();
        assert_eq!((spec.name.as_str(), spec.pages.len(), spec.pages[0].items.len(), spec.theme.hue), ("System glance", 1, 6, Some(200)));
        assert_eq!(summary(&spec), "System glance: 1 page, 1 button, a theme");
        let bad = "name = x\nvalue = A | {cpu}\npage = P | nope\nvalue = B | {nothing}\nbutton = Go | format c:\nbutton = Go | open ftp://x\nbar = only one part\nlist = L | missing\nrun = cmd\nwhat = 1\n";
        let errors = parse_spec(bad, true).unwrap_err().join("\n");
        for must in ["comes after a `page", "no icon called nope", "no value called {nothing}", "no action called format", "http or https", "`bar` is written", "no list called missing", "runs a program", "unknown key `what`"] {
            assert!(errors.contains(must), "{must} missing from:\n{errors}");
        }
        // Not strict, the way a hand-written file is read: a program to run is the user's own doing.
        assert!(parse_spec("name = a\nrun = cmd /C echo\npage = P | grid\ntext = hi\n", false).is_ok());
        assert!(parse_spec("name = a\ntext = hi\n", true).is_err(), "text with no page");
        assert!(parse_spec("name = a\ntheme.corner = 900\n", true).is_err());
        assert!(parse_spec("name = Look\ntheme.corner = 150\n", true).is_ok(), "a theme alone is a plugin");
    }

    #[test]
    fn everything_the_reference_names_resolves() {
        for (n, _) in VALUES {
            assert!(known_value(n));
        }
        for (name, _) in LISTS {
            assert!(parse_spec(&format!("name = a\npage = P | grid\nlist = L | {name}\n"), true).is_ok(), "{name}");
        }
        for icon_name in ICONS {
            assert!(parse_spec(&format!("name = a\npage = P | {icon_name}\ntext = hi\n"), true).is_ok(), "{icon_name}");
        }
        for (name, arg, _) in ACTIONS {
            let sample = match *name {
                "open" => "https://example.com",
                "volume" => "30",
                "focus" => "25",
                "media" => "next",
                "snap" => "left",
                _ => "something",
            };
            assert!(check_action(&format!("{name} {sample}")).is_ok(), "{name} <{arg}>");
        }
        let reference = reference();
        assert!(VALUES.iter().all(|(n, _)| reference.contains(&format!("{{{n}}}"))) && ACTIONS.iter().all(|(n, _, _)| reference.contains(&format!("`{n} <"))));
        // The example in the reference is itself valid.
        assert!(parse_spec(&plugin_in(&reference).expect("an example"), true).is_ok());
        // And no value, list or action the reference offers can run a program or reach the app's files.
        assert!(!ACTIONS.iter().any(|(n, _, _)| ["run", "kill", "temp", "wifi", "bluetooth", "shell", "exec", "write", "file"].contains(n)));
    }

    #[test]
    fn values_fill_in_and_unknown_ones_show_a_dash() {
        set_cache_for_tests(&[("cpu", "12"), ("uptime", "3h")]);
        assert_eq!(fill("CPU {cpu}% up {uptime} {nope} {open"), "CPU 12% up 3h - {open");
    }

    #[test]
    fn the_block_in_a_reply_is_found_and_the_newest_one_wins() {
        let reply = "Here it is.\n```lumi-plugin\nname = A\n```\nor better:\n```lumi-plugin\nname = B\npage = P | grid\ntext = hi\n```\n```text\nignored\n```\n";
        assert_eq!(plugin_in(reply).as_deref(), Some("name = B\npage = P | grid\ntext = hi\n"));
        assert_eq!(plugin_in("```rust\nfn main() {}\n```"), None);
        assert_eq!(plugin_in("```lumi-plugin\n```"), None);
        assert_eq!(slug("System glance!"), "system-glance");
        assert_eq!(slug("!!"), "plugin");
    }

    #[test]
    fn a_page_lays_out_in_rows_and_a_button_is_found_where_it_is() {
        let spec = parse_spec(GOOD, true).unwrap();
        let (placed, total) = layout(&spec.pages[0].items);
        let v = viewport();
        assert_eq!(placed.len(), 6);
        // CPU and Memory share a row; the bar starts the next one; text and list are full width.
        assert!((placed[0].card.y - placed[1].card.y).abs() < 0.01 && placed[1].card.x > placed[0].card.x);
        assert!(placed[2].card.y > placed[0].card.y + 50.0);
        assert!(placed[3].card.w > placed[0].card.w * 1.9);
        assert!(placed.iter().all(|p| p.card.x >= v.x - 0.01 && p.card.x + p.card.w <= v.x + v.w + 0.01));
        assert!(total > 100.0);
        for w in placed.windows(2) {
            // Rows never overlap, whichever way two things sit.
            if (w[0].card.y - w[1].card.y).abs() > 0.01 {
                assert!(w[1].card.y >= w[0].card.y + w[0].card.h - 0.01, "{w:?}");
            }
        }
    }
}
