use crate::dashboard::Target;
use crate::spring::Spring;

const HOP_START: f32 = -0.12;

pub struct Motion {
    pub open_time: Spring,
    pub open_date: Spring,
    pub closed_time: Spring,
    /// 1 while music plays, which swaps the collapsed notch's side items for the cover and bars.
    pub music: Spring,
    /// How tall the music progress wave is: 1 while playing, 0 when paused.
    pub wave: Spring,
    /// Which AI tool the Agents page is on, as a position so it slides.
    pub agent: Spring,
    /// 1 while a live activity shows in the closed notch.
    pub live: Spring,
    /// 1 while the list of every app's volume is open: the arrow beside the volume turns with it.
    pub sources: Spring,
    /// 1 while an AI tool is working: the wave beside the closed notch fades in with it.
    pub working: Spring,
    /// 1 while the list of older notifications is open under the chip.
    pub notices: Spring,
    /// 0 on the dashboard, 1 on the clipboard page: the two fade through each other.
    pub page: Spring,
    /// 1 while something is searched for in the launcher: the cards fade out and the results come in.
    pub search: Spring,
    /// Which result is selected, as a position so the highlight glides.
    pub launch_sel: Spring,
    /// 1 while the search field has the keyboard: its ring fades in.
    pub focus: Spring,
    /// How far each pinned app has arrived, and how much its icon swells after being opened.
    pub pin_pop: [Spring; crate::dashboard::MAX_PINNED],
    pub pin_kick: [Spring; crate::dashboard::MAX_PINNED],
    pins_seen: Option<usize>,
    /// How each interactive part answers the pointer.
    pub bubbles: Bubbles,
    /// One spring per character of the time, in fractions of the font size.
    pub hops: Vec<Spring>,
    last: Vec<u16>,
}

/// A small size change for every interactive part: a touch bigger on hover and smaller on press, with no
/// overshoot.
pub struct Bubbles {
    springs: [Spring; Target::COUNT],
}

impl Bubbles {
    fn new() -> Self {
        Self { springs: std::array::from_fn(|_| Spring::new(0.0, 520.0, 46.0).with_epsilon(0.0002, 0.01)) }
    }

    /// Points each spring at where it should be for what the pointer is doing.
    pub fn aim(&mut self, hover: Option<Target>, pressed: Option<Target>) {
        for t in Target::all() {
            self.springs[t.index()].target = if pressed == Some(t) {
                t.press()
            } else if hover == Some(t) {
                t.hover()
            } else {
                0.0
            };
        }
    }

    /// The size factor: 1.0 at rest.
    pub fn scale(&self, t: Target) -> f32 {
        1.0 + self.springs[t.index()].value
    }
}

fn pop(value: f32, stiffness: f32, damping: f32) -> Spring {
    Spring::new(value, stiffness, damping).with_epsilon(0.002, 0.05)
}

fn hop() -> Spring {
    Spring::new(0.0, 520.0, 46.0).with_epsilon(0.002, 0.05)
}

impl Motion {
    pub fn new() -> Self {
        Self {
            // All of them are critically damped (damping = 2 x the square root of the stiffness): they arrive without overshoot.
            open_time: pop(0.0, 260.0, 32.0),
            // Softer, so the date trails the time.
            open_date: pop(0.0, 180.0, 27.0),
            closed_time: pop(1.0, 260.0, 32.0),
            wave: pop(0.0, 120.0, 22.0),
            music: pop(0.0, 170.0, 26.0),
            page: pop(0.0, 260.0, 32.0),
            live: pop(0.0, 260.0, 32.0),
            sources: pop(0.0, 260.0, 32.0),
            working: pop(0.0, 120.0, 22.0),
            notices: pop(0.0, 260.0, 32.0),
            agent: pop(0.0, 260.0, 32.0),
            search: pop(0.0, 260.0, 32.0),
            // Quick, so the highlight keeps up with the arrow keys.
            launch_sel: pop(0.0, 700.0, 53.0),
            focus: pop(0.0, 400.0, 40.0),
            pin_pop: std::array::from_fn(|_| pop(1.0, 380.0, 39.0)),
            pin_kick: std::array::from_fn(|_| pop(0.0, 520.0, 46.0)),
            pins_seen: None,
            bubbles: Bubbles::new(),
            hops: Vec::new(),
            last: Vec::new(),
        }
    }

    pub fn set_search(&mut self, on: bool) {
        self.search.target = if on { 1.0 } else { 0.0 };
    }

    /// Points the highlight at result `index`. With no search showing there is nothing to glide across,
    /// so it just sits there ready for the first one.
    pub fn set_launch_selection(&mut self, index: usize, searching: bool) {
        self.launch_sel.target = index as f32;
        if !searching {
            self.launch_sel.snap();
        }
    }

