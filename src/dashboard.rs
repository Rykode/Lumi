/// A card of the open notch's dashboard. `x` is measured from the notch's centre, `y` from its top.
#[derive(Clone, Copy)]
#[derive(Debug)]
pub struct Card {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The strip along the top of the open notch that holds the page buttons.
pub const BAR: f32 = 42.0;
/// Space from the edge of the open body to everything in it, and between neighbours.
pub const EDGE: f32 = 12.0;
pub const GAP: f32 = 8.0;

/// The search row at the top of the dashboard, and how far it pushes everything under it down.
pub const SEARCH_H: f32 = 34.0;
pub const SEARCH_SHIFT: f32 = SEARCH_H + GAP;
/// A pinned app's icon, the space between two, and the most that are shown.
pub const PINNED_SIZE: f32 = 28.0;
const PINNED_STEP: f32 = PINNED_SIZE + 4.0;
pub const MAX_PINNED: usize = 6;
/// The result rows that replace the cards while something is searched for.
pub const LAUNCH_ROWS: usize = 6;

/// The width of the open body, which the user can change, and what is laid out inside it.
pub const DEFAULT_OPEN_W: f32 = 600.0;
pub const OPEN_W_RANGE: (f32, f32) = (560.0, 650.0);
// Per thread: everything that lays the island out runs on the interface thread, and tests stay apart.
thread_local! {
    /// Whether the plugins' tab is in the strip.
    static PLUGIN_TAB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static OPEN_W: std::cell::Cell<f32> = const { std::cell::Cell::new(DEFAULT_OPEN_W) };
}

/// Shows or hides the plugins' tab.
pub fn set_plugin_tab(on: bool) {
    PLUGIN_TAB.set(on);
}

/// Sets the width of the open body (held to its range).
pub fn set_open_width(w: f32) {
    OPEN_W.set(w.clamp(OPEN_W_RANGE.0, OPEN_W_RANGE.1));
}

/// The width of the open body.
pub fn open_width() -> f32 {
    OPEN_W.get()
}

/// Half the width of what is laid out inside the open body: 248 at the default width.
pub fn half() -> f32 {
    (open_width() - 2.0 * EDGE) / 2.0
}

/// How much wider than the default the cards of the top row are.
fn stretch() -> f32 {
    (2.0 * half() - 2.0 * GAP) / 480.0
}

pub fn clock() -> Card {
    Card { x: -half(), y: 14.0 + BAR + SEARCH_SHIFT, w: 200.0 * stretch(), h: 140.0 }
}
pub fn weather() -> Card {
    Card { x: -half() + clock().w + GAP, y: 14.0 + BAR + SEARCH_SHIFT, w: 152.0 * stretch(), h: 140.0 }
}
pub fn system() -> Card {
    let w = 128.0 * stretch();
    Card { x: half() - w, y: 14.0 + BAR + SEARCH_SHIFT, w, h: 140.0 }
}
/// The music player, a full-width row under the other cards.
pub fn media() -> Card {
    Card { x: -half(), y: 162.0 + BAR + SEARCH_SHIFT, w: 2.0 * half(), h: 64.0 }
}
/// The room the title and the progress line have in the player row: what is left of its width after the cover
/// at the left and the buttons at the right.
pub fn media_text_w() -> f32 {
    2.0 * half() - 276.0
}
/// How far the glances (and the bottom of the body) move up when the player row is not shown.
pub const PLAYER_SHIFT: f32 = 64.0 + 8.0;
/// Where a glance starts: under the player row.
/// Where a glance opens: under the cards, and under the row of plugin widgets when there is one.
pub fn glance_y() -> f32 {
    298.0 + BAR + SEARCH_SHIFT + widget_row_h()
}

/// How much taller the dashboard is while plugins have widgets for it: one row of small cards.
pub fn widget_row_h() -> f32 {
    if crate::kit::widget_count() > 0 { 64.0 } else { 0.0 }
}

/// Where the row of widgets goes, under the note, and the card of the `i`th of `of` widgets in it.
pub fn widget_card(i: usize, of: usize) -> Card {
    let of = of.clamp(1, 3) as f32;
    let w = (2.0 * half() - GAP * (of - 1.0)) / of;
    Card { x: -half() + i as f32 * (w + GAP), y: 298.0 + BAR + SEARCH_SHIFT, w, h: 56.0 }
}
/// The note, a full-width row under the player.
pub fn notes() -> Card {
    let pair = dash_pair_w();
    Card { x: -half(), y: 234.0 + BAR + SEARCH_SHIFT, w: 2.0 * half() - 2.0 * (pair + GAP), h: 56.0 }
}

/// The width of each of the two small cards at the right of the note: the next event, and the alerts.
fn dash_pair_w() -> f32 {
    (2.0 * half() * 0.27).round()
}
pub fn dash_calendar() -> Card {
    Card { x: -half() + notes().w + GAP, y: 234.0 + BAR + SEARCH_SHIFT, w: dash_pair_w(), h: 56.0 }
}
pub fn dash_alerts() -> Card {
    Card { x: half() - dash_pair_w(), y: 234.0 + BAR + SEARCH_SHIFT, w: dash_pair_w(), h: 56.0 }
}

/// The search field: with pinned icons beside it, it gives them room at the right.
pub fn launch_field(pinned: usize) -> Card {
    let icons = pinned.min(MAX_PINNED);
    let taken = if icons == 0 { 0.0 } else { icons as f32 * PINNED_STEP + GAP - 4.0 };
    Card { x: -half(), y: 14.0 + BAR, w: 2.0 * half() - taken, h: SEARCH_H }
}

/// Pinned icon `i` of `count`, which sit together against the right edge.
pub fn pinned_slot(i: usize, count: usize) -> Card {
    let count = count.min(MAX_PINNED);
    Card { x: half() - (count - i.min(count)) as f32 * PINNED_STEP + 4.0, y: 14.0 + BAR + (SEARCH_H - PINNED_SIZE) / 2.0, w: PINNED_SIZE, h: PINNED_SIZE }
}

/// Result row `i`, under the search field.
pub fn launch_row(i: usize) -> Card {
    Card { x: -half(), y: 14.0 + BAR + SEARCH_SHIFT + 34.0 * i as f32, w: 2.0 * half(), h: 30.0 }
}

/// More detail for one part of the dashboard, shown under the player when its card is clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glance {
    Clock,
    Weather,
    System,
    /// The volume slider, opened from the player row.
    Music,
}

impl Glance {
    pub fn height(self) -> f32 {
        match self {
            Glance::Clock => 204.0,
            Glance::Weather => 188.0,
            Glance::System => 84.0,
            Glance::Music => GLANCE_HEADER,
        }
    }

    pub fn card(self) -> Card {
        Card { x: -half(), y: glance_y(), w: 2.0 * half(), h: self.height() }
    }

