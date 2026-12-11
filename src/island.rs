//! Island state, sizes and shape. Pure logic, sizes in device-independent pixels (DIPs).

use std::f32::consts::{FRAC_PI_2, PI};

use crate::dashboard::{self, Card, Glance, Page, glance_y};
use crate::spectrum::Spectrum;
use crate::spring::Spring;

/// Fixed size of the window the island is drawn inside.
pub const CANVAS_W: f32 = 760.0;
pub const CANVAS_H: f32 = 628.0;

/// The size of the open island with nothing opened under the player.
fn expanded() -> (f32, f32) {
    (dashboard::open_width(), 302.0 + dashboard::BAR + dashboard::SEARCH_SHIFT)
}
/// What shows of the island while it is hidden: a small wide bar at the top.
const NUDGE: (f32, f32) = (72.0, 4.0);
/// The area around it that brings the notch out, and how long the pointer stays before it opens.
const HOT_ZONE: (f32, f32) = (170.0, 6.0);
const PEEK_DELAY: std::time::Duration = std::time::Duration::from_millis(350);
/// How long the pointer stays on the notch before it opens while buttons are beside it.
const BUTTON_DWELL: std::time::Duration = std::time::Duration::from_millis(500);
const ARC_STEPS: usize = 16;
/// How far the bottom ripples reach beyond the body, in DIPs: the window region leaves room for it.
pub const WAVE_ROOM: f32 = 4.0;
/// One row of the notification list and the room between rows, in DIPs.
pub const NOTICE_ROW_H: f32 = 62.0;
pub const NOTICE_ROW_GAP: f32 = 6.0;
/// The little island with the count of the other notifications: its size and the room above it.
pub const NOTICE_PILL: (f32, f32) = (46.0, 22.0);

/// A point of the line along the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinePoint {
    pub pos: (f32, f32),
    pub u: f32,
    pub swell: f32,
}

/// How the bottom edge ripples: how high, and the sound it follows (bands along the edge, a pulse
/// on the beat, and the phase the waves have reached).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub height: f32,
    pub sound: Spectrum,
}

impl Wave {
    /// Ripples that follow no sound: even all along the edge.
    #[cfg(test)]
    pub fn calm(height: f32, phase: f32) -> Self {
        Self { height, sound: Spectrum { bands: [1.0; crate::spectrum::BANDS], pulse: 0.0, phase, loud: 1.0 } }
    }
}

/// The sizes, roundness and springiness the user can change in Settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Appearance {
    /// The closed notch and pill, in DIPs.
    pub notch: (f32, f32),
    /// The width of the open body.
    pub open_w: f32,
    pub pill: (f32, f32),
    /// The gap above the pill.
    pub margin: f32,
    /// Multiplies the corner radii: 1.0 is the default look.
    pub corner: f32,
    /// 0 is stiff and settles at once, 1 is very bouncy.
    pub bounce: f32,
    /// Keep the notch out of sight, leaving only a small nudge at the top, until the pointer finds it.
    pub autohide: bool,
    /// How strongly the bottom edge ripples to music: 0 is flat, 1 the default, 2 twice as much.
    pub wave: f32,
}

/// How long the glow of an arriving notification lasts.
pub const PULSE: std::time::Duration = std::time::Duration::from_millis(1700);

/// The glow's strength `t` seconds after the arrival: it swells in a moment and fades away slowly.
pub fn pulse_at(t: f32) -> f32 {
    const RISE: f32 = 0.22;
    let total = PULSE.as_secs_f32();
    if t <= 0.0 || t >= total {
        0.0
    } else if t < RISE {
        let u = t / RISE;
        u * u * (3.0 - 2.0 * u)
    } else {
        let u = (t - RISE) / (total - RISE);
        let left = 1.0 - u;
        left * left * (3.0 - 2.0 * left)
    }
}

/// The height the closed notch is drawn for.
pub const CLOSED_HEIGHT: f32 = 44.0;


impl Default for Appearance {
    fn default() -> Self {
        Self { notch: (180.0, 30.0), open_w: dashboard::DEFAULT_OPEN_W, pill: (140.0, 36.0), margin: 8.0, corner: 1.0, bounce: 0.0, autohide: false, wave: 1.0 }
    }
}

impl Appearance {
    /// Spring damping for the body: lower bounces more.
    fn damping(&self) -> f32 {
        39.0 - 25.0 * self.bounce.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// Attached to the top edge of the screen, with concave "ears".
    Notch,
    /// Floating pill with a gap above it.
    Pill,
}

impl Style {
    pub fn top_margin(self, a: &Appearance) -> f32 {
        match self {
            Style::Notch => 0.0,
            Style::Pill => a.margin,
        }
    }

    pub fn collapsed_size(self, a: &Appearance) -> (f32, f32) {
        match self {
            Style::Notch => a.notch,
            Style::Pill => a.pill,
        }
    }
}

pub struct Island {
    pub style: Style,
    pub look: Appearance,
    pub w: Spring,
    pub h: Spring,
    pub hovered: bool,
    pub pinned: bool,
    /// The glance that is open under the player. Only set while the island is open.
    pub glance: Option<Glance>,
    /// The glance that was open last, so its content can fade out while the body shrinks.
    pub last_glance: Glance,
    /// Whether the volume glance shows every audio source, and how many there are.
    pub sources_open: bool,
    pub source_rows: usize,
    /// The open page. Only the dashboard has glances.
    pub page: Page,
    /// The size the closed notch grows to while a live activity shows.
    pub live: Option<(f32, f32)>,
    /// How many live activities are going on, which is on show, and which arrow the pointer is on (-1, 0, 1).
    pub live_count: usize,
    /// How many downloads the chip can scroll through, while it shows one.
    pub live_downloads: usize,
    /// The chip on show can be clicked: it opens something instead of the island.
    pub live_click: bool,
    /// The chip on show is a notification: it has a close button beside it.
    pub live_notice: bool,
    /// That notification has a one-time code in it, which a button beside the chip copies; it shows a tick for a
    /// moment once copied.
    pub notice_code: bool,
    /// How strongly the accent glow of an arriving notification shows now (0 none, 1 full).
    pub pulse: f32,
    /// Seconds since it began, which moves the band sideways.
    pub pulse_t: f32,
    pub code_copied: bool,
    /// The older notifications under the chip, and how far their list has opened (0 shut, 1 open).
    pub notice_rows: Vec<crate::stack::Row>,
    pub notice_list: f32,
    /// The id of the notification on the chip, how many others there are, and how many of them wait for room.
    pub notice_front: u32,
    pub notice_others: usize,
    pub notice_waiting: usize,
    /// The colour of the AI tool that is working, and whether its wave still needs room round the notch.
    pub agent_color: (f32, f32, f32),
    pub agent_room: bool,
    /// Whether `set_look` also sets the open width shared by the dashboard's layout.
    sets_open_width: bool,
    /// A newer version is waiting: the update button shows under the gear.
    pub update_ready: bool,
    pub live_index: usize,
    pub arrow_hot: i8,
    /// The activity on show is a download, so a button can put it away; and a download is going on but
    /// put away, so a button can bring it back.
    pub live_park: bool,
    pub restore: bool,
    /// How far along the put-away download is (0 to 1) when its size is known: the bring-back button's border follows it.
    pub restore_fraction: Option<f32>,
    /// Every download is paused, so the button's wiggle goes flat.
    pub restore_paused: bool,
    /// A button beside the notch was just clicked: the pointer may now be over the notch (the chip grew
    /// under it), and that must not open the island until the pointer has left and come back.
    pub hover_lock: bool,
    /// How many of the microphone, camera and location are in use: each adds an icon to the closed notch.
    pub sensors: usize,
    /// Whether something is there to play, so the dashboard shows its player row.
    pub player: bool,
    /// Which AI tool the Agents page shows.
    pub agent: usize,
    /// A text field of the island has the keyboard, so the island stays open.
    pub typing: bool,
    /// When the pointer found the nudge: the notch shows, and opens once the pointer stays a moment.
    pub peek_since: Option<std::time::Instant>,
    /// A chosen app is maximized in front, so the island hides like it does with auto-hide.
    pub app_hide: bool,
}

/// A line through points, in pixels.
pub type Path = Vec<(f32, f32)>;

impl Island {
    pub fn new(style: Style) -> Self {
        Self::with_look(style, Appearance::default())
    }

