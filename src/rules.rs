//! What Lumi does with a notification because of the app it came from or the words in it: hide it from the
//! island, play no sound for it, or mark it important (it stays longer and shows an accent bell). The history
//! keeps every notification whatever the rules say.
//!
//! The rules are lines of a text file the user can edit: `hide app=Discord`, `silent word=newsletter`,
//! `important app=Teams word=urgent`. A rule matches when every part it names matches.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::notifications::Notice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Hide,
    Silent,
    Important,
}

impl Action {
    fn word(self) -> &'static str {
        match self {
            Action::Hide => "hide",
            Action::Silent => "silent",
            Action::Important => "important",
        }
    }

    fn from_word(word: &str) -> Option<Action> {
        [Action::Hide, Action::Silent, Action::Important].into_iter().find(|a| a.word() == word.to_lowercase())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub action: Action,
    /// Part of the app's name; empty means any app.
    pub app: String,
    /// Part of the title or the message; empty means any text.
    pub word: String,
}

/// What the rules say to do with one notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub show: bool,
    pub sound: bool,
    pub important: bool,
}

impl Effect {
    pub const NONE: Effect = Effect { show: true, sound: true, important: false };
}

const HEADER: &str = "# Lumi notification rules. One rule a line; lines starting with # are notes.\n\
# <action> app=<part of the app's name> word=<part of the title or message>\n\
# Actions: hide (not on the island), silent (no Lumi sound), important (stays longer, accent bell).\n\
# A rule needs app=, word= or both; a rule with both matches only when both do. Capitals do not matter.\n\
# Examples:\n\
#   hide app=Discord\n\
#   silent word=newsletter\n\
#   important app=Teams word=urgent\n";

/// Reads the rules out of the file's text; what cannot be read is skipped.
pub fn parse(text: &str) -> Vec<Rule> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Rule> {
    let line = line.trim().trim_start_matches('\u{feff}');
    if line.starts_with('#') {
        return None;
    }
    let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let action = Action::from_word(first)?;
    let rest = format!(" {rest}");
    let value = |key: &str| {
        let at = rest.find(&format!(" {key}="))? + key.len() + 2;
        let other = if key == "app" { " word=" } else { " app=" };
        let tail = &rest[at..];
        let end = tail.find(other).unwrap_or(tail.len());
        Some(tail[..end].trim().to_string())
    };
    let (app, word) = (value("app").unwrap_or_default(), value("word").unwrap_or_default());
    (!app.is_empty() || !word.is_empty()).then_some(Rule { action, app, word })
}

fn matches(rule: &Rule, notice: &Notice) -> bool {
    let has = |text: &str, part: &str| text.to_lowercase().contains(&part.to_lowercase());
    (rule.app.is_empty() || has(&notice.app, &rule.app)) && (rule.word.is_empty() || has(&notice.title, &rule.word) || has(&notice.body, &rule.word))
}

/// The effect of all the rules on a notification: hiding wins, silence and importance add up.
pub fn effect_in(rules: &[Rule], notice: &Notice) -> Effect {
    let mut effect = Effect::NONE;
    for rule in rules.iter().filter(|r| matches(r, notice)) {
        match rule.action {
            Action::Hide => effect.show = false,
            Action::Silent => effect.sound = false,
            Action::Important => effect.important = true,
        }
    }
    effect
}

/// Whether the text has the plain rule `action app=<app>` (no words).
pub fn has_app_rule(text: &str, app: &str, action: Action) -> bool {
    parse(text).iter().any(|r| r.action == action && r.word.is_empty() && r.app.eq_ignore_ascii_case(app))
}

/// The text with the plain rule for `app` added, or taken away if it is there. Other lines stay as they are.
pub fn toggled(text: &str, app: &str, action: Action) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    let before = lines.len();
    lines.retain(|l| !parse_line(l).is_some_and(|r| r.action == action && r.word.is_empty() && r.app.eq_ignore_ascii_case(app)));
    let mut out = lines.join("\n");
    if lines.len() == before {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{} app={}", action.word(), app));
    }
    out.push('\n');
    out
}

fn file() -> Option<PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("notice_rules.txt"))
}

struct Cache {
    stamp: Option<SystemTime>,
    text: String,
    rules: Vec<Rule>,
}

thread_local! {
    static CACHE: RefCell<Option<Cache>> = const { RefCell::new(None) };
}

fn stamp() -> Option<SystemTime> {
    std::fs::metadata(file()?).and_then(|m| m.modified()).ok()
}

fn read() -> Cache {
    let stamp = stamp();
    let text = if cfg!(test) { String::new() } else { file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default() };
    let rules = parse(&text);
    Cache { stamp, text, rules }
}

/// Reads the file again when it has changed since it was read.
pub fn refresh() {
    if cfg!(test) {
        return;
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|k| k.stamp != stamp()) {
            *c = Some(read());
        }
    });
}

/// The rules in force; read once and again when the file changes (at each notification).
pub fn text() -> String {
    CACHE.with(|c| c.borrow_mut().get_or_insert_with(read).text.clone())
}

