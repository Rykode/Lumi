//! The mascot: a small character beside the clock in the closed notch that reacts to what is going on. A face is a
//! handful of numbers (how open the eyes are, the brows, the curve of the mouth, an extra such as a sweat drop),
//! each expression is one set of them, and the face eases from one set to the next. `pick` chooses the expression
//! from the values Lumi keeps, by a fixed order of what matters most.

use std::cell::RefCell;
use std::time::{Duration, Instant};

// ---- What the user can change -----------------------------------------------------------------

/// The user's choices, packed in one number so that Settings keeps them in one key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub on: bool,
    /// 0 round, 1 soft square.
    pub shape: u8,
    /// An index into `ACCESSORIES`.
    pub accessory: u8,
    /// 70 to 140, in percent.
    pub size: u8,
    /// The colour of the body: a hue, or the island's accent when None.
    pub hue: Option<u16>,
    /// Which things it reacts to, a bit for each of `REACTIONS`.
    pub reactions: u8,
    /// An index into `EYES`.
    pub eyes: u8,
}

pub const ACCESSORIES: &[&str] = &["None", "Glasses", "Shades", "Headphones", "Party hat", "Cat ears", "Antenna"];
pub const EYES: &[&str] = &["Dots", "Tall", "Round"];
pub const SHAPES: &[&str] = &["Round", "Soft square"];
/// What it can react to, in the order of the bits.
pub const REACTIONS: &[&str] = &["Notifications", "Finishing things", "Low battery", "Heavy CPU", "Focus", "Music", "Sleeping when idle", "Camera and microphone"];

impl Default for Config {
    fn default() -> Self {
        Config { on: true, shape: 0, accessory: 0, size: 100, hue: None, reactions: 0xFF, eyes: 0 }
    }
}

impl Config {
    pub fn pack(self) -> u64 {
        u64::from(self.on) | u64::from(self.shape.min(1)) << 1 | u64::from(self.accessory.min(15)) << 3 | u64::from(self.size.clamp(70, 140)) << 7 | u64::from(self.hue.unwrap_or(0).min(359)) << 14 | u64::from(self.hue.is_some()) << 23 | u64::from(self.reactions) << 24 | u64::from(self.eyes.min(7)) << 32
    }

    /// Reads a packed number, holding every part inside its range.
    pub fn unpack(n: u64) -> Config {
        let part = |shift: u32, bits: u32| ((n >> shift) & ((1u64 << bits) - 1)) as u32;
        Config {
            on: part(0, 1) == 1,
            shape: (part(1, 2) as u8).min(SHAPES.len() as u8 - 1),
            accessory: (part(3, 4) as u8).min(ACCESSORIES.len() as u8 - 1),
            size: (part(7, 7) as u8).clamp(70, 140),
            hue: (part(23, 1) == 1).then(|| (part(14, 9) as u16).min(359)),
            reactions: part(24, 8) as u8,
            eyes: (part(32, 3) as u8).min(EYES.len() as u8 - 1),
        }
    }

    pub fn reacts(&self, bit: usize) -> bool {
        self.reactions >> bit & 1 == 1
    }
}

// ---- Faces ------------------------------------------------------------------------------------

/// Something drawn beside the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    None,
    Zzz,
    Note,
    Sweat,
    Tear,
    Steam,
    Spark,
    Bang,
    Question,
    Heart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeKind {
    Dot,
    Arc,
    Heart,
    Star,
    Line,
}

/// A face as numbers. The ones that are plain numbers ease from one expression to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// 0 shut to 1 wide open.
    pub eye_open: f32,
    pub look_x: f32,
    pub look_y: f32,
    /// -1 lowered to 1 raised.
    pub brow_lift: f32,
    /// -1 worried (inner ends up) to 1 cross (inner ends down).
    pub brow_tilt: f32,
    /// -1 frown to 1 smile.
    pub mouth_curve: f32,
    /// 0 a line to 1 a wide open mouth.
    pub mouth_open: f32,
    /// 0.3 narrow to 1 wide.
    pub mouth_w: f32,
    pub blush: f32,
    /// The face's bounce, in radii (up is negative).
    pub bob: f32,
    pub kind: EyeKind,
    pub extra: Extra,
    /// Dark glasses over the eyes, from the expression rather than the accessory.
    pub shades: bool,
}