    pub fn with_look(style: Style, look: Appearance) -> Self {
        dashboard::set_open_width(look.open_w);
        Self::build(style, look, true)
    }

    /// An island that is only drawn (the settings preview): it never changes the open width the real ones use.
    pub fn preview(style: Style, look: Appearance) -> Self {
        Self::build(style, look, false)
    }

    fn build(style: Style, look: Appearance, sets_open_width: bool) -> Self {
        let (w, h) = style.collapsed_size(&look);
        let damping = look.damping();
        // Slightly under-damped so it overshoots a little.
        Self {
            style,
            look,
            sets_open_width,
            w: Spring::new(w, 380.0, damping),
            h: Spring::new(h, 380.0, damping),
            hovered: false,
            pinned: false,
            glance: None,
            last_glance: Glance::Music,
            sources_open: false,
            source_rows: 1,
            page: Page::Dashboard,
            live: None,
            live_count: 0,
            live_downloads: 0,
            live_click: false,
            live_notice: false,
            notice_code: false,
            pulse: 0.0,
            pulse_t: 0.0,
            code_copied: false,
            notice_rows: Vec::new(),
            notice_list: 0.0,
            notice_front: 0,
            notice_others: 0,
            notice_waiting: 0,
            agent_color: (1.0, 1.0, 1.0),
            agent_room: false,
            update_ready: false,
            live_index: 0,
            arrow_hot: 0,
            live_park: false,
            restore: false,
            restore_fraction: None,
            restore_paused: false,
            hover_lock: false,
            sensors: 0,
            player: true,
            agent: 0,
            typing: false,
            peek_since: None,
            app_hide: false,
        }
    }

    /// Where `glance` sits, taller when the audio sources are open under the volume row.
    pub fn glance_card(&self, glance: Glance) -> Card {
        let card = glance.card();
        if glance == Glance::Music && self.sources_open {
            Card { h: card.h + dashboard::sources_height(self.source_rows), ..card }
        } else {
            card
        }
    }

    /// How much wider the closed notch is on each side to make room for the sensor icons.
    pub fn wing(&self) -> f32 {
        if self.sensors == 0 { 0.0 } else { 12.0 + 18.0 * self.sensors.min(3) as f32 }
    }

    /// Switches between the notch and the pill, keeping hover and pin.
    pub fn set_style(&mut self, style: Style) {
        if self.style != style {
            let (hovered, pinned, look, app_hide) = (self.hovered, self.pinned, self.look, self.app_hide);
            *self = Island::with_look(style, look);
            self.hovered = hovered;
            self.pinned = pinned;
            self.app_hide = app_hide;
        }
    }

    /// How far the dashboard's lower part moves up while there is no player row to show.
    pub fn shift(&self) -> f32 {
        if self.player || self.page != Page::Dashboard { 0.0 } else { dashboard::PLAYER_SHIFT }
    }

    /// How much shorter the body is on a page than on the dashboard: pages are one card, with no
    /// room needed below it.
    fn trim(&self) -> f32 {
        let card = if self.page == Page::Chats { dashboard::chat_card() } else { dashboard::clip_card() };
        if self.page == Page::Dashboard { 0.0 } else { expanded().1 - (card.y + card.h + dashboard::EDGE) }
    }

    pub fn collapsed_height(&self) -> f32 {
        self.collapsed_size().1
    }

    pub fn collapsed_size(&self) -> (f32, f32) {
        self.style.collapsed_size(&self.look)
    }

    /// The closed notch including the room for the sensor icons: the size a live chip has to beat.
    pub fn closed_size(&self) -> (f32, f32) {
        let (w, h) = self.collapsed_size();
        (w + 2.0 * self.wing(), h)
    }

    pub fn top_margin(&self) -> f32 {
        self.style.top_margin(&self.look)
    }

    /// Where the two arrows of the live chip sit, outside the notch like the settings button: the centres
    /// (DIPs from the notch's middle and top, left then right) and their radius. Only while several
    /// activities are going on and the notch is closed.
    pub fn live_arrow_spots(&self) -> Option<([(f32, f32); 2], f32)> {
        let (w, h) = self.live?;
        if self.expanded() || self.live_count < 2 {
            return None;
        }
        let r = (h / 2.0 + 1.0).clamp(14.0, 18.0);
        // Past the ear of the notch, with a small gap.
        let x = w / 2.0 + 8.0 + 2.0 + r;
        Some(([(-x, h / 2.0), (x, h / 2.0)], r))
    }

    /// The round button that puts a download away, back to the time notch: just right of the chip (and
    /// of the arrows when there are some). Centre and radius, like `live_arrow_spots`.
    pub fn park_spot(&self) -> Option<((f32, f32), f32)> {
        let (w, h) = self.live?;
        if self.expanded() || !self.live_park {
            return None;
        }
        // Bigger than the arrows, because it holds the time, and right against the chip's ear.
        let r = (h / 2.0 - 8.0).clamp(18.0, 26.0);
        let arrow_r = (h / 2.0 + 1.0).clamp(14.0, 18.0);
        let x = if self.live_count >= 2 { w / 2.0 + 8.0 + 2.0 + 2.0 * arrow_r + 4.0 + r } else { w / 2.0 + 8.0 + 1.0 + r };
        Some(((x, h / 2.0), r))
    }

    /// The round button that shows the download on show in its folder: left of the chip, past the left arrow when
    /// there are some. Centre and radius, like `live_arrow_spots`.
    pub fn open_spot(&self) -> Option<((f32, f32), f32)> {
        let (w, h) = self.live?;
        if self.expanded() || self.live_downloads == 0 {
            return None;
        }
        let r = (h / 2.0 + 1.0).clamp(14.0, 18.0);
        let x = if self.live_count >= 2 { w / 2.0 + 8.0 + 2.0 + 2.0 * r + 4.0 + r } else { w / 2.0 + 8.0 + 2.0 + r };
        Some(((-x, h / 2.0), r))
    }

    /// The round button that copies the code in the notification on show: left of the chip, past the left arrow
    /// when there are some.
    pub fn code_spot(&self) -> Option<((f32, f32), f32)> {
        let (w, h) = self.live?;
        if self.expanded() || !self.live_notice || !self.notice_code {
            return None;
        }
        let r = (h / 2.0 + 1.0).clamp(14.0, 18.0);
        let x = if self.live_count >= 2 { w / 2.0 + 8.0 + 2.0 + 2.0 * r + 4.0 + r } else { w / 2.0 + 8.0 + 2.0 + r };
        Some(((-x, h / 2.0), r))
    }

