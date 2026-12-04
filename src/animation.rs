//! Time-based animation helpers. Animations derive from elapsed time rather
//! than frame counts, so speed stays constant whatever the tick rate.

use std::{f32::consts::TAU, time::Instant};

use ratatui::style::Color;

pub struct Clock(Instant);

impl Clock {
    pub fn new() -> Self {
        Self(Instant::now())
    }

    pub fn secs(&self) -> f32 {
        self.0.elapsed().as_secs_f32()
    }

    /// Smooth 0..1..0 wave with the given period in seconds.
    pub fn pulse(&self, period: f32) -> f32 {
        0.5 - 0.5 * (TAU * self.secs() / period).cos()
    }
}

/// Blends two RGB colours. Non-RGB colours (e.g. `Reset`) cannot be blended,
/// so they switch at the midpoint instead.
pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ => {
            if t < 0.5 {
                a
            } else {
                b
            }
        }
    }
}
