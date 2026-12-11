//! Lumi's settings: what they are, where they are saved, and the window that edits them.

mod edit;
pub mod startup;
pub mod ui;
pub use edit::TextEdit;
pub mod window;

use std::cell::Cell;
use std::path::PathBuf;

use crate::island::Style;

pub use window::{open, open_city};

/// Which look a settings file was written for (2 is the minimal look).
const LOOK_VERSION: u16 = 3;

/// The key combinations that can open and close the island.
pub const HOTKEYS: [&str; 4] = ["Ctrl+Alt+Space", "Ctrl+Shift+Space", "Ctrl+Alt+L", "Ctrl+Alt+I"];

/// Allowed values (inclusive) of the number settings.
pub mod range {
    pub const NOTCH_W: (u16, u16) = (140, 360);
    pub const NOTCH_H: (u16, u16) = (24, 80);
    pub const OPEN_W: (u16, u16) = (560, 650);
    pub const MONITOR: (u16, u16) = (0, 8);
    pub const HOTKEY: (u16, u16) = (0, 3);
    pub const PILL_W: (u16, u16) = (110, 360);
    pub const PILL_H: (u16, u16) = (28, 80);
    pub const MARGIN: (u16, u16) = (0, 48);
    /// Percent of the default corner radius.
    pub const CORNER: (u16, u16) = (0, 300);
    /// Percent.
    pub const BOUNCE: (u16, u16) = (0, 100);
    pub const WAVE: (u16, u16) = (0, 200);
    pub const THEME: (u16, u16) = (0, 8);
    /// The hue of the custom colour, in degrees.
    pub const HUE: (u16, u16) = (0, 359);
    pub const MASCOT_SIZE: (u16, u16) = (70, 140);
    /// Percent of the normal animation speed.
    pub const SPEED: (u16, u16) = (50, 200);
    /// How long a notification stays on the island, in seconds.
    pub const NOTICE_SECS: (u16, u16) = (2, 20);
    /// How many notifications the stack shows.
    pub const NOTICE_STACK: (u16, u16) = (3, 5);
    /// How strong the glow is when a notification arrives, in percent; 0 turns it off.
    pub const NOTICE_PULSE: (u16, u16) = (0, 100);
    /// Seconds before a copy a password manager made is wiped from the clipboard; 0 leaves it.
    pub const CLEAR_PRIVATE: (u16, u16) = (0, 300);
    /// An hour of the day.
    pub const QUIET_HOUR: (u16, u16) = (0, 23);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub style: Style,
    pub fahrenheit: bool,
    /// The weather beside the date and the time in the closed notch.
    pub flanks: bool,
    /// The cover and bars in the closed notch while music plays.
    pub music: bool,
    /// Whether copies are added to the clipboard history.
    pub clipboard: bool,
    /// Which live activities the closed notch may show.
    pub pop_volume: bool,
    pub pop_copy: bool,
    pub pop_caps: bool,
    pub pop_privacy: bool,
    pub pop_insert: bool,
    pub pop_notify: bool,
    pub pop_download: bool,
    /// Chips about what is coming: the next calendar event, rain, a Claude limit nearly used.
    pub pop_event: bool,
    pub pop_rain: bool,
    pub pop_limits: bool,
    /// The download chip's progress bar wiggles like the music one.
    pub wavy_download: bool,
    /// Which AI tools the Agents page reads.
    /// A wave beside the closed notch, in the colour of the tool, while an AI tool is working.
    pub agent_glow: bool,
    pub agent_claude: bool,
    pub agent_opencode: bool,
    pub agent_codex: bool,
    pub agent_antigravity: bool,
    /// Ask Anthropic, with the Claude Code login, how much of the plan's limits are used.
    pub claude_limits: bool,
    /// Clicking a clipboard row pastes it into the window that was in front.
    pub paste_click: bool,
    /// Ctrl+Alt+Space opens and closes the island from anywhere.
    pub hotkey: bool,
    /// Which screen the island sits on: 0 is the main one, then the others from left to right.
    pub monitor: u8,
    /// Show the closed island on every screen, not only the one it sits on.
    pub all_monitors: bool,
    /// Esc folds the open island.
    pub esc_closes: bool,
    /// Opening the island with the hotkey puts the cursor in the search field.
    pub hotkey_search: bool,
    /// Whether the launcher also searches file and folder names on the drives.
    pub launcher_files: bool,
    /// Which of `HOTKEYS` opens and closes the island.
    pub hotkey_combo: u8,
    /// Look for a newer version when Lumi starts.
    pub check_updates: bool,
    /// Hide the notch while a full-screen app is in front (the pointer at the top edge brings it back).
    pub hide_fullscreen: bool,
    /// Keep the notch out of sight until the pointer finds the small nudge at the top of the screen.
    pub autohide: bool,
    /// How the island looks: sizes in DIPs, roundness and bounce in percent, and the colour theme.
    pub notch_w: u16,
    pub notch_h: u16,
    /// The width of the open island.
    pub open_w: u16,
    pub pill_w: u16,
    pub pill_h: u16,
    pub pill_margin: u16,
    pub corner: u16,
    pub bounce: u16,
    /// How strongly the notch's bottom edge ripples to music, in percent.
    pub wave: u16,
    /// 0 to 7 are the named colours, 8 is the custom one, made from `hue`.
    pub theme: u16,
    pub hue: u16,
    /// The closed island's time on a 24-hour clock.
    pub hour24: bool,
    /// The date above the time in the closed island.
    pub show_date: bool,
    /// The closed island's time in the accent colour.
    pub accent_time: bool,
    /// How fast the island moves, in percent.
    pub speed: u16,
    pub notice_secs: u16,
    pub notice_stack: u16,
    pub notice_pulse: u16,
    pub clear_private: u16,
    /// Lumi holds its chips and sounds between these hours (0 to 23) while it is on.
    pub quiet_on: bool,
    pub quiet_from: u16,
    pub quiet_until: u16,
    /// The mascot's choices, packed (see `mascot::Config`).
    pub mascot: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: Style::Notch,
            fahrenheit: false,
            flanks: true,
            music: true,
            clipboard: true,
            pop_volume: true,
            pop_copy: true,
            pop_caps: true,
            pop_privacy: true,
            pop_insert: true,
            pop_notify: true,
            pop_download: true,
            pop_event: true,
            pop_rain: true,
            pop_limits: true,
            paste_click: true,
            hotkey: true,
            monitor: 0,
            all_monitors: false,
            esc_closes: true,
            hotkey_search: false,
            launcher_files: true,
            hotkey_combo: 0,
            check_updates: true,
            wavy_download: false,
            agent_glow: true,
            agent_claude: true,
            agent_opencode: true,
            agent_codex: true,
            agent_antigravity: false,
            claude_limits: false,
            hide_fullscreen: true,
            autohide: false,
            notch_w: 180,
            notch_h: 45,
            open_w: 600,
            pill_w: 220,
            pill_h: 52,
            pill_margin: 8,
            corner: 300,
            bounce: 0,
            wave: 100,
            theme: 0,
            hue: 165,
            hour24: system_24h(),
            show_date: true,
            accent_time: false,
            speed: 100,
            notice_secs: 5,
            notice_stack: 3,
            notice_pulse: 60,
            clear_private: 30,
            quiet_on: false,
            quiet_from: 22,
            quiet_until: 7,
            mascot: crate::mascot::Config { on: true, shape: 0, accessory: 0, size: 100, hue: None, reactions: 0xFF, eyes: 0, energy: 1 }.pack(),
        }
    }
}

