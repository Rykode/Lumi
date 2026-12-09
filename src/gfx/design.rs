//! What the whole app draws with: one neutral ramp (the `ds` colours), one accent, quiet hairlines and a few
//! radii. The surfaces, borders and text are neutral; the accent marks the selection, the progress and the
//! one number that matters.

pub(super) type Rgb = (f32, f32, f32);

/// The design system: a neutral ramp, three text roles, one hairline and the radii. Surfaces are steps of
/// the ramp, never tinted; depth comes from the steps and the hairline.
pub(super) mod ds {
    use super::Rgb;

    /// The island itself.
    pub const BG: Rgb = (0.0, 0.0, 0.0);
    /// Cards and rows at rest, when hovered, and selected.
    pub const SURFACE: Rgb = (0.068, 0.068, 0.074);
    pub const SURFACE_UP: Rgb = (0.104, 0.104, 0.112);
    pub const SURFACE_SEL: Rgb = (0.146, 0.146, 0.156);
    /// The hairline: white at a few percent over the surfaces.
    pub const HAIRLINE: Rgb = (0.15, 0.15, 0.16);
    /// Primary, secondary and muted text.
    pub const TEXT: Rgb = (0.93, 0.93, 0.94);
    pub const TEXT_2: Rgb = (0.63, 0.64, 0.67);
    pub const TEXT_3: Rgb = (0.43, 0.44, 0.47);
    /// Radii in DIPs: controls, cards, panels.
    pub const R_CONTROL: f32 = 8.0;
    /// A highlighted row inside a card: the card's radius less the padding between them, but not below 4.
    pub const R_ROW: f32 = 4.0;
    pub const R_CARD: f32 = 12.0;
    pub const R_PANEL: f32 = 16.0;
}
