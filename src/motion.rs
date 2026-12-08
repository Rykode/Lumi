use crate::dashboard::Target;
use crate::spring::Spring;

const HOP_START: f32 = -0.22;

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
    /// 0 on the dashboard, 1 on the clipboard page: the two fade through each other.
    pub page: Spring,
    /// How each interactive part answers the pointer.
    pub bubbles: Bubbles,
    /// One spring per character of the time, in fractions of the font size.
    pub hops: Vec<Spring>,
    last: Vec<u16>,
}

/// A bouncy size change for every interactive part: bigger on hover, squashed on press, and a
/// springy overshoot when it lets go.
pub struct Bubbles {
    springs: [Spring; Target::COUNT],
}

impl Bubbles {
    fn new() -> Self {
        Self { springs: std::array::from_fn(|_| Spring::new(0.0, 520.0, 15.0).with_epsilon(0.002, 0.05)) }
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
    Spring::new(0.0, 520.0, 15.0).with_epsilon(0.002, 0.05)
}

impl Motion {
    pub fn new() -> Self {
        Self {
            open_time: pop(0.0, 260.0, 12.0),
            // Softer, so the date trails the time.
            open_date: pop(0.0, 180.0, 11.0),
            closed_time: pop(1.0, 260.0, 12.0),
            wave: pop(0.0, 120.0, 18.0),
            music: pop(0.0, 170.0, 20.0),
            page: pop(0.0, 260.0, 26.0),
            live: pop(0.0, 260.0, 26.0),
            agent: pop(0.0, 260.0, 26.0),
            bubbles: Bubbles::new(),
            hops: Vec::new(),
            last: Vec::new(),
        }
    }

    pub fn set_agent(&mut self, index: usize) {
        self.agent.target = index as f32;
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
        [&mut self.open_time, &mut self.open_date, &mut self.closed_time, &mut self.wave, &mut self.music, &mut self.page, &mut self.live, &mut self.agent]
            .into_iter()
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
            && self.agent.at_rest()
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

    #[test]
    fn a_pressed_button_squashes_and_bounces_back_past_its_hover_size() {
        use crate::dashboard::Button;
        let target = Target::Button(Button::PlayPause);
        let mut m = Motion::new();
        m.bubbles.aim(Some(target), None);
        for _ in 0..240 {
            m.step(1.0 / 120.0);
        }
        assert!((m.bubbles.scale(target) - 1.10).abs() < 0.01);
        m.bubbles.aim(Some(target), Some(target));
        let mut low = f32::MAX;
        for _ in 0..60 {
            m.step(1.0 / 120.0);
            low = low.min(m.bubbles.scale(target));
        }
        assert!(low < 0.9, "pressed it should squash, got {low}");
        // Letting go springs back past the hover size before settling there.
        m.bubbles.aim(Some(target), None);
        let mut high = 0.0_f32;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            high = high.max(m.bubbles.scale(target));
        }
        assert!(high > 1.12, "it should overshoot, got {high}");
        assert!((m.bubbles.scale(target) - 1.10).abs() < 0.01);
        m.bubbles.aim(None, None);
        for _ in 0..600 {
            m.step(1.0 / 120.0);
        }
        assert!(!m.animating() && m.bubbles.scale(target) == 1.0, "it settles when the pointer leaves");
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
    fn a_hop_bounces_past_zero() {
        let mut m = Motion::new();
        m.on_time(&utf16("9:59"));
        m.on_time(&utf16("10:00"));
        let mut crossed = false;
        for _ in 0..240 {
            m.step(1.0 / 120.0);
            crossed |= m.hops.iter().any(|s| s.value > 0.01);
        }
        assert!(crossed, "digits should overshoot and come back");
    }

    #[test]
    fn open_pop_overshoots_then_settles_at_one() {
        let mut m = Motion::new();
        m.set_open(true);
        let mut peak = 0.0_f32;
        for _ in 0..600 {
            m.step(1.0 / 120.0);
            peak = peak.max(m.open_time.value);
        }
        assert!(peak > 1.02, "peak {peak}");
        assert_eq!(m.open_time.value, 1.0);
        assert_eq!(m.closed_time.value, 0.0);
    }
}