impl Settings {
    /// Reads `key=value` lines. Anything unknown or unreadable keeps its default, and numbers are
    /// held to their allowed range.
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        // The look the file was written for: files from before the minimal look keep their colours and sizes,
        // but not the bounce and the wavy bar, which belonged to the old one.
        let mut look = 0u16;
        let mut raw_open_w: Option<u16> = None;
        for line in text.lines() {
            let Some((key, value)) = line.trim().trim_start_matches('\u{feff}').split_once('=') else {
                continue;
            };
            let on = |v: &str| v.trim().eq_ignore_ascii_case("true");
            let value = value.trim();
            let number = |range: (u16, u16), keep: u16| value.parse::<u16>().map_or(keep, |v| v.clamp(range.0, range.1));
            match key.trim() {
                "style" => {
                    s.style = if value.eq_ignore_ascii_case("pill") { Style::Pill } else { Style::Notch };
                }
                "fahrenheit" => s.fahrenheit = on(value),
                "flanks" => s.flanks = on(value),
                "music" => s.music = on(value),
                "clipboard" => s.clipboard = on(value),
                "pop_volume" => s.pop_volume = on(value),
                "pop_copy" => s.pop_copy = on(value),
                "pop_caps" => s.pop_caps = on(value),
                "pop_privacy" => s.pop_privacy = on(value),
                "pop_insert" => s.pop_insert = on(value),
                "pop_notify" => s.pop_notify = on(value),
                "pop_download" => s.pop_download = on(value),
                "pop_event" => s.pop_event = on(value),
                "pop_rain" => s.pop_rain = on(value),
                "pop_limits" => s.pop_limits = on(value),
                "paste_click" => s.paste_click = on(value),
                "hotkey" => s.hotkey = on(value),
                "monitor" => s.monitor = number(range::MONITOR, u16::from(s.monitor)) as u8,
                "all_monitors" => s.all_monitors = on(value),
                "esc_closes" => s.esc_closes = on(value),
                "hotkey_search" => s.hotkey_search = on(value),
                "launcher_files" => s.launcher_files = on(value),
                "check_updates" => s.check_updates = on(value),
                "hotkey_combo" => s.hotkey_combo = number(range::HOTKEY, u16::from(s.hotkey_combo)) as u8,
                "wavy_download" => s.wavy_download = on(value),
                "agent_glow" => s.agent_glow = on(value),
                "agent_claude" => s.agent_claude = on(value),
                "agent_opencode" => s.agent_opencode = on(value),
                "agent_codex" => s.agent_codex = on(value),
                "agent_antigravity" => s.agent_antigravity = on(value),
                "claude_limits" => s.claude_limits = on(value),
                "hide_fullscreen" => s.hide_fullscreen = on(value),
                "autohide" => s.autohide = on(value),
                "notch_w" => s.notch_w = number(range::NOTCH_W, s.notch_w),
                "notch_h" => s.notch_h = number(range::NOTCH_H, s.notch_h),
                "open_w" => {
                    raw_open_w = value.trim().parse().ok();
                    s.open_w = number(range::OPEN_W, s.open_w);
                }
                "pill_w" => s.pill_w = number(range::PILL_W, s.pill_w),
                "pill_h" => s.pill_h = number(range::PILL_H, s.pill_h),
                "pill_margin" => s.pill_margin = number(range::MARGIN, s.pill_margin),
                "corner" => s.corner = number(range::CORNER, s.corner),
                "bounce" => s.bounce = number(range::BOUNCE, s.bounce),
                "wave" => s.wave = number(range::WAVE, s.wave),
                "theme" => s.theme = number(range::THEME, s.theme),
                "hue" => s.hue = number(range::HUE, s.hue),
                "hour24" => s.hour24 = on(value),
                "show_date" => s.show_date = on(value),
                "accent_time" => s.accent_time = on(value),
                "speed" => s.speed = number(range::SPEED, s.speed),
                "notice_secs" => s.notice_secs = number(range::NOTICE_SECS, s.notice_secs),
                "notice_stack" => s.notice_stack = number(range::NOTICE_STACK, s.notice_stack),
                "notice_pulse" => s.notice_pulse = number(range::NOTICE_PULSE, s.notice_pulse),
                "clear_private" => s.clear_private = number(range::CLEAR_PRIVATE, s.clear_private),
                "quiet_on" => s.quiet_on = on(value),
                "quiet_from" => s.quiet_from = number(range::QUIET_HOUR, s.quiet_from),
                "quiet_until" => s.quiet_until = number(range::QUIET_HOUR, s.quiet_until),
                // Held to range by `Config::unpack` wherever it is read.
                "mascot" => s.mascot = value.trim().parse().unwrap_or(s.mascot),
                "look" => look = number((0, 99), 0),
                _ => {}
            }
        }
        if look < 2 {
            s.bounce = 0;
            s.wavy_download = false;
        }
        // The old default width gives way to the new one; a width picked by hand stays.
        if look < 3 && raw_open_w == Some(520) {
            s.open_w = 600;
        }
        s
    }

    pub fn to_text(self) -> String {
        let style = if self.style == Style::Pill { "pill" } else { "notch" };
        format!(
            "look={LOOK_VERSION}\nstyle={style}\nfahrenheit={}\nflanks={}\nmusic={}\nclipboard={}\npop_volume={}\npop_copy={}\npop_caps={}\npop_privacy={}\npop_insert={}\npop_notify={}\npop_download={}\npop_event={}\npop_rain={}\npop_limits={}\npaste_click={}\nhotkey={}\nmonitor={}\nall_monitors={}\nesc_closes={}\nhotkey_search={}\nlauncher_files={}\nhotkey_combo={}\ncheck_updates={}\nwavy_download={}\nagent_glow={}\nagent_claude={}\nagent_opencode={}\nagent_codex={}\nagent_antigravity={}\nclaude_limits={}\nhide_fullscreen={}\nautohide={}\nnotch_w={}\nnotch_h={}\nopen_w={}\npill_w={}\npill_h={}\npill_margin={}\ncorner={}\nbounce={}\nwave={}\ntheme={}\nhue={}\nhour24={}\nshow_date={}\naccent_time={}\nspeed={}\nnotice_secs={}\nnotice_stack={}\nnotice_pulse={}\nclear_private={}\nquiet_on={}\nquiet_from={}\nquiet_until={}\nmascot={}\n",
            self.fahrenheit,
            self.flanks,
            self.music,
            self.clipboard,
            self.pop_volume,
            self.pop_copy,
            self.pop_caps,
            self.pop_privacy,
            self.pop_insert,
            self.pop_notify,
            self.pop_download,
            self.pop_event,
            self.pop_rain,
            self.pop_limits,
            self.paste_click,
            self.hotkey,
            self.monitor,
            self.all_monitors,
            self.esc_closes,
            self.hotkey_search,
            self.launcher_files,
            self.hotkey_combo,
            self.check_updates,
            self.wavy_download,
            self.agent_glow,
            self.agent_claude,
            self.agent_opencode,
            self.agent_codex,
            self.agent_antigravity,
            self.claude_limits,
            self.hide_fullscreen,
            self.autohide,
            self.notch_w,
            self.notch_h,
            self.open_w,
            self.pill_w,
            self.pill_h,
            self.pill_margin,
            self.corner,
            self.bounce,
            self.wave,
            self.theme,
            self.hue,
            self.hour24,
            self.show_date,
            self.accent_time,
            self.speed,
            self.notice_secs,
            self.notice_stack,
            self.notice_pulse,
            self.clear_private,
            self.quiet_on,
            self.quiet_from,
            self.quiet_until,
            self.mascot
        )
    }

    /// The AI tools the Agents page should read.
    pub fn agents(&self) -> Vec<crate::agents::Provider> {
        use crate::agents::Provider::*;
        [(self.agent_claude, ClaudeCode), (self.agent_opencode, OpenCode), (self.agent_codex, Codex), (self.agent_antigravity, Antigravity)]
            .into_iter()
            .filter_map(|(on, p)| on.then_some(p))
            .collect()
    }

    /// The sizes, roundness and bounce for the island.
    pub fn appearance(&self) -> crate::island::Appearance {
        crate::island::Appearance {
            notch: (self.notch_w as f32, self.notch_h as f32),
            open_w: f32::from(self.open_w),
            pill: (self.pill_w as f32, self.pill_h as f32),
            margin: self.pill_margin as f32,
            corner: self.corner as f32 / 100.0,
            bounce: self.bounce as f32 / 100.0,
            wave: self.wave as f32 / 100.0,
            autohide: self.autohide,
        }
    }
}

