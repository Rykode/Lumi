/// A card of the open notch's dashboard. `x` is measured from the notch's centre, `y` from its top.
#[derive(Clone, Copy)]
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

pub const CLOCK: Card = Card { x: -248.0, y: 14.0 + BAR, w: 200.0, h: 140.0 };
pub const WEATHER: Card = Card { x: -40.0, y: 14.0 + BAR, w: 152.0, h: 140.0 };
pub const SYSTEM: Card = Card { x: 120.0, y: 14.0 + BAR, w: 128.0, h: 140.0 };
/// The music player, a full-width row under the other cards.
pub const MEDIA: Card = Card { x: -248.0, y: 162.0 + BAR, w: 496.0, h: 66.0 };
/// How far the docks (and the bottom of the body) move up when the player row is not shown.
pub const PLAYER_SHIFT: f32 = MEDIA.h + 8.0;
/// Where a dock starts: under the player row.
pub const DOCK_Y: f32 = 236.0 + BAR;

/// More detail for one part of the dashboard, shown under the player when its card is clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dock {
    Clock,
    Weather,
    System,
    /// The volume slider, opened from the player row.
    Music,
}

impl Dock {
    pub fn height(self) -> f32 {
        match self {
            Dock::Clock => 204.0,
            Dock::Weather | Dock::System => 84.0,
            Dock::Music => DOCK_HEADER,
        }
    }

    pub fn card(self) -> Card {
        Card { x: -248.0, y: DOCK_Y, w: 496.0, h: self.height() }
    }