impl Face {
    const BASE: Face = Face { eye_open: 1.0, look_x: 0.0, look_y: 0.0, brow_lift: 0.0, brow_tilt: 0.0, mouth_curve: 0.3, mouth_open: 0.0, mouth_w: 0.6, blush: 0.0, bob: 0.0, kind: EyeKind::Dot, extra: Extra::None, shades: false };

    fn ease(&mut self, to: &Face, k: f32) {
        let mix = |a: &mut f32, b: f32| *a += (b - *a) * k;
        mix(&mut self.eye_open, to.eye_open);
        mix(&mut self.look_x, to.look_x);
        mix(&mut self.look_y, to.look_y);
        mix(&mut self.brow_lift, to.brow_lift);
        mix(&mut self.brow_tilt, to.brow_tilt);
        mix(&mut self.mouth_curve, to.mouth_curve);
        mix(&mut self.mouth_open, to.mouth_open);
        mix(&mut self.mouth_w, to.mouth_w);
        mix(&mut self.blush, to.blush);
        mix(&mut self.bob, to.bob);
        self.kind = to.kind;
        self.extra = to.extra;
        self.shades = to.shades;
    }

    /// Whether easing toward `to` has more to do.
    fn differs(&self, to: &Face) -> bool {
        let d = |a: f32, b: f32| (a - b).abs() > 0.01;
        d(self.eye_open, to.eye_open) || d(self.look_x, to.look_x) || d(self.look_y, to.look_y) || d(self.brow_lift, to.brow_lift) || d(self.brow_tilt, to.brow_tilt) || d(self.mouth_curve, to.mouth_curve) || d(self.mouth_open, to.mouth_open) || d(self.mouth_w, to.mouth_w) || d(self.blush, to.blush)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Expression {
    Neutral,
    Happy,
    Joy,
    Wink,
    Love,
    Excited,
    Proud,
    Cool,
    Sleepy,
    Asleep,
    Tired,
    Focused,
    Thinking,
    Surprised,
    Alarmed,
    Worried,
    Sad,
    Sweating,
    Hot,
    Bored,
    Dancing,
    Celebrating,
    Mischief,
    Confused,
}

impl Expression {
    pub const ALL: [Expression; 24] = [
        Expression::Neutral, Expression::Happy, Expression::Joy, Expression::Wink, Expression::Love, Expression::Excited, Expression::Proud, Expression::Cool, Expression::Sleepy, Expression::Asleep, Expression::Tired, Expression::Focused,
        Expression::Thinking, Expression::Surprised, Expression::Alarmed, Expression::Worried, Expression::Sad, Expression::Sweating, Expression::Hot, Expression::Bored, Expression::Dancing, Expression::Celebrating, Expression::Mischief, Expression::Confused,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Expression::Neutral => "Neutral",
            Expression::Happy => "Happy",
            Expression::Joy => "Joy",
            Expression::Wink => "Wink",
            Expression::Love => "Love",
            Expression::Excited => "Excited",
            Expression::Proud => "Proud",
            Expression::Cool => "Cool",
            Expression::Sleepy => "Sleepy",
            Expression::Asleep => "Asleep",
            Expression::Tired => "Tired",
            Expression::Focused => "Focused",
            Expression::Thinking => "Thinking",
            Expression::Surprised => "Surprised",
            Expression::Alarmed => "Alarmed",
            Expression::Worried => "Worried",
            Expression::Sad => "Sad",
            Expression::Sweating => "Sweating",
            Expression::Hot => "Hot",
            Expression::Bored => "Bored",
            Expression::Dancing => "Dancing",
            Expression::Celebrating => "Celebrating",
            Expression::Mischief => "Mischief",
            Expression::Confused => "Confused",
        }
    }

    /// The numbers of the expression.
    pub fn face(self) -> Face {
        let b = Face::BASE;
        match self {
            Expression::Neutral => Face { mouth_curve: 0.0, mouth_w: 0.45, ..b },
            Expression::Happy => Face { mouth_curve: 0.7, mouth_w: 0.65, blush: 0.3, ..b },
            Expression::Joy => Face { kind: EyeKind::Arc, mouth_curve: 1.0, mouth_open: 0.55, mouth_w: 0.75, blush: 0.6, brow_lift: 0.4, ..b },
            Expression::Wink => Face { kind: EyeKind::Line, eye_open: 0.1, mouth_curve: 0.9, mouth_w: 0.65, blush: 0.4, ..b },
            Expression::Love => Face { kind: EyeKind::Heart, mouth_curve: 0.9, mouth_w: 0.55, blush: 0.9, extra: Extra::Heart, ..b },
            Expression::Excited => Face { kind: EyeKind::Star, mouth_curve: 1.0, mouth_open: 0.8, mouth_w: 0.7, blush: 0.5, brow_lift: 0.8, extra: Extra::Spark, bob: -0.12, ..b },
            Expression::Proud => Face { eye_open: 0.7, look_y: -0.2, mouth_curve: 0.8, mouth_w: 0.5, brow_lift: 0.5, blush: 0.2, ..b },
            Expression::Cool => Face { eye_open: 0.9, mouth_curve: 0.55, mouth_w: 0.5, shades: true, ..b },
            Expression::Sleepy => Face { eye_open: 0.3, brow_lift: -0.2, mouth_curve: -0.1, mouth_open: 0.2, mouth_w: 0.4, look_y: 0.3, ..b },
            Expression::Asleep => Face { kind: EyeKind::Line, eye_open: 0.05, mouth_curve: 0.1, mouth_open: 0.25, mouth_w: 0.35, extra: Extra::Zzz, ..b },
            Expression::Tired => Face { eye_open: 0.45, brow_lift: -0.5, brow_tilt: -0.3, mouth_curve: -0.25, mouth_w: 0.5, look_y: 0.25, ..b },
            Expression::Focused => Face { eye_open: 0.65, brow_lift: -0.3, brow_tilt: 0.7, mouth_curve: -0.05, mouth_w: 0.4, look_x: 0.0, ..b },
            Expression::Thinking => Face { eye_open: 0.9, look_x: 0.7, look_y: -0.5, brow_lift: 0.6, brow_tilt: -0.2, mouth_curve: -0.1, mouth_w: 0.35, extra: Extra::Question, ..b },
            Expression::Surprised => Face { eye_open: 1.0, brow_lift: 1.0, mouth_curve: 0.0, mouth_open: 0.9, mouth_w: 0.35, ..b },
            Expression::Alarmed => Face { eye_open: 1.0, brow_lift: 0.9, brow_tilt: -0.4, mouth_curve: -0.3, mouth_open: 0.6, mouth_w: 0.45, extra: Extra::Bang, bob: -0.1, ..b },
            Expression::Worried => Face { eye_open: 0.95, brow_lift: 0.5, brow_tilt: -0.9, mouth_curve: -0.6, mouth_w: 0.5, look_y: 0.1, extra: Extra::Sweat, ..b },
            Expression::Sad => Face { eye_open: 0.7, brow_lift: 0.1, brow_tilt: -0.8, mouth_curve: -0.9, mouth_w: 0.45, look_y: 0.4, extra: Extra::Tear, ..b },
            Expression::Sweating => Face { eye_open: 0.85, brow_tilt: -0.5, brow_lift: 0.2, mouth_curve: -0.35, mouth_open: 0.3, mouth_w: 0.55, extra: Extra::Sweat, ..b },
            Expression::Hot => Face { eye_open: 0.6, brow_tilt: 0.3, mouth_curve: -0.2, mouth_open: 0.7, mouth_w: 0.6, blush: 1.0, extra: Extra::Steam, ..b },
            Expression::Bored => Face { eye_open: 0.5, look_x: -0.6, brow_lift: -0.4, mouth_curve: -0.15, mouth_w: 0.4, ..b },
            Expression::Dancing => Face { kind: EyeKind::Arc, mouth_curve: 1.0, mouth_open: 0.5, mouth_w: 0.7, blush: 0.5, extra: Extra::Note, bob: -0.18, ..b },
            Expression::Celebrating => Face { kind: EyeKind::Arc, mouth_curve: 1.0, mouth_open: 0.9, mouth_w: 0.8, blush: 0.7, brow_lift: 0.9, extra: Extra::Spark, bob: -0.2, ..b },
            Expression::Mischief => Face { eye_open: 0.7, brow_tilt: 0.6, brow_lift: 0.3, mouth_curve: 0.8, mouth_w: 0.7, look_x: 0.5, ..b },
            Expression::Confused => Face { eye_open: 0.9, look_x: -0.4, look_y: -0.2, brow_lift: 0.5, brow_tilt: -0.5, mouth_curve: -0.3, mouth_w: 0.35, extra: Extra::Question, ..b },
        }
    }
}

// ---- Choosing the expression ------------------------------------------------------------------

/// What `pick` looks at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mood {
    /// Seconds since a notification came, a thing finished, if either did.
    pub since_notice: Option<f32>,
    pub since_done: Option<f32>,
    /// Battery percent, and whether it is on battery.
    pub battery: u32,
    pub on_battery: bool,
    pub cpu: f32,
    pub focus: bool,
    pub music: bool,
    pub idle_secs: u64,
    pub hour: u32,
    pub watching: bool,
    pub searching: bool,
    /// Which second of the last minute it is, so a fidget comes and goes without a timer of its own.
    pub tick: u64,
}