/// Whether Windows is set to a 24-hour clock.
pub fn system_24h() -> bool {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_ITIME};
    use windows::core::PCWSTR;
    let mut buf = [0u16; 4];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_ITIME, Some(&mut buf)) };
    n > 0 && buf[0] == u16::from(b'1')
}

/// A Celsius reading as it should be shown.
pub fn degrees(celsius: i32, fahrenheit: bool) -> i32 {
    if fahrenheit { (celsius as f32 * 9.0 / 5.0 + 32.0).round() as i32 } else { celsius }
}

thread_local! {
    static CURRENT: Cell<Option<Settings>> = const { Cell::new(None) };
    /// Settings being tried out in the settings window: while set, `get` returns them.
    static DRAFT: Cell<Option<Settings>> = const { Cell::new(None) };
    /// The style that is saved while a command-line override is in force.
    static SAVED_STYLE: Cell<Option<Style>> = const { Cell::new(None) };
}

fn path() -> Option<PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("settings.txt"))
}

pub fn load() -> Settings {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Settings::parse(&t)).unwrap_or_default()
}

fn save(settings: Settings) {
    let Some(path) = path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, settings.to_text());
}

/// The settings in force. Read from the file on first use.
pub fn get() -> Settings {
    if let Some(draft) = DRAFT.get() {
        return draft;
    }
    with_theme(raw(), crate::kit::theme())
}

