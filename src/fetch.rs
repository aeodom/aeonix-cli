//! `aeonix fetch`: animated star on the left, system info on the right, the
//! terminal's 16 colours along the bottom. Live; exits on q / Esc / Ctrl+C.

use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

use color_eyre::Result;
use ratatui::{
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};

use crate::{
    animation::{lerp_color, Clock},
    event::{is_quit, Event, Events},
    info::{self, Info},
    star,
    terminal::Session,
    theme::Theme,
    util::truncate,
};

const GAP: u16 = 6;
const LABEL_W: usize = 6;
/// icon + two spaces + padded label + two spaces
const PREFIX_W: usize = 3 + LABEL_W + 2;
const MIN_INFO_W: u16 = 24;
const INFO_ROWS: u16 = 9; // 5 fields with a blank line between each
/// header, blank, star, blank, colour row
const TOTAL_H: u16 = 1 + 1 + star::H as u16 + 1 + 1;

pub async fn run(theme: Theme) -> Result<()> {
    let info = Info::gather();
    let mut uptime = info::uptime_string();
    let mut uptime_at = Instant::now();

    let mut term = Session::start()?;
    let mut events = Events::new(Duration::from_millis(33));
    let clock = Clock::new();

    loop {
        if uptime_at.elapsed() >= Duration::from_secs(1) {
            uptime = info::uptime_string();
            uptime_at = Instant::now();
        }
        term.draw(|f| draw(f, &theme, &info, &uptime, &clock))?;

        match events.next().await {
            Some(Event::Key(key)) if is_quit(&key) => break,
            None => break,
            _ => {}
        }
    }
    Ok(())
}

fn draw(f: &mut Frame, theme: &Theme, info: &Info, uptime: &str, clock: &Clock) {
    let area = f.area();
    f.render_widget(
        Block::new().style(Style::new().fg(theme.foreground).bg(theme.background)),
        area,
    );

    let star_w = star::W as u16;
    let need_w = star_w + GAP + MIN_INFO_W;
    if area.width < need_w || area.height < TOTAL_H {
        let msg = format!("terminal too small (needs {need_w}x{TOTAL_H})");
        f.render_widget(
            Paragraph::new(Span::styled(msg, Style::new().fg(theme.muted)))
                .alignment(Alignment::Center),
            Rect::new(area.x, area.y + area.height / 2, area.width, 1),
        );
        return;
    }

    // Nerd Font icons (nf-linux-nixos, window, terminal, clock, microchip).
    let fields: [(&str, &str, &str); 5] = [
        ("\u{f313}", "OS", info.os),
        ("\u{f2d0}", "WM", &info.wm),
        ("\u{f489}", "Shell", &info.shell),
        ("\u{f017}", "Uptime", uptime),
        ("\u{f2db}", "CPU", &info.cpu),
    ];
    let longest = fields.iter().map(|(_, _, v)| v.chars().count()).max().unwrap_or(0);
    let avail = area.width - star_w - GAP;
    let info_w = ((PREFIX_W + longest) as u16).max(MIN_INFO_W).min(avail);
    let total_w = star_w + GAP + info_w;

    let x0 = area.x + (area.width - total_w) / 2;
    let y0 = area.y + (area.height - TOTAL_H) / 2;
    let body_y = y0 + 2;

    // Header
    f.render_widget(
        Paragraph::new(Span::styled(
            "✦ AEONIX",
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        ))
        .alignment(Alignment::Center),
        Rect::new(x0, y0, total_w, 1),
    );

    // Star
    let mut grid = star::blank();
    star::draw_star(&mut grid, theme, clock.pulse(3.0));
    sparkles(&mut grid, theme, clock);
    f.render_widget(
        Paragraph::new(star::to_lines(&grid)),
        Rect::new(x0, body_y, star_w, star::H as u16),
    );

    // Info
    let value_w = info_w as usize - PREFIX_W;
    let mut lines: Vec<Line> = Vec::new();
    for (i, (icon, label, value)) in fields.iter().enumerate() {
        if i > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{icon}  "), Style::new().fg(theme.secondary)),
            Span::styled(
                format!("{:<w$}  ", label, w = LABEL_W),
                Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
            ),
            Span::styled(truncate(value, value_w), Style::new().fg(theme.foreground)),
        ]));
    }
    f.render_widget(
        Paragraph::new(lines),
        Rect::new(
            x0 + star_w + GAP,
            body_y + (star::H as u16 - INFO_ROWS) / 2,
            info_w,
            INFO_ROWS,
        ),
    );

    // Terminal colours: two cells wide x one row tall is roughly square.
    // Indexed 0-15 follow the terminal's own palette, not the AEONIX theme.
    let mut swatches: Vec<Span> = Vec::new();
    for i in 0..16u8 {
        swatches.push(Span::styled("██", Style::new().fg(Color::Indexed(i))));
        if i < 15 {
            swatches.push(Span::raw(" "));
        }
    }
    f.render_widget(
        Paragraph::new(Line::from(swatches)).alignment(Alignment::Center),
        Rect::new(x0, body_y + star::H as u16 + 1, total_w, 1),
    );
}

/// Four points circling the star, twinkling out of phase.
fn sparkles(grid: &mut star::Grid, theme: &Theme, clock: &Clock) {
    let t = clock.secs();
    for (k, ch) in ['✦', '✧', '·', '✧'].iter().enumerate() {
        let angle = t * 0.45 + k as f32 * TAU / 4.0;
        let col = (star::CX as f32 + star::ORBIT_RX * angle.cos()).round() as i32;
        let row = (star::CY as f32 + star::ORBIT_RY * angle.sin()).round() as i32;
        // Twinkle between a soft and a full-strength secondary colour.
        let twinkle = 0.5 - 0.5 * (t * 2.0 + k as f32 * 1.7).cos();
        let strength = 0.45 + 0.55 * twinkle;
        star::put(grid, col, row, *ch, lerp_color(theme.muted, theme.secondary, strength));
    }
}