/// The expression for a mood, most important first; a reaction the user switched off is skipped.
pub fn pick(m: &Mood, cfg: &Config) -> Expression {
    if cfg.reacts(0) && m.since_notice.is_some_and(|s| s < 10.0) {
        return Expression::Alarmed;
    }
    if cfg.reacts(1) && m.since_done.is_some_and(|s| s < 8.0) {
        return Expression::Celebrating;
    }
    if cfg.reacts(2) && m.on_battery && m.battery <= 15 {
        return if m.battery <= 8 { Expression::Sad } else { Expression::Worried };
    }
    if cfg.reacts(3) && m.cpu >= 90.0 {
        return if m.cpu >= 97.0 { Expression::Hot } else { Expression::Sweating };
    }
    if cfg.reacts(4) && m.focus {
        return Expression::Focused;
    }
    if cfg.reacts(5) && m.music {
        return Expression::Dancing;
    }
    if cfg.reacts(6) {
        if m.idle_secs >= 20 * 60 {
            return Expression::Asleep;
        }
        if m.idle_secs >= 6 * 60 {
            return Expression::Sleepy;
        }
    }
    if cfg.reacts(7) && m.watching {
        return Expression::Surprised;
    }
    if m.searching {
        return Expression::Thinking;
    }
    if (0..5).contains(&m.hour) {
        return Expression::Tired;
    }
    // Now and then it fidgets for a couple of seconds, a different way each time.
    if m.tick % 45 >= 42 {
        return [Expression::Wink, Expression::Mischief, Expression::Cool, Expression::Love, Expression::Bored, Expression::Proud][(m.tick / 45 % 6) as usize];
    }
    Expression::Happy
}