/// The settings as saved, without what an installed theme plugin lays over them.
pub fn raw() -> Settings {
    CURRENT.get().unwrap_or_else(|| {
        let loaded = load();
        CURRENT.set(Some(loaded));
        loaded
    })
}

#[cfg(test)]
pub fn with_theme_for_tests(s: Settings, theme: crate::kit::Theme) -> Settings {
    with_theme(s, theme)
}

/// `s` with the look a theme plugin asks for laid over it. Only what it names changes, and nothing is saved.
fn with_theme(mut s: Settings, theme: crate::kit::Theme) -> Settings {
    if let Some(hue) = theme.hue {
        s.theme = 8;
        s.hue = hue.clamp(range::HUE.0, range::HUE.1);
    }
    if let Some(corner) = theme.corner {
        s.corner = corner.clamp(range::CORNER.0, range::CORNER.1);
    }
    if let Some(bounce) = theme.bounce {
        s.bounce = bounce.clamp(range::BOUNCE.0, range::BOUNCE.1);
    }
    let m = theme.mascot;
    if m != crate::kit::MascotLook::default() {
        let mut c = crate::mascot::Config::unpack(s.mascot);
        c.on = m.on.unwrap_or(c.on);
        c.hue = m.hue.or(c.hue);
        c.accessory = m.accessory.unwrap_or(c.accessory);
        c.eyes = m.eyes.unwrap_or(c.eyes);
        c.shape = m.shape.unwrap_or(c.shape);
        c.size = m.size.unwrap_or(c.size);
        s.mascot = c.pack();
    }
    s
}