    /// The card that opens this dock, if any.
    pub fn source(self) -> Option<Card> {
        match self {
            Dock::Clock => Some(CLOCK),
            Dock::Weather => Some(WEATHER),
            Dock::System => Some(SYSTEM),
            Dock::Music => None,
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
        let y = MEDIA.y + 33.0;
        match self {
            Button::Previous => (MEDIA.x + 380.0, y, 15.0),
            Button::PlayPause => (MEDIA.x + 426.0, y, 19.0),
            Button::Next => (MEDIA.x + 472.0, y, 15.0),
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
pub const SEEK: Slider = Slider { x0: MEDIA.x + 72.0, x1: MEDIA.x + 292.0, y: MEDIA.y + 52.0 };
/// Height of the volume dock's first row; the audio sources open below it.
pub const DOCK_HEADER: f32 = 44.0;
pub const SOURCE_ROW: f32 = 26.0;
pub const MAX_SOURCES: usize = 6;

/// Extra dock height for `rows` audio sources.
pub fn sources_height(rows: usize) -> f32 {
    8.0 + rows.clamp(1, MAX_SOURCES) as f32 * SOURCE_ROW + 6.0
}

/// The music app's volume, in the volume dock's first row.
pub const VOLUME: Slider = Slider { x0: -248.0 + 58.0, x1: -248.0 + 352.0, y: DOCK_Y + 22.0 };

/// One audio source's volume, in the list that opens under the first row.
pub fn source_slider(i: usize) -> Slider {
    Slider { x0: -248.0 + 130.0, x1: -248.0 + 352.0, y: DOCK_Y + DOCK_HEADER + 8.0 + SOURCE_ROW * (i as f32 + 0.5) }
}

/// The arrow that opens the audio sources: centre and hit radius.
pub const ARROW: (f32, f32, f32) = (-248.0 + 458.0, DOCK_Y + 22.0, 15.0);

/// The city name on the weather card: clicking it changes the city.
pub const CITY_LINE: Card = Card { x: WEATHER.x + 8.0, y: WEATHER.y + 96.0, w: 136.0, h: 24.0 };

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
    /// The rest of the player row, which opens and closes the volume dock.
    Player,
    /// One of the three top cards, which open and close their dock.
    Card(Dock),
    Floating(Floating),
    /// Entry `i` of the clipboard history.
    ClipRow(usize),
    /// The pin on entry `i`, and the search field.
    ClipPin(usize),
    ClipSearch,
    ClipClear,
    /// The Agents page's widget: a click shows the next tool.
    AgentNext,
    /// The note being typed, a note to copy, and the cross that deletes one.
    NoteField,
    NoteRow(usize),
    NoteDelete(usize),
    /// A parked file or folder, and the cross that takes it off the shelf.
    ShelfItem(usize),
    ShelfDelete(usize),
    /// The calendar page's buttons: open Google Calendar, paste the copied address.
    CalendarOpen,
    CalendarPaste,
}

/// A part of the open notch that answers the pointer with a bubbly swell and squash.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Button(Button),
    Arrow,
    Player,
    Card(Dock),
    Seek,
    Volume,
    Source(usize),
    Floating(Floating),
    ClipRow(usize),
    ClipClear,
    AgentCard,
}

/// Rows of any list that swell on hover.
const ROW_SLOTS: usize = 6;

impl Target {
    pub const COUNT: usize = 25 + ROW_SLOTS;

    pub fn index(self) -> usize {
        match self {
            Target::Button(Button::Previous) => 0,
            Target::Button(Button::PlayPause) => 1,
            Target::Button(Button::Next) => 2,
            Target::Arrow => 3,
            Target::Player | Target::Card(Dock::Music) => 4,
            Target::Card(Dock::Clock) => 5,
            Target::Card(Dock::Weather) => 6,
            Target::Card(Dock::System) => 7,
            Target::Seek => 8,
            Target::Volume => 9,
            Target::Source(i) => 10 + i.min(MAX_SOURCES - 1),
            Target::Floating(Floating::Page(Page::Dashboard)) => 16,
            Target::Floating(Floating::Page(Page::Clipboard)) => 17,
            Target::Floating(Floating::Settings) => 18,
            Target::ClipClear => 19,
            Target::AgentCard => 21 + ROW_SLOTS,
            Target::Floating(Floating::Page(Page::Calendar)) => 22 + ROW_SLOTS,
            Target::Floating(Floating::Page(Page::Notes)) => 23 + ROW_SLOTS,
            Target::Floating(Floating::Page(Page::Files)) => 24 + ROW_SLOTS,
            Target::ClipRow(i) => 20 + i.min(ROW_SLOTS - 1),
            Target::Floating(Floating::Page(Page::Agents)) => 20 + ROW_SLOTS,
        }
    }

    pub fn all() -> impl Iterator<Item = Target> {
        [Target::Button(Button::Previous), Target::Button(Button::PlayPause), Target::Button(Button::Next), Target::Arrow, Target::Player, Target::Card(Dock::Clock), Target::Card(Dock::Weather), Target::Card(Dock::System), Target::Seek, Target::Volume]
            .into_iter()
            .chain((0..MAX_SOURCES).map(Target::Source))
            .chain(Floating::ALL.into_iter().map(Target::Floating))
            .chain([Target::ClipClear, Target::AgentCard])
            .chain((0..ROW_SLOTS).map(Target::ClipRow))
    }

    /// How much bigger it gets while the pointer is over it (0.1 = 10 %).
    pub fn hover(self) -> f32 {
        match self {
            Target::Button(_) => 0.10,
            Target::Arrow => 0.12,
            Target::Player | Target::Card(_) => 0.012,
            Target::Seek | Target::Volume | Target::Source(_) => 0.25,
            Target::Floating(Floating::Settings) => 0.12,
            Target::Floating(Floating::Page(_)) => 0.025,
            Target::ClipClear => 0.08,
            Target::AgentCard => 0.01,
            Target::ClipRow(_) => 0.012,
        }
    }

    /// The same while pressed: buttons squash, slider thumbs swell.
    pub fn press(self) -> f32 {
        match self {
            Target::Button(_) => -0.16,
            Target::Arrow => -0.18,
            Target::Player | Target::Card(_) => -0.025,
            Target::Seek | Target::Volume | Target::Source(_) => 0.5,
            Target::Floating(Floating::Settings) => -0.18,
            Target::Floating(Floating::Page(_)) => -0.05,
            Target::ClipClear => -0.14,
            Target::AgentCard => -0.015,
            Target::ClipRow(_) => -0.03,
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
            Hit::ClipPin(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::ClipSearch => Target::AgentCard,
            Hit::AgentNext | Hit::NoteField => Target::AgentCard,
            Hit::NoteRow(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
            Hit::NoteDelete(_) | Hit::ShelfDelete(_) | Hit::CalendarOpen | Hit::CalendarPaste => Target::ClipClear,
            Hit::ShelfItem(i) => Target::ClipRow(i.min(ROW_SLOTS - 1)),
        }
    }
}

/// The pages of the open notch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Dashboard,
    Clipboard,
    Agents,
    Calendar,
    Notes,
    Files,
}

impl Page {
    pub const ALL: [Page; 6] = [Page::Dashboard, Page::Clipboard, Page::Agents, Page::Calendar, Page::Notes, Page::Files];

    /// The position of the page in the row of tabs, which is also where it sits while sliding.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Home",
            Page::Clipboard => "Clipboard",
            Page::Agents => "Agents",
            Page::Calendar => "Calendar",
            Page::Notes => "Notes",
            Page::Files => "Files",
        }
    }
}

/// A round button: the page buttons sit in the open notch's top strip, settings floats beside it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Floating {
    Page(Page),
    Settings,
}