// ---- Living ----------------------------------------------------------------------------------

struct Live {
    face: Face,
    to: Expression,
    at: Instant,
    since_notice: Option<Instant>,
    since_done: Option<Instant>,
    blink_at: Instant,
}

thread_local! {
    static LIVE: RefCell<Live> = RefCell::new(Live { face: Expression::Happy.face(), to: Expression::Happy, at: Instant::now(), since_notice: None, since_done: None, blink_at: Instant::now() + Duration::from_secs(3) });
}

/// A notification came in.
pub fn notice() {
    LIVE.with(|l| l.borrow_mut().since_notice = Some(Instant::now()));
}

/// Something finished: a task ticked off, a timer, a download.
pub fn cheer() {
    LIVE.with(|l| l.borrow_mut().since_done = Some(Instant::now()));
}

/// How long a blink lasts, and how long between them.
const BLINK: Duration = Duration::from_millis(160);

fn blink_gap(now: Instant, base: Instant) -> Duration {
    // Not on a beat: between three and six seconds, from the clock.
    Duration::from_millis(3000 + (now.duration_since(base).as_millis() as u64 * 2654435761 % 3000))
}

/// Eases the face toward the expression and gives it with the blink applied. Call once per frame.
pub fn frame(mood: &Mood, cfg: &Config, now: Instant) -> (Expression, Face) {
    LIVE.with(|l| {
        let mut l = l.borrow_mut();
        let mut mood = *mood;
        mood.since_notice = l.since_notice.map(|t| now.duration_since(t).as_secs_f32());
        mood.since_done = l.since_done.map(|t| now.duration_since(t).as_secs_f32());
        let to = pick(&mood, cfg);
        let dt = now.duration_since(l.at).as_secs_f32().min(0.2);
        l.at = now;
        l.to = to;
        let target = to.face();
        l.face.ease(&target, 1.0 - (-dt * 12.0).exp());
        let mut face = l.face;
        if now >= l.blink_at {
            let into = now.duration_since(l.blink_at);
            if into < BLINK {
                let half = BLINK.as_secs_f32() / 2.0;
                let t = into.as_secs_f32();
                // Shut at the middle of the blink, open at either end.
                face.eye_open *= ((t - half).abs() / half).clamp(0.0, 1.0);
            } else {
                l.blink_at = now + blink_gap(now, l.blink_at);
            }
        }
        // Dancing and celebrating move all the time; the rest only bob when they change.
        if matches!(to, Expression::Dancing | Expression::Celebrating | Expression::Excited) {
            face.bob = target.bob * (0.5 + 0.5 * (now.duration_since(l.blink_at.min(now)).as_secs_f32() * 9.0).sin().abs());
        }
        (to, face)
    })
}