    /// The round button that closes the notification on show: right of the chip, past the arrows when there are some.
    pub fn notice_spot(&self) -> Option<((f32, f32), f32)> {
        let (w, h) = self.live?;
        if self.expanded() || !self.live_notice {
            return None;
        }
        let r = (h / 2.0 + 1.0).clamp(14.0, 18.0);
        let x = if self.live_count >= 2 { w / 2.0 + 8.0 + 2.0 + 2.0 * r + 4.0 + r } else { w / 2.0 + 8.0 + 2.0 + r };
        Some(((x, h / 2.0), r))
    }

    /// Whether the list of older notifications under the chip is open enough to be used.
    pub fn notice_list_open(&self) -> bool {
        self.live.is_some() && self.live_notice && !self.expanded() && self.notice_list > 0.6 && !self.notice_rows.is_empty()
    }

    /// Where each row of the list sits: its top, from the top of the canvas, and how far it has slid away.
    /// Rows that go give their room back as they slide, so the ones under them move up smoothly.
    pub fn notice_row_tops(&self) -> Vec<(f32, f32)> {
        let Some((_, h)) = self.live else { return Vec::new() };
        let mut y = h + NOTICE_ROW_GAP;
        self.notice_rows
            .iter()
            .map(|r| {
                let at = y;
                let ease = r.leave * r.leave * (3.0 - 2.0 * r.leave);
                y += (NOTICE_ROW_H + NOTICE_ROW_GAP) * (1.0 - ease);
                (at, r.leave)
            })
            .collect()
    }

    /// The little island under the chip, with how many other notifications there are, while the list is shut:
    /// its top from the top of the canvas and the count.
    pub fn notice_pill(&self) -> Option<(f32, usize)> {
        let (_, h) = self.live?;
        (self.live_notice && !self.expanded() && self.notice_others > 0 && !self.notice_list_open()).then_some((h + 4.0, self.notice_others))
    }

    /// While the island is open, the notification that came in shows on a pill under it: its left and right
    /// from the notch's centre, and its top and bottom from the top of the canvas.
    pub fn notice_toast(&self) -> Option<(f32, f32, f32, f32)> {
        if !self.live_notice || !self.expanded() {
            return None;
        }
        let (l, _, r, b) = self.rect();
        let half = ((r - l) / 2.0 - 24.0).min(210.0);
        Some((-half, half, b + 10.0, b + 10.0 + NOTICE_ROW_H))
    }

    /// Whether the point `(dx, dy)` is on that pill.
    pub fn notice_toast_at(&self, dx: f32, dy: f32) -> bool {
        self.notice_toast().is_some_and(|(l, r, t, b)| dx >= l && dx <= r && dy >= t && dy <= b)
    }

    /// The little island under the open list, with how many more are waiting for room.
    pub fn notice_tail(&self) -> Option<(f32, usize)> {
        let (_, h) = self.live?;
        if !self.notice_list_open() || self.notice_waiting == 0 {
            return None;
        }
        let end = self.notice_row_tops().last().map_or(h, |&(top, _)| top + NOTICE_ROW_H);
        Some((end + NOTICE_ROW_GAP, self.notice_waiting))
    }

    /// Whether the point `(dx, dy)` is on the list, the little islands or the gaps between: clicks there never
    /// reach the dashboard under them.
    pub fn notice_area_at(&self, dx: f32, dy: f32) -> bool {
        let Some((w, h)) = self.live else { return false };
        if !self.live_notice || self.expanded() {
            return false;
        }
        if let Some((top, _)) = self.notice_pill() {
            return dx.abs() <= NOTICE_PILL.0 / 2.0 + 6.0 && dy >= top - 6.0 && dy <= top + NOTICE_PILL.1 + 6.0;
        }
        if !self.notice_list_open() {
            return false;
        }
        let end = self.notice_tail().map_or_else(|| self.notice_row_tops().last().map_or(h, |&(top, _)| top + NOTICE_ROW_H), |(top, _)| top + NOTICE_PILL.1);
        dx >= -w / 2.0 - 4.0 && dx <= w / 2.0 + 44.0 && dy >= h - 6.0 && dy <= end + 4.0
    }

    /// The row under the point `(dx, dy)` (DIPs from the notch's middle and top), when the list is open.
    pub fn notice_row_at(&self, dx: f32, dy: f32) -> Option<usize> {
        let (w, _) = self.live?;
        if !self.notice_list_open() || dx.abs() > w / 2.0 {
            return None;
        }
        self.notice_row_tops().iter().position(|&(top, leave)| leave < 0.3 && dy >= top && dy <= top + NOTICE_ROW_H)
    }

    /// The round button that brings a put-away download back, beside the closed notch.
    pub fn restore_spot(&self) -> Option<((f32, f32), f32)> {
        if self.live.is_some() || !self.restore || self.expanded() {
            return None;
        }
        let (w, h) = self.closed_size();
        let r = (h / 2.0 + 1.0).clamp(14.0, 18.0);
        Some(((w / 2.0 + 8.0 + 2.0 + r, h / 2.0), r))
    }

    /// Every round button beside the notch now: its id (-1 previous, 1 next, 2 put away, 3 bring back, 4 close a notification,
    /// 5 show a download in its folder, 6 copy a code), centre and radius.
    pub fn side_buttons(&self) -> Vec<(i8, (f32, f32), f32)> {
        let mut out = Vec::new();
        if let Some((spots, r)) = self.live_arrow_spots() {
            out.push((-1, spots[0], r));
            out.push((1, spots[1], r));
        }
        if let Some((spot, r)) = self.park_spot() {
            out.push((2, spot, r));
        }
        if let Some((spot, r)) = self.restore_spot() {
            out.push((3, spot, r));
        }
        if let Some((spot, r)) = self.open_spot() {
            out.push((5, spot, r));
        }
        if let Some((spot, r)) = self.notice_spot() {
            out.push((4, spot, r));
        }
        if let Some((spot, r)) = self.code_spot() {
            out.push((6, spot, r));
        }
        if let (Some((w, _)), true) = (self.live, self.notice_list_open()) {
            let r = 15.0;
            for (i, (top, leave)) in self.notice_row_tops().into_iter().enumerate().take(6) {
                if leave < 0.3 {
                    out.push((10 + i as i8, (w / 2.0 + 8.0 + 2.0 + r, top + NOTICE_ROW_H / 2.0), r));
                }
            }
        }
        out
    }

    /// What the pill under the open island covers, in pixels.
    pub fn notice_toast_region(&self, scale: f32) -> Option<Vec<(f32, f32)>> {
        let (l, r, t, b) = self.notice_toast()?;
        let mid = CANVAS_W / 2.0;
        let (l, r, t, b) = ((mid + l - 2.0) * scale, (mid + r + 2.0) * scale, (t - 2.0) * scale, (b + 2.0) * scale);
        Some(vec![(l, t), (r, t), (r, b), (l, b)])
    }

