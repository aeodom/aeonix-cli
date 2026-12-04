//! `aeonix stats`: a minimal live resource box, all four metrics in one row. Exits on q / Esc / Ctrl+C.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use color_eyre::Result;
use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Padding, Paragraph},
    Frame,
};
use sysinfo::{Disks, System, MINIMUM_CPU_UPDATE_INTERVAL};

use crate::{
    event::{is_quit, Event, Events},
    terminal::Session,
    theme::Theme,
};

/// glyph + two spaces + label padded to 4 + space + percentage (4)
const CELL_W: u16 = 12;
const SEP: u16 = 3;
/// four cells, three separators, one space of padding each side, two borders
const BOX_W: u16 = 4 * CELL_W + 3 * SEP + 4;
/// top border, one row, bottom border
const BOX_H: u16 = 3;

// Nerd Font glyphs: microchip, memory, swap, hard disk.
const ICON_CPU: &str = "\u{f2db}";
const ICON_MEM: &str = "\u{f035b}";
const ICON_SWAP: &str = "\u{f04e1}";
const ICON_DISK: &str = "\u{f0a0}";

#[derive(Clone, Copy, Default)]
struct Usage {
    cpu: f32,
    mem: f32,
    swap: f32,
    disk: f32,
}

struct Sampler {
    sys: System,
    disks: Disks,
    disks_at: Instant,
}

impl Sampler {
    fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        Self {
            sys,
            disks: Disks::new_with_refreshed_list(),
            disks_at: Instant::now(),
        }
    }

    fn sample(&mut self) -> Usage {
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        // Disk usage changes slowly; re-listing every few seconds is plenty.
        if self.disks_at.elapsed() >= Duration::from_secs(5) {
            self.disks = Disks::new_with_refreshed_list();
            self.disks_at = Instant::now();
        }
        Usage {
            cpu: self.sys.global_cpu_usage(),
            mem: percent(self.sys.used_memory(), self.sys.total_memory()),
            swap: percent(self.sys.used_swap(), self.sys.total_swap()),
            disk: root_disk_percent(&self.disks),
        }
    }
}

fn percent(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f64 / total as f64 * 100.0) as f32
    }
}

/// The disk metric always measures `/`.
fn root_disk_percent(disks: &Disks) -> f32 {
    disks
        .list()
        .iter()
        .find(|d| d.mount_point() == Path::new("/"))
        .map(|d| percent(d.total_space().saturating_sub(d.available_space()), d.total_space()))
        .unwrap_or(0.0)
}

/// Fixed width (4 chars) so the layout never shifts as digits change.
fn format_percent(value: f32) -> String {
    let n = value.round().clamp(0.0, 100.0) as u32;
    format!("{n:>3}%")
}

pub async fn run(theme: Theme) -> Result<()> {
    let mut sampler = Sampler::new();
    // CPU usage is computed between two samples; wait out the minimum interval
    // so the first frame already shows a real value.
    tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL).await;
    let mut usage = sampler.sample();
    let mut sampled_at = Instant::now();

    let mut term = Session::start()?;
    let mut events = Events::new(Duration::from_millis(100));

    loop {
        if sampled_at.elapsed() >= Duration::from_secs(1) {
            usage = sampler.sample();
            sampled_at = Instant::now();
        }
        term.draw(|f| draw(f, &theme, &usage))?;

        match events.next().await {
            Some(Event::Key(key)) if is_quit(&key) => break,
            None => break,
            _ => {}
        }
    }
    Ok(())
}

fn draw(f: &mut Frame, theme: &Theme, usage: &Usage) {
    let area = f.area();
    f.render_widget(
        Block::new().style(Style::new().fg(theme.foreground).bg(theme.background)),
        area,
    );

    if area.width < BOX_W || area.height < BOX_H {
        let msg = format!("terminal too small (needs {BOX_W}x{BOX_H})");
        f.render_widget(
            Paragraph::new(Span::styled(msg, Style::new().fg(theme.muted)))
                .alignment(Alignment::Center),
            Rect::new(area.x, area.y + area.height / 2, area.width, 1),
        );
        return;
    }

    let rect = Rect::new(
        area.x + (area.width - BOX_W) / 2,
        area.y + (area.height - BOX_H) / 2,
        BOX_W,
        BOX_H,
    );
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.muted))
        .title(Span::styled(
            " AEONIX ",
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Center)
        .padding(Padding::horizontal(1));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    // One row: glyph, label and percentage for each metric.
    let cells = [
        (ICON_CPU, "CPU", usage.cpu),
        (ICON_MEM, "MEM", usage.mem),
        (ICON_SWAP, "SWAP", usage.swap),
        (ICON_DISK, "DISK", usage.disk),
    ];
    let mut spans: Vec<Span> = Vec::new();
    for (i, (icon, label, value)) in cells.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" ".repeat(SEP as usize)));
        }
        spans.push(Span::styled(format!("{icon}  "), Style::new().fg(theme.secondary)));
        spans.push(Span::styled(format!("{label:<4} "), Style::new().fg(theme.muted)));
        spans.push(Span::styled(format_percent(*value), Style::new().fg(theme.foreground)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)).alignment(Alignment::Center), inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_handles_zero_total() {
        assert_eq!(percent(5, 0), 0.0);
        assert_eq!(percent(50, 200), 25.0);
    }

    #[test]
    fn percent_text_is_fixed_width() {
        assert_eq!(format_percent(7.2), "  7%");
        assert_eq!(format_percent(99.6), "100%");
        assert_eq!(format_percent(250.0), "100%");
        assert_eq!(format_percent(-3.0), "  0%");
    }
}