/// Whether frames are needed soon: the face is still easing, a blink is going, or the face moves by itself.
pub fn busy(now: Instant) -> bool {
    LIVE.with(|l| {
        let l = l.borrow();
        l.face.differs(&l.to.face()) || (now >= l.blink_at && now.duration_since(l.blink_at) < BLINK + Duration::from_millis(40)) || matches!(l.to, Expression::Dancing | Expression::Celebrating | Expression::Excited)
    })
}

/// How long until the mascot next needs a frame when it is at rest: its next blink.
pub fn next_wake(now: Instant) -> Duration {
    LIVE.with(|l| l.borrow().blink_at.saturating_duration_since(now)).max(Duration::from_millis(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mood() -> Mood {
        Mood { battery: 100, hour: 14, ..Default::default() }
    }

    #[test]
    fn a_config_survives_packing_and_unknown_numbers_are_held_to_range() {
        let c = Config { on: true, shape: 1, accessory: 5, size: 120, hue: Some(280), reactions: 0b1010_0110, eyes: 2 };
        assert_eq!(Config::unpack(c.pack()), c);
        assert_eq!(Config::unpack(Config::default().pack()), Config::default());
        let wild = Config::unpack(u64::MAX);
        assert!(wild.shape <= 1 && (wild.accessory as usize) < ACCESSORIES.len() && (70..=140).contains(&wild.size) && wild.hue.is_none_or(|h| h < 360) && (wild.eyes as usize) < EYES.len());
        assert_eq!(Config::unpack(0).size, 70);
    }

    #[test]
    fn there_are_twenty_four_expressions_each_in_range_and_none_the_same() {
        assert_eq!(Expression::ALL.len(), 24);
        for e in Expression::ALL {
            let f = e.face();
            assert!((0.0..=1.0).contains(&f.eye_open) && (-1.0..=1.0).contains(&f.brow_lift) && (-1.0..=1.0).contains(&f.brow_tilt) && (-1.0..=1.0).contains(&f.mouth_curve) && (0.0..=1.0).contains(&f.mouth_open) && (0.3..=1.0).contains(&f.mouth_w) && (0.0..=1.0).contains(&f.blush) && (-0.3..=0.1).contains(&f.bob), "{e:?}");
            assert!(!e.label().is_empty());
        }
        for (i, a) in Expression::ALL.iter().enumerate() {
            for b in &Expression::ALL[i + 1..] {
                assert_ne!(a.face(), b.face(), "{a:?} and {b:?} look the same");
            }
        }
    }

    #[test]
    fn the_order_of_what_matters_decides_the_face() {
        let cfg = Config::default();
        assert_eq!(pick(&mood(), &cfg), Expression::Happy);
        assert_eq!(pick(&Mood { music: true, ..mood() }, &cfg), Expression::Dancing);
        assert_eq!(pick(&Mood { music: true, focus: true, ..mood() }, &cfg), Expression::Focused, "focus beats music");
        assert_eq!(pick(&Mood { focus: true, cpu: 95.0, ..mood() }, &cfg), Expression::Sweating);
        assert_eq!(pick(&Mood { cpu: 99.0, ..mood() }, &cfg), Expression::Hot);
        assert_eq!(pick(&Mood { on_battery: true, battery: 12, ..mood() }, &cfg), Expression::Worried);
        assert_eq!(pick(&Mood { on_battery: true, battery: 5, ..mood() }, &cfg), Expression::Sad);
        assert_eq!(pick(&Mood { on_battery: false, battery: 5, ..mood() }, &cfg), Expression::Happy, "plugged in is fine");
        assert_eq!(pick(&Mood { since_done: Some(2.0), on_battery: true, battery: 5, ..mood() }, &cfg), Expression::Celebrating);
        assert_eq!(pick(&Mood { since_notice: Some(1.0), since_done: Some(2.0), ..mood() }, &cfg), Expression::Alarmed);
        assert_eq!(pick(&Mood { since_notice: Some(30.0), ..mood() }, &cfg), Expression::Happy, "it calms down");
        assert_eq!(pick(&Mood { idle_secs: 7 * 60, ..mood() }, &cfg), Expression::Sleepy);
        assert_eq!(pick(&Mood { idle_secs: 30 * 60, music: true, ..mood() }, &cfg), Expression::Dancing, "music keeps it up");
        assert_eq!(pick(&Mood { idle_secs: 30 * 60, ..mood() }, &cfg), Expression::Asleep);
        assert_eq!(pick(&Mood { hour: 3, ..mood() }, &cfg), Expression::Tired);
        assert_eq!(pick(&Mood { searching: true, ..mood() }, &cfg), Expression::Thinking);
        // A reaction that is switched off is passed over.
        let quiet = Config { reactions: 0, ..cfg };
        assert_eq!(pick(&Mood { music: true, cpu: 99.0, since_notice: Some(1.0), idle_secs: 9999, ..mood() }, &quiet), Expression::Happy);
        // It fidgets for a few seconds of each 45.
        assert_ne!(pick(&Mood { tick: 43, ..mood() }, &cfg), Expression::Happy);
        assert_eq!(pick(&Mood { tick: 10, ..mood() }, &cfg), Expression::Happy);
    }

    #[test]
    fn the_face_eases_toward_the_expression_and_settles() {
        let cfg = Config::default();
        let start = Instant::now();
        let m = Mood { cpu: 99.0, ..mood() };
        let (e, first) = frame(&m, &cfg, start);
        assert_eq!(e, Expression::Hot);
        let target = Expression::Hot.face();
        assert!((first.blush - target.blush).abs() > 0.05, "it has not arrived at once");
        let mut now = start;
        let mut last = first;
        for _ in 0..60 {
            now += Duration::from_millis(33);
            last = frame(&m, &cfg, now).1;
        }
        assert!((last.blush - target.blush).abs() < 0.02 && (last.mouth_open - target.mouth_open).abs() < 0.03);
        assert!(!LIVE.with(|l| l.borrow().face.differs(&target)), "settled");
    }
}