    /// What the notifications under the chip cover, in pixels, so the pointer can go from the chip down the list
    /// and to the round buttons beside it: the open list with its buttons, or the little island with the count.
    pub fn notice_list_region(&self, scale: f32) -> Option<Vec<(f32, f32)>> {
        let (w, h) = self.live?;
        let mid = CANVAS_W / 2.0;
        let rect = |left: f32, right: f32, top: f32, bottom: f32| vec![((mid + left) * scale, top * scale), ((mid + right) * scale, top * scale), ((mid + right) * scale, bottom * scale), ((mid + left) * scale, bottom * scale)];
        if let Some((top, _)) = self.notice_pill() {
            let half = NOTICE_PILL.0 / 2.0 + 6.0;
            return Some(rect(-half, half, h - 2.0, top + NOTICE_PILL.1 + 6.0));
        }
        if !self.notice_list_open() {
            return None;
        }
        let end = self.notice_tail().map_or_else(|| self.notice_row_tops().last().map_or(h, |&(top, _)| top + NOTICE_ROW_H), |(top, _)| top + NOTICE_PILL.1) + 4.0;
        Some(rect(-w / 2.0 - 4.0, w / 2.0 + 44.0, h - 6.0, end))
    }

    /// Outlines of the buttons beside the notch in pixels, for the window region, grown by `grow` and made
    /// roomy enough for the swell when the pointer is on them.
    pub fn live_arrow_region(&self, scale: f32, grow: f32) -> Vec<Vec<(f32, f32)>> {
        let mid = CANVAS_W / 2.0;
        self.side_buttons()
            .into_iter()
            .map(|(_, (dx, dy), r)| {
                (0..24)
                    .map(|i| {
                        let a = i as f32 / 24.0 * std::f32::consts::TAU;
                        let reach = r * 1.25 + grow / scale;
                        ((mid + dx + reach * a.cos()) * scale, ((dy + reach * a.sin()) * scale).max(0.0))
                    })
                    .collect()
            })
            .collect()
    }

    /// Which button beside the notch is at the point `(dx, dy)` (DIPs from the notch's middle and top):
    /// -1 previous, 1 next, 2 put the download away, 3 bring it back.
    pub fn live_arrow_at(&self, dx: f32, dy: f32) -> Option<i8> {
        self.side_buttons().into_iter().find(|(_, (cx, cy), r)| (dx - cx).powi(2) + (dy - cy).powi(2) <= (r + 4.0).powi(2)).map(|(id, _, _)| id)
    }

    /// Whether only the nudge shows: auto-hide is on and nothing asks for the island.
    pub fn nudged(&self) -> bool {
        self.autohide_on() && !self.expanded() && self.peek_since.is_none() && self.live.is_none() && self.sensors == 0
    }

    /// Whether the island hides behind its nudge: by the setting, or while a chosen app is maximized.
    pub fn autohide_on(&self) -> bool {
        self.look.autohide || self.app_hide
    }

    /// The size the island rests at while closed: the notch, or just the nudge.
    pub fn rest_size(&self) -> (f32, f32) {
        if self.nudged() { NUDGE } else { self.closed_size() }
    }

    /// 0 while only the nudge shows, 1 once the closed notch is fully out, for fading its contents.
    pub fn revealed(&self) -> f32 {
        if !self.autohide_on() {
            return 1.0;
        }
        ((self.h.value - NUDGE.1) / (self.collapsed_height() - NUDGE.1).max(1.0)).clamp(0.0, 1.0)
    }

    /// The pointer moved over the island. With auto-hide the first move only brings the notch out; it
    /// opens once the pointer has stayed a moment.
    pub fn pointer_moved(&mut self, now: std::time::Instant) {
        if self.hover_lock {
            return;
        }
        // The download chip is for watching and scrolling: it opens with a click, not by hovering.
        if (self.live_downloads > 0 || self.live_click) && !self.expanded() {
            return;
        }
        // The pointer has to stay a moment before the island opens when it is hidden behind its nudge, and
        // when round buttons sit beside the notch: on the way to one the pointer crosses the notch, and that
        // must not open the island and take the button away.
        let dwell = self.autohide_on() || !self.side_buttons().is_empty();
        if !dwell || self.expanded() {
            self.hovered = true;
        } else if let Some(since) = self.peek_since {
            if now.duration_since(since) >= if self.autohide_on() { PEEK_DELAY } else { BUTTON_DWELL } {
                self.hovered = true;
            }
        } else {
            self.peek_since = Some(now);
        }
    }

    /// The pointer left the island.
    pub fn pointer_left(&mut self) {
        self.hover_lock = false;
        self.hovered = false;
        self.peek_since = None;
    }

    /// An invisible area around the nudge that catches the pointer: in pixels, like `outline`.
    pub fn hot_zone(&self, scale: f32) -> Option<Vec<(f32, f32)>> {
        if !self.nudged() {
            return None;
        }
        let (cx, half) = (CANVAS_W / 2.0 * scale, HOT_ZONE.0 / 2.0 * scale);
        let bottom = (self.top_margin() + NUDGE.1 + HOT_ZONE.1) * scale;
        Some(vec![(cx - half, 0.0), (cx + half, 0.0), (cx + half, bottom), (cx - half, bottom)])
    }

    /// Applies new sizes and springiness; the body animates to them.
    pub fn set_look(&mut self, look: Appearance) {
        self.look = look;
        if self.sets_open_width {
            dashboard::set_open_width(look.open_w);
        }
        let damping = look.damping();
        self.w.damping = damping;
        self.h.damping = damping;
    }

    pub fn expanded(&self) -> bool {
        self.hovered || self.pinned || self.typing
    }

    /// How far the floating buttons have appeared: 0 until the body is nearly open, then 1.
    /// They join the window region as soon as this is above 0, so nothing is clipped while it fades in.
    pub fn floating(&self) -> f32 {
        ((self.w.value - (dashboard::open_width() - 16.0)) / 10.0).clamp(0.0, 1.0)
    }

    pub fn retarget(&mut self) {
        // The glance closes with the island; the page waits until the island is shut (see `step`), so
        // it does not flip to the dashboard while closing.
        if !self.expanded() {
            self.glance = None;
        }
        if self.page != Page::Dashboard {
            self.glance = None;
        }
        // The volume glance belongs to the player.
        if !self.player && self.glance == Some(Glance::Music) {
            self.glance = None;
        }
        if self.glance != Some(Glance::Music) {
            self.sources_open = false;
        }
        if let Some(glance) = self.glance {
            self.last_glance = glance;
        }
        let (w, h) = match (self.expanded(), self.glance) {
            (true, Some(glance)) => (dashboard::open_width(), glance_y() + self.glance_card(glance).h + 12.0 - self.shift()),
            (true, None) => (expanded().0, expanded().1 + if self.page == Page::Dashboard { dashboard::widget_row_h() } else { 0.0 } - self.shift() - self.trim()),
            _ => self.live.unwrap_or_else(|| self.rest_size()),
        };
        self.w.target = w;
        self.h.target = h;
    }

    pub fn step(&mut self, dt: f32) {
        self.w.step(dt);
        self.h.step(dt);
        // Once it has closed, the next hover opens the plain dashboard.
        if !self.expanded() && self.page != Page::Dashboard && self.progress() <= 0.001 {
            self.page = Page::Dashboard;
        }
    }

    /// Whether the mascot has no place now: while a chip or the open body has the island.
    pub fn mascot_hidden(&self) -> bool {
        self.live.is_some() || self.expanded()
    }