/// Runs `draw` with `draft` standing in for the settings, so a preview shows what has not been saved yet.
pub fn with_draft<R>(draft: Settings, draw: impl FnOnce() -> R) -> R {
    DRAFT.set(Some(draft));
    let out = draw();
    DRAFT.set(None);
    out
}

/// Changes the settings in memory only, for a command-line override.
pub fn set_for_session(change: impl FnOnce(&mut Settings)) {
    let before = raw();
    let mut s = before;
    change(&mut s);
    if s.style != before.style && SAVED_STYLE.get().is_none() {
        SAVED_STYLE.set(Some(before.style));
    }
    CURRENT.set(Some(s));
}

/// Changes and saves the settings, and tells the main loop to apply them.
pub fn update(change: impl FnOnce(&mut Settings)) {
    let before = raw();
    let mut s = before;
    change(&mut s);
    if s != before {
        CURRENT.set(Some(s));
        // A style picked in the window is kept; a command-line one is not.
        let mut to_save = s;
        match SAVED_STYLE.get() {
            Some(_) if s.style != before.style => SAVED_STYLE.set(None),
            Some(saved) => to_save.style = saved,
            None => {}
        }
        save(to_save);
        crate::window::SETTINGS_TICK.set(true);
    }
}

/// Today's temperature text for a Celsius value, without the degree sign.
pub fn temp(celsius: i32) -> i32 {
    degrees(celsius, get().fahrenheit)
}

