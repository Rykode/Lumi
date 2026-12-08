//! Island state: what it is, where it wants to be, how it animates.
//! Pure logic (no Win32), all sizes in device-independent pixels (DIPs).

use crate::spring::Spring;

/// Size of the (fixed) window canvas the island is drawn inside.
pub const CANVAS_W: f32 = 460.0;
pub const CANVAS_H: f32 = 140.0;
/// Gap between the top of the screen and the island.
pub const TOP_MARGIN: f32 = 8.0;

const COLLAPSED: (f32, f32) = (140.0, 36.0);
const EXPANDED: (f32, f32) = (400.0, 104.0);

pub struct Island {
    pub w: Spring,
    pub h: Spring,
    pub hovered: bool,
    pub pinned: bool,
}

impl Island {
    pub fn new() -> Self {
        // Slightly under-damped = a little overshoot, the "Dynamic Island" feel.
        Self {
            w: Spring::new(COLLAPSED.0, 380.0, 24.0),
            h: Spring::new(COLLAPSED.1, 380.0, 24.0),
            hovered: false,
            pinned: false,
        }
    }

    pub fn expanded(&self) -> bool {
        self.hovered || self.pinned
    }

    /// Re-aim the springs at the current state's target size.
    pub fn retarget(&mut self) {
        let (w, h) = if self.expanded() { EXPANDED } else { COLLAPSED };
        self.w.target = w;
        self.h.target = h;
    }

    pub fn step(&mut self, dt: f32) {
        self.w.step(dt);
        self.h.step(dt);
    }

    pub fn animating(&self) -> bool {
        !(self.w.at_rest() && self.h.at_rest())
    }

    /// 0.0 collapsed .. 1.0 expanded, for fading content in and out.
    pub fn progress(&self) -> f32 {
        let t = (self.h.value - COLLAPSED.1) / (EXPANDED.1 - COLLAPSED.1);
        t.clamp(0.0, 1.0)
    }

    /// Current pill rect in DIPs within the canvas: (left, top, right, bottom).
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        let w = self.w.value.max(1.0);
        let h = self.h.value.max(1.0);
        let left = (CANVAS_W - w) / 2.0;
        (left, 0.0, left + w, h)
    }

    /// Corner radius: fully round when short, softer when tall.
    pub fn radius(&self) -> f32 {
        (self.h.value / 2.0).min(34.0)
    }
}
