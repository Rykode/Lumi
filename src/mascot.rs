//! The mascot: a pair of eyes beside the clock in the closed notch that react to what is going on. A look is a handful
//! of numbers (how open the eyes are, how far the lids cover them from above and below, where they look, an extra
//! such as a sweat drop), each expression is one set of them, and the eyes ease from one set to the next. `pick`
//! chooses the expression from the values Lumi keeps, by a fixed order of what matters most.

use std::cell::RefCell;
use std::time::{Duration, Instant};

// ---- What the user can change -----------------------------------------------------------------

/// The user's choices, packed in one number so that Settings keeps them in one key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub on: bool,
    /// 0 soft corners, 1 square ones.
    pub shape: u8,
    /// An index into `ACCESSORIES`.
    pub accessory: u8,
    /// 70 to 140, in percent.
    pub size: u8,
    /// The colour of the eyes: a hue, or the island's accent when None.
    pub hue: Option<u16>,
    /// Which things it reacts to, a bit for each of `REACTIONS`.
    pub reactions: u8,
    /// An index into `EYES`.
    pub eyes: u8,
    /// How lively it is: 0 calm, 1 bubbly, 2 wild.
    pub energy: u8,
}

pub const ENERGY: &[&str] = &["Calm", "Bubbly", "Wild"];
pub const ACCESSORIES: &[&str] = &["None", "Glasses", "Shades", "Headphones", "Party hat"];
pub const EYES: &[&str] = &["Pills", "Tall", "Round"];
pub const SHAPES: &[&str] = &["Soft", "Square"];

impl Default for Config {
    fn default() -> Self {
        Config { on: true, shape: 0, accessory: 0, size: 100, hue: None, reactions: 0xFF, eyes: 0, energy: 1 }
    }
}

impl Config {
    pub fn pack(self) -> u64 {
        u64::from(self.on) | u64::from(self.shape.min(1)) << 1 | u64::from(self.accessory.min(15)) << 3 | u64::from(self.size.clamp(70, 140) - 70) << 7 | u64::from(self.hue.unwrap_or(0).min(359)) << 14 | u64::from(self.hue.is_some()) << 23 | u64::from(self.reactions) << 24 | u64::from(self.eyes.min(7)) << 32 | u64::from(self.energy.min(3)) << 35
    }