    /// The card that opens this glance, if any.
    pub fn source(self) -> Option<Card> {
        match self {
            Glance::Clock => Some(clock()),
            Glance::Weather => Some(weather()),
            Glance::System => Some(system()),
            Glance::Music => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

impl Button {
    pub const ALL: [Button; 3] = [Button::Previous, Button::PlayPause, Button::Next];

    /// Centre of the button and the radius that hits it, in DIPs from the notch's centre.
    pub fn spot(self) -> (f32, f32, f32) {
        let m = media();
        let (y, right) = (m.y + 32.0, m.x + m.w);
        match self {
            Button::Previous => (right - 116.0, y, 15.0),
            Button::PlayPause => (right - 70.0, y, 19.0),
            Button::Next => (right - 24.0, y, 15.0),
        }
    }
}

/// A horizontal slider: its ends and its line, in DIPs from the notch's centre.
#[derive(Clone, Copy)]
pub struct Slider {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
}

impl Slider {
    /// 0.0 to 1.0 for a pointer at `dx`, clamped to the ends.
    pub fn value_at(&self, dx: f32) -> f32 {
        ((dx - self.x0) / (self.x1 - self.x0)).clamp(0.0, 1.0)
    }

    fn hit(&self, dx: f32, dy: f32) -> bool {
        dx >= self.x0 - 8.0 && dx <= self.x1 + 8.0 && (dy - self.y).abs() <= 11.0
    }
}

/// The music progress line in the player.
pub fn seek() -> Slider {
    let m = media();
    Slider { x0: m.x + 72.0, x1: m.x + 72.0 + media_text_w(), y: m.y + 52.0 }
}
/// Height of the volume glance's first row; the audio sources open below it.
pub const GLANCE_HEADER: f32 = 54.0;
pub const SOURCE_ROW: f32 = 26.0;
pub const MAX_SOURCES: usize = 6;

/// Extra glance height for `rows` audio sources.
pub fn sources_height(rows: usize) -> f32 {
    8.0 + rows.clamp(1, MAX_SOURCES) as f32 * SOURCE_ROW + 6.0
}

/// The music app's volume, in the volume glance's first row.
pub fn volume() -> Slider {
    Slider { x0: -half() + 58.0, x1: half() - 144.0, y: glance_y() + GLANCE_HEADER / 2.0 }
}

/// One audio source's volume, in the list that opens under the first row.
pub fn source_slider(i: usize) -> Slider {
    Slider { x0: -half() + 130.0, x1: half() - 144.0, y: glance_y() + GLANCE_HEADER + 8.0 + SOURCE_ROW * (i as f32 + 0.5) }
}

/// The arrow that opens the audio sources: centre and hit radius.
pub fn arrow() -> (f32, f32, f32) {
    (half() - 38.0, glance_y() + GLANCE_HEADER / 2.0, 15.0)
}

/// The city name on the weather card: clicking it changes the city.
pub fn city_line() -> Card {
    let w = weather();
    Card { x: w.x + 8.0, y: w.y + 96.0, w: w.w - 16.0, h: 24.0 }
}

/// What a pointer is over.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Button(Button),
    Seek,
    Volume,
    /// The volume of audio source `i` in the opened list.
    Source(usize),
    /// The arrow that opens and closes the audio sources.
    Arrow,
    /// The rest of the player row, which opens and closes the volume glance.
    Player,
    /// One of the three top cards, which open and close their glance.
    Card(Glance),
    Floating(Floating),
    /// Entry `i` of the clipboard history.
    ClipRow(usize),
    /// The pin on entry `i`, and the search field.
    ClipPin(usize),
    ClipSearch,
    ClipClear,
    /// The Agents page's widget: a click shows the next tool.
    AgentNext,
    /// The reload button on a Claude limits widget.
    AgentReload,
    /// The note being typed, a note to copy, and the cross that deletes one.
    NoteField,
    /// The search field, result row `i`, the pin on it, and a pinned app's icon.
    LaunchField,
    /// The Alerts page: a row, Clear, Snooze and the search field.
    AlertRow(usize),
    AlertClear,
    AlertSnooze,
    AlertSearch,
    LaunchRow(usize),
    LaunchPin(usize),
    Pinned(usize),
    /// A parked file or folder, and the cross that takes it off the shelf.
    ShelfItem(usize),
    ShelfDelete(usize),
    /// The calendar page's buttons: open Google Calendar, paste the copied address.
    CalendarOpen,
    CalendarPaste,
    CalendarPrev,
    CalendarNext,
    CalendarToday,
    CalendarRefresh,
    /// A day of the shown month in the grid.
    CalendarDay(u32),
    /// A shelf row's buttons: show in its folder, copy its path; and Clear on the page.
    ShelfReveal(usize),
    ShelfCopy(usize),
    ShelfClear,
    /// The Chats page: a chat's chip, New, Pin and Delete, and the field a message is typed in.
    ChatChip(usize),
    ChatNew,
    ChatPin,
    ChatDelete,
    ChatInput,
    /// The strip at the bottom of the Chats page that is dragged to make it taller or shorter.
    ChatGrip,
    /// The button on a clipboard row that asks Claude about it.
    ClipAsk(usize),
    /// Copies the code in the newest answer of the chat on show.
    ChatCopy,
    /// Installs the plugin in the newest answer.
    ChatInstall,
    /// The Files page's Phone button, and the two buttons of its panel.
    /// The Phone page: its three views, the buttons of the pairing view, Clear, and a row with its buttons.
    PhoneView(u8),
    PhoneToggle,
    PhoneNewCode,
    PhoneClear,
    PhoneItem(usize),
    PhoneReveal(usize),
    PhoneCopy(usize),
    PhoneDelete(usize),
    /// The small cards beside the note on the dashboard: they open the calendar and the alerts.
    DashCalendar,
    DashAlerts,
    /// A plugin page: the switch between pages in the header, and a button on the page (its place in the page).
    PluginPage(usize),
    PluginButton(usize),
    /// Removes the plugin whose page is on show (asks first).
    PluginRemove,
    /// The Tasks page: the field to add one, Clear for the done ones, a row (ticks it) and its cross.
    TaskField,
    TaskClear,
    TaskItem(usize),
    TaskDelete(usize),
}

/// A part of the open notch that answers the pointer, with a small size change or a quiet highlight.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Button(Button),
    Arrow,
    Player,
    Card(Glance),
    Seek,
    Volume,
    Source(usize),
    Floating(Floating),
    ClipRow(usize),
    ClipClear,
    AgentCard,
    NoteCard,
    /// An icon button that has no row to belong to.
    Tool(Tool),
    /// An icon button on row `i` of a list.
    RowTool(RowTool, usize),
    /// The launcher's search field, and pinned app `i` beside it.
    LaunchField,
    Pinned(usize),
    /// The Alerts page's search field and Snooze button.
    AlertSearch,
    AlertSnooze,
}

/// The icon buttons of the calendar page and the Agents page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    CalendarPrev,
    CalendarNext,
    CalendarRefresh,
    AgentReload,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::CalendarPrev, Tool::CalendarNext, Tool::CalendarRefresh, Tool::AgentReload];
}

/// The icon buttons on the rows of the clipboard history and the file shelf.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowTool {
    Pin,
    Reveal,
    Copy,
    Delete,
}

impl RowTool {
    pub const ALL: [RowTool; 4] = [RowTool::Pin, RowTool::Reveal, RowTool::Copy, RowTool::Delete];

    fn slot(self) -> usize {
        self as usize
    }
}

/// Rows of any list that take a highlight on hover.
const ROW_SLOTS: usize = 6;

impl Target {
    const ROW_TOOLS_END: usize = 26 + ROW_SLOTS + Tool::ALL.len() + RowTool::ALL.len() * ROW_SLOTS;
    pub const COUNT: usize = Self::ROW_TOOLS_END + ROW_SLOTS + 8;

    pub fn index(self) -> usize {
        match self {
            Target::Button(Button::Previous) => 0,
            Target::Button(Button::PlayPause) => 1,
            Target::Button(Button::Next) => 2,
            Target::Arrow => 3,
            Target::Player | Target::Card(Glance::Music) => 4,
            Target::Card(Glance::Clock) => 5,
            Target::Card(Glance::Weather) => 6,
            Target::Card(Glance::System) => 7,
            Target::Seek => 8,
            Target::Volume => 9,
            Target::Source(i) => 10 + i.min(MAX_SOURCES - 1),
            Target::Floating(Floating::Page(Page::Dashboard)) => 16,
            Target::Floating(Floating::Page(Page::Clipboard)) => 17,
            Target::Floating(Floating::Settings) => 18,
            Target::Floating(Floating::Update) => 25 + ROW_SLOTS,
            Target::ClipClear => 19,
            Target::AgentCard => 21 + ROW_SLOTS,
            Target::Floating(Floating::Page(Page::Calendar)) => 22 + ROW_SLOTS,
            Target::Floating(Floating::Page(Page::Files)) => 23 + ROW_SLOTS,
            Target::NoteCard => 24 + ROW_SLOTS,
            Target::ClipRow(i) => 20 + i.min(ROW_SLOTS - 1),
            Target::Floating(Floating::Page(Page::Agents)) => 20 + ROW_SLOTS,
            Target::Tool(t) => 26 + ROW_SLOTS + t as usize,
            Target::RowTool(t, i) => 26 + ROW_SLOTS + Tool::ALL.len() + t.slot() * ROW_SLOTS + i.min(ROW_SLOTS - 1),
            Target::Pinned(i) => Self::ROW_TOOLS_END + i.min(ROW_SLOTS - 1),
            Target::LaunchField => Self::ROW_TOOLS_END + ROW_SLOTS,
            Target::Floating(Floating::Page(Page::Alerts)) => Self::ROW_TOOLS_END + ROW_SLOTS + 1,
            Target::AlertSearch => Self::ROW_TOOLS_END + ROW_SLOTS + 2,
            Target::AlertSnooze => Self::ROW_TOOLS_END + ROW_SLOTS + 3,
            Target::Floating(Floating::Page(Page::Chats)) => Self::ROW_TOOLS_END + ROW_SLOTS + 4,
            Target::Floating(Floating::Page(Page::Phone)) => Self::ROW_TOOLS_END + ROW_SLOTS + 5,
            Target::Floating(Floating::Page(Page::Tasks)) => Self::ROW_TOOLS_END + ROW_SLOTS + 6,
            Target::Floating(Floating::Page(Page::Plugin)) => Self::ROW_TOOLS_END + ROW_SLOTS + 7,
        }
    }

    pub fn all() -> impl Iterator<Item = Target> {
        [Target::Button(Button::Previous), Target::Button(Button::PlayPause), Target::Button(Button::Next), Target::Arrow, Target::Player, Target::Card(Glance::Clock), Target::Card(Glance::Weather), Target::Card(Glance::System), Target::Seek, Target::Volume]
            .into_iter()
            .chain((0..MAX_SOURCES).map(Target::Source))
            .chain(Floating::ALL.into_iter().map(Target::Floating))
            .chain([Target::ClipClear, Target::AgentCard, Target::NoteCard])
            .chain((0..ROW_SLOTS).map(Target::ClipRow))
            .chain(Tool::ALL.into_iter().map(Target::Tool))
            .chain(RowTool::ALL.into_iter().flat_map(|t| (0..ROW_SLOTS).map(move |i| Target::RowTool(t, i))))
            .chain((0..ROW_SLOTS).map(Target::Pinned))
            .chain([Target::LaunchField, Target::AlertSearch, Target::AlertSnooze])
    }

    /// How much bigger it gets while the pointer is over it (0.1 = 10 %).
    pub fn hover(self) -> f32 {
        match self {
            Target::Button(_) => 0.04,
            Target::Arrow => 0.04,
            Target::Player | Target::Card(_) => 0.001,
            Target::Seek | Target::Volume | Target::Source(_) => 0.15,
            Target::Floating(Floating::Settings | Floating::Update) => 0.04,
            Target::Floating(Floating::Page(_)) => 0.001,
            Target::ClipClear => 0.001,
            Target::AgentCard | Target::NoteCard => 0.001,
            Target::ClipRow(_) => 0.001,
            // Icon buttons grow a little and take their hover colour and motion.
            Target::Tool(_) | Target::RowTool(..) => 0.12,
            // A pinned app is a button: it rises a little, and the field only takes a surface step.
            Target::Pinned(_) => 0.08,
            Target::LaunchField | Target::AlertSearch => 0.001,
            Target::AlertSnooze => 0.001,
        }
    }

    /// The same while pressed: buttons shrink a little, slider thumbs grow.
    pub fn press(self) -> f32 {
        match self {
            Target::Button(_) => -0.05,
            Target::Arrow => -0.05,
            Target::Player | Target::Card(_) => -0.01,
            Target::Seek | Target::Volume | Target::Source(_) => 0.3,
            Target::Floating(Floating::Settings | Floating::Update) => -0.05,
            Target::Floating(Floating::Page(_)) => -0.02,
            Target::ClipClear => -0.03,
            Target::AgentCard | Target::NoteCard => -0.01,
            Target::ClipRow(_) => -0.01,
            Target::Tool(_) | Target::RowTool(..) => -0.1,
            Target::Pinned(_) => -0.1,
            Target::LaunchField | Target::AlertSearch => -0.01,
            Target::AlertSnooze => -0.03,
        }
    }