/// A page button: the tabs share the width of the top strip.
pub fn tab(page: Page) -> Card {
    let count = Page::ALL.len() as f32;
    let w = (496.0 - GAP * (count - 1.0)) / count;
    Card { x: -248.0 + page.index() as f32 * (w + GAP), y: EDGE, w, h: 36.0 }
}

/// How far the pages slide when they change: the width of the body.
pub const SLIDE: f32 = 520.0;

impl Floating {
    pub const ALL: [Floating; 7] = [Floating::Page(Page::Dashboard), Floating::Page(Page::Clipboard), Floating::Page(Page::Agents), Floating::Page(Page::Calendar), Floating::Page(Page::Notes), Floating::Page(Page::Files), Floating::Settings];

    /// Centre and radius, in DIPs from the notch's centre.
    pub fn spot(self) -> (f32, f32, f32) {
        match self {
            Floating::Page(page) => {
                let t = tab(page);
                (t.x + t.w / 2.0, t.y + t.h / 2.0, t.h / 2.0)
            }
            Floating::Settings => (296.0, 34.0, 17.0),
        }
    }
}

/// How much bigger than its button the region around it is, so a button swelling under the
/// pointer (and bouncing on release) is not cut off by the window region.
pub const BUBBLE_ROOM: f32 = 1.25;

/// Outlines (in pixels) of the buttons outside the body and of the strips joining each to it, so
/// the pointer can cross the gap without leaving the window and closing the notch.
pub fn floating_region(canvas_w: f32, scale: f32, grow: f32) -> Vec<Vec<(f32, f32)>> {
    let mid = canvas_w / 2.0;
    Floating::ALL
        .into_iter()
        .filter(|f| f.spot().0.abs() > 260.0)
        .flat_map(|f| {
            let (cx, cy, r) = f.spot();
            let wide = r * BUBBLE_ROOM + grow;
            let r = r + grow;
            let circle: Vec<(f32, f32)> = (0..24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    ((mid + cx + wide * a.cos()) * scale, (cy + wide * a.sin()) * scale)
                })
                .collect();
            let (from, to) = (mid + cx.signum() * 240.0, mid + cx);
            let strip = vec![(from * scale, (cy - r) * scale), (to * scale, (cy - r) * scale), (to * scale, (cy + r) * scale), (from * scale, (cy + r) * scale)];
            [circle, strip]
        })
        .collect()
}

/// The clipboard page: one card holding a header and the newest entries.
pub const CLIP_CARD: Card = Card { x: -248.0, y: 14.0 + BAR, w: 496.0, h: 214.0 };
pub const CLIP_CLEAR: Card = Card { x: 248.0 - 82.0, y: 14.0 + BAR + 8.0, w: 70.0, h: 28.0 };
pub const CLIP_SEARCH: Card = Card { x: -248.0 + 112.0, y: 14.0 + BAR + 8.0, w: 248.0 - 82.0 - 8.0 - (-248.0 + 112.0), h: 28.0 };
pub const CLIP_ROWS: usize = 4;