    /// What every island does about the launcher: the search fades in, the highlight goes to the selection and
    /// new pins pop in.
    pub fn follow_launcher(&mut self, searching: bool, selected: usize, pins: usize) {
        self.set_search(searching);
        self.set_launch_selection(selected, searching);
        self.on_pins(pins);
    }

    pub fn set_focus(&mut self, on: bool) {
        self.focus.target = if on { 1.0 } else { 0.0 };
    }

    /// A pinned app that was not there before pops in; the ones already there, and the first count, do not move.
    pub fn on_pins(&mut self, count: usize) {
        if let Some(before) = self.pins_seen {
            for i in before..count.min(self.pin_pop.len()) {
                self.pin_pop[i].value = 0.0;
                self.pin_pop[i].velocity = 0.0;
                self.pin_pop[i].target = 1.0;
            }
        }
        self.pins_seen = Some(count);
    }

    /// The icon of pinned app `i` swells as it is opened and settles back.
    pub fn kick_pin(&mut self, i: usize) {
        if let Some(spring) = self.pin_kick.get_mut(i) {
            spring.value = 0.16;
            spring.velocity = 0.0;
        }
    }

    pub fn set_agent(&mut self, index: usize) {
        self.agent.target = index as f32;
    }

    pub fn set_notices(&mut self, open: bool) {
        self.notices.target = if open { 1.0 } else { 0.0 };
    }

    pub fn set_working(&mut self, on: bool) {
        self.working.target = if on { 1.0 } else { 0.0 };
    }

    pub fn set_sources(&mut self, open: bool) {
        self.sources.target = if open { 1.0 } else { 0.0 };
    }

    pub fn set_live(&mut self, on: bool) {
        self.live.target = if on { 1.0 } else { 0.0 };
    }

    pub fn set_page(&mut self, page: crate::dashboard::Page) {
        self.page.target = page.index() as f32;
    }

    pub fn set_music(&mut self, playing: bool) {
        self.music.target = if playing { 1.0 } else { 0.0 };
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.wave.target = if playing { 1.0 } else { 0.0 };
    }

    /// The wave is not on screen: drop it at once rather than animating it away unseen.
    pub fn park_wave(&mut self) {
        self.wave.target = 0.0;
        self.wave.snap();
    }

    pub fn set_open(&mut self, open: bool) {
        let (o, c) = if open { (1.0, 0.0) } else { (0.0, 1.0) };
        self.open_time.target = o;
        self.open_date.target = o;
        self.closed_time.target = c;
    }

