//! What the settings window shows and where: its layout, the state it draws, and how its parts
//! animate. Pure logic, sizes in device-independent pixels (DIPs).

use super::Settings;
use super::edit::TextEdit;
use crate::island::Style;
use crate::spring::Spring;

pub const W: f32 = 400.0;
pub const TITLE_H: f32 = 52.0;
const MARGIN: f32 = 16.0;
const ROW_H: f32 = 40.0;
const HEAD_H: f32 = 24.0;
const GAP: f32 = 10.0;
const PAD: f32 = 4.0;
const QUIT_H: f32 = 40.0;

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
    ClearHistory,
    City,
    /// Accept and cancel the city being typed.
    CitySave,
    CityCancel,
    Startup,
    Quit,
    Minimize,
    Close,
}

impl Control {
    pub const ALL: [Control; 19] = [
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
        Control::ClearHistory,
        Control::City,
        Control::CitySave,
        Control::CityCancel,
        Control::Startup,
        Control::Quit,
        Control::Minimize,
        Control::Close,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// How much the control swells under the pointer and squashes when pressed.
    fn swell(self) -> (f32, f32) {
        match self {
            Control::Minimize | Control::Close | Control::CitySave | Control::CityCancel => (0.08, -0.1),
            Control::Flanks
            | Control::Music
            | Control::Clipboard
            | Control::Startup
            | Control::PopVolume
            | Control::PopCopy
            | Control::PopCaps
            | Control::PopPrivacy => (0.06, -0.1),
            Control::Notch | Control::Pill | Control::Celsius | Control::Fahrenheit => (0.0, -0.03),
            _ => (0.04, -0.07),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Widget {
    Toggle(Control),
    /// Two labelled switches side by side in one row.
    Pair(Control, &'static str, Control, &'static str),
    Segmented(Control, &'static str, Control, &'static str),
    Button(Control, &'static str),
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
    pub groups: Vec<Group>,
    /// The row that holds the city, which turns into a text field while it is edited.
    pub city_row: Rect,
    pub quit: Rect,
    pub minimize: Rect,
    pub close: Rect,
    pub height: f32,
}

type RowSpec = (&'static str, Widget);

const GROUPS: &[(&str, &[RowSpec])] = &[
    (
        "Island",
        &[
            ("Style", Widget::Segmented(Control::Notch, "Notch", Control::Pill, "Pill")),
            ("Date and weather when closed", Widget::Toggle(Control::Flanks)),
            ("Music when closed", Widget::Toggle(Control::Music)),
        ],
    ),
    (
        "Weather",
        &[
            ("Temperature", Widget::Segmented(Control::Celsius, "\u{b0}C", Control::Fahrenheit, "\u{b0}F")),
            ("City", Widget::Button(Control::City, "Change")),
        ],
    ),
    (
        "Clipboard",
        &[("Keep history", Widget::Toggle(Control::Clipboard)), ("Saved copies", Widget::Button(Control::ClearHistory, "Clear"))],
    ),
    (
        "Pop-ups",
        &[
            ("", Widget::Pair(Control::PopVolume, "Volume", Control::PopCopy, "Copied")),
            ("", Widget::Pair(Control::PopCaps, "Caps Lock", Control::PopPrivacy, "Mic & camera")),
        ],
    ),
    ("General", &[("Start with Windows", Widget::Toggle(Control::Startup))]),
];

impl Row {
    /// The two switches of a `Pair` row: the right end of each half of the row.
    pub fn pair_switches(&self) -> (Rect, Rect) {
        let half = self.rect.w / 2.0;
        let switch = |right: f32| Rect { x: right - 14.0 - 44.0, ..self.widget_rect };
        (switch(self.rect.x + half), switch(self.rect.x + self.rect.w))
    }
}

impl Layout {
    pub fn new() -> Self {
        let inner = W - 2.0 * MARGIN;
        let mut y = TITLE_H;
        let mut groups = Vec::new();
        for &(title, rows) in GROUPS {
            let heading = Rect { x: MARGIN, y, w: inner, h: HEAD_H };
            let card = Rect { x: MARGIN, y: y + HEAD_H, w: inner, h: rows.len() as f32 * ROW_H + 2.0 * PAD };
            let rows = rows
                .iter()
                .enumerate()
                .map(|(i, &(label, widget))| {
                    let rect = Rect { x: card.x, y: card.y + PAD + i as f32 * ROW_H, w: card.w, h: ROW_H };
                    let (w, h) = match widget {
                        Widget::Toggle(_) | Widget::Pair(..) => (44.0, 24.0),
                        Widget::Segmented(..) => (144.0, 28.0),
                        Widget::Button(..) => (96.0, 28.0),
                    };
                    let widget_rect = Rect { x: rect.x + rect.w - 14.0 - w, y: rect.y + (ROW_H - h) / 2.0, w, h };
                    Row { label, widget, rect, widget_rect }
                })
                .collect();
            y = card.y + card.h + GAP;
            groups.push(Group { title, heading, card, rows });
        }
        let city_row = groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| matches!(r.widget, Widget::Button(Control::City, _)))
            .map_or(Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, |r| r.rect);
        let quit = Rect { x: MARGIN, y, w: inner, h: QUIT_H };
        let button = |from_right: f32| Rect { x: W - 12.0 - from_right, y: 10.0, w: 32.0, h: 32.0 };
        Self { groups, city_row, quit, minimize: button(68.0), close: button(32.0), height: y + QUIT_H + MARGIN }
    }

    /// The text field, accept and cancel buttons that replace the city row while it is edited.
    pub fn city_edit(&self) -> (Rect, Rect, Rect) {
        let r = self.city_row;
        let button = |x: f32| Rect { x, y: r.y + 5.0, w: 30.0, h: 30.0 };
        let cancel = button(r.x + r.w - 12.0 - 30.0);
        let save = button(cancel.x - 6.0 - 30.0);
        let left = r.x + 12.0;
        (Rect { x: left, y: r.y + 6.0, w: save.x - 8.0 - left, h: 28.0 }, save, cancel)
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
                Widget::Pair(left, _, right, _) if row.rect.contains(x, y) => {
                    return Some(if x < row.rect.x + row.rect.w / 2.0 { left } else { right });
                }
                Widget::Segmented(left, _, right, _) if row.widget_rect.contains(x, y) => {
                    return Some(if x < row.widget_rect.x + row.widget_rect.w / 2.0 { left } else { right });
                }
                Widget::Button(control, _) if row.widget_rect.contains(x, y) => return Some(control),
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
            Control::Minimize => return Some(self.minimize),
            Control::Close => return Some(self.close),
            Control::CitySave => return Some(self.city_edit().1),
            Control::CityCancel => return Some(self.city_edit().2),
            _ => {}
        }
        self.groups.iter().flat_map(|g| &g.rows).find_map(|row| match row.widget {
            Widget::Toggle(c) | Widget::Button(c, _) if c == control => Some(row.widget_rect),
            Widget::Pair(l, _, r, _) if l == control || r == control => {
                let (first, second) = row.pair_switches();
                Some(if l == control { first } else { second })
            }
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
    pub settings: Settings,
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
    pub fn is_on(&self, control: Control) -> bool {
        let s = &self.settings;
        match control {
            Control::Notch => s.style == Style::Notch,
            Control::Pill => s.style == Style::Pill,
            Control::Celsius => !s.fahrenheit,
            Control::Fahrenheit => s.fahrenheit,
            Control::Flanks => s.flanks,
            Control::Music => s.music,
            Control::Clipboard => s.clipboard,
            Control::Startup => self.startup,
            Control::PopVolume => s.pop_volume,
            Control::PopCopy => s.pop_copy,
            Control::PopCaps => s.pop_caps,
            Control::PopPrivacy => s.pop_privacy,
            _ => false,
        }
    }
}

/// The springs behind the window: switches, the sliding highlight of each segmented control, and
/// the pointer's swell on every control.
pub struct Motion {
    toggles: [Spring; 8],
    pub style: Spring,
    pub unit: Spring,
    swells: [Spring; Control::ALL.len()],
}

const TOGGLES: [Control; 8] = [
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
            toggles: std::array::from_fn(|_| spring(0.0, 380.0, 26.0)),
            style: spring(0.0, 380.0, 26.0),
            unit: spring(0.0, 380.0, 26.0),
            swells: std::array::from_fn(|_| spring(0.0, 520.0, 15.0)),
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

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.toggles.iter_mut().chain([&mut self.style, &mut self.unit]).chain(self.swells.iter_mut())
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
            && self.swells.iter().all(Spring::at_rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View { settings: Settings::default(), startup: false, city: None, hover: None, pressed: None, edit: None, caret_on: true }
    }

    #[test]
    fn every_control_is_found_where_it_is_drawn() {
        let layout = Layout::new();
        for control in Control::ALL {
            let rect = layout.rect_of(control).unwrap_or_else(|| panic!("{control:?} has no place"));
            let (x, y) = rect.centre();
            let editing = matches!(control, Control::CitySave | Control::CityCancel);
            assert_eq!(layout.hit(x, y, editing), Some(control), "{control:?} at {x},{y}");
            if editing {
                assert_eq!(layout.hit(x, y, false), Some(Control::City), "{control:?} sits where the Change button is");
            }
        }
    }

    #[test]
    fn everything_fits_inside_the_window() {
        let layout = Layout::new();
        for control in Control::ALL {
            let r = layout.rect_of(control).unwrap();
            assert!(r.x >= 0.0 && r.x + r.w <= W && r.y >= 0.0 && r.y + r.h <= layout.height, "{control:?} {r:?}");
        }
        for group in &layout.groups {
            assert!(group.card.y + group.card.h <= layout.quit.y);
            for row in &group.rows {
                if !row.label.is_empty() {
                    assert!(row.widget_rect.x > row.rect.x + 150.0, "{} leaves room for its label", row.label);
                }
            }
        }
    }

    #[test]
    fn a_whole_toggle_row_switches_but_a_button_row_only_its_button() {
        let layout = Layout::new();
        let flanks = layout.groups[0].rows[1].rect;
        assert_eq!(layout.hit(flanks.x + 8.0, flanks.y + 20.0, false), Some(Control::Flanks));
        let city = &layout.groups[1].rows[1];
        assert_eq!(layout.hit(city.rect.x + 8.0, city.rect.y + 20.0, false), None);
        assert_eq!(layout.hit(city.widget_rect.x + 5.0, city.widget_rect.y + 5.0, false), Some(Control::City));
    }

    #[test]
    fn while_the_city_is_edited_its_row_holds_a_field_and_two_buttons() {
        let layout = Layout::new();
        let (field, save, cancel) = layout.city_edit();
        let row = layout.city_row;
        assert!(field.x >= row.x && save.x > field.x + field.w && cancel.x > save.x + save.w);
        assert!(cancel.x + cancel.w <= row.x + row.w && field.w > 150.0);
        let button = layout.groups[1].rows[1].widget_rect;
        let (bx, by) = button.centre();
        assert_ne!(layout.hit(bx, by, true), Some(Control::City), "the Change button is gone");
        let (fx, fy) = field.centre();
        assert_eq!(layout.hit(fx, fy, true), None, "the field is not a button");
    }

    #[test]
    fn segments_are_halves() {
        let layout = Layout::new();
        let row = &layout.groups[0].rows[0];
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
    fn controls_swell_under_the_pointer_and_squash_when_pressed() {
        let mut v = view();
        let mut m = Motion::new(&v);
        v.hover = Some(Control::Quit);
        m.aim(&v);
        for _ in 0..240 {
            m.step(1.0 / 120.0);
        }
        assert!((m.scale(Control::Quit) - 1.04).abs() < 0.005);
        assert_eq!(m.scale(Control::City), 1.0);
        v.pressed = Some(Control::Quit);
        m.aim(&v);
        for _ in 0..240 {
            m.step(1.0 / 120.0);
        }
        assert!(m.scale(Control::Quit) < 0.95);
    }
}
