//! What the settings window shows and where: its layout, the state it draws, and how its parts
//! animate. Pure logic, sizes in device-independent pixels (DIPs).

use super::Settings;
use super::edit::TextEdit;
use crate::island::Style;
use crate::spring::Spring;

pub const W: f32 = 760.0;
/// Room around the window that holds its shadow.
pub const SHADOW: f32 = 32.0;

/// The window's size in pixels, shadow included.
pub fn frame(layout: &Layout, scale: f32) -> (u32, u32) {
    (((W + 2.0 * SHADOW) * scale).round() as u32, ((layout.height + 2.0 * SHADOW) * scale).round() as u32)
}
/// The strip along the top of the window that drags it and holds its two buttons.
pub const TITLE_H: f32 = 56.0;
/// The rail of tab buttons down the left side.
pub const RAIL_W: f32 = 184.0;
const MARGIN: f32 = 16.0;
/// The preview of the closed island under every page: its height and the room above it.
pub const PREVIEW_H: f32 = 132.0;
const PREVIEW_GAP: f32 = 12.0;
const ROW_H: f32 = 36.0;
const HEAD_H: f32 = 28.0;
const GAP: f32 = 12.0;
const PAD: f32 = 4.0;
const QUIT_H: f32 = 36.0;
const BTN_GAP: f32 = 8.0;
/// One tab button in the rail, the room between them, and where the first starts.
const TAB_H: f32 = 36.0;
const TAB_GAP: f32 = 4.0;
const TABS_TOP: f32 = 64.0;
/// The room between a widget and the right edge of its row.
const ROW_INSET: f32 = 16.0;
/// The room between the two columns of a page.
const COL_GAP: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    pub fn centre(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// Everything in the window that can be pointed at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Notch,
    Pill,
    Celsius,
    Fahrenheit,
    Flanks,
    Music,
    Clipboard,
    PopVolume,
    PopCopy,
    PopCaps,
    PopPrivacy,
    PopInsert,
    PopNotify,
    PopDownload,
    WavyBar,
    PopEvent,
    PopRain,
    PopLimits,
    AgentGlow,
    PasteClick,
    Hotkey,
    /// Steps through the key combinations for the hotkey.
    HotkeyCombo,
    EscCloses,
    HotkeySearch,
    LauncherFiles,
    ChatFolder,
    PluginsFolder,
    RebuildIndex,
    ClearRecents,
    AllMonitors,
    /// Steps through the screens the island can sit on.
    Monitor,
    ClearHistory,
    City,
    /// Accept and cancel the city being typed.
    CitySave,
    CityCancel,
    Startup,
    HideFullscreen,
    AutoHide,
    ChooseApps,
    ChooseFolders,
    Quit,
    /// Keeps what was changed, and puts every setting back to its default (still unsaved).
    Save,
    Reset,
    Minimize,
    Close,
    TabLook,
    TabBehavior,
    TabPopups,
    TabWidgets,
    TabAgents,
    TabAbout,
    CheckUpdates,
    CheckNow,
    InstallUpdate,
    ReleaseNotes,
    /// Opens Lumi's Patreon page.
    Support,
    AgentClaude,
    AgentOpenCode,
    AgentCodex,
    AgentAntigravity,
    ClaudeLimits,
    CalendarPaste,
    CalendarClear,
    NotchW,
    NotchH,
    OpenW,
    PillW,
    PillH,
    Margin,
    Corner,
    Bounce,
    Wave,
    Theme0,
    Theme1,
    Theme2,
    Theme3,
    Theme4,
    Theme5,
    Theme6,
    Theme7,
    /// The custom colour, and the hue it is made from.
    Theme8,
    Hue,
    Hour24,
    ShowDate,
    AccentTime,
    Speed,
    /// How long a notification stays, and how many the stack shows.
    NoticeSecs,
    NoticeStack,
    NoticePulse,
    ClearPrivate,
    QuietOn,
    QuietFrom,
    QuietUntil,
    NoticeSound,
    NoticeRules,
    TabDisplay,
    TabMascot,
    MascotOn,
    MascotSize,
    MascotHue,
    MascotFollow,
    MascotSoft,
    MascotSquare,
    /// Step through the accessories, the eye styles, and the looks to try.
    MascotAccessory,
    MascotEyes,
    MascotTry,
    MascotEnergy,
    MascotReact0,
    MascotReact1,
    MascotReact2,
    MascotReact3,
    MascotReact4,
    MascotReact5,
    MascotReact6,
    MascotReact7,
}

/// A slider's range and how its value is written.
pub struct SliderSpec {
    pub min: u16,
    pub max: u16,
    pub unit: &'static str,
}

/// The pages of the settings window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Look,
    Display,
    Behavior,
    Popups,
    Widgets,
    Agents,
    Mascot,
    About,
}

impl Tab {
    pub const ALL: [Tab; 8] = [Tab::Look, Tab::Display, Tab::Behavior, Tab::Popups, Tab::Widgets, Tab::Agents, Tab::Mascot, Tab::About];