/// The buttons that connect the calendar, in the agenda column.
pub const CAL_OPEN: Card = Card { x: -16.0, y: 14.0 + BAR + 146.0, w: 132.0, h: 28.0 };
pub const CAL_PASTE: Card = Card { x: 124.0, y: 14.0 + BAR + 146.0, w: 108.0, h: 28.0 };

/// The Notes page: a field to type in, and the newest notes under it.
pub const NOTE_FIELD: Card = Card { x: -236.0, y: 14.0 + BAR + 38.0, w: 472.0, h: 30.0 };
pub const NOTE_ROWS: usize = 5;

/// The Files page: the parked items in rows.
pub const SHELF_ROWS: usize = 5;

pub fn shelf_row(i: usize) -> Card {
    Card { x: -236.0, y: 14.0 + BAR + 44.0 + 32.0 * i as f32, w: 472.0, h: 28.0 }
}

pub fn note_row(i: usize) -> Card {
    Card { x: -236.0, y: 14.0 + BAR + 78.0 + 26.0 * i as f32, w: 472.0, h: 24.0 }
}

pub fn clip_row(i: usize) -> Card {
    Card { x: -248.0 + 12.0, y: 14.0 + BAR + 46.0 + 40.0 * i as f32, w: 472.0, h: 36.0 }
}

/// Which parts of the open notch are drawn, and so can be hit.
#[derive(Clone, Copy)]
pub struct Shown {
    pub player: bool,
    pub cards: bool,
    /// The dock that is open and drawn, if any.
    pub dock: Option<Dock>,
    /// How many audio source rows are drawn under the volume dock's first row.
    pub sources: usize,
    /// The round buttons beside the notch.
    pub floating: bool,
    pub page: Page,
    /// How many clipboard rows are drawn.
    pub clip_rows: usize,
    /// How many notes are drawn.
    pub note_rows: usize,
    /// How many parked items are drawn.
    pub shelf_rows: usize,
    /// Whether the calendar page shows its connect buttons.
    pub calendar_connect: bool,
}