    /// Reads a packed number, holding every part inside its range.
    pub fn unpack(n: u64) -> Config {
        let part = |shift: u32, bits: u32| ((n >> shift) & ((1u64 << bits) - 1)) as u32;
        Config {
            on: part(0, 1) == 1,
            shape: (part(1, 2) as u8).min(SHAPES.len() as u8 - 1),
            accessory: (part(3, 4) as u8).min(ACCESSORIES.len() as u8 - 1),
            size: (70 + part(7, 7) as u8).min(140),
            hue: (part(23, 1) == 1).then(|| (part(14, 9) as u16).min(359)),
            reactions: part(24, 8) as u8,
            eyes: (part(32, 3) as u8).min(EYES.len() as u8 - 1),
            energy: (part(35, 2) as u8).min(ENERGY.len() as u8 - 1),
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

/// A look as numbers. The ones that are plain numbers ease from one expression to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// How tall the eyes are: 0 shut, 1 as drawn, a little over 1 wide with surprise.
    pub eye_open: f32,
    /// How wide they are, 1 as drawn.
    pub eye_w: f32,
    /// How much of the eye the upper lid covers at the end near the nose and at the far end (0 to 0.7): the first
    /// higher than the second is cross, the other way worried or sad.
    pub lid_in: f32,
    pub lid_out: f32,
    /// How much the lower lid pushes up: a smile in the eyes.
    pub squint: f32,
    pub look_x: f32,
    pub look_y: f32,
    pub blush: f32,
    /// The bounce, in radii (up is negative).
    pub bob: f32,
    /// The size of the pair, 1 as drawn; it pops above 1 when a look changes.
    pub scale: f32,
    pub kind: EyeKind,
    pub extra: Extra,
    /// Dark glasses over the eyes, from the expression rather than the accessory.
    pub shades: bool,
}

impl Face {
    const BASE: Face = Face { eye_open: 1.0, eye_w: 1.0, lid_in: 0.0, lid_out: 0.0, squint: 0.0, look_x: 0.0, look_y: 0.0, blush: 0.0, bob: 0.0, scale: 1.0, kind: EyeKind::Dot, extra: Extra::None, shades: false };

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
            Expression::Neutral => b,
            Expression::Happy => Face { squint: 0.3, blush: 0.35, ..b },
            Expression::Joy => Face { kind: EyeKind::Arc, blush: 0.6, ..b },
            Expression::Wink => Face { squint: 0.3, blush: 0.4, ..b },
            Expression::Love => Face { kind: EyeKind::Heart, blush: 0.9, extra: Extra::Heart, ..b },
            Expression::Excited => Face { kind: EyeKind::Star, blush: 0.5, extra: Extra::Spark, bob: -0.12, ..b },
            Expression::Proud => Face { eye_open: 0.85, lid_in: 0.15, lid_out: 0.15, squint: 0.15, look_y: -0.3, blush: 0.2, ..b },
            Expression::Cool => Face { shades: true, ..b },
            Expression::Sleepy => Face { eye_open: 0.9, lid_in: 0.5, lid_out: 0.5, look_y: 0.35, ..b },
            Expression::Asleep => Face { kind: EyeKind::Line, eye_open: 0.05, extra: Extra::Zzz, ..b },
            Expression::Tired => Face { lid_in: 0.2, lid_out: 0.5, look_y: 0.3, ..b },
            Expression::Focused => Face { eye_open: 0.9, lid_in: 0.5, lid_out: 0.1, ..b },
            Expression::Thinking => Face { look_x: 0.8, look_y: -0.6, lid_out: 0.15, extra: Extra::Question, ..b },
            Expression::Surprised => Face { eye_open: 1.3, eye_w: 1.15, ..b },
            Expression::Alarmed => Face { eye_open: 1.3, eye_w: 1.1, extra: Extra::Bang, bob: -0.1, ..b },
            Expression::Worried => Face { lid_in: 0.0, lid_out: 0.5, look_y: 0.15, extra: Extra::Sweat, ..b },
            Expression::Sad => Face { lid_in: 0.0, lid_out: 0.65, look_y: 0.45, extra: Extra::Tear, ..b },
            Expression::Sweating => Face { eye_open: 0.9, lid_in: 0.3, lid_out: 0.25, extra: Extra::Sweat, ..b },
            Expression::Hot => Face { eye_open: 0.8, lid_in: 0.35, lid_out: 0.35, blush: 1.0, extra: Extra::Steam, ..b },
            Expression::Bored => Face { eye_open: 0.9, lid_in: 0.5, lid_out: 0.5, look_x: -0.7, ..b },
            Expression::Dancing => Face { kind: EyeKind::Arc, blush: 0.5, extra: Extra::Note, bob: -0.18, ..b },
            Expression::Celebrating => Face { kind: EyeKind::Arc, eye_w: 1.15, blush: 0.7, extra: Extra::Spark, bob: -0.2, ..b },
            Expression::Mischief => Face { lid_in: 0.45, lid_out: 0.05, squint: 0.2, look_x: 0.7, ..b },
            Expression::Confused => Face { look_x: -0.5, look_y: -0.3, lid_in: 0.1, lid_out: 0.3, extra: Extra::Question, ..b },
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
    /// A running count of seconds, so a fidget comes and goes without a timer of its own.
    pub tick: u64,
}

/// The expression for a mood, most important first; a reaction the user switched off is skipped.
pub fn pick(m: &Mood, cfg: &Config) -> Expression {
    if cfg.reacts(0) && m.since_notice.is_some_and(|s| s < 14.0) {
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
    if cfg.reacts(6) && (0..5).contains(&m.hour) {
        return Expression::Tired;
    }
    // Now and then it fidgets for a couple of seconds, a different way each time.
    if m.tick % 45 >= 42 {
        return [Expression::Wink, Expression::Mischief, Expression::Cool, Expression::Love, Expression::Bored, Expression::Proud][(m.tick / 45 % 6) as usize];
    }
    Expression::Happy
}

// ---- Living ----------------------------------------------------------------------------------

/// The fields that move on springs, in the order of `Face::fields`.
const FIELDS: usize = 10;

impl Face {
    fn fields(&self) -> [f32; FIELDS] {
        [self.eye_open, self.eye_w, self.lid_in, self.lid_out, self.squint, self.look_x, self.look_y, self.blush, self.bob, self.scale]
    }

    fn set_fields(&mut self, f: [f32; FIELDS]) {
        self.eye_open = f[0].clamp(0.02, 1.7);
        self.eye_w = f[1].clamp(0.7, 1.6);
        self.lid_in = f[2].clamp(0.0, 0.7);
        self.lid_out = f[3].clamp(0.0, 0.7);
        self.squint = f[4].clamp(0.0, 0.6);
        self.look_x = f[5].clamp(-1.2, 1.2);
        self.look_y = f[6].clamp(-1.2, 1.2);
        self.blush = f[7].clamp(0.0, 1.0);
        self.bob = f[8].clamp(-0.9, 0.4);
        self.scale = f[9].clamp(0.6, 1.6);
    }
}

struct Live {
    /// Where each field is, and how fast it is going.
    x: [f32; FIELDS],
    v: [f32; FIELDS],
    face: Face,
    to: Expression,
    at: Instant,
    since_notice: Option<Instant>,
    since_done: Option<Instant>,
    blink_at: Instant,
    /// Where the eyes wander to while nothing else holds them, and when they pick another place.
    wander: (f32, f32),
    wander_at: Instant,
    start: Instant,
}

thread_local! {
    /// An expression shown whatever is going on: for previews and for trying faces in Settings.
    static FORCED: std::cell::Cell<Option<Expression>> = const { std::cell::Cell::new(None) };
    static LIVE: RefCell<Live> = RefCell::new({
        let now = Instant::now();
        let face = Expression::Happy.face();
        Live { x: face.fields(), v: [0.0; FIELDS], face, to: Expression::Happy, at: now, since_notice: None, since_done: None, blink_at: now + Duration::from_secs(3), wander: (0.0, 0.0), wander_at: now, start: now }
    });
}

/// Shows one expression whatever is going on (None goes back to choosing).
pub fn force(e: Option<Expression>) {
    FORCED.set(e);
}

/// The look being shown by hand, if any.
pub fn forced() -> Option<Expression> {
    FORCED.get()
}

/// A notification came in: the eyes jump.
pub fn notice() {
    LIVE.with(|l| {
        let mut l = l.borrow_mut();
        l.since_notice = Some(Instant::now());
        l.v[8] -= 7.0;
        l.v[9] += 9.0;
    });
}

/// Something finished: a task ticked off, a timer, a download. The eyes hop for joy.
pub fn cheer() {
    LIVE.with(|l| {
        let mut l = l.borrow_mut();
        l.since_done = Some(Instant::now());
        l.v[8] -= 8.0;
        l.v[9] += 7.0;
    });
}

/// How long a blink lasts.
const BLINK: Duration = Duration::from_millis(150);

fn blink_gap(now: Instant, base: Instant, energy: u8) -> Duration {
    // Not on a beat: a bubbly one blinks more often, sometimes twice in a row.
    let (low, span) = match energy {
        0 => (3000, 3000),
        1 => (1800, 2400),
        _ => (1100, 1800),
    };
    Duration::from_millis(low + (now.duration_since(base).as_millis() as u64 * 2654435761 % span))
}

/// The spring each energy gives the eyes: stiffness and damping (a bubbly one overshoots, a wild one rings).
fn spring_of(energy: u8) -> (f32, f32) {
    match energy {
        0 => (260.0, 32.0),
        1 => (430.0, 14.0),
        _ => (520.0, 8.5),
    }
}

/// Moves the eyes toward the expression and gives them with the blink and the idle life applied. Call once per frame.
pub fn frame(mood: &Mood, cfg: &Config, now: Instant) -> (Expression, Face) {
    LIVE.with(|l| {
        let mut l = l.borrow_mut();
        let mut mood = *mood;
        mood.since_notice = l.since_notice.map(|t| now.duration_since(t).as_secs_f32());
        mood.since_done = l.since_done.map(|t| now.duration_since(t).as_secs_f32());
        let forced = FORCED.get();
        let to = forced.unwrap_or_else(|| pick(&mood, cfg));
        let dt = now.duration_since(l.at).as_secs_f32().min(0.1);
        l.at = now;
        let t = now.duration_since(l.start).as_secs_f32();
        let lively = cfg.energy > 0;
        let mut target = to.face();
        // A new look pops: the eyes swell, hop and squash, and spring back.
        if to != l.to {
            l.to = to;
            if lively && forced.is_none() || forced.is_some() && lively {
                let punch = if cfg.energy >= 2 { 1.5 } else { 1.0 };
                l.v[9] += 6.0 * punch;
                l.v[8] -= 4.5 * punch;
                l.v[0] -= 5.0 * punch;
                l.v[1] += 4.0 * punch;
            }
        }
        if lively {
            // Between looks it is never still: a breath, a sway, and a glance about now and then.
            let amp = if cfg.energy >= 2 { 1.6 } else { 1.0 };
            target.bob += 0.05 * amp * (t * 2.6).sin();
            target.scale += 0.025 * amp * (t * 3.1 + 1.0).sin();
            target.eye_w += 0.03 * amp * (t * 2.3).sin();
            if now >= l.wander_at {
                let h = (now.duration_since(l.start).as_millis() as u64).wrapping_mul(2654435761);
                l.wander = (((h >> 3) % 1000) as f32 / 1000.0 * 1.2 - 0.6, ((h >> 13) % 1000) as f32 / 1000.0 * 0.8 - 0.45);
                l.wander_at = now + Duration::from_millis(900 + (h >> 7) % 1700);
            }
            // Only where the look does not decide where to look.
            let free = if target.look_x.abs() + target.look_y.abs() < 0.2 { 1.0 } else { 0.0 };
            target.look_x += l.wander.0 * free * amp * 0.8;
            target.look_y += l.wander.1 * free * amp * 0.8;
            if matches!(to, Expression::Dancing | Expression::Celebrating | Expression::Excited) {
                // They hop to a beat.
                let beat = (t * 9.0).sin();
                target.bob -= 0.16 * amp * beat.abs();
                target.scale += 0.07 * amp * beat.abs();
                target.eye_w += 0.08 * amp * beat;
            }
        }
        let goal = target.fields();
        let mut x = l.x;
        let mut v = l.v;
        if forced.is_some() && !lively {
            x = goal;
            v = [0.0; FIELDS];
        } else {
            let (k, c) = spring_of(cfg.energy);
            // Small steps keep a stiff spring steady whatever the frame time.
            let steps = ((dt / 0.004).ceil() as usize).clamp(1, 30);
            let h = dt / steps as f32;
            for _ in 0..steps {
                for i in 0..FIELDS {
                    v[i] += (k * (goal[i] - x[i]) - c * v[i]) * h;
                    x[i] += v[i] * h;
                }
            }
        }
        l.x = x;
        l.v = v;
        let mut face = Face { kind: target.kind, extra: target.extra, shades: target.shades, ..l.face };
        face.set_fields(x);
        l.face = face;
        if now >= l.blink_at {
            let into = now.duration_since(l.blink_at);
            if into < BLINK {
                let half = BLINK.as_secs_f32() / 2.0;
                let shut = 1.0 - ((into.as_secs_f32() - half).abs() / half).clamp(0.0, 1.0);
                // Shut at the middle of the blink, and squashed wide as it goes.
                face.eye_open *= 1.0 - shut * 0.97;
                if lively {
                    face.eye_w *= 1.0 + 0.2 * shut;
                }
            } else {
                l.blink_at = now + blink_gap(now, l.blink_at, cfg.energy);
            }
        }
        (to, face)
    })
}

/// Whether frames are needed now: a calm mascot only while it moves or blinks, a lively one all the time it shows.
pub fn busy(now: Instant, cfg: &Config) -> bool {
    if cfg.energy > 0 {
        return true;
    }
    LIVE.with(|l| {
        let l = l.borrow();
        // A look picked by hand has not been drawn yet.
        if FORCED.get().is_some_and(|f| f != l.to) {
            return true;
        }
        let moving = l.v.iter().any(|v| v.abs() > 0.02) || l.x.iter().zip(l.to.face().fields()).any(|(a, b)| (a - b).abs() > 0.01);
        moving || (now >= l.blink_at && now.duration_since(l.blink_at) < BLINK + Duration::from_millis(40))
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
        let c = Config { on: true, shape: 1, accessory: 4, size: 120, hue: Some(280), reactions: 0b1010_0110, eyes: 2, energy: 2 };
        assert_eq!(Config::unpack(c.pack()), c);
        assert_eq!(Config::unpack(Config::default().pack()), Config::default());
        let wild = Config::unpack(u64::MAX);
        assert!(wild.shape <= 1 && (wild.accessory as usize) < ACCESSORIES.len() && (70..=140).contains(&wild.size) && wild.hue.is_none_or(|h| h < 360) && (wild.eyes as usize) < EYES.len());
        assert_eq!(Config::unpack(0).size, 70);
        for size in [70u8, 100, 127, 128, 135, 140] {
            let c = Config { size, hue: Some(200), ..Config::default() };
            assert_eq!((Config::unpack(c.pack()).size, Config::unpack(c.pack()).hue), (size, Some(200)), "size {size}");
        }
    }

    #[test]
    fn there_are_twenty_four_expressions_each_in_range_and_none_the_same() {
        assert_eq!(Expression::ALL.len(), 24);
        for e in Expression::ALL {
            let f = e.face();
            assert!((0.0..=1.4).contains(&f.eye_open) && (0.8..=1.3).contains(&f.eye_w) && (0.0..=0.7).contains(&f.lid_in) && (0.0..=0.7).contains(&f.lid_out) && (0.0..=0.6).contains(&f.squint) && (-1.0..=1.0).contains(&f.look_x) && (-1.0..=1.0).contains(&f.look_y) && (0.0..=1.0).contains(&f.blush) && (-0.3..=0.1).contains(&f.bob) && (0.9..=1.2).contains(&f.scale), "{e:?}");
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
        let seen: std::collections::HashSet<Expression> = (0..6).map(|n| pick(&Mood { tick: 45 * n + 43, ..mood() }, &cfg)).collect();
        assert_eq!(seen.len(), 6, "a different fidget each time");
        assert_eq!(pick(&Mood { tick: 10, ..mood() }, &cfg), Expression::Happy);
    }

    #[test]
    fn a_bubbly_mascot_overshoots_and_settles_and_a_calm_one_does_not_overshoot() {
        let m = Mood { cpu: 99.0, ..mood() };
        let target = Expression::Hot.face();
        for (energy, overshoots) in [(1u8, true), (0u8, false)] {
            let cfg = Config { energy, ..Config::default() };
            LIVE.with(|l| {
                let mut l = l.borrow_mut();
                let now = Instant::now();
                let face = Expression::Happy.face();
                *l = Live { x: face.fields(), v: [0.0; FIELDS], face, to: Expression::Happy, at: now, since_notice: None, since_done: None, blink_at: now + Duration::from_secs(60), wander: (0.0, 0.0), wander_at: now + Duration::from_secs(600), start: now };
            });
            let start = Instant::now();
            let (e, first) = frame(&m, &cfg, start);
            assert_eq!(e, Expression::Hot);
            assert!((first.lid_in - target.lid_in).abs() > 0.05, "it has not arrived at once");
            let (mut now, mut top, mut last) = (start, 0.0f32, first);
            for _ in 0..150 {
                now += Duration::from_millis(16);
                last = frame(&m, &cfg, now).1;
                top = top.max(last.lid_in);
            }
            assert_eq!(top > target.lid_in + 0.01, overshoots, "energy {energy}: highest {top} against {}", target.lid_in);
            assert!((last.lid_in - target.lid_in).abs() < 0.03 && (last.eye_open - target.eye_open).abs() < 0.05, "settled");
        }
    }

    #[test]
    fn a_calm_mascot_rests_between_blinks_and_a_lively_one_never_does() {
        let calm = Config { energy: 0, ..Config::default() };
        let lively = Config { energy: 1, ..Config::default() };
        let now = Instant::now();
        assert!(busy(now, &lively));
        LIVE.with(|l| {
            let mut l = l.borrow_mut();
            let face = Expression::Happy.face();
            l.x = face.fields();
            l.v = [0.0; FIELDS];
            l.to = Expression::Happy;
            l.blink_at = now + Duration::from_secs(5);
        });
        assert!(!busy(now, &calm), "settled and not blinking: no frames");
        assert!(next_wake(now) >= Duration::from_secs(4));
    }

    #[test]
    fn every_look_stays_inside_what_the_drawing_can_take_even_when_kicked_hard() {
        let cfg = Config { energy: 2, ..Config::default() };
        let mut now = Instant::now();
        for _ in 0..40 {
            notice();
            cheer();
            for e in Expression::ALL {
                FORCED.set(Some(e));
                now += Duration::from_millis(33);
                let (_, f) = frame(&mood(), &cfg, now);
                assert!((0.0..=1.7).contains(&f.eye_open) && (0.0..=0.7).contains(&f.lid_in) && (0.0..=0.7).contains(&f.lid_out) && (0.0..=0.6).contains(&f.squint) && (0.6..=1.6).contains(&f.scale) && (-0.9..=0.4).contains(&f.bob), "{e:?} {f:?}");
            }
        }
        FORCED.set(None);
    }
}