    pub fn from_hit(hit: Hit) -> Target {
        match hit {
            Hit::Button(b) => Target::Button(b),
            Hit::Seek => Target::Seek,
            Hit::Volume => Target::Volume,
            Hit::Source(i) => Target::Source(i),
            Hit::Arrow => Target::Arrow,
            Hit::Player => Target::Player,
            Hit::Card(d) => Target::Card(d),
            Hit::Floating(f) => Target::Floating(f),
            Hit::ClipRow(i) => Target::ClipRow(i),
            Hit::ClipClear => Target::ClipClear,
            Hit::ClipPin(i) => Target::RowTool(RowTool::Pin, i),
            Hit::ClipSearch => Target::AgentCard,
            Hit::AgentNext => Target::AgentCard,
            Hit::AgentReload => Target::Tool(Tool::AgentReload),
            Hit::CalendarPrev => Target::Tool(Tool::CalendarPrev),
            Hit::CalendarNext => Target::Tool(Tool::CalendarNext),
            Hit::CalendarRefresh => Target::Tool(Tool::CalendarRefresh),
            Hit::NoteField => Target::NoteCard,
            Hit::LaunchField => Target::LaunchField,
            Hit::AlertRow(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::AlertClear => Target::ClipClear,
            Hit::AlertSnooze => Target::AlertSnooze,
            Hit::AlertSearch => Target::AlertSearch,
            Hit::LaunchRow(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::Pinned(i) => Target::Pinned(i.min(ROW_SLOTS - 1)),
            Hit::LaunchPin(i) => Target::RowTool(RowTool::Pin, i.min(ROW_SLOTS - 1)),
            Hit::CalendarDay(_) => Target::AgentCard,
            Hit::CalendarOpen | Hit::CalendarPaste | Hit::CalendarToday | Hit::ShelfClear => Target::ClipClear,
            Hit::ShelfDelete(i) => Target::RowTool(RowTool::Delete, i),
            Hit::ShelfReveal(i) => Target::RowTool(RowTool::Reveal, i),
            Hit::ShelfCopy(i) => Target::RowTool(RowTool::Copy, i),
            Hit::ShelfItem(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::ChatChip(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::ChatNew => Target::RowTool(RowTool::Copy, 0),
            Hit::ChatPin => Target::RowTool(RowTool::Pin, 0),
            Hit::ChatDelete => Target::RowTool(RowTool::Delete, 0),
            Hit::ChatInput => Target::AlertSearch,
            Hit::ChatGrip => Target::AgentCard,
            Hit::ClipAsk(i) => Target::RowTool(RowTool::Reveal, i),
            Hit::ChatCopy => Target::RowTool(RowTool::Copy, 1),
            Hit::ChatInstall => Target::RowTool(RowTool::Reveal, 1),
            // The last slot of tools no list of rows reaches on this page, so no row lights with them.
            Hit::PhoneView(0) => Target::RowTool(RowTool::Reveal, 4),
            Hit::PhoneView(1) => Target::RowTool(RowTool::Copy, 5),
            Hit::PhoneView(2) => Target::RowTool(RowTool::Pin, 5),
            Hit::PhoneView(_) => Target::RowTool(RowTool::Reveal, 5),
            Hit::PhoneToggle => Target::RowTool(RowTool::Delete, 5),
            Hit::PhoneNewCode => Target::RowTool(RowTool::Copy, 4),
            Hit::PhoneClear => Target::RowTool(RowTool::Pin, 4),
            Hit::PhoneItem(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::PhoneReveal(i) => Target::RowTool(RowTool::Reveal, i.min(ROW_SLOTS - 1)),
            Hit::PhoneCopy(i) => Target::RowTool(RowTool::Copy, i.min(ROW_SLOTS - 1)),
            Hit::PhoneDelete(i) => Target::RowTool(RowTool::Delete, i.min(ROW_SLOTS - 1)),
            Hit::PluginPage(i) => Target::RowTool(RowTool::Reveal, i.min(3)),
            Hit::PluginRemove => Target::ClipClear,
            Hit::PluginButton(i) => Target::ClipRow(crate::kit::button_ordinal(i).min(ROW_SLOTS - 1)),
            Hit::DashCalendar => Target::RowTool(RowTool::Copy, 5),
            Hit::DashAlerts => Target::RowTool(RowTool::Pin, 5),
            Hit::TaskField => Target::AlertSearch,
            Hit::TaskClear => Target::ClipClear,
            Hit::TaskItem(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::TaskDelete(i) => Target::RowTool(RowTool::Delete, i.min(ROW_SLOTS - 1)),
        }
    }
}

/// The pages of the open notch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Dashboard,
    // The calendar and the alerts come right after Home, which they belong to, and the phone after Files, so the
    // lit tab only ever moves one way as the pages slide.
    Calendar,
    Alerts,
    Clipboard,
    Agents,
    Files,
    Phone,
    Chats,
    Tasks,
    /// The pages plugins add, a tab only while some plugin has one.
    Plugin,
}

impl Page {
    pub const ALL: [Page; 10] = [Page::Dashboard, Page::Calendar, Page::Alerts, Page::Clipboard, Page::Agents, Page::Files, Page::Phone, Page::Chats, Page::Tasks, Page::Plugin];

    /// The position of the page in the row of tabs, which is also where it sits while sliding.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The tabs in the strip, in order. Calendar and Alerts belong to Home, and Phone to Files: the cards on the
    /// dashboard and the buttons in the Files header open them.
    const STRIP: [Page; 6] = [Page::Dashboard, Page::Clipboard, Page::Agents, Page::Files, Page::Chats, Page::Tasks];
    const STRIP_WITH_PLUGINS: [Page; 7] = [Page::Dashboard, Page::Clipboard, Page::Agents, Page::Files, Page::Chats, Page::Tasks, Page::Plugin];

    /// The tabs there are now: the plugins' tab joins them while a plugin has a page.
    pub fn strip() -> &'static [Page] {
        if PLUGIN_TAB.get() { &Page::STRIP_WITH_PLUGINS } else { &Page::STRIP }
    }

    /// Which tab of the strip lights up while this page is open.
    pub fn slot(self) -> usize {
        match self {
            Page::Dashboard | Page::Calendar | Page::Alerts => 0,
            Page::Clipboard => 1,
            Page::Agents => 2,
            Page::Files | Page::Phone => 3,
            Page::Chats => 4,
            Page::Tasks => 5,
            Page::Plugin => 6,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Home",
            Page::Clipboard => "Clipboard",
            Page::Agents => "Agents",
            Page::Calendar => "Calendar",
            Page::Files => "Files",
            Page::Alerts => "Alerts",
            Page::Chats => "Chats",
            Page::Phone => "Phone",
            Page::Tasks => "Tasks",
            Page::Plugin => "Plugins",
        }
    }
}

/// A round button: the page buttons sit in the open notch's top strip, settings floats beside it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Floating {
    Page(Page),
    Settings,
    /// Under the gear, only while a newer version is waiting.
    Update,
}

/// A page button: the tabs share the width of the top strip.
pub fn tab(page: Page) -> Card {
    let count = Page::strip().len() as f32;
    let gap = 4.0;
    let w = (2.0 * half() - gap * (count - 1.0)) / count;
    Card { x: -half() + page.slot() as f32 * (w + gap), y: EDGE, w, h: 36.0 }
}

/// Where the lit tab is, in tab places, while the page value `t` (a page number, fractional mid-slide) shows.
pub fn slot_at(t: f32) -> f32 {
    let last = Page::ALL.len() - 1;
    let t = t.clamp(0.0, last as f32);
    let (from, to) = (t.floor() as usize, (t.ceil() as usize).min(last));
    let (a, b) = (Page::ALL[from].slot() as f32, Page::ALL[to].slot() as f32);
    a + (b - a) * (t - from as f32)
}

/// How far the pages slide when they change: the width of the body.
pub fn slide() -> f32 {
    open_width()
}

impl Floating {
    pub const ALL: [Floating; 9] = [Floating::Page(Page::Dashboard), Floating::Page(Page::Clipboard), Floating::Page(Page::Agents), Floating::Page(Page::Files), Floating::Page(Page::Chats), Floating::Page(Page::Tasks), Floating::Page(Page::Plugin), Floating::Settings, Floating::Update];

    /// The buttons that are there: the update one only when there is an update.
    pub fn shown(update: bool) -> impl Iterator<Item = Floating> {
        Floating::ALL.into_iter().filter(move |f| (update || *f != Floating::Update) && (*f != Floating::Page(Page::Plugin) || Page::strip().contains(&Page::Plugin)))
    }

    /// Centre and radius, in DIPs from the notch's centre.
    pub fn spot(self) -> (f32, f32, f32) {
        match self {
            Floating::Page(page) => {
                let t = tab(page);
                (t.x + t.w / 2.0, t.y + t.h / 2.0, t.h / 2.0)
            }
            Floating::Settings => (half() + 39.0, 25.0, 21.0),
            Floating::Update => (half() + 39.0, 77.0, 21.0),
        }
    }
}

/// How much bigger than its button the region around it is, so a button growing under the
/// pointer is not cut off by the window region.
pub const BUBBLE_ROOM: f32 = 1.25;

/// Outlines (in pixels) of the buttons outside the body and of the strips joining each to it, so
/// the pointer can cross the gap without leaving the window and closing the notch.
pub fn floating_region(canvas_w: f32, scale: f32, grow: f32, update: bool) -> Vec<Vec<(f32, f32)>> {
    let mid = canvas_w / 2.0;
    Floating::shown(update)
        .filter(|f| f.spot().0.abs() > half() + 12.0)
        .flat_map(|f| {
            let (cx, cy, r) = f.spot();
            let wide = r * BUBBLE_ROOM + grow;
            let r = r + grow;
            let circle: Vec<(f32, f32)> = (0..24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    ((mid + cx + wide * a.cos()) * scale, ((cy + wide * a.sin()) * scale).max(0.0))
                })
                .collect();
            let (from, to) = (mid + cx.signum() * (half() - 8.0), mid + cx);
            let strip = vec![(from * scale, (cy - r) * scale), (to * scale, (cy - r) * scale), (to * scale, (cy + r) * scale), (from * scale, (cy + r) * scale)];
            [circle, strip]
        })
        .collect()
}

/// The clipboard page: one card holding a header and the newest entries.
pub fn clip_card() -> Card {
    Card { x: -half(), y: 14.0 + BAR, w: 2.0 * half(), h: 214.0 }
}
pub fn clip_clear() -> Card {
    Card { x: half() - 82.0, y: 14.0 + BAR + 8.0, w: 70.0, h: 28.0 }
}
pub fn clip_search() -> Card {
    Card { x: -half() + 112.0, y: 14.0 + BAR + 8.0, w: 2.0 * half() - 202.0, h: 28.0 }
}
pub const CLIP_ROWS: usize = 4;

/// The Alerts page has the clipboard page's shape: a title, a search field, Snooze and Clear in the header,
/// and the same rows under it.
pub fn alert_row(i: usize) -> Card {
    clip_row(i)
}
pub fn alert_clear() -> Card {
    clip_clear()
}
pub fn alert_snooze() -> Card {
    Card { x: half() - 82.0 - GAP - 84.0, y: 14.0 + BAR + 8.0, w: 84.0, h: 28.0 }
}
pub fn alert_search() -> Card {
    Card { x: -half() + 112.0, y: 14.0 + BAR + 8.0, w: 2.0 * half() - 202.0 - 92.0, h: 28.0 }
}

/// The Chats page: the title, a chip per chat (and a plus while there is room for another), Pin and Delete in the
/// header, the last lines of the chat, a status line and the field a message is typed in.
pub const CHAT_LINE_H: f32 = 20.0;
/// The room the lines have before the page is stretched, and how far it may be stretched, in DIPs.
const CHAT_TEXT_H: f32 = 100.0;
pub const CHAT_EXTRA_MAX: f32 = 220.0;

static CHAT_EXTRA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// How much taller than usual the Chats page has been dragged out to be.
pub fn chat_extra() -> f32 {
    f32::from_bits(CHAT_EXTRA.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn set_chat_extra(extra: f32) {
    CHAT_EXTRA.store(extra.clamp(0.0, CHAT_EXTRA_MAX).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// The Chats page's card: the clipboard page's, taller by what was dragged out.
pub fn chat_card() -> Card {
    let c = clip_card();
    Card { h: c.h + chat_extra(), ..c }
}

/// How many lines of the chat fit.
pub fn chat_lines() -> usize {
    (chat_text().h / CHAT_LINE_H) as usize
}

/// The strip along the bottom edge of the card that is dragged to change the height.
pub fn chat_grip() -> Card {
    let c = chat_card();
    Card { x: -half(), y: c.y + c.h - 8.0, w: 2.0 * half(), h: EDGE + 12.0 }
}
pub fn chat_slot(i: usize) -> Card {
    let (left, right) = (-half() + 76.0, half() - 110.0);
    let w = (right - left - 4.0 * 6.0) / 5.0;
    Card { x: left + i as f32 * (w + 6.0), y: 14.0 + BAR + 8.0, w, h: 28.0 }
}
pub fn chat_pin() -> Card {
    Card { x: half() - 12.0 - 28.0 - 6.0 - 62.0, y: 14.0 + BAR + 8.0, w: 62.0, h: 28.0 }
}
pub fn chat_delete() -> Card {
    Card { x: half() - 12.0 - 28.0, y: 14.0 + BAR + 8.0, w: 28.0, h: 28.0 }
}
/// Where the lines of the chat are drawn: left, top, width.
pub fn chat_text() -> Card {
    Card { x: -half() + 16.0, y: 14.0 + BAR + 46.0, w: 2.0 * half() - 40.0, h: CHAT_TEXT_H + chat_extra() }
}
pub fn chat_status() -> Card {
    let t = chat_text();
    Card { x: -half() + 16.0, y: t.y + t.h + 4.0, w: 2.0 * half() - 32.0, h: 18.0 }
}
/// The Copy code button, on the status line, left of what the chat has used.
pub fn chat_copy() -> Card {
    let s = chat_status();
    Card { x: s.x + s.w - 130.0 - 8.0 - 76.0, y: s.y - 1.0, w: 76.0, h: 20.0 }
}
/// The Install button, left of Copy code, while the answer holds a plugin.
pub fn chat_install() -> Card {
    let c = chat_copy();
    Card { x: c.x - 8.0 - 64.0, y: c.y, w: 64.0, h: c.h }
}
pub fn chat_input() -> Card {
    Card { x: -half() + 12.0, y: 14.0 + BAR + 172.0 + chat_extra(), w: 2.0 * half() - 24.0, h: 32.0 }
}

/// The calendar page: month arrows beside the title, Today and Refresh at the right, and the grid.
pub fn cal_prev() -> Card {
    Card { x: -half() + 156.0, y: 14.0 + BAR + 9.0, w: 24.0, h: 26.0 }
}
pub fn cal_next() -> Card {
    Card { x: -half() + 184.0, y: 14.0 + BAR + 9.0, w: 24.0, h: 26.0 }
}
pub fn cal_today() -> Card {
    Card { x: half() - 78.0, y: 14.0 + BAR + 9.0, w: 62.0, h: 26.0 }
}
pub fn cal_refresh() -> Card {
    Card { x: half() - 112.0, y: 14.0 + BAR + 9.0, w: 26.0, h: 26.0 }
}
pub fn cal_grid_x() -> f32 {
    -half() + 16.0
}
pub const CAL_GRID_Y: f32 = 14.0 + BAR + 64.0;
pub const CAL_CELL: (f32, f32) = (26.0, 23.0);

/// The day under the pointer in the month grid, for a month that starts on weekday `first` (Monday 0)
/// and has `days` days.
pub fn calendar_day_at(dx: f32, dy: f32, first: usize, days: u32) -> Option<u32> {
    let (col, row) = ((dx - cal_grid_x()) / CAL_CELL.0, (dy - CAL_GRID_Y) / CAL_CELL.1);
    if !(0.0..7.0).contains(&col) || !(0.0..6.0).contains(&row) {
        return None;
    }
    let slot = row as usize * 7 + col as usize;
    (slot >= first && slot < first + days as usize).then(|| (slot - first) as u32 + 1)
}

/// The reload button beside the tool's name on the Agents page.
pub fn agent_reload() -> Card {
    Card { x: -half() + 148.0, y: 14.0 + BAR + 9.0, w: 26.0, h: 26.0 }
}

/// The buttons that connect the calendar, in the agenda column.
pub fn cal_open() -> Card {
    Card { x: -half() + 232.0, y: 14.0 + BAR + 152.0, w: 132.0, h: 28.0 }
}
pub fn cal_paste() -> Card {
    Card { x: -half() + 372.0, y: 14.0 + BAR + 152.0, w: 108.0, h: 28.0 }
}

/// The Phone page: the three views in the header (what came, what waits, the code to pair), and the pairing
/// buttons; rows are the clipboard's.
pub fn phone_view_button(v: u8) -> Card {
    const WIDTHS: [f32; 4] = [56.0, 78.0, 54.0, 50.0];
    let x: f32 = WIDTHS.iter().take(v as usize).map(|w| w + 4.0).sum();
    Card { x: -half() + 86.0 + x, y: 14.0 + BAR + 8.0, w: WIDTHS[v as usize % 4], h: 28.0 }
}
/// The plugins' tab: one button per page in the header.
pub fn plugin_switch(i: usize) -> Card {
    Card { x: -half() + 96.0 + i as f32 * 94.0, y: 14.0 + BAR + 8.0, w: 90.0, h: 28.0 }
}

/// The Tasks page: the field that adds one sits between the title and Clear.
pub fn task_field() -> Card {
    Card { x: -half() + 84.0, y: 14.0 + BAR + 8.0, w: 2.0 * half() - 84.0 - 94.0, h: 28.0 }
}
pub fn phone_toggle() -> Card {
    Card { x: -half() + 196.0, y: 14.0 + BAR + 214.0 - 12.0 - 28.0, w: 96.0, h: 28.0 }
}
pub fn phone_new_code() -> Card {
    Card { x: -half() + 196.0 + 96.0 + 8.0, y: 14.0 + BAR + 214.0 - 12.0 - 28.0, w: 96.0, h: 28.0 }
}

/// The Files page: the parked items in rows.
pub const SHELF_ROWS: usize = 4;

/// The shelf's rows are as roomy as the clipboard's.
pub fn shelf_row(i: usize) -> Card {
    clip_row(i)
}

pub fn clip_row(i: usize) -> Card {
    Card { x: -half() + 12.0, y: 14.0 + BAR + 46.0 + 40.0 * i as f32, w: 2.0 * half() - 24.0, h: 36.0 }
}

/// Which parts of the open notch are drawn, and so can be hit.
#[derive(Clone, Copy)]
pub struct Shown {
    pub player: bool,
    pub cards: bool,
    /// The glance that is open and drawn, if any.
    pub glance: Option<Glance>,
    /// How many audio source rows are drawn under the volume glance's first row.
    pub sources: usize,
    /// The round buttons beside the notch.
    pub floating: bool,
    /// Whether the update button under the gear is drawn.
    pub update: bool,
    pub page: Page,
    /// How many clipboard rows are drawn.
    pub clip_rows: usize,
    /// Whether the reload button of the Agents page is drawn.
    pub agent_reload: bool,
    /// Whether the note row is drawn.
    pub note: bool,
    /// How many pinned icons and search result rows are drawn on the dashboard.
    pub pinned: usize,
    pub launch_rows: usize,
    /// How many Alerts rows are drawn.
    pub alert_rows: usize,
    /// Whether the body has grown past the search row.
    pub search: bool,
    /// The view of the Phone page (0 received, 1 sent, 2 pairing), how many rows it lists, and whether the link is on.
    pub phone_view: u8,
    pub phone_rows: usize,
    /// How many task rows are drawn.
    pub task_rows: usize,
    /// Whether a task is ticked, which is when Clear is drawn.
    pub task_done: bool,
    /// How many plugin pages there are, while the plugins' page is open.
    pub plugin_pages: usize,
    pub phone_on: bool,
    /// How many chats there are, for the chips of the Chats page.
    pub chats: usize,
    /// Whether the newest answer on the Chats page has code in it.
    pub chat_code: bool,
    pub chat_plugin: bool,
    /// How many parked items are drawn.
    pub shelf_rows: usize,
    /// Whether the calendar page shows its connect buttons.
    pub calendar_connect: bool,
    /// The shown month's first weekday and length, for the grid.
    pub calendar_grid: Option<(usize, u32)>,
}

pub fn hit(dx: f32, dy: f32, shown: Shown) -> Option<Hit> {
    if shown.floating {
        for f in Floating::shown(shown.update) {
            let (cx, cy, r) = f.spot();
            let on = match f {
                Floating::Page(page) => tab(page).contains(dx, dy),
                Floating::Settings | Floating::Update => (dx - cx).powi(2) + (dy - cy).powi(2) <= r * r,
            };
            if on {
                return Some(Hit::Floating(f));
            }
        }
    }
    if shown.page == Page::Calendar {
        for (card, hit) in [(cal_prev(), Hit::CalendarPrev), (cal_next(), Hit::CalendarNext), (cal_today(), Hit::CalendarToday), (cal_refresh(), Hit::CalendarRefresh)] {
            if card.contains(dx, dy) {
                return Some(hit);
            }
        }
        if let Some((first, days)) = shown.calendar_grid
            && let Some(day) = calendar_day_at(dx, dy, first, days)
        {
            return Some(Hit::CalendarDay(day));
        }
        if shown.calendar_connect {
            if cal_open().contains(dx, dy) {
                return Some(Hit::CalendarOpen);
            }
            if cal_paste().contains(dx, dy) {
                return Some(Hit::CalendarPaste);
            }
        }
        return None;
    }
    if shown.page == Page::Files {
        for v in 1..4u8 {
            if phone_view_button(v).contains(dx, dy) {
                return Some(Hit::PhoneView(v));
            }
        }
        if shown.shelf_rows > 0 && clip_clear().contains(dx, dy) {
            return Some(Hit::ShelfClear);
        }
        return (0..shown.shelf_rows.min(SHELF_ROWS)).find_map(|i| {
            let row = shelf_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 40.0 {
                Some(Hit::ShelfDelete(i))
            } else if dx >= row.x + row.w - 70.0 {
                Some(Hit::ShelfCopy(i))
            } else if dx >= row.x + row.w - 100.0 {
                Some(Hit::ShelfReveal(i))
            } else {
                Some(Hit::ShelfItem(i))
            }
        });
    }
    if shown.page == Page::Agents {
        if shown.agent_reload && agent_reload().contains(dx, dy) {
            return Some(Hit::AgentReload);
        }
        return clip_card().contains(dx, dy).then_some(Hit::AgentNext);
    }
    if shown.page == Page::Phone {
        for v in 0..4u8 {
            if phone_view_button(v).contains(dx, dy) {
                return Some(Hit::PhoneView(v));
            }
        }
        if shown.phone_view == 2 {
            if phone_toggle().contains(dx, dy) {
                return Some(Hit::PhoneToggle);
            }
            // New code is only drawn while the link is on.
            return (shown.phone_on && phone_new_code().contains(dx, dy)).then_some(Hit::PhoneNewCode);
        }
        if shown.phone_view == 0 && shown.phone_rows > 0 && clip_clear().contains(dx, dy) {
            return Some(Hit::PhoneClear);
        }
        return (0..shown.phone_rows.min(CLIP_ROWS)).find_map(|i| {
            let row = clip_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 40.0 {
                Some(Hit::PhoneDelete(i))
            } else if shown.phone_view == 0 && dx >= row.x + row.w - 70.0 {
                Some(Hit::PhoneCopy(i))
            } else if shown.phone_view == 0 && dx >= row.x + row.w - 100.0 {
                Some(Hit::PhoneReveal(i))
            } else {
                Some(Hit::PhoneItem(i))
            }
        });
    }
    if shown.page == Page::Plugin {
        for i in 0..shown.plugin_pages.min(crate::kit::MAX_TOTAL_PAGES) {
            if plugin_switch(i).contains(dx, dy) {
                return Some(Hit::PluginPage(i));
            }
        }
        if shown.plugin_pages > 0 && (Card { x: clip_clear().x - 10.0, w: clip_clear().w + 10.0, ..clip_clear() }).contains(dx, dy) {
            return Some(Hit::PluginRemove);
        }
        return crate::kit::button_at(dx, dy).map(Hit::PluginButton);
    }
    if shown.page == Page::Tasks {
        if task_field().contains(dx, dy) {
            return Some(Hit::TaskField);
        }
        if shown.task_done && clip_clear().contains(dx, dy) {
            return Some(Hit::TaskClear);
        }
        return (0..shown.task_rows.min(CLIP_ROWS)).find_map(|i| {
            let row = clip_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 40.0 {
                Some(Hit::TaskDelete(i))
            } else {
                Some(Hit::TaskItem(i))
            }
        });
    }
    if shown.page == Page::Chats {
        if shown.chat_plugin && chat_install().contains(dx, dy) {
            return Some(Hit::ChatInstall);
        }
        if shown.chat_code && chat_copy().contains(dx, dy) {
            return Some(Hit::ChatCopy);
        }
        // Pin, Delete and the field are only drawn while there is a chat.
        for (card, hit) in [(chat_grip(), Hit::ChatGrip), (chat_pin(), Hit::ChatPin), (chat_delete(), Hit::ChatDelete), (chat_input(), Hit::ChatInput)] {
            if card.contains(dx, dy) && (hit == Hit::ChatGrip || shown.chats > 0) {
                return Some(hit);
            }
        }
        // The chips, and the plus in the slot after them while there is room for another chat.
        if (0..shown.chats).any(|i| chat_slot(i).contains(dx, dy)) {
            return (0..shown.chats).find(|&i| chat_slot(i).contains(dx, dy)).map(Hit::ChatChip);
        }
        return (shown.chats < 5 && chat_slot(shown.chats).contains(dx, dy)).then_some(Hit::ChatNew);
    }
    if shown.page == Page::Alerts {
        for (card, hit) in [(alert_clear(), Hit::AlertClear), (alert_snooze(), Hit::AlertSnooze), (alert_search(), Hit::AlertSearch)] {
            if card.contains(dx, dy) {
                return Some(hit);
            }
        }
        return (0..shown.alert_rows.min(CLIP_ROWS)).find(|&i| alert_row(i).contains(dx, dy)).map(Hit::AlertRow);
    }
    if shown.page == Page::Clipboard {
        if clip_clear().contains(dx, dy) {
            return Some(Hit::ClipClear);
        }
        if clip_search().contains(dx, dy) {
            return Some(Hit::ClipSearch);
        }
        return (0..shown.clip_rows.min(CLIP_ROWS)).find_map(|i| {
            let row = clip_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 44.0 {
                Some(Hit::ClipPin(i))
            } else if dx >= row.x + row.w - 72.0 {
                Some(Hit::ClipAsk(i))
            } else {
                Some(Hit::ClipRow(i))
            }
        });
    }
    if shown.launch_rows > 0
        && let Some(hit) = (0..shown.launch_rows.min(LAUNCH_ROWS)).find_map(|i| {
            let row = launch_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 40.0 {
                Some(Hit::LaunchPin(i))
            } else {
                Some(Hit::LaunchRow(i))
            }
        })
    {
        return Some(hit);
    }
    if shown.search && launch_field(shown.pinned).contains(dx, dy) {
        return Some(Hit::LaunchField);
    }
    if let Some(i) = (0..shown.pinned.min(MAX_PINNED)).filter(|_| shown.search).find(|&i| pinned_slot(i, shown.pinned).contains(dx, dy)) {
        return Some(Hit::Pinned(i));
    }
    if shown.launch_rows > 0 {
        return None;
    }
    for button in Button::ALL.into_iter().filter(|_| shown.player) {
        let (cx, cy, r) = button.spot();
        if (dx - cx).powi(2) + (dy - cy).powi(2) <= r * r {
            return Some(Hit::Button(button));
        }
    }
    if shown.glance == Some(Glance::Music) {
        let (ax, ay, r) = arrow();
        if (dx - ax).powi(2) + (dy - ay).powi(2) <= r * r {
            return Some(Hit::Arrow);
        }
        if volume().hit(dx, dy) {
            return Some(Hit::Volume);
        }
        if let Some(i) = (0..shown.sources).find(|&i| source_slider(i).hit(dx, dy)) {
            return Some(Hit::Source(i));
        }
    }
    if shown.player && seek().hit(dx, dy) {
        return Some(Hit::Seek);
    }
    if shown.player && media().contains(dx, dy) {
        return Some(Hit::Player);
    }
    if shown.note {
        if dash_calendar().contains(dx, dy) {
            return Some(Hit::DashCalendar);
        }
        if dash_alerts().contains(dx, dy) {
            return Some(Hit::DashAlerts);
        }
    }
    if shown.note && notes().contains(dx, dy) {
        return Some(Hit::NoteField);
    }
    if shown.cards {
        return [Glance::Clock, Glance::Weather, Glance::System]
            .into_iter()
            .find(|d| d.source().is_some_and(|c| c.contains(dx, dy)))
            .map(Hit::Card);
    }
    None
}

impl Card {
    pub fn contains(&self, dx: f32, dy: f32) -> bool {
        dx >= self.x && dx <= self.x + self.w && dy >= self.y && dy <= self.y + self.h
    }
}

/// Seconds for the wave's crests to travel one wavelength.
pub const WAVE_PERIOD: f32 = 1.6;

/// Points of the music progress wave from `x0` to `x1` around the line `cy`.
/// `phase` (radians) slides the crests along; the height eases in over the first few pixels
/// so the line starts flat under its round cap.
pub fn wave(x0: f32, x1: f32, cy: f32, amplitude: f32, wavelength: f32, phase: f32, step: f32) -> Vec<(f32, f32)> {
    let (step, wavelength) = (step.max(0.1), wavelength.max(1.0));
    let count = ((x1 - x0) / step).ceil().max(1.0) as usize;
    (0..=count)
        .map(|i| {
            let x = (x0 + i as f32 * step).min(x1);
            let ease = ((x - x0) / (wavelength / 4.0)).clamp(0.0, 1.0);
            (x, cy + amplitude * ease * (std::f32::consts::TAU * (x - x0) / wavelength - phase).sin())
        })
        .collect()
}

/// "850 B/s", "12 KB/s", "1.2 MB/s". Each unit stops where its rounded value would read 1000.
pub fn speed_text(bytes_per_sec: u64) -> String {
    let b = bytes_per_sec as f64;
    if b < 1_000.0 {
        format!("{bytes_per_sec} B/s")
    } else if b < 999_500.0 {
        format!("{:.0} KB/s", b / 1_000.0)
    } else if b < 999_950_000.0 {
        format!("{:.1} MB/s", b / 1_000_000.0)
    } else {
        format!("{:.2} GB/s", b / 1_000_000_000.0)
    }
}

/// "512 GB", "1.8 TB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b < 999_500_000_000.0 { format!("{:.0} GB", b / 1_000_000_000.0) } else { format!("{:.1} TB", b / 1_000_000_000_000.0) }
}

/// "1 Gbps", "2.5 Gbps", "100 Mbps".
pub fn link_text(bits_per_sec: u64) -> String {
    let b = bits_per_sec as f64;
    if b >= 999_500_000.0 {
        let g = b / 1_000_000_000.0;
        if (g - g.round()).abs() < 0.05 { format!("{:.0} Gbps", g) } else { format!("{g:.1} Gbps") }
    } else {
        format!("{:.0} Mbps", b / 1_000_000.0)
    }
}

/// "3d 4h", "5h 12m" or "12m".
pub fn uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3_600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_stays_within_its_height_and_starts_flat() {
        let points = wave(10.0, 110.0, 50.0, 3.0, 40.0, 1.0, 1.0);
        assert_eq!(points.first().map(|p| p.0), Some(10.0));
        assert_eq!(points.last().map(|p| p.0), Some(110.0));
        assert!(points.iter().all(|p| (p.1 - 50.0).abs() <= 3.0 + 1e-4));
        assert!((points[0].1 - 50.0).abs() < 1e-3, "a wave starts on the centre line");
        // A different phase moves the crests; no amplitude gives a straight line.
        assert_ne!(points[40].1, wave(10.0, 110.0, 50.0, 3.0, 40.0, 2.0, 1.0)[40].1);
        assert!(wave(10.0, 110.0, 50.0, 0.0, 40.0, 1.0, 1.0).iter().all(|p| p.1 == 50.0));
    }

    #[test]
    fn speeds_and_sizes_read_like_a_task_manager() {
        assert_eq!(speed_text(850), "850 B/s");
        assert_eq!(speed_text(12_400), "12 KB/s");
        assert_eq!(speed_text(1_250_000), "1.2 MB/s");
        assert_eq!(size_text(512_110_000_000), "512 GB");
        assert_eq!(size_text(1_800_000_000_000), "1.8 TB");
        assert_eq!(link_text(1_000_000_000), "1 Gbps");
        assert_eq!(link_text(100_000_000), "100 Mbps");
        assert_eq!(link_text(2_500_000_000), "2.5 Gbps");
        assert_eq!(speed_text(999_700), "1.0 MB/s");
        assert_eq!(size_text(999_600_000_000), "1.0 TB");
    }

    #[test]
    fn uptime_picks_two_units() {
        assert_eq!(uptime(59), "0m");
        assert_eq!(uptime(12 * 60), "12m");
        assert_eq!(uptime(5 * 3600 + 12 * 60 + 30), "5h 12m");
        assert_eq!(uptime(3 * 86_400 + 4 * 3600 + 59 * 60), "3d 4h");
    }

    #[test]
    fn cards_fit_inside_the_open_body_without_overlapping() {
        let cards = [clock(), weather(), system()];
        for c in cards.into_iter().chain([media(), notes()]) {
            assert!(c.x >= -300.0 + EDGE - 0.01 && c.x + c.w <= 300.0 - EDGE + 0.01);
            assert!(c.y >= 12.0 && c.y + c.h <= 302.0 + BAR + SEARCH_SHIFT - EDGE + 0.01);
        }
        assert!((notes().y - (media().y + media().h) - 8.0).abs() < 0.01);
        assert!((glance_y() - (notes().y + notes().h) - 8.0).abs() < 0.01);
        for glance in [Glance::Clock, Glance::Weather, Glance::System, Glance::Music] {
            let card = glance.card();
            assert!(card.x >= -300.0 + EDGE - 0.01 && card.x + card.w <= 300.0 - EDGE + 0.01);
        }
        for pair in cards.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].w);
            assert!((gap - 8.0).abs() < 0.01, "gap {gap}");
        }
        assert!((media().y - (clock().y + clock().h) - 8.0).abs() < 0.01);
        assert!(weather().contains(0.0, clock().y + 4.0));
        assert!(!weather().contains(-100.0, clock().y + 4.0));
    }

    const BOTH: Shown = Shown {
        player: true,
        cards: true,
        glance: Some(Glance::Music),
        sources: 3,
        floating: true,
        update: true,
        page: Page::Dashboard,
        clip_rows: 0,
        note: true,
        pinned: 0,
        launch_rows: 0,
        alert_rows: 0,
        chats: 0,
        search: true,
        phone_view: 0,
        phone_rows: 0,
        task_rows: 0,
        task_done: false,
        plugin_pages: 0,
        phone_on: false,
        chat_code: false,
        chat_plugin: false,
        agent_reload: true,
        shelf_rows: 0,
        calendar_connect: false,
        calendar_grid: Some((1, 31)),
    };

    #[test]
    fn buttons_sit_inside_the_player_and_do_not_overlap() {
        for b in Button::ALL {
            let (cx, cy, r) = b.spot();
            assert!(media().contains(cx - r, cy - r) && media().contains(cx + r, cy + r), "{b:?}");
            assert_eq!(hit(cx, cy, BOTH), Some(Hit::Button(b)), "{b:?}");
        }
        for pair in Button::ALL.windows(2) {
            let (a, b) = (pair[0].spot(), pair[1].spot());
            let gap = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
            assert!(gap >= a.2 + b.2, "{:?} overlaps {:?}", pair[0], pair[1]);
        }
    }

    #[test]
    fn sliders_and_the_player_row_are_hit_in_order() {
        let mid = |s: Slider| (s.x0 + s.x1) / 2.0;
        assert_eq!(hit(mid(seek()), seek().y, BOTH), Some(Hit::Seek));
        assert_eq!(hit(mid(volume()), volume().y, BOTH), Some(Hit::Volume));
        assert_eq!(hit(media().x + 40.0, media().y + 32.0, BOTH), Some(Hit::Player));
        // Parts that are not drawn cannot be hit.
        let no_glance = Shown { glance: None, ..BOTH };
        assert_eq!(hit(mid(volume()), volume().y, no_glance), None);
        // The volume slider belongs to the music glance only.
        assert_eq!(hit(mid(volume()), volume().y, Shown { glance: Some(Glance::Clock), ..BOTH }), None);
        assert_eq!(hit(mid(seek()), seek().y, Shown { player: false, ..BOTH }), None);
        assert_eq!(hit(0.0, 0.0, BOTH), None);
    }

    #[test]
    fn the_top_cards_open_their_glances() {
        assert_eq!(hit(clock().x + 20.0, clock().y + 20.0, BOTH), Some(Hit::Card(Glance::Clock)));
        assert_eq!(hit(weather().x + 20.0, weather().y + 20.0, BOTH), Some(Hit::Card(Glance::Weather)));
        assert_eq!(hit(system().x + 20.0, system().y + 20.0, BOTH), Some(Hit::Card(Glance::System)));
        assert_eq!(hit(clock().x + 20.0, clock().y + 20.0, Shown { cards: false, ..BOTH }), None);
        assert!(weather().contains(city_line().x, city_line().y) && weather().contains(city_line().x + city_line().w, city_line().y + city_line().h));
    }

    #[test]
    fn the_arrow_and_source_rows_belong_to_the_volume_glance() {
        let (ax, ay, _) = arrow();
        assert_eq!(hit(ax, ay, BOTH), Some(Hit::Arrow));
        assert_eq!(hit(ax, ay, Shown { glance: Some(Glance::Clock), ..BOTH }), None);
        let row = |i: usize| (source_slider(i).x0 + 50.0, source_slider(i).y);
        for i in 0..3 {
            assert_eq!(hit(row(i).0, row(i).1, BOTH), Some(Hit::Source(i)));
        }
        // Rows that are not drawn cannot be hit, and rows do not touch the first row's slider.
        assert_eq!(hit(row(3).0, row(3).1, BOTH), None);
        assert_eq!(hit(row(0).0, row(0).1, Shown { sources: 0, ..BOTH }), None);
        assert!(source_slider(0).y - volume().y >= 22.0);
        // The arrow does not overlap the first slider or its percentage.
        assert!(arrow().0 - arrow().2 > volume().x1 + 8.0);
        assert!(sources_height(MAX_SOURCES) > sources_height(1));
        assert_eq!(sources_height(0), sources_height(1));
    }

    #[test]
    fn the_chats_page_hits_its_parts_only_where_they_are_drawn() {
        let none = Shown { page: Page::Chats, chats: 0, ..BOTH };
        let some = Shown { chats: 2, ..none };
        let at = |c: Card| (c.x + 4.0, c.y + 4.0);
        let (x, y) = at(chat_input());
        assert_eq!(hit(x, y, none), None, "no field without a chat");
        assert_eq!(hit(x, y, some), Some(Hit::ChatInput));
        let (x, y) = at(chat_pin());
        assert_eq!((hit(x, y, none), hit(x, y, some)), (None, Some(Hit::ChatPin)));
        let (x, y) = at(chat_slot(0));
        assert_eq!((hit(x, y, none), hit(x, y, some)), (Some(Hit::ChatNew), Some(Hit::ChatChip(0))), "the first slot is the plus until there is a chat");
        let (x, y) = at(chat_slot(2));
        assert_eq!(hit(x, y, some), Some(Hit::ChatNew));
        let full = Shown { chats: 5, ..none };
        let (x, y) = at(chat_slot(4));
        assert_eq!(hit(x, y, full), Some(Hit::ChatChip(4)));
        let (x, y) = at(chat_grip());
        assert_eq!(hit(x, y, none), Some(Hit::ChatGrip), "the grip works with or without chats");
    }

    #[test]
    fn six_tabs_share_the_strip_and_each_is_hit_where_it_is_drawn() {
        assert_eq!(Page::ALL.len(), 10);
        assert_eq!(Page::strip().len(), 6);
        assert_eq!(Page::Alerts.label(), "Alerts");
        assert_eq!(Page::ALL[6], Page::Phone);
        assert_eq!(Page::ALL[8], Page::Tasks);
        assert!(Page::ALL.windows(2).all(|p| p[0].slot() <= p[1].slot()), "the lit tab only moves one way as the pages slide");
        // The calendar and the alerts light Home, the phone lights Files.
        assert_eq!((Page::Calendar.slot(), Page::Alerts.slot(), Page::Phone.slot()), (0, 0, Page::Files.slot()));
        assert_eq!(tab(Page::Calendar).x, tab(Page::Dashboard).x);
        for pair in Page::strip().windows(2) {
            let (a, b) = (tab(pair[0]), tab(pair[1]));
            assert!(a.x + a.w < b.x, "{:?} and {:?} do not overlap", pair[0], pair[1]);
        }
        let (first, last) = (tab(Page::Dashboard), tab(Page::Tasks));
        assert!((last.x + last.w) - first.x >= 2.0 * half() - 0.01, "together they span the width");
        for page in Page::strip().iter().copied() {
            let t = tab(page);
            assert_eq!(hit(t.x + t.w / 2.0, t.y + t.h / 2.0, BOTH), Some(Hit::Floating(Floating::Page(page))), "{page:?}");
        }
        assert_eq!((slot_at(0.0), slot_at(2.0), slot_at(5.0), slot_at(6.0), slot_at(8.0)), (0.0, 0.0, 3.0, 3.0, 5.0));
        assert!((slot_at(0.5) - 0.0).abs() < 1e-6 && (slot_at(2.5) - 0.5).abs() < 1e-6, "the light slides between places");
        // The cards beside the note open the calendar and the alerts, and the note keeps what is left.
        assert!(notes().w > 200.0 && notes().x + notes().w < dash_calendar().x && dash_calendar().x + dash_calendar().w < dash_alerts().x);
        let c = dash_calendar();
        assert_eq!(hit(c.x + 10.0, c.y + 10.0, BOTH), Some(Hit::DashCalendar));
        let a = dash_alerts();
        assert_eq!(hit(a.x + 10.0, a.y + 10.0, BOTH), Some(Hit::DashAlerts));
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, BOTH), Some(Hit::NoteField));
        // The Files header: Parked is lit on the files page itself, the other three open the phone views.
        let on = Shown { page: Page::Files, ..BOTH };
        assert_eq!(hit(phone_view_button(0).x + 5.0, phone_view_button(0).y + 5.0, on), None, "Parked is where you are");
        assert_eq!(hit(phone_view_button(3).x + 5.0, phone_view_button(3).y + 5.0, on), Some(Hit::PhoneView(3)));
        let phone = Shown { page: Page::Phone, ..BOTH };
        assert_eq!(hit(phone_view_button(0).x + 5.0, phone_view_button(0).y + 5.0, phone), Some(Hit::PhoneView(0)));
        assert!(tab(Page::Tasks).w >= 58.0, "an icon and the open tab's label still fit: {}", tab(Page::Tasks).w);
        // The Tasks page: its field, Clear, and each row with its cross.
        let on = Shown { page: Page::Tasks, task_rows: 2, task_done: true, ..BOTH };
        let f = task_field();
        assert_eq!(hit(f.x + 20.0, f.y + 5.0, on), Some(Hit::TaskField));
        assert_eq!(hit(clip_clear().x + 5.0, clip_clear().y + 5.0, on), Some(Hit::TaskClear));
        let row = clip_row(1);
        assert_eq!(hit(row.x + 100.0, row.y + 5.0, on), Some(Hit::TaskItem(1)));
        assert_eq!(hit(row.x + row.w - 10.0, row.y + 5.0, on), Some(Hit::TaskDelete(1)));
        assert_eq!(hit(clip_row(2).x + 100.0, clip_row(2).y + 5.0, on), None, "no third row is drawn");
        assert_eq!(hit(clip_clear().x + 5.0, clip_clear().y + 5.0, Shown { task_done: false, ..on }), None, "no Clear without a ticked task");
    }

    #[test]
    fn the_alerts_page_answers_on_its_own_and_hides_the_dashboard() {
        let on = Shown { page: Page::Alerts, alert_rows: 2, ..BOTH };
        assert_eq!(hit(alert_row(1).x + 40.0, alert_row(1).y + 5.0, on), Some(Hit::AlertRow(1)));
        assert_eq!(hit(alert_row(2).x + 40.0, alert_row(2).y + 5.0, on), None, "rows that are not drawn");
        assert_eq!(hit(alert_clear().x + 10.0, alert_clear().y + 5.0, on), Some(Hit::AlertClear));
        assert_eq!(hit(alert_snooze().x + 10.0, alert_snooze().y + 5.0, on), Some(Hit::AlertSnooze));
        assert_eq!(hit(alert_search().x + 20.0, alert_search().y + 5.0, on), Some(Hit::AlertSearch));
        assert!(alert_search().x + alert_search().w < alert_snooze().x && alert_snooze().x + alert_snooze().w < alert_clear().x, "the header's parts sit side by side");
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, on), None, "the dashboard's parts do not answer here");
        assert_eq!(Target::from_hit(Hit::AlertSearch), Target::AlertSearch);
        assert_ne!(Target::from_hit(Hit::AlertSnooze), Target::from_hit(Hit::AlertSearch), "each lights on its own");
    }

    #[test]
    fn the_search_field_and_each_pinned_icon_answer_the_pointer_on_their_own() {
        assert_ne!(Target::from_hit(Hit::LaunchField), Target::NoteCard, "hovering the search must not move the note row");
        assert_eq!(Target::from_hit(Hit::Pinned(3)), Target::Pinned(3));
        assert!(Target::all().any(|t| t == Target::Pinned(MAX_PINNED - 1)) && Target::all().any(|t| t == Target::LaunchField));
        assert!(Target::Pinned(0).press() < -0.05 && Target::Pinned(0).hover() > 0.02, "a pinned icon grows a little and shrinks when pressed");
    }

    #[test]
    fn every_target_has_its_own_slot() {
        let mut seen = [false; Target::COUNT];
        for t in Target::all() {
            assert!(!seen[t.index()], "{t:?} shares a slot");
            seen[t.index()] = true;
        }
        // The tabs of the calendar, the alerts and the phone are gone from the strip; their places stay empty.
        for retired in [Page::Calendar, Page::Alerts, Page::Phone] {
            seen[Target::Floating(Floating::Page(retired)).index()] = true;
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(Target::from_hit(Hit::Button(Button::Next)), Target::Button(Button::Next));
        assert_eq!(Target::from_hit(Hit::Source(2)).index(), 12);
        // Buttons squash when pressed; slider thumbs swell.
        assert!(Target::Button(Button::PlayPause).press() < 0.0 && Target::Volume.press() > 0.0);
    }

    #[test]
    fn every_target_has_a_slot_of_its_own() {
        let mut seen = std::collections::HashSet::new();
        for t in Target::all() {
            assert!(t.index() < Target::COUNT, "{t:?} is out of range");
            // The clipboard and shelf rows share the same slots by design, as do a card and the player.
            if !matches!(t, Target::Player) {
                assert!(seen.insert(t.index()), "{t:?} shares a slot");
            }
        }
        assert_eq!(Target::from_hit(Hit::ClipPin(2)), Target::RowTool(RowTool::Pin, 2));
        assert_eq!(Target::from_hit(Hit::CalendarRefresh), Target::Tool(Tool::CalendarRefresh));
        assert_eq!(Target::from_hit(Hit::ShelfDelete(1)), Target::RowTool(RowTool::Delete, 1));
    }

    #[test]
    fn the_floating_buttons_and_the_clipboard_page_are_hit() {
        // With a plugin page there is a seventh tab, and every button is hit where it is drawn.
        set_plugin_tab(true);
        for f in Floating::ALL {
            let (cx, cy, _) = f.spot();
            assert_eq!(hit(cx, cy, BOTH), Some(Hit::Floating(f)));
            assert_ne!(hit(cx, cy, Shown { floating: false, ..BOTH }), Some(Hit::Floating(f)));
            if f == Floating::Update {
                assert_ne!(hit(cx, cy, Shown { update: false, ..BOTH }), Some(Hit::Floating(f)), "no update, no button");
            }
        }
        // The page buttons sit in the top strip above the cards; settings floats outside the 600-wide body.
        for f in Floating::ALL {
            let (cx, cy, r) = f.spot();
            match f {
                Floating::Settings | Floating::Update => assert!(cx.abs() - r > 300.0),
                Floating::Page(page) => {
                    let t = tab(page);
                    assert!(t.y + t.h < clock().y && t.x >= -288.01 && t.x + t.w <= 288.01, "{cx} {cy} {r}");
                }
            }
        }
        let (a, b, c) = (tab(Page::Dashboard), tab(Page::Clipboard), tab(Page::Tasks));
        assert!(a.x + a.w < b.x && b.x + b.w < c.x, "the tabs do not overlap");
        assert!((c.x + c.w) - a.x >= 480.0, "and together they span the width");
        // A click anywhere along a tab, not only its middle, switches page.
        assert_eq!(hit(a.x + 5.0, a.y + 2.0, BOTH), Some(Hit::Floating(Floating::Page(Page::Dashboard))));
        assert_eq!(hit(b.x + b.w - 5.0, b.y + b.h - 2.0, BOTH), Some(Hit::Floating(Floating::Page(Page::Clipboard))));

        let clips = Shown { page: Page::Clipboard, clip_rows: 3, ..BOTH };
        assert_eq!(hit(clip_row(1).x + 40.0, clip_row(1).y + 5.0, clips), Some(Hit::ClipRow(1)));
        assert_eq!(hit(clip_row(3).x + 40.0, clip_row(3).y + 5.0, clips), None, "rows that are not drawn");
        assert_eq!(hit(clip_row(1).x + clip_row(1).w - 10.0, clip_row(1).y + 5.0, clips), Some(Hit::ClipPin(1)));
        assert_eq!(hit(clip_search().x + 20.0, clip_search().y + 5.0, clips), Some(Hit::ClipSearch));
        assert!(clip_search().x + clip_search().w < clip_clear().x && clip_search().w > 120.0);
        assert_eq!(hit(clip_clear().x + 10.0, clip_clear().y + 5.0, clips), Some(Hit::ClipClear));
        // The dashboard's parts do not answer while the clipboard page is open.
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, clips), None);
        assert_eq!(hit(launch_field(0).x + 20.0, launch_field(0).y + 5.0, Shown { page: Page::Files, ..BOTH }), None, "nor does the search row");
        assert!(clip_row(CLIP_ROWS - 1).y + 36.0 <= clip_card().y + clip_card().h);
        assert!(clip_search().y + clip_search().h < clip_row(0).y);
    }

    #[test]
    fn the_calendar_grid_and_header_buttons_are_hit() {
        // December 2026 starts on a Tuesday (slot 1) and has 31 days.
        let on = Shown { page: Page::Calendar, calendar_grid: Some((1, 31)), ..BOTH };
        assert_eq!(calendar_day_at(cal_grid_x() + 26.0 * 1.5, CAL_GRID_Y + 5.0, 1, 31), Some(1));
        assert_eq!(calendar_day_at(cal_grid_x() + 5.0, CAL_GRID_Y + 5.0, 1, 31), None, "before the 1st");
        assert_eq!(calendar_day_at(cal_grid_x() + 26.0 * 6.5, CAL_GRID_Y + 23.0 * 3.5, 1, 31), Some(27), "Sunday of the fourth row");
        assert_eq!(calendar_day_at(cal_grid_x() + 26.0 * 5.5, CAL_GRID_Y + 23.0 * 4.5, 1, 31), None, "past the 31st");
        assert_eq!(hit(cal_grid_x() + 40.0, CAL_GRID_Y + 5.0, on), Some(Hit::CalendarDay(1)));
        assert_eq!(hit(cal_prev().x + 5.0, cal_prev().y + 5.0, on), Some(Hit::CalendarPrev));
        assert_eq!(hit(cal_next().x + 5.0, cal_next().y + 5.0, on), Some(Hit::CalendarNext));
        assert_eq!(hit(cal_today().x + 5.0, cal_today().y + 5.0, on), Some(Hit::CalendarToday));
        assert_eq!(hit(cal_refresh().x + 5.0, cal_refresh().y + 5.0, on), Some(Hit::CalendarRefresh));
        assert!(cal_next().x + cal_next().w <= cal_grid_x() + 7.0 * CAL_CELL.0 + 28.0);
        assert!(cal_refresh().x + cal_refresh().w < cal_today().x);
        assert!(CAL_GRID_Y + 6.0 * CAL_CELL.1 <= clip_card().y + clip_card().h);
    }

    #[test]
    fn the_shelf_rows_have_their_buttons() {
        let on = Shown { page: Page::Files, shelf_rows: 2, ..BOTH };
        let row = shelf_row(1);
        assert_eq!(hit(row.x + 60.0, row.y + 5.0, on), Some(Hit::ShelfItem(1)));
        assert_eq!(hit(row.x + row.w - 10.0, row.y + 5.0, on), Some(Hit::ShelfDelete(1)));
        assert_eq!(hit(row.x + row.w - 55.0, row.y + 5.0, on), Some(Hit::ShelfCopy(1)));
        assert_eq!(hit(row.x + row.w - 85.0, row.y + 5.0, on), Some(Hit::ShelfReveal(1)));
        assert_eq!(hit(clip_clear().x + 5.0, clip_clear().y + 5.0, on), Some(Hit::ShelfClear));
        assert_eq!(hit(clip_clear().x + 5.0, clip_clear().y + 5.0, Shown { shelf_rows: 0, ..on }), None);
    }

    #[test]
    fn the_agents_reload_button_is_hit_only_when_shown() {
        let on = Shown { page: Page::Agents, agent_reload: true, ..BOTH };
        assert_eq!(hit(agent_reload().x + 5.0, agent_reload().y + 5.0, on), Some(Hit::AgentReload));
        assert_eq!(hit(agent_reload().x + 5.0, agent_reload().y + 5.0, Shown { agent_reload: false, ..on }), Some(Hit::AgentNext));
        assert_eq!(hit(clip_card().x + 300.0, clip_card().y + 100.0, on), Some(Hit::AgentNext));
    }

    #[test]
    fn the_calendar_connect_buttons_are_hit_only_when_shown() {
        let on = Shown { page: Page::Calendar, calendar_connect: true, ..BOTH };
        assert_eq!(hit(cal_open().x + 10.0, cal_open().y + 5.0, on), Some(Hit::CalendarOpen));
        assert_eq!(hit(cal_paste().x + 10.0, cal_paste().y + 5.0, on), Some(Hit::CalendarPaste));
        assert_eq!(hit(cal_paste().x + 10.0, cal_paste().y + 5.0, Shown { calendar_connect: false, ..on }), None);
        assert!(cal_open().x + cal_open().w < cal_paste().x && cal_paste().x + cal_paste().w <= clip_card().x + clip_card().w - 16.0);
    }

    #[test]
    fn the_search_row_answers_and_the_cards_sit_below_it() {
        let field = launch_field(0);
        assert_eq!(hit(field.x + 20.0, field.y + 5.0, BOTH), Some(Hit::LaunchField));
        assert!(clock().y >= field.y + SEARCH_H, "the cards start under the row");
        assert!(launch_field(3).w < launch_field(0).w, "pinned icons take room from the field");
        assert!((launch_field(0).w - 2.0 * half()).abs() < 0.01, "with none the field spans the width");
    }

    #[test]
    fn pinned_icons_are_hit_only_when_drawn() {
        let three = Shown { pinned: 3, ..BOTH };
        let slot = pinned_slot(2, 3);
        assert_eq!(hit(slot.x + 5.0, slot.y + 5.0, three), Some(Hit::Pinned(2)));
        assert_ne!(hit(slot.x + 5.0, slot.y + 5.0, Shown { pinned: 2, ..BOTH }), Some(Hit::Pinned(2)), "only two are drawn");
        assert!(launch_field(3).x + launch_field(3).w <= pinned_slot(0, 3).x);
        assert!(pinned_slot(2, 3).x + pinned_slot(2, 3).w <= half() + 0.01);
    }

    #[test]
    fn result_rows_replace_the_cards() {
        let rows = Shown { launch_rows: 3, ..BOTH };
        let r = launch_row(1);
        assert_eq!(hit(r.x + 30.0, r.y + 5.0, rows), Some(Hit::LaunchRow(1)));
        assert_eq!(hit(r.x + r.w - 10.0, r.y + 5.0, rows), Some(Hit::LaunchPin(1)));
        assert_eq!(hit(launch_row(3).x + 30.0, launch_row(3).y + 5.0, rows), None, "rows that are not drawn");
        assert_eq!(hit(clock().x + 20.0, clock().y + clock().h - 8.0, rows), None, "the cards are hidden under the rows");
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, rows), None);
        let field = launch_field(0);
        assert_eq!(hit(field.x + 20.0, field.y + 5.0, rows), Some(Hit::LaunchField), "the field stays");
        assert!(launch_row(LAUNCH_ROWS - 1).y + launch_row(0).h <= 302.0 + BAR + SEARCH_SHIFT - EDGE);
    }

    #[test]
    fn the_note_row_answers_on_the_dashboard_only_when_drawn() {
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, BOTH), Some(Hit::NoteField));
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, Shown { note: false, ..BOTH }), None);
        assert_eq!(hit(notes().x + 30.0, notes().y + 10.0, Shown { page: Page::Clipboard, ..BOTH }), None);
    }

    #[test]
    fn the_floating_region_stays_inside_the_canvas() {
        for scale in [1.0, 1.5] {
            for shape in floating_region(760.0, scale, 2.0, true) {
                assert!(shape.iter().all(|p| p.0 >= 0.0 && p.0 <= 760.0 * scale && p.1 >= 0.0 && p.1 <= 505.0 * scale));
            }
        }
        // Only the settings button is outside the body: its circle, and a strip across the gap to the body.
        assert_eq!(floating_region(760.0, 1.0, 0.0, false).len(), 2);
        assert_eq!(floating_region(760.0, 1.0, 0.0, true).len(), 4, "the update button has its own strip");
    }

    #[test]
    fn a_slider_clamps_to_its_ends() {
        assert_eq!(volume().value_at(volume().x0 - 50.0), 0.0);
        assert_eq!(volume().value_at(volume().x1 + 50.0), 1.0);
        assert!((volume().value_at((volume().x0 + volume().x1) / 2.0) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn the_layout_holds_together_at_every_width() {
        for w in [OPEN_W_RANGE.0, DEFAULT_OPEN_W, OPEN_W_RANGE.1] {
            set_open_width(w);
            let (c, we, sy, m) = (clock(), weather(), system(), media());
            // The three cards fill the row with the same gap between them and at both ends.
            assert!((we.x - (c.x + c.w) - GAP).abs() < 0.01 && (sy.x - (we.x + we.w) - GAP).abs() < 0.01, "{w}");
            assert!((sy.x + sy.w - half()).abs() < 0.01 && (c.x + half()).abs() < 0.01);
            assert!((m.w - 2.0 * half()).abs() < 0.01 && (open_width() - (m.w + 2.0 * EDGE)).abs() < 0.01);
            // The player's buttons and progress line fit in its row, apart.
            let (prev, play, next) = (Button::Previous.spot(), Button::PlayPause.spot(), Button::Next.spot());
            assert!(prev.0 + prev.2 < play.0 - play.2 && play.0 + play.2 < next.0 - next.2 && next.0 + next.2 <= m.x + m.w, "{w}");
            assert!(seek().x1 < prev.0 - prev.2 - 8.0 && seek().x1 - seek().x0 > 150.0, "{w}");
            // The floating settings button stays inside the canvas, and every tab inside the body.
            let (cx, _, r) = Floating::Settings.spot();
            assert!(cx + r * BUBBLE_ROOM <= crate::island::CANVAS_W / 2.0, "{w}");
            for page in Page::ALL {
                let t = tab(page);
                assert!(t.x >= -half() - 0.01 && t.x + t.w <= half() + 0.01 || page == Page::Plugin);
            }
            set_plugin_tab(true);
            for page in Page::strip().iter().copied() {
                let t = tab(page);
                assert!(t.x >= -half() - 0.01 && t.x + t.w <= half() + 0.01, "{page:?} at {w}");
            }
            set_plugin_tab(false);
        }
        set_open_width(DEFAULT_OPEN_W);
    }
}