    pub fn animating(&self) -> bool {
        !(self.w.at_rest() && self.h.at_rest())
    }

    /// 0.0 collapsed .. 1.0 expanded.
    pub fn progress(&self) -> f32 {
        let min_h = self.collapsed_height();
        ((self.h.value - min_h) / (expanded().1 - self.shift() - self.trim() - min_h)).clamp(0.0, 1.0)
    }

    /// Body rect in DIPs inside the canvas: (left, top, right, bottom).
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        let w = self.w.value.max(1.0);
        let h = self.h.value.max(1.0);
        let left = (CANVAS_W - w) / 2.0;
        (left, 0.0, left + w, h)
    }

    /// (bottom corner radius, ear radius) in DIPs.
    fn corners(&self) -> (f32, f32) {
        let p = self.progress();
        match self.style {
            // The closed notch takes the whole roundness; the open one stops at 150% so its cards still fit.
            Style::Notch => {
                let (c, open) = (self.look.corner, self.look.corner.min(1.5));
                (10.0 * c * (1.0 - p) + 24.0 * open * p, 8.0 * c * (1.0 - p) + 14.0 * open * p)
            }
            Style::Pill => ((self.h.value / 2.0).min(34.0) * self.look.corner.min(1.0), 0.0),
        }
    }

    /// The flat bottom edge as a line in pixels, `inset` pixels inside the body, rippled exactly like the
    /// outline: each point with how far along the edge it is (0 left, 1 right) and how far the ripples
    /// swell it, from -1 (a trough) to 1 (a crest).
    pub fn bottom_line(&self, scale: f32, wave: Option<Wave>, inset: f32) -> Vec<LinePoint> {
        let (l, _, r, b) = self.rect();
        let (l, r, b) = (l * scale, r * scale, b * scale);
        let radius = (self.corners().0 * scale).min((r - l) / 2.0).min(b / 2.0);
        let (x0, x1) = (l + radius, r - radius);
        let wave = wave.filter(|w| w.height > 0.01);
        let reach = wave.map_or(1.0, |w| w.height * scale).max(0.001);
        let steps = ripple_steps(x1 - x0, scale);
        (0..=steps)
            .map(|i| {
                let u = i as f32 / steps as f32;
                let offset = wave.map_or(0.0, |w| ripple_offset(w, u, scale));
                LinePoint { pos: (x0 + (x1 - x0) * u, b - inset + offset), u, swell: (offset / reach).clamp(-1.0, 1.0) }
            })
            .collect()
    }

    /// The two side edges of the closed body, each from the top down, in pixels, `grow` pixels out from the
    /// body: the ear, the wall and the bottom corner, so something can run along the outside of it.
    pub fn side_paths(&self, scale: f32, grow: f32) -> (Path, Path) {
        let (l, _, r, b) = self.rect();
        let (l, r, b) = (l * scale - grow, r * scale + grow, b * scale + grow);
        let (radius, ear) = self.corners();
        let ear = ear.min(self.h.value.max(0.0)) * scale;
        let radius = (radius * scale + grow).min((r - l) / 2.0).min(b / 2.0);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        match self.style {
            Style::Pill => {
                let t = -grow;
                arc(&mut left, (l + radius, t + radius), radius, PI * 1.5, PI);
                arc(&mut left, (l + radius, b - radius), radius, PI, FRAC_PI_2);
                arc(&mut right, (r - radius, t + radius), radius, PI * 1.5, PI * 2.0);
                arc(&mut right, (r - radius, b - radius), radius, 0.0, FRAC_PI_2);
            }
            Style::Notch => {
                let (l0, r0) = (l + grow, r - grow);
                let inner = (ear - grow).max(0.0);
                arc(&mut left, (l0 - ear, ear), inner, -FRAC_PI_2, 0.0);
                arc(&mut left, (l + radius, b - radius), radius, PI, FRAC_PI_2);
                arc(&mut right, (r0 + ear, ear), inner, -FRAC_PI_2, -PI);
                arc(&mut right, (r - radius, b - radius), radius, 0.0, FRAC_PI_2);
            }
        }
        (left, right)
    }

    /// Outline polygon in pixels. `grow` pads it outwards, used for the hit region.
    pub fn outline(&self, scale: f32, grow: f32) -> Vec<(f32, f32)> {
        self.outline_waved(scale, grow, None)
    }

    /// The outline with the bottom edge rippling: `wave` is the height of the ripples in DIPs and the
    /// phase (radians) they have reached. Whole harmonics only, so the phase can loop without a seam.
    pub fn outline_waved(&self, scale: f32, grow: f32, wave: Option<Wave>) -> Vec<(f32, f32)> {
        let (l, _, r, b) = self.rect();
        let (l, r, b) = (l * scale - grow, r * scale + grow, b * scale + grow);
        let (radius, ear) = self.corners();
        // A small body has small ears, so they never reach below it.
        let ear = ear.min(self.h.value.max(0.0));
        let radius = (radius * scale + grow).min((r - l) / 2.0).min(b / 2.0);
        let ear = ear * scale;
        let mut pts = Vec::new();

        match self.style {
            Style::Pill => {
                let t = -grow;
                arc(&mut pts, (l + radius, t + radius), radius, PI, PI * 1.5);
                arc(&mut pts, (r - radius, t + radius), radius, PI * 1.5, PI * 2.0);
                arc(&mut pts, (r - radius, b - radius), radius, 0.0, FRAC_PI_2);
                ripple(&mut pts, (r - radius, l + radius, b), wave, scale);
                arc(&mut pts, (l + radius, b - radius), radius, FRAC_PI_2, PI);
            }
            Style::Notch => {
                // Padding shrinks the empty disc inside each ear instead of moving it.
                let (l0, r0) = (l + grow, r - grow);
                let inner = (ear - grow).max(0.0);
                pts.push((l0 - ear, -grow));
                pts.push((r0 + ear, -grow));
                arc(&mut pts, (r0 + ear, ear), inner, -FRAC_PI_2, -PI);
                arc(&mut pts, (r - radius, b - radius), radius, 0.0, FRAC_PI_2);
                ripple(&mut pts, (r - radius, l + radius, b), wave, scale);
                arc(&mut pts, (l + radius, b - radius), radius, FRAC_PI_2, PI);
                arc(&mut pts, (l0 - ear, ear), inner, 0.0, -FRAC_PI_2);
            }
        }
        pts
    }
}

/// How far the rippled bottom edge is pushed down at `u` along it (0 left, 1 right): two travelling
/// waves that die away at both corners, each stretch swelling with its own part of the sound and a
/// beat pushing the whole edge down.
fn ripple_offset(wave: Wave, u: f32, scale: f32) -> f32 {
    let sound = wave.sound;
    let envelope = (PI * u).sin();
    let travelling = (2.0 * PI * 3.0 * u - sound.phase).sin() + 0.5 * (2.0 * PI * 5.0 * u + 2.0 * sound.phase).sin();
    let swell = 0.3 + 0.7 * sound.level_at(u);
    wave.height * scale * envelope * (travelling / 1.5 * swell + 0.35 * sound.pulse)
}

/// How many points a bottom edge this wide is rippled with.
fn ripple_steps(width: f32, scale: f32) -> usize {
    ((width.abs() / (2.5 * scale)).ceil() as usize).clamp(8, 200)
}

