#[derive(Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    /// Distance and speed below which the spring counts as settled.
    pub epsilon: f32,
    pub speed_epsilon: f32,
}

impl Spring {
    pub fn new(value: f32, stiffness: f32, damping: f32) -> Self {
        Self { value, velocity: 0.0, target: value, stiffness, damping, epsilon: 0.05, speed_epsilon: 0.05 }
    }

    pub fn with_epsilon(mut self, position: f32, speed: f32) -> Self {
        self.epsilon = position;
        self.speed_epsilon = speed;
        self
    }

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
        (self.target - self.value).abs() < self.epsilon && self.velocity.abs() < self.speed_epsilon
    }

    pub fn snap(&mut self) {
        self.value = self.target;
        self.velocity = 0.0;
    }
}
