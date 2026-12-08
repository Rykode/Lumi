//! A small damped spring used to animate every island dimension.

#[derive(Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Higher = snappier.
    pub stiffness: f32,
    /// Lower than critical damping (2 * sqrt(stiffness)) = overshoot / bounce.
    pub damping: f32,
}

impl Spring {
    pub fn new(value: f32, stiffness: f32, damping: f32) -> Self {
        Self { value, velocity: 0.0, target: value, stiffness, damping }
    }

    /// Advance by `dt` seconds. Sub-stepped so large frame gaps stay stable.
    pub fn step(&mut self, dt: f32) {
        let mut remaining = dt.min(0.1);
        while remaining > 0.0 {
            let h = remaining.min(1.0 / 240.0);
            let accel = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= h;
        }
    }

    pub fn at_rest(&self) -> bool {
        (self.target - self.value).abs() < 0.05 && self.velocity.abs() < 0.05
    }

    pub fn snap(&mut self) {
        self.value = self.target;
        self.velocity = 0.0;
    }
}