    pub fn control(self) -> Control {
        match self {
            Tab::Look => Control::TabLook,
            Tab::Display => Control::TabDisplay,
            Tab::Behavior => Control::TabBehavior,
            Tab::Popups => Control::TabPopups,
            Tab::Widgets => Control::TabWidgets,
            Tab::Agents => Control::TabAgents,
            Tab::Mascot => Control::TabMascot,
            Tab::About => Control::TabAbout,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Look => "Look",
            Tab::Display => "Display",
            Tab::Behavior => "Behavior",
            Tab::Popups => "Pop-ups",
            Tab::Widgets => "Widgets",
            Tab::Agents => "Agents",
            Tab::Mascot => "Mascot",
            Tab::About => "About",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

impl Control {
    pub const THEMES: [Control; 9] = [
        Control::Theme0,
        Control::Theme1,
        Control::Theme2,
        Control::Theme3,
        Control::Theme4,
        Control::Theme5,
        Control::Theme6,
        Control::Theme7,
        Control::Theme8,
    ];

    pub fn theme_index(self) -> Option<usize> {
        Self::THEMES.iter().position(|&c| c == self)
    }

    pub fn tab(self) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.control() == self)
    }

    /// The range of a slider control.
    pub fn slider(self) -> Option<SliderSpec> {
        use super::range as r;
        let (range, unit) = match self {
            Control::NotchW => (r::NOTCH_W, ""),
            Control::NotchH => (r::NOTCH_H, ""),
            Control::OpenW => (r::OPEN_W, ""),
            Control::PillW => (r::PILL_W, ""),
            Control::PillH => (r::PILL_H, ""),
            Control::Margin => (r::MARGIN, ""),
            Control::Corner => (r::CORNER, "%"),
            Control::Bounce => (r::BOUNCE, "%"),
            Control::Wave => (r::WAVE, "%"),
            Control::Hue => (r::HUE, "°"),
            Control::Speed => (r::SPEED, "%"),
            Control::MascotSize => (r::MASCOT_SIZE, "%"),
            Control::MascotHue => (r::HUE, "\u{b0}"),
            Control::NoticeSecs => (r::NOTICE_SECS, " s"),
            Control::NoticeStack => (r::NOTICE_STACK, ""),
            Control::NoticePulse => (r::NOTICE_PULSE, "%"),
            Control::ClearPrivate => (r::CLEAR_PRIVATE, " s"),
            Control::QuietFrom | Control::QuietUntil => (r::QUIET_HOUR, ":00"),
            _ => return None,
        };
        Some(SliderSpec { min: range.0, max: range.1, unit })
    }

    pub const REACTS: [Control; 8] = [Control::MascotReact0, Control::MascotReact1, Control::MascotReact2, Control::MascotReact3, Control::MascotReact4, Control::MascotReact5, Control::MascotReact6, Control::MascotReact7];

    pub const ALL: [Control; 115] = [
        Control::TabLook,
        Control::TabDisplay,
        Control::TabBehavior,
        Control::TabPopups,
        Control::TabWidgets,
        Control::TabAgents,
        Control::TabAbout,
        Control::TabMascot,
        Control::MascotOn,
        Control::MascotSize,
        Control::MascotHue,
        Control::MascotFollow,
        Control::MascotSoft,
        Control::MascotSquare,
        Control::MascotAccessory,
        Control::MascotEyes,
        Control::MascotTry,
        Control::MascotEnergy,
        Control::MascotReact0,
        Control::MascotReact1,
        Control::MascotReact2,
        Control::MascotReact3,
        Control::MascotReact4,
        Control::MascotReact5,
        Control::MascotReact6,
        Control::MascotReact7,
        Control::CheckUpdates,
        Control::CheckNow,
        Control::InstallUpdate,
        Control::ReleaseNotes,
        Control::Support,
        Control::AgentClaude,
        Control::AgentOpenCode,
        Control::AgentCodex,
        Control::AgentAntigravity,
        Control::ClaudeLimits,
        Control::CalendarPaste,
        Control::CalendarClear,
        Control::NotchW,
        Control::NotchH,
        Control::OpenW,
        Control::PillW,
        Control::PillH,
        Control::Margin,
        Control::Corner,
        Control::Bounce,
        Control::Wave,
        Control::Theme0,
        Control::Theme1,
        Control::Theme2,
        Control::Theme3,
        Control::Theme4,
        Control::Theme5,
        Control::Theme6,
        Control::Theme7,
        Control::Theme8,
        Control::Hue,
        Control::Hour24,
        Control::ShowDate,
        Control::AccentTime,
        Control::Speed,
        Control::NoticeSecs,
        Control::NoticeStack,
        Control::NoticePulse,
        Control::ClearPrivate,
        Control::QuietOn,
        Control::QuietFrom,
        Control::QuietUntil,
        Control::NoticeSound,
        Control::NoticeRules,
        Control::Notch,
        Control::Pill,
        Control::Celsius,
        Control::Fahrenheit,
        Control::Flanks,
        Control::Music,
        Control::Clipboard,
        Control::PopVolume,
        Control::PopCopy,
        Control::PopCaps,
        Control::PopPrivacy,
        Control::PopInsert,
        Control::PopNotify,
        Control::PopDownload,
        Control::WavyBar,
        Control::PopEvent,
        Control::PopRain,
        Control::PopLimits,
        Control::AgentGlow,
        Control::PasteClick,
        Control::Hotkey,
        Control::HotkeyCombo,
        Control::EscCloses,
        Control::HotkeySearch,
        Control::LauncherFiles,
        Control::ChatFolder,
        Control::PluginsFolder,
        Control::RebuildIndex,
        Control::ClearRecents,
        Control::AllMonitors,
        Control::Monitor,
        Control::ClearHistory,
        Control::City,
        Control::CitySave,
        Control::CityCancel,
        Control::Startup,
        Control::HideFullscreen,
        Control::AutoHide,
        Control::ChooseApps,
        Control::ChooseFolders,
        Control::Quit,
        Control::Save,
        Control::Reset,
        Control::Minimize,
        Control::Close,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(0)
    }

    /// How much the control scales when pressed (nothing on hover).
    fn swell(self) -> (f32, f32) {
        match self {
            Control::NotchW | Control::NotchH | Control::OpenW | Control::PillW | Control::PillH | Control::Margin | Control::Corner | Control::Bounce | Control::Wave | Control::Hue | Control::MascotSize | Control::MascotHue | Control::Speed | Control::NoticeSecs | Control::NoticeStack | Control::NoticePulse | Control::ClearPrivate | Control::QuietFrom | Control::QuietUntil => (0.0, 0.0),
            // A hair above rest: not a size change, a level the drawing reads as how much the pointer is on it.
            _ => (0.001, -0.03),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Widget {
    Toggle(Control),
    Segmented(Control, &'static str, Control, &'static str),
    Button(Control, &'static str),
    /// A slider with its value written beside it.
    Slider(Control),
    /// The colour theme swatches.
    Swatches,
}

pub struct Row {
    pub label: &'static str,
    pub widget: Widget,
    pub rect: Rect,
    pub widget_rect: Rect,
}

pub struct Group {
    pub title: &'static str,
    pub heading: Rect,
    pub card: Rect,
    pub rows: Vec<Row>,
}

pub struct Layout {
    /// The page tabs, one under the other in the rail at the left.
    pub tabs: [Rect; Tab::ALL.len()],
    pub groups: Vec<Group>,
    /// The row that holds the city, which turns into a text field while it is edited.
    pub city_row: Rect,
    pub quit: Rect,
    pub save: Rect,
    pub reset: Rect,
    /// Where the closed island is shown, under the page.
    pub preview: Rect,
    pub minimize: Rect,
    pub close: Rect,
    pub height: f32,
}

type RowSpec = (&'static str, Widget);
type GroupSpec = (&'static str, &'static [RowSpec]);
/// Groups side by side: each column is a stack of groups, and a band is a row of columns.
type Band = &'static [&'static [GroupSpec]];

const LOOK: &[Band] = &[
    &[&[("Colours", &[("", Widget::Swatches), ("Custom hue", Widget::Slider(Control::Hue))])]],
    &[
        &[
            (
                "Shape",
                &[("Style", Widget::Segmented(Control::Notch, "Notch", Control::Pill, "Pill")), ("Roundness", Widget::Slider(Control::Corner)), ("Bounciness", Widget::Slider(Control::Bounce))],
            ),
            ("Open island", &[("Width", Widget::Slider(Control::OpenW))]),
        ],
        &[
            ("Notch", &[("Width", Widget::Slider(Control::NotchW)), ("Height", Widget::Slider(Control::NotchH))]),
            ("Pill", &[("Width", Widget::Slider(Control::PillW)), ("Height", Widget::Slider(Control::PillH)), ("Gap above", Widget::Slider(Control::Margin))]),
        ],
    ],
];

const DISPLAY: &[Band] = &[&[
    &[(
        "Time and date",
        &[("24-hour clock", Widget::Toggle(Control::Hour24)), ("Show the date", Widget::Toggle(Control::ShowDate)), ("Time in the accent colour", Widget::Toggle(Control::AccentTime))],
    )],
    &[("Motion", &[("Speed", Widget::Slider(Control::Speed))])],
]];

const BEHAVIOR: &[Band] = &[&[
    &[
        (
            "Closed island",
            &[("Weather when closed", Widget::Toggle(Control::Flanks)), ("Music when closed", Widget::Toggle(Control::Music)), ("Music waves", Widget::Slider(Control::Wave))],
        ),
        ("Windows", &[("Start with Windows", Widget::Toggle(Control::Startup))]),
        (
            "Hotkeys",
            &[("Open or fold anywhere", Widget::Toggle(Control::Hotkey)), ("Keys", Widget::Button(Control::HotkeyCombo, "Change")), ("Esc folds the island", Widget::Toggle(Control::EscCloses)), ("Hotkey starts search", Widget::Toggle(Control::HotkeySearch))],
        ),
    ],
    &[(
        "Visibility",
        &[
            ("Hide until hovered", Widget::Toggle(Control::AutoHide)),
            ("Hide over full-screen apps", Widget::Toggle(Control::HideFullscreen)),
            ("Hide behind these apps", Widget::Button(Control::ChooseApps, "Choose")),
            ("Screen", Widget::Button(Control::Monitor, "Change")),
            ("Show on every screen", Widget::Toggle(Control::AllMonitors)),
        ],
    ),
    ("Quiet time", &[("Hold chips and sounds", Widget::Toggle(Control::QuietOn)), ("From", Widget::Slider(Control::QuietFrom)), ("Until", Widget::Slider(Control::QuietUntil))])],
]];

const POPUPS: &[Band] = &[&[
    &[(
        "Show a pop-up for",
        &[
            ("Volume", Widget::Toggle(Control::PopVolume)),
            ("Copied", Widget::Toggle(Control::PopCopy)),
            ("Caps Lock", Widget::Toggle(Control::PopCaps)),
            ("Mic and camera", Widget::Toggle(Control::PopPrivacy)),
            ("Insert key", Widget::Toggle(Control::PopInsert)),
            ("Windows notifications", Widget::Toggle(Control::PopNotify)),
            ("Next calendar event", Widget::Toggle(Control::PopEvent)),
            ("Rain coming", Widget::Toggle(Control::PopRain)),
        ],
    )],
    &[(
        "Downloads",
        &[("Show downloads", Widget::Toggle(Control::PopDownload)), ("Watched folders", Widget::Button(Control::ChooseFolders, "Choose")), ("Wavy download bar", Widget::Toggle(Control::WavyBar))],
    ),
    ("Notifications", &[("Stays for", Widget::Slider(Control::NoticeSecs)), ("Stack shows", Widget::Slider(Control::NoticeStack)), ("Pulse", Widget::Slider(Control::NoticePulse)), ("Sound", Widget::Button(Control::NoticeSound, "Choose")), ("Rules", Widget::Button(Control::NoticeRules, "Edit"))])],
]];

const WIDGETS: &[Band] = &[&[
    &[
        (
            "Weather",
            &[("Temperature", Widget::Segmented(Control::Celsius, "\u{b0}C", Control::Fahrenheit, "\u{b0}F")), ("City", Widget::Button(Control::City, "Change"))],
        ),
        ("Clipboard", &[("Keep history", Widget::Toggle(Control::Clipboard)), ("Paste when clicked", Widget::Toggle(Control::PasteClick)), ("Saved copies", Widget::Button(Control::ClearHistory, "Clear")), ("Wipe passwords", Widget::Slider(Control::ClearPrivate))]),
    ],
    &[(
        "Google Calendar",
        &[("Link", Widget::Button(Control::CalendarPaste, "Paste link")), ("Remove link", Widget::Button(Control::CalendarClear, "Remove"))],
    ),
    (
        "Launcher",
        &[("Search files", Widget::Toggle(Control::LauncherFiles)), ("File index", Widget::Button(Control::RebuildIndex, "Rebuild")), ("Recent launches", Widget::Button(Control::ClearRecents, "Clear"))],
    ),
    ("Chats", &[("Chat folder", Widget::Button(Control::ChatFolder, "Choose")), ("Plugins", Widget::Button(Control::PluginsFolder, "Open folder"))])],
]];

const AGENTS: &[Band] = &[&[&[
    ("Closed island", &[("Wave when an agent works", Widget::Toggle(Control::AgentGlow))]),
    ("Claude plan limits", &[("Fetch limits from Anthropic", Widget::Toggle(Control::ClaudeLimits)), ("Alert near a limit", Widget::Toggle(Control::PopLimits))]),
    (
        "Watch these tools",
        &[
            ("Claude Code", Widget::Toggle(Control::AgentClaude)),
            ("OpenCode", Widget::Toggle(Control::AgentOpenCode)),
            ("Codex", Widget::Toggle(Control::AgentCodex)),
            ("Antigravity", Widget::Toggle(Control::AgentAntigravity)),
        ],
    ),
]]];

const MASCOT: &[Band] = &[&[
    &[
        (
            "Eyes",
            &[
                ("Show the mascot", Widget::Toggle(Control::MascotOn)),
                ("Size", Widget::Slider(Control::MascotSize)),
                ("Corners", Widget::Segmented(Control::MascotSoft, "Soft", Control::MascotSquare, "Square")),
                ("Style", Widget::Button(Control::MascotEyes, "Change")),
                ("Accessory", Widget::Button(Control::MascotAccessory, "Change")),
                ("Energy", Widget::Button(Control::MascotEnergy, "Change")),
                ("Try a look", Widget::Button(Control::MascotTry, "Next")),
            ],
        ),
        ("Colour", &[("Follow the accent", Widget::Toggle(Control::MascotFollow)), ("Hue", Widget::Slider(Control::MascotHue))]),
    ],
    &[(
        "Reacts to",
        &[
            ("Notifications", Widget::Toggle(Control::MascotReact0)),
            ("Finishing things", Widget::Toggle(Control::MascotReact1)),
            ("Low battery", Widget::Toggle(Control::MascotReact2)),
            ("Heavy CPU", Widget::Toggle(Control::MascotReact3)),
            ("Focus", Widget::Toggle(Control::MascotReact4)),
            ("Music", Widget::Toggle(Control::MascotReact5)),
            ("Idle and night", Widget::Toggle(Control::MascotReact6)),
            ("Camera and mic", Widget::Toggle(Control::MascotReact7)),
        ],
    )],
]];

const ABOUT: &[Band] = &[&[&[
    (
        "Updates",
        &[("Check when Lumi starts", Widget::Toggle(Control::CheckUpdates)), ("Check for updates", Widget::Button(Control::CheckNow, "Check")), ("Install the update", Widget::Button(Control::InstallUpdate, "Update"))],
    ),
    ("About", &[("Release notes", Widget::Button(Control::ReleaseNotes, "Open"))]),
    ("Support", &[("Support Lumi on Patreon", Widget::Button(Control::Support, "Support"))]),
]]];

fn bands_of(tab: Tab) -> &'static [Band] {
    match tab {
        Tab::Look => LOOK,
        Tab::Display => DISPLAY,
        Tab::Behavior => BEHAVIOR,
        Tab::Popups => POPUPS,
        Tab::Widgets => WIDGETS,
        Tab::Agents => AGENTS,
        Tab::Mascot => MASCOT,
        Tab::About => ABOUT,
    }
}

impl Row {
    /// The part of a slider row that follows the pointer; the value is written to its right.
    pub fn slider_track(&self) -> Rect {
        Rect { w: 88.0, ..self.widget_rect }
    }

    /// Swatch `i` of a `Swatches` row.
    pub fn swatch(&self, i: usize) -> Rect {
        let r = self.widget_rect;
        let step = (r.w - 24.0) / 8.0;
        Rect { x: r.x + step * i as f32, y: r.y, w: 24.0, h: 24.0 }
    }
}

/// How tall a group is, with the room under it.
fn group_height(rows: usize) -> f32 {
    HEAD_H + rows as f32 * ROW_H + 2.0 * PAD + GAP
}

/// How tall the bands of a tab are in all, from the title bar down: each band is as tall as its tallest column.
fn content_height(tab: Tab) -> f32 {
    bands_of(tab).iter().map(|band| band.iter().map(|column| column.iter().map(|(_, rows)| group_height(rows.len())).sum::<f32>()).fold(0.0, f32::max)).sum()
}

impl Layout {
    pub fn new() -> Self {
        Self::for_tab(Tab::Look)
    }

    /// The height of the window: it fits the tallest tab and the rail, so changing tab never resizes it.
    pub fn window_height() -> f32 {
        let tallest = Tab::ALL.into_iter().map(content_height).fold(0.0, f32::max);
        let rail = TABS_TOP + Tab::ALL.len() as f32 * (TAB_H + TAB_GAP) + 3.0 * QUIT_H + 2.0 * BTN_GAP + 2.0 * MARGIN;
        (TITLE_H + tallest + PREVIEW_GAP + PREVIEW_H + MARGIN).max(rail)
    }

    pub fn for_tab(tab: Tab) -> Self {
        let height = Self::window_height();
        let (left, inner) = (RAIL_W + MARGIN, W - RAIL_W - 2.0 * MARGIN);
        let mut y = TITLE_H;
        let mut groups = Vec::new();
        for band in bands_of(tab) {
            let columns = band.len() as f32;
            let width = (inner - COL_GAP * (columns - 1.0)) / columns;
            let mut tallest: f32 = 0.0;
            for (c, column) in band.iter().enumerate() {
                let x = left + c as f32 * (width + COL_GAP);
                let mut at = y;
                for &(title, rows) in column.iter() {
                    let heading = Rect { x, y: at, w: width, h: HEAD_H };
                    let card = Rect { x, y: at + HEAD_H, w: width, h: rows.len() as f32 * ROW_H + 2.0 * PAD };
                    let rows = rows
                        .iter()
                        .enumerate()
                        .map(|(i, &(label, widget))| {
                            let rect = Rect { x: card.x, y: card.y + PAD + i as f32 * ROW_H, w: card.w, h: ROW_H };
                            let (w, h) = match widget {
                                Widget::Toggle(_) => (36.0, 20.0),
                                Widget::Segmented(..) => (128.0, 28.0),
                                Widget::Button(..) => (80.0, 28.0),
                                Widget::Slider(_) => (136.0, 24.0),
                                Widget::Swatches => (252.0, 24.0),
                            };
                            let widget_rect = Rect { x: rect.x + rect.w - ROW_INSET - w, y: rect.y + (ROW_H - h) / 2.0, w, h };
                            Row { label, widget, rect, widget_rect }
                        })
                        .collect();
                    at = card.y + card.h + GAP;
                    groups.push(Group { title, heading, card, rows });
                }
                tallest = tallest.max(at - y);
            }
            y += tallest;
        }
        let city_row = groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| matches!(r.widget, Widget::Button(Control::City, _)))
            .map_or(Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, |r| r.rect);
        let quit = Rect { x: 12.0, y: height - MARGIN - QUIT_H, w: RAIL_W - 24.0, h: QUIT_H };
        let reset = Rect { y: quit.y - BTN_GAP - QUIT_H, ..quit };
        let save = Rect { y: reset.y - BTN_GAP - QUIT_H, ..quit };
        let button = |from_right: f32| Rect { x: W - 12.0 - from_right, y: 12.0, w: 32.0, h: 32.0 };
        let tabs = std::array::from_fn(|i| Rect { x: 12.0, y: TABS_TOP + i as f32 * (TAB_H + TAB_GAP), w: RAIL_W - 24.0, h: TAB_H });
        let preview = Rect { x: left, y: height - MARGIN - PREVIEW_H, w: inner, h: PREVIEW_H };
        Self { tabs, groups, city_row, quit, save, reset, preview, minimize: button(68.0), close: button(32.0), height }
    }

    /// The value a slider takes for a pointer at `x` (DIPs): clamped to its ends.
    pub fn slider_value(&self, control: Control, x: f32) -> Option<u16> {
        let spec = control.slider()?;
        let row = self.groups.iter().flat_map(|g| &g.rows).find(|r| matches!(r.widget, Widget::Slider(c) if c == control))?;
        let track = row.slider_track();
        let t = ((x - track.x) / track.w).clamp(0.0, 1.0);
        Some((spec.min as f32 + t * (spec.max - spec.min) as f32).round() as u16)
    }

    /// The text field, accept and cancel buttons that replace the city row while it is edited.
    pub fn city_edit(&self) -> (Rect, Rect, Rect) {
        let r = self.city_row;
        let button = |x: f32| Rect { x, y: r.y + 4.0, w: 28.0, h: 28.0 };
        let cancel = button(r.x + r.w - 12.0 - 28.0);
        let save = button(cancel.x - 4.0 - 28.0);
        let left = r.x + 12.0;
        (Rect { x: left, y: r.y + 4.0, w: save.x - 8.0 - left, h: 28.0 }, save, cancel)
    }

    /// The control under a point, in DIPs from the window's top left. While the city is edited its
    /// row holds the field and its two buttons instead of the Change button.
    pub fn hit(&self, x: f32, y: f32, editing: bool) -> Option<Control> {
        if self.close.contains(x, y) {
            return Some(Control::Close);
        }
        if self.minimize.contains(x, y) {
            return Some(Control::Minimize);
        }
        if self.quit.contains(x, y) {
            return Some(Control::Quit);
        }
        if self.save.contains(x, y) {
            return Some(Control::Save);
        }
        if self.reset.contains(x, y) {
            return Some(Control::Reset);
        }
        if let Some(i) = self.tabs.iter().position(|t| t.contains(x, y)) {
            return Some(Tab::ALL[i].control());
        }
        if editing && self.city_row.contains(x, y) {
            let (_, save, cancel) = self.city_edit();
            return if save.contains(x, y) {
                Some(Control::CitySave)
            } else if cancel.contains(x, y) {
                Some(Control::CityCancel)
            } else {
                None
            };
        }
        for row in self.groups.iter().flat_map(|g| &g.rows) {
            match row.widget {
                // The whole row is the switch.
                Widget::Toggle(control) if row.rect.contains(x, y) => return Some(control),
                Widget::Segmented(left, _, right, _) if row.widget_rect.contains(x, y) => {
                    return Some(if x < row.widget_rect.x + row.widget_rect.w / 2.0 { left } else { right });
                }
                Widget::Button(control, _) if row.widget_rect.contains(x, y) => return Some(control),
                Widget::Slider(control) if row.widget_rect.contains(x, y) => return Some(control),
                Widget::Swatches => {
                    if let Some(i) = (0..Control::THEMES.len()).find(|&i| row.swatch(i).contains(x, y)) {
                        return Some(Control::THEMES[i]);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The window can be dragged by its title bar, except over its two buttons.
    pub fn drags(&self, x: f32, y: f32) -> bool {
        (0.0..TITLE_H).contains(&y) && (0.0..W).contains(&x) && self.hit(x, y, false).is_none()
    }

    /// The rectangle a control is drawn in (a segment is half of its control).
    pub fn rect_of(&self, control: Control) -> Option<Rect> {
        match control {
            Control::Quit => return Some(self.quit),
            Control::Save => return Some(self.save),
            Control::Reset => return Some(self.reset),
            Control::Minimize => return Some(self.minimize),
            Control::Close => return Some(self.close),
            Control::CitySave => return Some(self.city_edit().1),
            Control::CityCancel => return Some(self.city_edit().2),
            _ => {}
        }
        if let Some(tab) = control.tab() {
            return Some(self.tabs[tab.index()]);
        }
        self.groups.iter().flat_map(|g| &g.rows).find_map(|row| match row.widget {
            Widget::Toggle(c) | Widget::Button(c, _) if c == control => Some(row.widget_rect),
            Widget::Slider(c) if c == control => Some(row.slider_track()),
            Widget::Swatches if control.theme_index().is_some() => control.theme_index().map(|i| row.swatch(i)),
            Widget::Segmented(l, _, r, _) if l == control || r == control => {
                let half = row.widget_rect.w / 2.0;
                let x = row.widget_rect.x + if l == control { 0.0 } else { half };
                Some(Rect { x, w: half, ..row.widget_rect })
            }
            _ => None,
        })
    }
}

/// What the window draws.
#[derive(Clone, Debug)]
pub struct View {
    pub tab: Tab,
    /// The settings being edited; they only take effect when saved.
    pub settings: Settings,
    /// The settings as they are saved and in force.
    pub saved: Settings,
    pub startup: bool,
    pub city: Option<String>,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    /// The city being typed, while the city row is a text field.
    pub edit: Option<TextEdit>,
    /// Whether the caret is in the visible half of its blink.
    pub caret_on: bool,
}

impl View {
    /// Whether there is something to save.
    pub fn dirty(&self) -> bool {
        self.settings != self.saved
    }

    /// A slider's current value.
    pub fn value_of(&self, control: Control) -> u16 {
        let s = &self.settings;
        match control {
            Control::NotchW => s.notch_w,
            Control::NotchH => s.notch_h,
            Control::OpenW => s.open_w,
            Control::PillW => s.pill_w,
            Control::PillH => s.pill_h,
            Control::Margin => s.pill_margin,
            Control::Corner => s.corner,
            Control::Bounce => s.bounce,
            Control::Wave => s.wave,
            Control::Hue => s.hue,
            Control::Speed => s.speed,
            Control::NoticeSecs => s.notice_secs,
            Control::NoticeStack => s.notice_stack,
            Control::NoticePulse => s.notice_pulse,
            Control::ClearPrivate => s.clear_private,
            Control::QuietFrom => s.quiet_from,
            Control::QuietUntil => s.quiet_until,
            Control::MascotSize => u16::from(crate::mascot::Config::unpack(s.mascot).size),
            Control::MascotHue => crate::mascot::Config::unpack(s.mascot).hue.unwrap_or(0),
            _ => 0,
        }
    }

    pub fn is_on(&self, control: Control) -> bool {
        let s = &self.settings;
        match control {
            Control::MascotOn => crate::mascot::Config::unpack(s.mascot).on,
            Control::MascotFollow => crate::mascot::Config::unpack(s.mascot).hue.is_none(),
            Control::MascotSoft => crate::mascot::Config::unpack(s.mascot).shape == 0,
            Control::MascotSquare => crate::mascot::Config::unpack(s.mascot).shape == 1,
            c if Control::REACTS.contains(&c) => crate::mascot::Config::unpack(s.mascot).reacts(Control::REACTS.iter().position(|r| *r == c).unwrap_or(0)),
            Control::Notch => s.style == Style::Notch,
            Control::Pill => s.style == Style::Pill,
            Control::Celsius => !s.fahrenheit,
            Control::Fahrenheit => s.fahrenheit,
            Control::Flanks => s.flanks,
            Control::Hour24 => s.hour24,
            Control::ShowDate => s.show_date,
            Control::AccentTime => s.accent_time,
            Control::Music => s.music,
            Control::Clipboard => s.clipboard,
            Control::Startup => self.startup,
            Control::HideFullscreen => s.hide_fullscreen,
            Control::AutoHide => s.autohide,
            Control::PopVolume => s.pop_volume,
            Control::PopCopy => s.pop_copy,
            Control::PopCaps => s.pop_caps,
            Control::PopPrivacy => s.pop_privacy,
            Control::PopInsert => s.pop_insert,
            Control::PopNotify => s.pop_notify,
            Control::PopDownload => s.pop_download,
            Control::WavyBar => s.wavy_download,
            Control::PopEvent => s.pop_event,
            Control::PopRain => s.pop_rain,
            Control::PopLimits => s.pop_limits,
            Control::AgentGlow => s.agent_glow,
            Control::PasteClick => s.paste_click,
            Control::Hotkey => s.hotkey,
            Control::EscCloses => s.esc_closes,
            Control::HotkeySearch => s.hotkey_search,
            Control::QuietOn => s.quiet_on,
            Control::LauncherFiles => s.launcher_files,
            Control::CheckUpdates => s.check_updates,
            Control::AllMonitors => s.all_monitors,
            Control::AgentClaude => s.agent_claude,
            Control::AgentOpenCode => s.agent_opencode,
            Control::AgentCodex => s.agent_codex,
            Control::AgentAntigravity => s.agent_antigravity,
            Control::ClaudeLimits => s.claude_limits,
            c if c.tab().is_some() => c.tab() == Some(self.tab),
            c if c.theme_index().is_some() => c.theme_index() == Some(s.theme as usize),
            _ => false,
        }
    }
}

/// The springs behind the window: switches, the sliding highlight of each segmented control, and
/// the press on every control. All are critically damped, so nothing overshoots.
pub struct Motion {
    toggles: [Spring; TOGGLES.len()],
    pub style: Spring,
    pub unit: Spring,
    /// Which tab the highlight is on, from 0 at the top of the rail.
    pub tab: Spring,
    swells: [Spring; Control::ALL.len()],
}

const TOGGLES: [Control; 46] = [
    Control::MascotOn,
    Control::MascotFollow,
    Control::MascotSoft,
    Control::MascotSquare,
    Control::MascotReact0,
    Control::MascotReact1,
    Control::MascotReact2,
    Control::MascotReact3,
    Control::MascotReact4,
    Control::MascotReact5,
    Control::MascotReact6,
    Control::MascotReact7,
    Control::QuietOn,
    Control::LauncherFiles,
    Control::HotkeySearch,
    Control::Hour24,
    Control::ShowDate,
    Control::AccentTime,
    Control::AgentGlow,
    Control::CheckUpdates,
    Control::EscCloses,
    Control::AllMonitors,
    Control::PopEvent,
    Control::PopRain,
    Control::PopLimits,
    Control::PasteClick,
    Control::Hotkey,
    Control::WavyBar,
    Control::PopDownload,
    Control::AutoHide,
    Control::PopNotify,
    Control::ClaudeLimits,
    Control::AgentClaude,
    Control::AgentOpenCode,
    Control::AgentCodex,
    Control::AgentAntigravity,
    Control::PopInsert,
    Control::HideFullscreen,
    Control::Flanks,
    Control::Music,
    Control::Clipboard,
    Control::Startup,
    Control::PopVolume,
    Control::PopCopy,
    Control::PopCaps,
    Control::PopPrivacy,
];

fn spring(value: f32, stiffness: f32, damping: f32) -> Spring {
    Spring::new(value, stiffness, damping).with_epsilon(0.002, 0.05)
}

impl Motion {
    /// Starts settled on `view`, so opening the window does not play an animation.
    pub fn new(view: &View) -> Self {
        let mut m = Self {
            toggles: std::array::from_fn(|_| spring(0.0, 420.0, 42.0)),
            style: spring(0.0, 420.0, 42.0),
            unit: spring(0.0, 420.0, 42.0),
            tab: spring(0.0, 420.0, 42.0),
            swells: std::array::from_fn(|_| Spring::new(0.0, 600.0, 50.0).with_epsilon(0.0002, 0.01)),
        };
        m.aim(view);
        for s in m.springs() {
            s.snap();
        }
        m
    }

    /// Points every spring at where it belongs for `view`.
    pub fn aim(&mut self, view: &View) {
        for (spring, control) in self.toggles.iter_mut().zip(TOGGLES) {
            spring.target = if view.is_on(control) { 1.0 } else { 0.0 };
        }
        self.style.target = if view.is_on(Control::Pill) { 1.0 } else { 0.0 };
        self.unit.target = if view.is_on(Control::Fahrenheit) { 1.0 } else { 0.0 };
        self.tab.target = view.tab.index() as f32;
        for control in Control::ALL {
            let (hover, press) = control.swell();
            self.swells[control.index()].target = if view.pressed == Some(control) {
                press
            } else if view.hover == Some(control) {
                hover
            } else {
                0.0
            };
        }
    }

    /// 0 off, 1 on, for one of the four switches.
    pub fn toggle(&self, control: Control) -> f32 {
        TOGGLES.iter().position(|&c| c == control).map_or(0.0, |i| self.toggles[i].value.clamp(0.0, 1.0))
    }

    /// The size factor of a control: 1.0 at rest.
    pub fn scale(&self, control: Control) -> f32 {
        1.0 + self.swells[control.index()].value
    }

    /// How much the pointer is on `control`, from 0 to 1, easing in and out (pressing keeps it at 1).
    pub fn level(&self, control: Control) -> f32 {
        (self.swells[control.index()].value.abs() / 0.001).clamp(0.0, 1.0)
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.toggles.iter_mut().chain([&mut self.style, &mut self.unit, &mut self.tab]).chain(self.swells.iter_mut())
    }

    pub fn step(&mut self, dt: f32) {
        for s in self.springs() {
            s.step(dt);
            if s.at_rest() {
                s.snap();
            }
        }
    }

    pub fn animating(&self) -> bool {
        !(self.toggles.iter().all(Spring::at_rest)
            && self.style.at_rest()
            && self.unit.at_rest()
            && self.tab.at_rest()
            && self.swells.iter().all(Spring::at_rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View { tab: Tab::Look, settings: Settings::default(), saved: Settings::default(), startup: false, city: None, hover: None, pressed: None, edit: None, caret_on: true }
    }

    /// The layout of whichever tab draws `control`.
    fn layout_with(control: Control) -> Layout {
        // The city's field and buttons belong to the Widgets page.
        if matches!(control, Control::CitySave | Control::CityCancel) {
            return Layout::for_tab(Tab::Widgets);
        }
        Tab::ALL
            .into_iter()
            .map(Layout::for_tab)
            .find(|l| l.rect_of(control).is_some())
            .unwrap_or_else(|| panic!("{control:?} is on no tab"))
    }

    #[test]
    fn every_switch_has_a_spring_to_draw_from() {
        let motion = Motion::new(&view());
        for control in TOGGLES {
            assert!((0.0..=1.0).contains(&motion.toggle(control)), "{control:?}");
        }
    }

    #[test]
    fn every_control_is_found_where_it_is_drawn() {
        for control in Control::ALL {
            let layout = layout_with(control);
            let rect = layout.rect_of(control).unwrap();
            let (x, y) = rect.centre();
            let editing = matches!(control, Control::CitySave | Control::CityCancel);
            assert_eq!(layout.hit(x, y, editing), Some(control), "{control:?} at {x},{y}");
            if editing {
                assert_eq!(layout.hit(x, y, false), Some(Control::City), "{control:?} sits where the Change button is");
            }
        }
    }

    #[test]
    fn the_window_is_one_height_for_every_tab_and_fits_a_laptop() {
        let height = Layout::window_height();
        for tab in Tab::ALL {
            assert_eq!(Layout::for_tab(tab).height, height);
        }
        // 1080p at 150 % leaves about 670 DIPs below the taskbar.
        assert!(height < 660.0, "{height}");
    }

    #[test]
    fn sliders_follow_the_pointer_and_stop_at_their_ends() {
        let layout = layout_with(Control::NotchW);
        let track = layout.rect_of(Control::NotchW).unwrap();
        let spec = Control::NotchW.slider().unwrap();
        assert_eq!(layout.slider_value(Control::NotchW, track.x - 50.0), Some(spec.min));
        assert_eq!(layout.slider_value(Control::NotchW, track.x + track.w + 50.0), Some(spec.max));
        let middle = layout.slider_value(Control::NotchW, track.x + track.w / 2.0).unwrap();
        assert!(middle > spec.min + 40 && middle < spec.max - 40);
        assert_eq!(layout.slider_value(Control::City, 10.0), None);
    }

    #[test]
    fn the_swatches_pick_the_theme_and_the_tabs_the_page() {
        let look = Layout::for_tab(Tab::Look);
        for (i, control) in Control::THEMES.into_iter().enumerate() {
            let (x, y) = look.rect_of(control).unwrap().centre();
            assert_eq!(look.hit(x, y, false), Some(control));
            assert_eq!(control.theme_index(), Some(i));
        }
        let (x, y) = look.tabs[Tab::Agents.index()].centre();
        assert_eq!(look.hit(x, y, false), Some(Control::TabAgents));
        assert_eq!(Control::TabPopups.tab(), Some(Tab::Popups));
    }

    #[test]
    fn everything_fits_inside_the_window() {
        for control in Control::ALL {
            let layout = layout_with(control);
            let r = layout.rect_of(control).unwrap();
            assert!(r.x >= 0.0 && r.x + r.w <= W && r.y >= 0.0 && r.y + r.h <= layout.height, "{control:?} {r:?}");
        }
        for tab in Tab::ALL {
            let layout = Layout::for_tab(tab);
            for group in &layout.groups {
                assert!(group.card.y + group.card.h <= layout.height, "{tab:?} {}", group.title);
                for row in &group.rows {
                    if !row.label.is_empty() {
                        assert!(row.widget_rect.x > row.rect.x + 90.0, "{} leaves room for its label", row.label);
                    }
                }
            }
            // The rail holds every tab and the quit button, apart.
            assert!(layout.tabs.iter().all(|t| t.y + t.h < layout.save.y) && layout.save.y + layout.save.h < layout.reset.y && layout.reset.y + layout.reset.h < layout.quit.y && layout.quit.y + layout.quit.h <= layout.height);
        }
    }

    #[test]
    fn a_whole_toggle_row_switches_but_a_button_row_only_its_button() {
        let flanks = Layout::for_tab(Tab::Behavior).groups[0].rows[0].rect;
        let layout = Layout::for_tab(Tab::Behavior);
        assert_eq!(layout.hit(flanks.x + 8.0, flanks.y + 20.0, false), Some(Control::Flanks));
        let layout = Layout::for_tab(Tab::Widgets);
        let city = &layout.groups[0].rows[1];
        assert_eq!(layout.hit(city.rect.x + 8.0, city.rect.y + 20.0, false), None);
        assert_eq!(layout.hit(city.widget_rect.x + 5.0, city.widget_rect.y + 5.0, false), Some(Control::City));
    }

    #[test]
    fn while_the_city_is_edited_its_row_holds_a_field_and_two_buttons() {
        let layout = Layout::for_tab(Tab::Widgets);
        let (field, save, cancel) = layout.city_edit();
        let row = layout.city_row;
        assert!(field.x >= row.x && save.x > field.x + field.w && cancel.x > save.x + save.w);
        assert!(cancel.x + cancel.w <= row.x + row.w && field.w > 150.0);
        let button = layout.groups[0].rows[1].widget_rect;
        let (bx, by) = button.centre();
        assert_ne!(layout.hit(bx, by, true), Some(Control::City), "the Change button is gone");
        let (fx, fy) = field.centre();
        assert_eq!(layout.hit(fx, fy, true), None, "the field is not a button");
    }

    #[test]
    fn segments_are_halves() {
        let layout = Layout::new();
        let row = &layout.groups[1].rows[0];
        let (r, y) = (row.widget_rect, row.widget_rect.y + 10.0);
        assert_eq!(layout.hit(r.x + 3.0, y, false), Some(Control::Notch));
        assert_eq!(layout.hit(r.x + r.w - 3.0, y, false), Some(Control::Pill));
    }

    #[test]
    fn only_the_empty_title_bar_drags() {
        let layout = Layout::new();
        assert!(layout.drags(100.0, 20.0));
        assert!(!layout.drags(layout.close.x + 5.0, layout.close.y + 5.0));
        assert!(!layout.drags(layout.minimize.x + 5.0, layout.minimize.y + 5.0));
        assert!(!layout.drags(100.0, TITLE_H + 5.0));
    }

    #[test]
    fn switches_and_segments_follow_the_settings() {
        let mut v = view();
        v.settings.music = false;
        v.settings.style = Style::Pill;
        let mut m = Motion::new(&v);
        assert_eq!(m.toggle(Control::Flanks), 1.0);
        assert_eq!(m.toggle(Control::Music), 0.0);
        assert_eq!(m.style.value, 1.0);
        assert!(!m.animating(), "opening does not animate");

        v.settings.music = true;
        v.settings.fahrenheit = true;
        m.aim(&v);
        assert!(m.animating());
        for _ in 0..240 {
            m.step(1.0 / 120.0);
        }
        assert!(!m.animating());
        assert_eq!(m.toggle(Control::Music), 1.0);
        assert_eq!(m.unit.value, 1.0);
    }

    #[test]
    fn controls_only_shrink_a_little_when_pressed() {
        let mut v = view();
        let mut m = Motion::new(&v);
        v.hover = Some(Control::Quit);
        m.aim(&v);
        for _ in 0..240 {
            m.step(1.0 / 120.0);
        }
        assert!((m.scale(Control::Quit) - 1.001).abs() < 0.0003, "no swell on hover, only a level: {}", m.scale(Control::Quit));
        assert!((m.level(Control::Quit) - 1.0).abs() < 0.3 && m.level(Control::City) == 0.0);
        v.pressed = Some(Control::Quit);
        m.aim(&v);
        for _ in 0..240 {
            m.step(1.0 / 120.0);
        }
        let pressed = m.scale(Control::Quit);
        assert!((0.96..0.98).contains(&pressed), "{pressed}");
    }

    #[test]
    fn nothing_overshoots() {
        let mut v = view();
        let mut m = Motion::new(&v);
        v.settings.music = true;
        v.tab = Tab::About;
        v.pressed = Some(Control::Quit);
        m.aim(&v);
        let (mut top, mut low) = (0.0f32, 1.0f32);
        for _ in 0..480 {
            m.step(1.0 / 240.0);
            top = top.max(m.tab.value).max(m.toggle(Control::Music));
            low = low.min(m.scale(Control::Quit));
        }
        assert!(top <= 7.0 + 1e-3, "{top}");
        assert!(low >= 0.97 - 1e-3, "{low}");
    }
}