pub fn effect(notice: &Notice) -> Effect {
    refresh();
    CACHE.with(|c| effect_in(&c.borrow_mut().get_or_insert_with(read).rules, notice))
}

/// Whether the rules mark it important; for drawing, so it does not look at the file.
pub fn important(notice: &Notice) -> bool {
    CACHE.with(|c| effect_in(&c.borrow_mut().get_or_insert_with(read).rules, notice).important)
}

/// Switches the plain rule for an app on or off and keeps the file.
pub fn toggle_app(app: &str, action: Action) {
    let new = toggled(&text(), app, action);
    if !cfg!(test)
        && let Some(path) = file()
    {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, &new);
    }
    CACHE.with(|c| *c.borrow_mut() = Some(Cache { stamp: stamp(), rules: parse(&new), text: new }));
}

/// Opens the rules file in the user's editor; it is made with its notes first if it is not there yet.
pub fn open_file() {
    use windows::{
        Win32::{Foundation::HWND, UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}},
        core::{HSTRING, w},
    };
    let Some(path) = file() else { return };
    if !path.exists() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let current = text();
        let _ = std::fs::write(&path, format!("{HEADER}{current}"));
    }
    unsafe {
        ShellExecuteW(Some(HWND::default()), w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

/// What the list for one app can switch.
pub const CHOICES: [(&str, Action); 3] = [("Hide from the island", Action::Hide), ("No Lumi sound", Action::Silent), ("Important: stays longer", Action::Important)];

/// Opens the list of rules for `app` at the pointer; each pick switches a rule and the list opens again.
pub fn choose_for_app(app: &str) -> bool {
    use crate::picker::{self, Item, Mark};
    let mut changed = false;
    loop {
        let now = text();
        let mut items: Vec<Item> = CHOICES.iter().map(|(label, action)| Item::new(*label, if has_app_rule(&now, app, *action) { Mark::Check } else { Mark::None }, true)).collect();
        items.push(Item::rule());
        items.push(Item::new("Edit all rules…", Mark::Plus, true));
        let Some(at) = picker::choose(&format!("Rules for {app}"), items) else {
            return changed;
        };
        match CHOICES.get(at) {
            Some((_, action)) => {
                toggle_app(app, *action);
                changed = true;
            }
            None => {
                open_file();
                return changed;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(app: &str, title: &str, body: &str) -> Notice {
        Notice { app: app.into(), title: title.into(), body: body.into(), id: 1, aumid: String::new() }
    }

    fn rule(action: Action, app: &str, word: &str) -> Rule {
        Rule { action, app: app.into(), word: word.into() }
    }

    #[test]
    fn a_line_names_an_action_and_an_app_or_a_word_or_both() {
        let rules = parse("# a note\nhide app=Discord\nSILENT word=news letter\nimportant app=Teams word=very urgent\nhide\nfly app=x\n\n");
        assert_eq!(
            rules,
            [rule(Action::Hide, "Discord", ""), rule(Action::Silent, "", "news letter"), rule(Action::Important, "Teams", "very urgent")],
            "a rule with neither part and an unknown action are skipped"
        );
        assert_eq!(parse("important word=a app=b"), [rule(Action::Important, "b", "a")], "the parts may come in either order");
    }

    #[test]
    fn a_rule_matches_when_all_its_parts_do_whatever_the_capitals() {
        let n = notice("Microsoft Teams", "Pat", "This is URGENT, call me");
        assert_eq!(effect_in(&parse("important app=teams word=urgent"), &n), Effect { important: true, ..Effect::NONE });
        assert_eq!(effect_in(&parse("hide app=teams word=lunch"), &n), Effect::NONE, "the word is not there");
        assert_eq!(effect_in(&parse("silent word=PAT"), &n), Effect { sound: false, ..Effect::NONE }, "the title counts");
        assert_eq!(effect_in(&parse("hide app=slack"), &n), Effect::NONE);
    }

    #[test]
    fn hiding_wins_and_the_rest_add_up() {
        let n = notice("Teams", "t", "b");
        let all = parse("silent app=teams\nimportant app=teams\nhide app=teams");
        assert_eq!(effect_in(&all, &n), Effect { show: false, sound: false, important: true });
        assert_eq!(effect_in(&[], &n), Effect::NONE);
    }

    #[test]
    fn switching_an_app_rule_adds_and_removes_only_its_own_line() {
        let text = "# keep\nhide word=spam\n";
        let on = toggled(text, "Discord", Action::Hide);
        assert_eq!(on, "# keep\nhide word=spam\nhide app=Discord\n");
        assert!(has_app_rule(&on, "discord", Action::Hide));
        assert!(!has_app_rule(&on, "Discord", Action::Silent));
        assert_eq!(toggled(&on, "DISCORD", Action::Hide), text, "off again, the other lines are as they were");
        assert!(!has_app_rule(text, "spam", Action::Hide), "a word rule is not an app rule");
        assert_eq!(toggled("", "A", Action::Silent), "silent app=A\n");
    }

    #[test]
    fn the_notes_at_the_top_of_a_new_file_are_not_rules() {
        assert!(parse(HEADER).is_empty());
    }
}