/// A wind speed in km/h as the unit's number and name: km/h, or mph with Fahrenheit.
pub fn wind(kmh: u32) -> (u32, &'static str) {
    if get().fahrenheit { ((kmh as f32 * 0.621_371).round() as u32, "mph") } else { (kmh, "km/h") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_plugin_changes_what_is_read_but_never_what_is_saved() {
        let theme = crate::kit::Theme { hue: Some(280), corner: Some(150), ..Default::default() };
        let base = Settings::default();
        let themed = with_theme(base, theme);
        assert_eq!((themed.theme, themed.hue, themed.corner, themed.bounce), (8, 280, 150, base.bounce));
        assert_eq!(with_theme(base, crate::kit::Theme::default()), base);
        // What the file says is not touched by it.
        assert_eq!(base.to_text(), Settings::default().to_text());
    }

    #[test]
    fn the_old_default_width_moves_up_and_a_chosen_one_stays_inside_the_range() {
        assert_eq!(Settings::parse("look=2\nopen_w=520").open_w, 600);
        assert_eq!(Settings::parse("look=3\nopen_w=560").open_w, 560);
        assert_eq!(Settings::parse("look=2\nopen_w=500").open_w, 560, "a narrow choice is held to the new least, not made wide");
        assert_eq!(Settings::parse("look=3\nopen_w=900").open_w, 650);
    }

    #[test]
    fn a_file_from_the_old_look_loses_its_bounce_and_wavy_bar_once() {
        let old = Settings::parse("corner=120
bounce=50
wavy_download=true
theme=3");
        assert_eq!((old.bounce, old.wavy_download, old.corner, old.theme), (0, false, 120, 3));
        let new = Settings::parse("look=2
bounce=40
wavy_download=true");
        assert_eq!((new.bounce, new.wavy_download), (40, true), "a file of the new look keeps what it says");
        assert!(Settings { bounce: 40, ..Settings::default() }.to_text().starts_with("look=3
"));
    }

    #[test]
    fn defaults_when_the_file_is_missing_or_junk() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("nonsense\n=\nstyle"), Settings::default());
    }

    #[test]
    fn hotkey_search_is_off_by_default_and_survives_a_save() {
        assert!(!Settings::default().hotkey_search);
        assert!(!Settings::parse("look=2").hotkey_search, "a file from before the setting has it off");
        let saved = Settings { hotkey_search: true, ..Settings::default() };
        assert!(Settings::parse(&saved.to_text()).hotkey_search);
    }

    #[test]
    fn launcher_files_is_on_by_default_and_survives_a_save() {
        assert!(Settings::default().launcher_files);
        assert!(Settings::parse("look=2").launcher_files, "a file from before the setting has it on");
        let saved = Settings { launcher_files: false, ..Settings::default() };
        assert!(!Settings::parse(&saved.to_text()).launcher_files);
    }

    #[test]
    fn quiet_time_is_off_by_default_from_ten_to_seven_and_survives_a_save() {
        let d = Settings::default();
        assert!(!d.quiet_on);
        assert_eq!((d.quiet_from, d.quiet_until), (22, 7));
        assert!(!Settings::parse("look=2").quiet_on, "a file from before the setting has it off");
        let saved = Settings { quiet_on: true, quiet_from: 23, quiet_until: 6, ..Settings::default() };
        let back = Settings::parse(&saved.to_text());
        assert_eq!((back.quiet_on, back.quiet_from, back.quiet_until), (true, 23, 6));
        assert_eq!(Settings::parse("quiet_from=99").quiet_from, range::QUIET_HOUR.1, "an hour is held to the day");
    }

    #[test]
    fn settings_round_trip_through_text() {
        let s = Settings {
            style: Style::Pill,
            fahrenheit: true,
            flanks: false,
            music: false,
            clipboard: false,
            pop_volume: false,
            pop_copy: false,
            pop_caps: true,
            pop_privacy: false,
            pop_insert: false,
            pop_notify: false,
            pop_download: false,
            pop_event: false,
            pop_rain: false,
            pop_limits: false,
            paste_click: false,
            hotkey: false,
            monitor: 2,
            all_monitors: true,
            esc_closes: false,
            hotkey_search: true,
            launcher_files: false,
            hotkey_combo: 3,
            check_updates: false,
            wavy_download: false,
            agent_glow: false,
            agent_claude: false,
            agent_opencode: true,
            agent_codex: false,
            agent_antigravity: true,
            claude_limits: true,
            hide_fullscreen: false,
            autohide: false,
            notch_w: 200,
            notch_h: 34,
            open_w: 560,
            pill_w: 170,
            pill_h: 40,
            pill_margin: 20,
            corner: 60,
            bounce: 80,
            wave: 150,
            theme: 8,
            hue: 300,
            hour24: !Settings::default().hour24,
            show_date: false,
            accent_time: true,
            speed: 140,
            notice_secs: 12,
            notice_stack: 5,
            notice_pulse: 25,
            clear_private: 90,
            quiet_on: true,
            quiet_from: 21,
            quiet_until: 8,
            mascot: 12345,
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert_eq!(Settings::parse(&Settings::default().to_text()), Settings::default());
    }

    #[test]
    fn parsing_tolerates_spacing_case_and_unknown_keys() {
        let s = Settings::parse("\u{feff} style = PILL \nfahrenheit=TRUE\nfuture=1\nmusic=false\r\n");
        assert_eq!(s.style, Style::Pill);
        assert!(s.fahrenheit && !s.music && s.flanks);
    }

    #[test]
    fn numbers_are_held_to_their_range_and_bad_ones_keep_the_default() {
        let s = Settings::parse("look=2
notch_w=9999\nnotch_h=1\npill_margin=abc\ncorner=-5\ntheme=99\nbounce=40");
        assert_eq!(s.notch_w, range::NOTCH_W.1);
        assert_eq!(s.notch_h, range::NOTCH_H.0);
        assert_eq!(s.pill_margin, Settings::default().pill_margin);
        assert_eq!(s.corner, Settings::default().corner, "negative is not a number here");
        assert_eq!(s.theme, range::THEME.1);
        assert_eq!(s.bounce, 40);
    }

    #[test]
    fn the_appearance_follows_the_settings() {
        let a = Settings { notch_w: 200, corner: 50, bounce: 100, ..Settings::default() }.appearance();
        assert_eq!(a.notch.0, 200.0);
        assert_eq!(a.corner, 0.5);
        assert_eq!(a.bounce, 1.0);
        assert_eq!(Settings::default().appearance(), crate::island::Appearance { notch: (180.0, 45.0), pill: (220.0, 52.0), corner: 3.0, ..Default::default() });
    }

    #[test]
    fn fahrenheit_converts_and_celsius_passes_through() {
        assert_eq!(degrees(0, true), 32);
        assert_eq!(degrees(100, true), 212);
        assert_eq!(degrees(-40, true), -40);
        assert_eq!(degrees(21, true), 70);
        assert_eq!(degrees(21, false), 21);
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn updates_are_saved_and_flag_the_main_loop() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-settings-test-{}", std::process::id()));
        unsafe { std::env::set_var("APPDATA", &dir) };
        crate::window::SETTINGS_TICK.set(false);

        update(|s| s.fahrenheit = true);
        assert!(crate::window::SETTINGS_TICK.replace(false));
        assert!(load().fahrenheit);
        assert_eq!(temp(0), 32);

        update(|s| s.fahrenheit = true);
        assert!(!crate::window::SETTINGS_TICK.get(), "no change, no flag");

        set_for_session(|s| s.style = Style::Pill);
        assert_eq!(get().style, Style::Pill);
        assert_eq!(load().style, Style::Notch, "a session override is not saved");
        update(|s| s.music = false);
        assert_eq!(get().style, Style::Pill);
        assert_eq!(load().style, Style::Notch, "nor is it saved by another change");
        assert!(!load().music);
        update(|s| s.style = Style::Pill);
        update(|s| s.style = Style::Notch);
        update(|s| s.style = Style::Pill);
        assert_eq!(load().style, Style::Pill, "a style picked in the window is saved");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