    /// Kicks the characters that differ from the previous time, compared from the right so an
    /// unchanged AM/PM suffix stays put. The first call only records it.
    pub fn on_time(&mut self, text: &[u16]) {
        let first = self.last.is_empty();
        self.hops.resize_with(text.len(), hop);
        if !first {
            for (i, spring) in self.hops.iter_mut().enumerate() {
                let from_right = text.len() - 1 - i;
                let before = self.last.len().checked_sub(from_right + 1).map(|j| self.last[j]);
                if before != Some(text[i]) {
                    spring.value = HOP_START;
                    spring.velocity = 0.0;
                }
            }
        }
        self.last = text.to_vec();
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.open_time, &mut self.open_date, &mut self.closed_time, &mut self.wave, &mut self.music, &mut self.page, &mut self.live, &mut self.sources, &mut self.working, &mut self.notices, &mut self.agent, &mut self.search, &mut self.launch_sel, &mut self.focus]
            .into_iter()
            .chain(self.pin_pop.iter_mut())
            .chain(self.pin_kick.iter_mut())
            .chain(self.bubbles.springs.iter_mut())
            .chain(self.hops.iter_mut())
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
        !(self.open_time.at_rest()
            && self.open_date.at_rest()
            && self.closed_time.at_rest()
            && self.wave.at_rest()
            && self.music.at_rest()
            && self.page.at_rest()
            && self.live.at_rest()
            && self.sources.at_rest()
            && self.working.at_rest()
            && self.notices.at_rest()
            && self.agent.at_rest()
            && self.search.at_rest()
            && self.launch_sel.at_rest()
            && self.focus.at_rest()
            && self.pin_pop.iter().all(Spring::at_rest)
            && self.pin_kick.iter().all(Spring::at_rest)
            && self.bubbles.springs.iter().all(Spring::at_rest)
            && self.hops.iter().all(Spring::at_rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn settle(m: &mut Motion) {
        for _ in 0..600 {
            m.step(1.0 / 120.0);
        }
    }

    fn settled_after(m: &mut Motion, frames: usize) {
        for _ in 0..frames {
            if m.animating() {
                m.step(1.0 / 120.0);
            }
        }
    }

    #[test]
    fn every_island_follows_the_launcher_the_same_way() {
        let mut m = Motion::new();
        m.on_pins(1);
        m.follow_launcher(true, 2, 2);
        assert_eq!(m.search.target, 1.0);
        assert_eq!(m.launch_sel.target, 2.0);
        assert_eq!(m.pin_pop[1].value, 0.0, "a pin added meanwhile pops in");
        m.follow_launcher(false, 0, 2);
        assert_eq!((m.search.target, m.launch_sel.value), (0.0, 0.0), "no search: the selection waits at the top");
    }

    #[test]
    fn the_working_wave_and_the_sources_list_keep_the_loop_running_until_they_arrive() {
        let mut m = Motion::new();
        m.set_working(true);
        assert!(m.animating(), "the wave beside the notch has somewhere to go");
        settled_after(&mut m, 600);
        assert!((m.working.value - 1.0).abs() < 0.01, "it arrives instead of freezing part way: {}", m.working.value);
        m.set_sources(true);
        assert!(m.animating());
        settled_after(&mut m, 600);
        assert!((m.sources.value - 1.0).abs() < 0.01, "{}", m.sources.value);
    }

    #[test]
    fn a_search_fades_the_cards_out_and_the_results_in_and_back() {
        let mut m = Motion::new();
        assert_eq!(m.search.value, 0.0);
        m.set_search(true);
        assert!(m.animating());
        m.step(1.0 / 120.0);
        assert!(m.search.value > 0.0 && m.search.value < 0.5, "it eases in, not a cut: {}", m.search.value);
        settled_after(&mut m, 600);
        assert!((m.search.value - 1.0).abs() < 0.01 && !m.animating());
        m.set_search(false);
        settled_after(&mut m, 600);
        assert_eq!(m.search.value, 0.0);
    }

    #[test]
    fn the_selection_glides_between_rows_and_jumps_when_nothing_is_searched() {
        let mut m = Motion::new();
        m.set_launch_selection(0, true);
        settled_after(&mut m, 600);
        m.set_launch_selection(3, true);
        assert_eq!(m.launch_sel.value, 0.0, "it starts from the row it was on");
        let mut last = 0.0;
        for _ in 0..12 {
            m.step(1.0 / 120.0);
            assert!(m.launch_sel.value >= last && m.launch_sel.value < 3.0, "a smooth, forward glide: {}", m.launch_sel.value);
            last = m.launch_sel.value;
        }
        assert!(last > 0.0);
        settled_after(&mut m, 600);
        assert!((m.launch_sel.value - 3.0).abs() < 0.01);
        m.set_launch_selection(1, false);
        assert_eq!(m.launch_sel.value, 1.0, "with no search showing there is nothing to glide across");
    }

    #[test]
    fn a_new_pin_pops_in_and_the_others_stay_put() {
        let mut m = Motion::new();
        m.on_pins(2);
        assert!(m.pin_pop.iter().all(|s| s.value == 1.0), "pins already there at the start do not animate");
        m.on_pins(3);
        assert_eq!((m.pin_pop[0].value, m.pin_pop[1].value, m.pin_pop[2].value), (1.0, 1.0, 0.0));
        assert!(m.animating());
        let mut high = 0.0_f32;
        for _ in 0..600 {
            m.step(1.0 / 120.0);
            high = high.max(m.pin_pop[2].value);
        }
        assert!((m.pin_pop[2].value - 1.0).abs() < 0.01 && high < 1.02, "arrives without overshoot: {high}");
        m.on_pins(2);
        assert!(m.pin_pop[2].value > 0.9, "an unpinned icon just goes");
    }

    #[test]
    fn launching_a_pinned_app_swells_its_icon_and_settles() {
        let mut m = Motion::new();
        m.kick_pin(1);
        assert!(m.pin_kick[1].value > 0.1 && m.pin_kick[0].value == 0.0);
        assert!(m.animating());
        let mut low = f32::MAX;
        for _ in 0..600 {
            m.step(1.0 / 120.0);
            low = low.min(m.pin_kick[1].value);
        }
        assert!(low >= -0.001 && m.pin_kick[1].value == 0.0, "it settles back without dipping below: {low}");
    }

    #[test]
    fn the_search_field_ring_fades_with_the_keyboard() {
        let mut m = Motion::new();
        m.set_focus(true);
        m.step(1.0 / 120.0);
        assert!(m.focus.value > 0.0 && m.focus.value < 1.0);
        settled_after(&mut m, 600);
        assert!((m.focus.value - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_pressed_button_shrinks_a_touch_and_never_overshoots() {
        use crate::dashboard::Button;
        let target = Target::Button(Button::PlayPause);
        let mut m = Motion::new();
        m.bubbles.aim(Some(target), None);
        let mut high = 0.0_f32;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            high = high.max(m.bubbles.scale(target));
        }
        assert!((m.bubbles.scale(target) - 1.04).abs() < 0.005);
        assert!(high < 1.045, "hover must not overshoot, got {high}");
        m.bubbles.aim(Some(target), Some(target));
        let mut low = f32::MAX;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            low = low.min(m.bubbles.scale(target));
        }
        assert!((0.94..0.96).contains(&low), "pressed it shrinks by about 5%, got {low}");
        // Letting go goes back to the hover size without passing it.
        m.bubbles.aim(Some(target), None);
        let mut high = 0.0_f32;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            high = high.max(m.bubbles.scale(target));
        }
        assert!(high < 1.045, "no overshoot on release, got {high}");
        m.bubbles.aim(None, None);
        for _ in 0..600 {
            m.step(1.0 / 120.0);
        }
        assert!(!m.animating() && m.bubbles.scale(target) == 1.0, "it settles when the pointer leaves");
    }

    /// The main loop only steps the springs while `animating()`, so a hover that is a hair above rest must
    /// still count as moving, or the highlight would never arrive.
    #[test]
    fn a_hover_highlight_arrives_and_leaves_in_the_real_loop() {
        let target = Target::ClipRow(0);
        let mut m = Motion::new();
        m.bubbles.aim(Some(target), None);
        assert!(m.animating(), "the hover has somewhere to go");
        for _ in 0..240 {
            if m.animating() {
                m.step(1.0 / 120.0);
            }
        }
        assert!((m.bubbles.scale(target) - 1.001).abs() < 0.0003, "hover level {}", m.bubbles.scale(target));
        m.bubbles.aim(None, None);
        assert!(m.animating(), "and it has to leave again");
        for _ in 0..240 {
            if m.animating() {
                m.step(1.0 / 120.0);
            }
        }
        assert_eq!(m.bubbles.scale(target), 1.0);
    }

    #[test]
    fn the_icon_turn_on_hover_eases_in_and_the_arrow_flips_smoothly() {
        use crate::dashboard::Floating;
        let gear = Target::Floating(Floating::Settings);
        let mut m = Motion::new();
        m.bubbles.aim(Some(gear), None);
        for _ in 0..6 {
            m.step(1.0 / 120.0);
        }
        let part = (m.bubbles.scale(gear) - 1.0) / gear.hover();
        assert!(part > 0.05 && part < 0.95, "partway through its turn, got {part}");
        m.set_sources(true);
        let mut last = 0.0_f32;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            assert!(m.sources.value >= last - 1e-4 && m.sources.value <= 1.0001, "no overshoot");
            last = m.sources.value;
        }
        assert!((m.sources.value - 1.0).abs() < 0.001);
    }

    #[test]
    fn first_time_does_not_hop() {
        let mut m = Motion::new();
        m.on_time(&utf16("12:44"));
        assert!(!m.animating());
    }

    #[test]
    fn only_changed_digits_hop() {
        let mut m = Motion::new();
        m.on_time(&utf16("12:44"));
        m.on_time(&utf16("12:45"));
        let moving: Vec<bool> = m.hops.iter().map(|s| !s.at_rest()).collect();
        assert_eq!(moving, [false, false, false, false, true]);
        assert!(m.animating());
        settle(&mut m);
        assert!(!m.animating());
        assert!(m.hops.iter().all(|s| s.value == 0.0));
    }

    #[test]
    fn unchanged_am_pm_suffix_stays_put() {
        let mut m = Motion::new();
        m.on_time(&utf16("12:59 PM"));
        m.on_time(&utf16("1:00 PM"));
        let moving: Vec<bool> = m.hops.iter().map(|s| !s.at_rest()).collect();
        assert_eq!(moving, [true, false, true, true, false, false, false]);
    }

    #[test]
    fn settles_within_a_second_and_a_half() {
        let mut m = Motion::new();
        m.on_time(&utf16("12:44"));
        m.on_time(&utf16("12:45"));
        m.set_open(true);
        let mut steps = 0;
        while m.animating() && steps < 1000 {
            m.step(1.0 / 120.0);
            steps += 1;
        }
        assert!(steps <= 180, "took {steps} steps at 120 Hz");
    }

    #[test]
    fn a_hop_settles_without_overshoot() {
        let mut m = Motion::new();
        m.on_time(&utf16("9:59"));
        m.on_time(&utf16("10:00"));
        let mut over = false;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            over |= m.hops.iter().any(|s| s.value > 0.001);
        }
        assert!(!over, "digits arrive without passing their place");
    }

    #[test]
    fn open_pop_settles_at_one_without_overshoot() {
        let mut m = Motion::new();
        m.set_open(true);
        let mut peak = 0.0_f32;
        for _ in 0..600 {
            m.step(1.0 / 120.0);
            peak = peak.max(m.open_time.value);
        }
        assert!(peak <= 1.001, "peak {peak}");
        assert_eq!(m.open_time.value, 1.0);
        assert_eq!(m.closed_time.value, 0.0);
    }
}
