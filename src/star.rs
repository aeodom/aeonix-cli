//! The four-pointed star, drawn into a character grid. Shared by `fetch`
//! (animated) and the system-management UI (static, plus a comet), which can
//! draw extra glyphs into the same grid before it is turned into lines.

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

use crate::{animation::lerp_color, theme::Theme};

pub const W: usize = 25;
pub const H: usize = 13;
/// Centre cell. Odd dimensions put the centre on a real cell, so all four
/// points are symmetric.
pub const CX: usize = 12;
pub const CY: usize = 6;
/// Star half-extent in columns/rows. Sits just inside the orbit.
const STAR_RX: f32 = 10.0;
const STAR_RY: f32 = 5.0;
/// Orbit radii (columns/rows) for things circling the star. 2:1 because
/// terminal cells are about twice as tall as wide.
pub const ORBIT_RX: f32 = 12.0;
pub const ORBIT_RY: f32 = 6.0;

pub type Grid = Vec<Vec<(char, Color)>>;

pub fn blank() -> Grid {
    vec![vec![(' ', Color::Reset); W]; H]
}

/// `pulse` is 0..1: it breathes the star's size and brightens its core.
/// Pass 1.0 for a static star.
pub fn draw_star(grid: &mut Grid, theme: &Theme, pulse: f32) {
    let scale = 0.86 + 0.14 * pulse;
    for r in 0..H {
        for c in 0..W {
            let x = (c as f32 - CX as f32) / STAR_RX;
            let y = (r as f32 - CY as f32) / STAR_RY;
            // |x|^0.5 + |y|^0.5 <= 1 is an astroid: a four-pointed star.
            let f = x.abs().sqrt() + y.abs().sqrt();
            if f > scale {
                continue;
            }
            let t = f / scale; // 0 at the core, 1 at the edge
            // Full blocks only: shade glyphs (░▒▓) blend the colour into the
            // background and make themed colours look dim. The gradient is
            // carried by colour instead.
            let ch = '█';
            let base = lerp_color(theme.primary, theme.secondary, t);
            let glow = (1.0 - t) * pulse * 0.6;
            grid[r][c] = (ch, lerp_color(base, theme.foreground, glow));
        }
    }
}

/// Writes a glyph if the position is inside the grid and the cell is empty.
pub fn put(grid: &mut Grid, col: i32, row: i32, ch: char, color: Color) {
    if col < 0 || row < 0 || col as usize >= W || row as usize >= H {
        return;
    }
    let cell = &mut grid[row as usize][col as usize];
    if cell.0 == ' ' {
        *cell = (ch, color);
    }
}

pub fn to_lines(grid: &Grid) -> Vec<Line<'static>> {
    grid.iter()
        .map(|row| {
            let mut spans = Vec::new();
            let mut run = String::new();
            let mut color = Color::Reset;
            for &(ch, c) in row {
                if !run.is_empty() && c != color {
                    spans.push(Span::styled(std::mem::take(&mut run), Style::new().fg(color)));
                }
                color = c;
                run.push(ch);
            }
            if !run.is_empty() {
                spans.push(Span::styled(run, Style::new().fg(color)));
            }
            Line::from(spans)
        })
        .collect()
}