/// Points along the flat bottom edge from `x_from` to `x_to` at height `y`, rippled.
fn ripple(pts: &mut Vec<(f32, f32)>, (x_from, x_to, y): (f32, f32, f32), wave: Option<Wave>, scale: f32) {
    let Some(wave) = wave.filter(|w| w.height > 0.01) else {
        return;
    };
    let steps = ripple_steps(x_from - x_to, scale);
    for i in 1..steps {
        let u = i as f32 / steps as f32;
        pts.push((x_from + (x_to - x_from) * u, y + ripple_offset(wave, u, scale)));
    }
}

/// Appends points along an arc from angle `from` to `to` (radians, y down).
fn arc(pts: &mut Vec<(f32, f32)>, center: (f32, f32), radius: f32, from: f32, to: f32) {
    for i in 0..=ARC_STEPS {
        let a = from + (to - from) * i as f32 / ARC_STEPS as f32;
        pts.push((center.0 + radius * a.cos(), center.1 + radius * a.sin()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(pts: &[(f32, f32)]) -> (f32, f32, f32, f32) {
        pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, &(x, y)| {
            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
        })
    }

    #[test]
    fn the_side_paths_run_down_the_outside_of_each_edge() {
        for style in [Style::Notch, Style::Pill] {
            let island = Island::new(style);
            let (l, _, r, _) = island.rect();
            let (left, right) = island.side_paths(1.0, 5.0);
            assert!(left.len() > 10 && right.len() > 10);
            let mid = (l + r) / 2.0;
            assert!(left.iter().all(|p| p.0 < mid) && right.iter().all(|p| p.0 > mid), "{style:?}: each path stays on its own side");
            // From the top down.
            assert!(left.first().unwrap().1 < left.last().unwrap().1 && right.first().unwrap().1 < right.last().unwrap().1);
        }
    }

    #[test]
    fn notch_sits_flush_with_ears_at_rest() {
        let island = Island::new(Style::Notch);
        let (min_x, min_y, max_x, max_y) = bounds(&island.outline(1.0, 0.0));
        let (w, h) = Style::Notch.collapsed_size(&Appearance::default());
        assert!(min_y.abs() < 0.01, "top edge must touch the screen edge");
        assert!((max_y - h).abs() < 0.01);
        assert!(((max_x - min_x) - (w + 2.0 * 8.0)).abs() < 0.01, "ears add 8 px each side");
    }

    #[test]
    fn notch_ear_is_concave() {
        let island = Island::new(Style::Notch);
        let (_, _, r, _) = island.rect();
        let ear = 8.0;
        let center = (r + ear, ear);
        let in_ear: Vec<_> = island
            .outline(1.0, 0.0)
            .into_iter()
            .filter(|p| p.0 > r + 0.01 && p.0 < r + ear - 0.01 && p.1 > 0.01 && p.1 < ear - 0.01)
            .collect();
        assert!(!in_ear.is_empty());
        for p in in_ear {
            let d = ((p.0 - center.0).powi(2) + (p.1 - center.1).powi(2)).sqrt();
            assert!((d - ear).abs() < 0.01, "ear point {p:?} is {d} from the ear centre");
        }
    }

    #[test]
    fn pill_has_a_clear_top() {
        let island = Island::new(Style::Pill);
        let (_, min_y, _, _) = bounds(&island.outline(1.0, 0.0));
        assert!(min_y.abs() < 0.01);
        assert_eq!(Style::Pill.top_margin(&Appearance::default()), 8.0);
    }

    #[test]
    fn pages_close_their_glances_and_collapse_to_the_dashboard() {
        let mut island = Island::new(Style::Notch);
        island.hovered = true;
        island.glance = Some(Glance::Clock);
        island.page = Page::Clipboard;
        island.retarget();
        assert_eq!(island.glance, None);
        let page_height = dashboard::clip_card().y + dashboard::clip_card().h + dashboard::EDGE;
        assert_eq!(island.h.target, page_height, "a page ends right under its card");
        island.w.snap();
        island.h.snap();
        island.hovered = false;
        island.retarget();
        island.step(1.0 / 120.0);
        assert_eq!(island.page, Page::Clipboard, "it stays while the island closes");
        for _ in 0..600 {
            island.step(1.0 / 120.0);
        }
        assert_eq!(island.page, Page::Dashboard, "and resets once it is shut");
    }

    #[test]
    fn floating_buttons_wait_for_the_body_to_open() {
        let mut island = Island::new(Style::Notch);
        assert_eq!(island.floating(), 0.0);
        island.w.value = dashboard::open_width();
        assert_eq!(island.floating(), 1.0);
        island.w.value = 480.0;
        assert_eq!(island.floating(), 0.0);
    }

    #[test]
    fn a_live_activity_grows_the_closed_notch_only() {
        let mut island = Island::new(Style::Notch);
        island.live = Some((250.0, 34.0));
        island.retarget();
        assert_eq!((island.w.target, island.h.target), (250.0, 34.0));
        island.hovered = true;
        island.retarget();
        assert_eq!((island.w.target, island.h.target), expanded(), "hovering opens the dashboard instead");
        island.hovered = false;
        island.live = None;
        island.retarget();
        assert_eq!((island.w.target, island.h.target), Style::Notch.collapsed_size(&Appearance::default()));
    }

    #[test]
    fn sensor_icons_widen_the_closed_notch_on_both_sides() {
        let mut island = Island::new(Style::Notch);
        let base = Style::Notch.collapsed_size(&Appearance::default());
        island.retarget();
        assert_eq!(island.w.target, base.0);
        for n in 1..=3 {
            island.sensors = n;
            island.retarget();
            assert_eq!(island.w.target, base.0 + 2.0 * (12.0 + 18.0 * n as f32));
            assert_eq!(island.h.target, base.1);
        }
        island.hovered = true;
        island.retarget();
        assert_eq!(island.w.target, expanded().0, "open, the wings are gone");
    }

    #[test]
    fn other_pages_keep_their_height() {
        let mut island = Island::new(Style::Notch);
        island.hovered = true;
        island.page = Page::Clipboard;
        island.retarget();
        let card = dashboard::clip_card();
        assert_eq!(island.h.target, card.y + card.h + dashboard::EDGE, "the search row only lengthens the dashboard");
    }

    #[test]
    fn the_folder_button_sits_left_of_a_download_chip_and_nowhere_else() {
        let mut island = Island::new(Style::Notch);
        island.live = Some((340.0, 56.0));
        island.live_count = 1;
        assert!(island.open_spot().is_none(), "no download on show, no button");
        island.live_downloads = 1;
        let ((x, y), r) = island.open_spot().expect("a download chip is on show");
        assert!(x < -170.0 && (y - 28.0).abs() < 0.01 && (14.0..=18.0).contains(&r), "left of the chip, on its middle line: {x} {y} {r}");
        assert!(island.side_buttons().iter().any(|(id, _, _)| *id == 5));
        assert_eq!(island.live_arrow_at(x, y), Some(5));
        // With several activities the left arrow keeps its place and the folder button goes past it.
        island.live_count = 3;
        let ((later, _), _) = island.open_spot().unwrap();
        let (spots, arrow_r) = island.live_arrow_spots().unwrap();
        assert!(later < spots[0].0 - 2.0 * arrow_r, "clear of the arrow: {later} {spots:?}");
        island.hovered = true;
        assert!(island.open_spot().is_none(), "the open notch has no round buttons");
    }

    #[test]
    fn without_a_player_the_dashboard_is_shorter_and_drops_the_volume_glance() {
        let mut island = Island::new(Style::Notch);
        island.hovered = true;
        island.retarget();
        let full = island.h.target;
        island.player = false;
        island.retarget();
        assert_eq!(island.h.target, full - dashboard::PLAYER_SHIFT);
        island.glance = Some(Glance::Clock);
        island.retarget();
        assert_eq!(island.h.target, glance_y() + Glance::Clock.height() + 12.0 - dashboard::PLAYER_SHIFT);
        island.glance = Some(Glance::Music);
        island.retarget();
        assert_eq!(island.glance, None);
        // Other pages have their own height, whether or not there is a player.
        island.page = Page::Clipboard;
        island.retarget();
        assert_eq!(island.h.target, dashboard::clip_card().y + dashboard::clip_card().h + dashboard::EDGE);
    }

    #[test]
    fn the_chosen_sizes_gap_roundness_and_bounce_are_followed() {
        let look = Appearance { notch: (220.0, 40.0), open_w: dashboard::DEFAULT_OPEN_W, pill: (170.0, 44.0), margin: 24.0, corner: 0.5, bounce: 1.0, autohide: false, wave: 1.0 };
        let mut island = Island::with_look(Style::Notch, look);
        assert_eq!((island.w.value, island.h.value), (220.0, 40.0));
        assert_eq!(island.top_margin(), 0.0);
        assert!(island.w.damping < Island::new(Style::Notch).w.damping, "more bounce is less damping");

        island.set_style(Style::Pill);
        assert_eq!((island.w.value, island.h.value), (170.0, 44.0), "the pill keeps the chosen look");
        assert_eq!(island.top_margin(), 24.0);

        // Roundness scales the corners of the notch.
        let notch = Island::with_look(Style::Notch, look);
        let plain = Island::new(Style::Notch);
        let radius = |i: &Island| i.corners().0;
        assert!((radius(&notch) - radius(&plain) * 0.5).abs() < 0.01);

        island.set_look(Appearance { notch: (200.0, 34.0), ..look });
        island.retarget();
        island.set_style(Style::Notch);
        island.retarget();
        assert_eq!((island.w.target, island.h.target), (200.0, 34.0));
    }

    #[test]
    fn stays_inside_canvas_while_animating() {
        for style in [Style::Notch, Style::Pill] {
            let mut island = Island::new(style);
            for (open, glance, sources) in [
                (true, None, false),
                (true, Some(Glance::Weather), false),
                (true, Some(Glance::Music), false),
                (true, Some(Glance::Music), true),
                (true, Some(Glance::Clock), false),
                (true, None, false),
                (false, Some(Glance::System), false),
                (true, Some(Glance::Music), true),
            ] {
                island.hovered = open;
                island.glance = glance;
                island.sources_open = sources;
                island.source_rows = 6;
                island.retarget();
                for _ in 0..240 {
                    island.step(1.0 / 120.0);
                    let (min_x, _, max_x, max_y) = bounds(&island.outline(1.0, 2.0));
                    assert!(min_x >= 0.0 && max_x <= CANVAS_W, "{style:?} x {min_x}..{max_x}");
                    assert!(max_y <= CANVAS_H, "{style:?} y {max_y}");
                }
            }
        }
    }

    #[test]
    fn with_auto_hide_only_the_nudge_shows_until_the_pointer_stays() {
        use std::time::{Duration, Instant};
        let look = Appearance { autohide: true, ..Default::default() };
        let mut island = Island::with_look(Style::Notch, look);
        island.retarget();
        assert!(island.nudged());
        assert_eq!((island.w.target, island.h.target), (NUDGE.0, NUDGE.1));
        assert!(island.hot_zone(1.0).is_some_and(|z| z.iter().all(|p| p.1 <= NUDGE.1 + HOT_ZONE.1 + 0.01)));
        for _ in 0..600 {
            island.step(1.0 / 120.0);
        }
        assert!(island.revealed() < 0.01, "the clock and the rest are hidden");

        let t0 = Instant::now();
        island.pointer_moved(t0);
        island.retarget();
        assert!(!island.nudged() && !island.expanded(), "the first move brings the notch out");
        assert_eq!(island.h.target, island.collapsed_size().1);
        assert!(island.hot_zone(1.0).is_none());
        island.pointer_moved(t0 + Duration::from_millis(100));
        assert!(!island.expanded(), "a moment of dwelling comes first");
        island.pointer_moved(t0 + Duration::from_millis(400));
        assert!(island.expanded(), "then it opens");

        island.pointer_left();
        island.retarget();
        assert!(island.nudged(), "and it hides again once the pointer is gone");

        // Something to show keeps the notch out: a live chip, or a sensor in use.
        island.sensors = 1;
        assert!(!island.nudged());
        island.sensors = 0;
        island.live = Some((250.0, 34.0));
        assert!(!island.nudged());
        // Without the setting nothing changes.
        let mut plain = Island::new(Style::Notch);
        plain.pointer_moved(t0);
        assert!(plain.hovered && !plain.nudged() && plain.revealed() == 1.0);
    }

    #[test]
    fn a_chosen_app_maximized_hides_the_island_like_auto_hide() {
        let mut island = Island::new(Style::Notch);
        island.retarget();
        assert!(!island.nudged());
        island.app_hide = true;
        island.retarget();
        assert!(island.nudged());
        assert_eq!(island.h.target, NUDGE.1);
        island.app_hide = false;
        island.retarget();
        assert!(!island.nudged());
        assert_eq!(island.h.target, island.collapsed_size().1);
        island.app_hide = true;
        island.set_style(Style::Pill);
        assert!(island.app_hide, "switching style keeps it");
    }

    #[test]
    fn the_nudge_stays_inside_the_canvas_for_both_styles() {
        for style in [Style::Notch, Style::Pill] {
            let mut island = Island::with_look(style, Appearance { autohide: true, ..Default::default() });
            island.retarget();
            island.w.snap();
            island.h.snap();
            let (min_x, min_y, max_x, max_y) = bounds(&island.outline(1.0, 2.0));
            assert!(min_x >= 0.0 && max_x <= CANVAS_W && min_y >= -2.5 && max_y < 20.0, "{style:?} {min_x} {max_x} {min_y} {max_y}");
        }
    }

    #[test]
    fn the_ripples_follow_the_sound_and_never_leave_their_room() {
        let mut island = Island::new(Style::Notch);
        island.w.snap();
        island.h.snap();
        let flat = bounds(&island.outline(1.0, 0.0));
        let loud = Spectrum { bands: [1.0; crate::spectrum::BANDS], pulse: 1.0, phase: 0.7, loud: 1.0 };
        let quiet = Spectrum { bands: [0.0; crate::spectrum::BANDS], pulse: 0.0, phase: 0.7, loud: 0.0 };
        let reach = |sound| {
            let line = island.bottom_line(1.0, Some(Wave { height: 2.6, sound }), 0.0);
            line.iter().fold(0.0f32, |m, p| m.max((p.pos.1 - flat.3).abs()))
        };
        assert!(reach(loud) <= WAVE_ROOM + 0.01, "{}", reach(loud));
        assert!(reach(quiet) < reach(loud) * 0.6, "quiet {} loud {}", reach(quiet), reach(loud));
        // The middle follows the bass and the ends the treble.
        let bass = Spectrum { bands: [1.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], pulse: 0.0, phase: 0.0, loud: 0.3 };
        let line = island.bottom_line(1.0, Some(Wave { height: 2.6, sound: bass }), 0.0);
        let busy = |from: usize, to: usize| line[from..to].windows(2).map(|w| (w[1].pos.1 - w[0].pos.1).abs()).sum::<f32>();
        let n = line.len();
        assert!(busy(n * 2 / 5, n * 3 / 5) > busy(1, n / 5), "more movement in the middle");
    }

    #[test]
    fn the_rippled_bottom_stays_within_its_room_and_joins_the_corners() {
        for style in [Style::Notch, Style::Pill] {
            let mut island = Island::new(style);
            island.w.snap();
            island.h.snap();
            let flat = bounds(&island.outline(1.0, 0.0));
            for phase in [0.0, 1.3, 2.9, 5.0] {
                let waved = island.outline_waved(1.0, 0.0, Some(Wave { height: 2.4, ..Wave::calm(2.4, phase) }));
                assert!(waved.len() > island.outline(1.0, 0.0).len());
                let b = bounds(&waved);
                assert!(b.3 <= flat.3 + WAVE_ROOM && b.3 >= flat.3 - 0.01, "{style:?} {phase}: {b:?} vs {flat:?}");
                assert!((b.0 - flat.0).abs() < 0.01 && (b.2 - flat.2).abs() < 0.01, "the sides do not move");
            }
            assert_eq!(island.outline_waved(1.0, 0.0, Some(Wave::calm(0.0, 1.0))), island.outline(1.0, 0.0), "no height, no ripple");
        }
    }

    #[test]
    fn the_light_on_the_line_rides_the_wave_crests() {
        let mut island = Island::new(Style::Notch);
        island.w.snap();
        island.h.snap();
        let (_, _, _, bottom) = island.rect();
        let line = island.bottom_line(1.0, Some(Wave::calm(2.6, 0.9)), 0.0);
        assert!(line.first().is_some_and(|p| p.u == 0.0) && line.last().is_some_and(|p| p.u == 1.0));
        let mut crests = 0;
        for p in &line {
            assert!((-1.0..=1.0).contains(&p.swell));
            if p.swell > 0.5 {
                crests += 1;
                assert!(p.pos.1 > bottom, "a crest bulges down");
            }
        }
        assert!(crests > 0, "there are crests");
        // It lies inside the body by the inset, and the same ripples are on the outline.
        let inside = island.bottom_line(1.0, Some(Wave::calm(2.6, 0.9)), 1.5);
        assert!(line.iter().zip(&inside).all(|(a, b)| (a.pos.1 - b.pos.1 - 1.5).abs() < 1e-4 && a.pos.0 == b.pos.0));
        // And the crests move: a later phase puts them somewhere else.
        let later = island.bottom_line(1.0, Some(Wave::calm(2.6, 2.4)), 0.0);
        let at = |l: &[LinePoint]| l.iter().enumerate().max_by(|a, b| a.1.swell.total_cmp(&b.1.swell)).map(|(i, _)| i).unwrap();
        assert_ne!(at(&line), at(&later));
    }

    #[test]
    fn crossing_the_notch_towards_a_side_button_does_not_open_the_island() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut island = Island::new(Style::Notch);
        // Nothing beside the notch: it opens at once, as ever.
        island.pointer_moved(t0);
        assert!(island.hovered);
        island.pointer_left();
        // A download chip with its put-away button: the pointer has to rest on the notch first.
        island.live = Some((380.0, 66.0));
        island.live_park = true;
        island.pointer_moved(t0);
        assert!(!island.hovered, "passing over");
        island.pointer_moved(t0 + Duration::from_millis(200));
        assert!(!island.hovered);
        island.pointer_moved(t0 + Duration::from_millis(600));
        assert!(island.hovered, "resting opens it");
        // The same for the button that brings a download back beside the plain notch.
        island.pointer_left();
        island.live = None;
        island.live_park = false;
        island.restore = true;
        island.pointer_moved(t0);
        assert!(!island.hovered);
        // Reaching a button (the window clears the wait) starts it afresh.
        island.peek_since = None;
        island.pointer_moved(t0 + Duration::from_secs(5));
        assert!(!island.hovered);
        island.pointer_left();
        assert!(island.peek_since.is_none());
    }

    fn with_notices(open: f32, others: usize, waiting: usize) -> Island {
        let notice = |id: u32| crate::notifications::Notice { app: "App".into(), title: "t".into(), body: String::new(), id, aumid: String::new() };
        let mut island = Island::new(Style::Notch);
        island.live = Some((400.0, 62.0));
        island.live_notice = true;
        island.live_count = 1;
        island.notice_rows = vec![crate::stack::Row { notice: notice(2), leave: 0.0, enter: 1.0 }, crate::stack::Row { notice: notice(3), leave: 0.0, enter: 1.0 }];
        (island.notice_list, island.notice_others, island.notice_waiting) = (open, others, waiting);
        island
    }

    #[test]
    fn a_little_island_counts_the_other_notifications_and_the_waiting_ones() {
        let shut = with_notices(0.0, 9, 7);
        assert_eq!(shut.notice_pill().map(|p| p.1), Some(9), "the others, while the list is shut");
        assert!(shut.notice_tail().is_none() && shut.notice_area_at(0.0, 62.0 + 4.0 + 10.0), "and it is not the dashboard");
        let open = with_notices(1.0, 9, 7);
        assert!(open.notice_pill().is_none());
        let (top, count) = open.notice_tail().unwrap();
        assert_eq!(count, 7, "the waiting ones, under the last row");
        assert!(top >= 62.0 + 6.0 + 2.0 * (NOTICE_ROW_H + NOTICE_ROW_GAP) - 0.1);
        assert!(open.notice_area_at(0.0, 62.0 + 3.0), "the gap between the chip and the first row is part of the list");
        assert!(open.notice_area_at(230.0, 100.0), "and the buttons' column beside the rows");
        assert_eq!(open.notice_row_at(0.0, 62.0 + 6.0 + 10.0), Some(0));
        assert_eq!(open.notice_row_at(0.0, 62.0 + 3.0), None);
        assert!(with_notices(1.0, 2, 0).notice_tail().is_none(), "nothing waits, no second island");
        assert!(with_notices(0.0, 0, 0).notice_pill().is_none(), "one notification is just the chip");
    }

    #[test]
    fn the_arrival_glow_swells_quickly_and_fades_out_by_itself() {
        let total = PULSE.as_secs_f32();
        assert_eq!((pulse_at(-1.0), pulse_at(0.0), pulse_at(total), pulse_at(total + 5.0)), (0.0, 0.0, 0.0, 0.0));
        assert!((pulse_at(0.22) - 1.0).abs() < 1e-4, "full at the top of the swell");
        assert!(pulse_at(0.1) > 0.0 && pulse_at(0.1) < 1.0);
        let fade: Vec<f32> = (0..8).map(|k| pulse_at(0.22 + (total - 0.22) * k as f32 / 8.0)).collect();
        assert!(fade.windows(2).all(|w| w[0] > w[1]), "only fades after that: {fade:?}");
    }
}