pub fn hit(dx: f32, dy: f32, shown: Shown) -> Option<Hit> {
    if shown.floating {
        for f in Floating::ALL {
            let (cx, cy, r) = f.spot();
            let on = match f {
                Floating::Page(page) => tab(page).contains(dx, dy),
                Floating::Settings => (dx - cx).powi(2) + (dy - cy).powi(2) <= r * r,
            };
            if on {
                return Some(Hit::Floating(f));
            }
        }
    }
    if shown.page == Page::Calendar {
        if shown.calendar_connect {
            if CAL_OPEN.contains(dx, dy) {
                return Some(Hit::CalendarOpen);
            }
            if CAL_PASTE.contains(dx, dy) {
                return Some(Hit::CalendarPaste);
            }
        }
        return None;
    }
    if shown.page == Page::Files {
        return (0..shown.shelf_rows.min(SHELF_ROWS)).find_map(|i| {
            let row = shelf_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 30.0 {
                Some(Hit::ShelfDelete(i))
            } else {
                Some(Hit::ShelfItem(i))
            }
        });
    }
    if shown.page == Page::Notes {
        if NOTE_FIELD.contains(dx, dy) {
            return Some(Hit::NoteField);
        }
        return (0..shown.note_rows.min(NOTE_ROWS)).find_map(|i| {
            let row = note_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 30.0 {
                Some(Hit::NoteDelete(i))
            } else {
                Some(Hit::NoteRow(i))
            }
        });
    }
    if shown.page == Page::Agents {
        return CLIP_CARD.contains(dx, dy).then_some(Hit::AgentNext);
    }
    if shown.page == Page::Clipboard {
        if CLIP_CLEAR.contains(dx, dy) {
            return Some(Hit::ClipClear);
        }
        if CLIP_SEARCH.contains(dx, dy) {
            return Some(Hit::ClipSearch);
        }
        return (0..shown.clip_rows.min(CLIP_ROWS)).find_map(|i| {
            let row = clip_row(i);
            if !row.contains(dx, dy) {
                None
            } else if dx >= row.x + row.w - 44.0 {
                Some(Hit::ClipPin(i))
            } else {
                Some(Hit::ClipRow(i))
            }
        });
    }
    for button in Button::ALL.into_iter().filter(|_| shown.player) {
        let (cx, cy, r) = button.spot();
        if (dx - cx).powi(2) + (dy - cy).powi(2) <= r * r {
            return Some(Hit::Button(button));
        }
    }
    if shown.dock == Some(Dock::Music) {
        let (ax, ay, r) = ARROW;
        if (dx - ax).powi(2) + (dy - ay).powi(2) <= r * r {
            return Some(Hit::Arrow);
        }
        if VOLUME.hit(dx, dy) {
            return Some(Hit::Volume);
        }
        if let Some(i) = (0..shown.sources).find(|&i| source_slider(i).hit(dx, dy)) {
            return Some(Hit::Source(i));
        }
    }
    if shown.player && SEEK.hit(dx, dy) {
        return Some(Hit::Seek);
    }
    if shown.player && MEDIA.contains(dx, dy) {
        return Some(Hit::Player);
    }
    if shown.cards {
        return [Dock::Clock, Dock::Weather, Dock::System]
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
        let cards = [CLOCK, WEATHER, SYSTEM];
        for c in cards.into_iter().chain([MEDIA]) {
            assert!(c.x >= -260.0 + EDGE - 0.01 && c.x + c.w <= 260.0 - EDGE + 0.01);
            assert!(c.y >= 12.0 && c.y + c.h <= 240.0 + BAR - EDGE + 0.01);
        }
        assert!((DOCK_Y - (MEDIA.y + MEDIA.h) - 8.0).abs() < 0.01);
        for dock in [Dock::Clock, Dock::Weather, Dock::System, Dock::Music] {
            let card = dock.card();
            assert!(card.x >= -260.0 + EDGE - 0.01 && card.x + card.w <= 260.0 - EDGE + 0.01);
        }
        for pair in cards.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].w);
            assert!((gap - 8.0).abs() < 0.01, "gap {gap}");
        }
        assert!((MEDIA.y - (CLOCK.y + CLOCK.h) - 8.0).abs() < 0.01);
        assert!(WEATHER.contains(0.0, 60.0));
        assert!(!WEATHER.contains(-100.0, 60.0));
    }

    const BOTH: Shown = Shown {
        player: true,
        cards: true,
        dock: Some(Dock::Music),
        sources: 3,
        floating: true,
        page: Page::Dashboard,
        clip_rows: 0,
        note_rows: 0,
        shelf_rows: 0,
        calendar_connect: false,
    };

    #[test]
    fn buttons_sit_inside_the_player_and_do_not_overlap() {
        for b in Button::ALL {
            let (cx, cy, r) = b.spot();
            assert!(MEDIA.contains(cx - r, cy - r) && MEDIA.contains(cx + r, cy + r), "{b:?}");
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
        assert_eq!(hit(mid(SEEK), SEEK.y, BOTH), Some(Hit::Seek));
        assert_eq!(hit(mid(VOLUME), VOLUME.y, BOTH), Some(Hit::Volume));
        assert_eq!(hit(MEDIA.x + 40.0, MEDIA.y + 33.0, BOTH), Some(Hit::Player));
        // Parts that are not drawn cannot be hit.
        let no_dock = Shown { dock: None, ..BOTH };
        assert_eq!(hit(mid(VOLUME), VOLUME.y, no_dock), None);
        // The volume slider belongs to the music dock only.
        assert_eq!(hit(mid(VOLUME), VOLUME.y, Shown { dock: Some(Dock::Clock), ..BOTH }), None);
        assert_eq!(hit(mid(SEEK), SEEK.y, Shown { player: false, ..BOTH }), None);
        assert_eq!(hit(0.0, 0.0, BOTH), None);
    }

    #[test]
    fn the_top_cards_open_their_docks() {
        assert_eq!(hit(CLOCK.x + 20.0, CLOCK.y + 20.0, BOTH), Some(Hit::Card(Dock::Clock)));
        assert_eq!(hit(WEATHER.x + 20.0, WEATHER.y + 20.0, BOTH), Some(Hit::Card(Dock::Weather)));
        assert_eq!(hit(SYSTEM.x + 20.0, SYSTEM.y + 20.0, BOTH), Some(Hit::Card(Dock::System)));
        assert_eq!(hit(CLOCK.x + 20.0, CLOCK.y + 20.0, Shown { cards: false, ..BOTH }), None);
        assert!(WEATHER.contains(CITY_LINE.x, CITY_LINE.y) && WEATHER.contains(CITY_LINE.x + CITY_LINE.w, CITY_LINE.y + CITY_LINE.h));
    }

    #[test]
    fn the_arrow_and_source_rows_belong_to_the_volume_dock() {
        let (ax, ay, _) = ARROW;
        assert_eq!(hit(ax, ay, BOTH), Some(Hit::Arrow));
        assert_eq!(hit(ax, ay, Shown { dock: Some(Dock::Clock), ..BOTH }), None);
        let row = |i: usize| (source_slider(i).x0 + 50.0, source_slider(i).y);
        for i in 0..3 {
            assert_eq!(hit(row(i).0, row(i).1, BOTH), Some(Hit::Source(i)));
        }
        // Rows that are not drawn cannot be hit, and rows do not touch the first row's slider.
        assert_eq!(hit(row(3).0, row(3).1, BOTH), None);
        assert_eq!(hit(row(0).0, row(0).1, Shown { sources: 0, ..BOTH }), None);
        assert!(source_slider(0).y - VOLUME.y >= 22.0);
        // The arrow does not overlap the first slider or its percentage.
        assert!(ARROW.0 - ARROW.2 > VOLUME.x1 + 8.0);
        assert!(sources_height(MAX_SOURCES) > sources_height(1));
        assert_eq!(sources_height(0), sources_height(1));
    }

    #[test]
    fn every_target_has_its_own_slot() {
        let mut seen = [false; Target::COUNT];
        for t in Target::all() {
            assert!(!seen[t.index()], "{t:?} shares a slot");
            seen[t.index()] = true;
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(Target::from_hit(Hit::Button(Button::Next)), Target::Button(Button::Next));
        assert_eq!(Target::from_hit(Hit::Source(2)).index(), 12);
        // Buttons squash when pressed; slider thumbs swell.
        assert!(Target::Button(Button::PlayPause).press() < 0.0 && Target::Volume.press() > 0.0);
    }

    #[test]
    fn the_floating_buttons_and_the_clipboard_page_are_hit() {
        for f in Floating::ALL {
            let (cx, cy, _) = f.spot();
            assert_eq!(hit(cx, cy, BOTH), Some(Hit::Floating(f)));
            assert_ne!(hit(cx, cy, Shown { floating: false, ..BOTH }), Some(Hit::Floating(f)));
        }
        // The page buttons sit in the top strip above the cards; settings floats outside the 520-wide body.
        for f in Floating::ALL {
            let (cx, cy, r) = f.spot();
            match f {
                Floating::Settings => assert!(cx.abs() - r > 260.0),
                Floating::Page(page) => {
                    let t = tab(page);
                    assert!(t.y + t.h < CLOCK.y && t.x >= -248.01 && t.x + t.w <= 248.01, "{cx} {cy} {r}");
                }
            }
        }
        let (a, b, c) = (tab(Page::Dashboard), tab(Page::Clipboard), tab(Page::Files));
        assert!(a.x + a.w < b.x && b.x + b.w < c.x, "the tabs do not overlap");
        assert!((c.x + c.w) - a.x >= 480.0, "and together they span the width");
        // A click anywhere along a tab, not only its middle, switches page.
        assert_eq!(hit(a.x + 5.0, a.y + 2.0, BOTH), Some(Hit::Floating(Floating::Page(Page::Dashboard))));
        assert_eq!(hit(b.x + b.w - 5.0, b.y + b.h - 2.0, BOTH), Some(Hit::Floating(Floating::Page(Page::Clipboard))));

        let clips = Shown { page: Page::Clipboard, clip_rows: 3, ..BOTH };
        assert_eq!(hit(clip_row(1).x + 40.0, clip_row(1).y + 5.0, clips), Some(Hit::ClipRow(1)));
        assert_eq!(hit(clip_row(3).x + 40.0, clip_row(3).y + 5.0, clips), None, "rows that are not drawn");
        assert_eq!(hit(clip_row(1).x + clip_row(1).w - 10.0, clip_row(1).y + 5.0, clips), Some(Hit::ClipPin(1)));
        assert_eq!(hit(CLIP_SEARCH.x + 20.0, CLIP_SEARCH.y + 5.0, clips), Some(Hit::ClipSearch));
        const { assert!(CLIP_SEARCH.x + CLIP_SEARCH.w < CLIP_CLEAR.x && CLIP_SEARCH.w > 120.0) };
        assert_eq!(hit(CLIP_CLEAR.x + 10.0, CLIP_CLEAR.y + 5.0, clips), Some(Hit::ClipClear));
        // The dashboard's parts do not answer while the clipboard page is open.
        assert_eq!(hit(CLOCK.x + 20.0, CLOCK.y + 20.0, clips), None);
        assert!(clip_row(CLIP_ROWS - 1).y + 36.0 <= CLIP_CARD.y + CLIP_CARD.h);
        assert!(CLIP_SEARCH.y + CLIP_SEARCH.h < clip_row(0).y);
    }

    #[test]
    fn the_calendar_connect_buttons_are_hit_only_when_shown() {
        let on = Shown { page: Page::Calendar, calendar_connect: true, ..BOTH };
        assert_eq!(hit(CAL_OPEN.x + 10.0, CAL_OPEN.y + 5.0, on), Some(Hit::CalendarOpen));
        assert_eq!(hit(CAL_PASTE.x + 10.0, CAL_PASTE.y + 5.0, on), Some(Hit::CalendarPaste));
        assert_eq!(hit(CAL_PASTE.x + 10.0, CAL_PASTE.y + 5.0, Shown { calendar_connect: false, ..on }), None);
        const { assert!(CAL_OPEN.x + CAL_OPEN.w < CAL_PASTE.x && CAL_PASTE.x + CAL_PASTE.w <= CLIP_CARD.x + CLIP_CARD.w - 16.0) };
    }

    #[test]
    fn the_notes_page_has_a_field_rows_and_delete_crosses() {
        let notes = Shown { page: Page::Notes, note_rows: 2, ..BOTH };
        assert_eq!(hit(NOTE_FIELD.x + 20.0, NOTE_FIELD.y + 10.0, notes), Some(Hit::NoteField));
        let row = note_row(1);
        assert_eq!(hit(row.x + 40.0, row.y + 10.0, notes), Some(Hit::NoteRow(1)));
        assert_eq!(hit(row.x + row.w - 10.0, row.y + 10.0, notes), Some(Hit::NoteDelete(1)));
        assert_eq!(hit(note_row(2).x + 40.0, note_row(2).y + 10.0, notes), None, "no third note");
        assert!(note_row(NOTE_ROWS - 1).y + 24.0 <= CLIP_CARD.y + CLIP_CARD.h);
    }

    #[test]
    fn the_floating_region_stays_inside_the_canvas() {
        for scale in [1.0, 1.5] {
            for shape in floating_region(680.0, scale, 2.0) {
                assert!(shape.iter().all(|p| p.0 >= 0.0 && p.0 <= 680.0 * scale && p.1 >= 0.0 && p.1 <= 505.0 * scale));
            }
        }
        // Only the settings button is outside the body: its circle, and a strip across the gap to the body.
        assert_eq!(floating_region(680.0, 1.0, 0.0).len(), 2);
    }

    #[test]
    fn a_slider_clamps_to_its_ends() {
        assert_eq!(VOLUME.value_at(VOLUME.x0 - 50.0), 0.0);
        assert_eq!(VOLUME.value_at(VOLUME.x1 + 50.0), 1.0);
        assert!((VOLUME.value_at((VOLUME.x0 + VOLUME.x1) / 2.0) - 0.5).abs() < 1e-5);
    }
}
