//! The shared system-management screen: a pulsing star with a comet orbiting
//! it, and an `AEONIX` heading above a `STDOUT` panel showing the latest line
//! of the running command's output. When the command ends, `l` opens a
//! scrollable view of its complete output for debugging.
//!
//! The loop `select!`s over input/animation ticks and the subprocess channel,
//! and only draws on ticks, so the comet keeps moving at a steady rate no
//! matter how fast (or whether) the command prints.

use std::{collections::VecDeque, time::Duration};

use color_eyre::Result;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Padding, Paragraph},
    Frame,
};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    animation::{lerp_color, Clock},
    event::{is_ctrl_c, is_quit, Event, Events},
    runner::{self, Job, Msg, Outcome},
    star,
    terminal::Session,
    theme::{Status, Theme},
    util::truncate,
};

const GAP: u16 = 6;
const RIGHT_MIN: u16 = 30;
const RIGHT_MAX: u16 = 56;
/// heading, blank, panel (3), blank, status, "Press q", "Press l"
const RIGHT_ROWS: u16 = 9;
const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
/// Keeps memory bounded on enormous builds; the oldest lines are dropped.
const MAX_LOG_LINES: usize = 50_000;

enum Phase {
    Running,
    Done(Outcome),
}

impl Phase {
    fn status(&self) -> Status {
        match self {
            Phase::Running => Status::Running,
            Phase::Done(Outcome::Success) => Status::Success,
            Phase::Done(Outcome::Failed(_)) => Status::Error,
            Phase::Done(Outcome::Interrupted) => Status::Interrupted,
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Normal,
    Command,
    Error,
    Warning,
}

fn classify(line: &str) -> Kind {
    if line.starts_with("$ ") {
        return Kind::Command;
    }
    let lower = line.to_lowercase();
    if lower.contains("error") || lower.starts_with("fatal") {
        Kind::Error
    } else if lower.contains("warning") {
        Kind::Warning
    } else {
        Kind::Normal
    }
}

/// The scrollable log. Lines are hard-wrapped to the current width, so
/// nothing is cut off; the wrapped rows are rebuilt when the width changes.
struct LogView {
    top: usize,
    max_top: usize,
    page: usize,
    width: usize,
    rows: Vec<(String, Kind)>,
}

impl LogView {
    fn new() -> Self {
        Self {
            top: usize::MAX, // open at the bottom, where failures usually are
            max_top: 0,
            page: 1,
            width: 0, // forces the first wrap
            rows: Vec::new(),
        }
    }
}

struct State {
    /// Latest output line, shown in the STDOUT panel (includes live progress).
    line: String,
    phase: Phase,
    /// Every real output line, for the log view.
    log: VecDeque<String>,
    dropped: usize,
    view: Option<LogView>,
}

impl State {
    fn new() -> Self {
        Self {
            line: String::new(),
            phase: Phase::Running,
            log: VecDeque::new(),
            dropped: 0,
            view: None,
        }
    }

    fn push_line(&mut self, text: String, progress: bool) {
        self.line = text.trim_start().to_string();
        if progress {
            return;
        }
        if self.log.len() >= MAX_LOG_LINES {
            self.log.pop_front();
            self.dropped += 1;
        }
        self.log.push_back(text);
    }
}

/// Runs the job with the management UI and returns how it ended.
/// The user can only leave once the command has finished.
pub async fn run(theme: Theme, job: Job) -> Result<Outcome> {
    let mut term = Session::start()?;
    let mut events = Events::new(Duration::from_millis(33));
    let clock = Clock::new();
    let runner::Handle { mut rx, ctl } = runner::spawn(job);
    let mut state = State::new();

    loop {
        tokio::select! {
            event = events.next() => match event {
                None => break,
                Some(Event::Tick) => {
                    term.draw(|f| draw(f, &theme, &clock, &mut state))?;
                }
                Some(Event::Key(key)) => {
                    if on_key(&mut state, &key, &ctl) {
                        break;
                    }
                }
            },
            msg = rx.recv(), if matches!(state.phase, Phase::Running) => match msg {
                Some(Msg::Line { text, progress }) => state.push_line(text, progress),
                Some(Msg::Done(outcome)) => state.phase = Phase::Done(outcome),
                None => {
                    state.phase = Phase::Done(Outcome::Failed("runner stopped unexpectedly".into()))
                }
            },
        }
    }

    Ok(match state.phase {
        Phase::Done(outcome) => outcome,
        Phase::Running => Outcome::Interrupted,
    })
}

/// Returns true when AEONIX should exit.
fn on_key(state: &mut State, key: &KeyEvent, ctl: &UnboundedSender<()>) -> bool {
    if let Some(view) = state.view.as_mut() {
        if is_ctrl_c(key) {
            return true;
        }
        let page = view.page.max(1);
        let mut close = false;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => view.top = view.top.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                view.top = view.top.saturating_add(1).min(view.max_top)
            }
            KeyCode::PageUp => view.top = view.top.saturating_sub(page),
            KeyCode::PageDown => view.top = view.top.saturating_add(page).min(view.max_top),
            KeyCode::Home | KeyCode::Char('g') => view.top = 0,
            KeyCode::End | KeyCode::Char('G') => view.top = view.max_top,
            KeyCode::Char('q') | KeyCode::Char('l') | KeyCode::Esc => close = true,
            _ => {}
        }
        if close {
            state.view = None;
        }
        return false;
    }

    match state.phase {
        Phase::Running => {
            if is_ctrl_c(key) {
                let _ = ctl.send(());
            }
            false
        }
        Phase::Done(_) => {
            if key.code == KeyCode::Char('l') {
                state.view = Some(LogView::new());
                false
            } else {
                is_quit(key)
            }
        }
    }
}

fn draw(f: &mut Frame, theme: &Theme, clock: &Clock, state: &mut State) {
    if state.view.is_some() {
        draw_logs(f, theme, state);
    } else {
        draw_summary(f, theme, clock, &state.line, &state.phase);
    }
}

fn outcome_text(outcome: &Outcome) -> (char, String) {
    match outcome {
        Outcome::Success => ('✔', "Completed".to_string()),
        Outcome::Failed(reason) => ('✘', format!("Failed: {reason}")),
        Outcome::Interrupted => ('■', "Interrupted".to_string()),
    }
}

fn draw_summary(f: &mut Frame, theme: &Theme, clock: &Clock, line: &str, phase: &Phase) {
    let area = f.area();
    f.render_widget(
        Block::new().style(Style::new().fg(theme.foreground).bg(theme.background)),
        area,
    );

    let star_w = star::W as u16;
    let star_h = star::H as u16;
    let need_w = star_w + GAP + RIGHT_MIN;
    if area.width < need_w || area.height < star_h {
        let msg = format!("terminal too small (needs {need_w}x{star_h})");
        f.render_widget(
            Paragraph::new(Span::styled(msg, Style::new().fg(theme.muted)))
                .alignment(Alignment::Center),
            Rect::new(area.x, area.y + area.height / 2, area.width, 1),
        );
        return;
    }

    let right_w = (area.width - star_w - GAP).min(RIGHT_MAX);
    let total_w = star_w + GAP + right_w;
    let x0 = area.x + (area.width - total_w) / 2;
    let y0 = area.y + (area.height - star_h) / 2;
    let color = theme.status(phase.status());

    // Pulsing star (same rhythm as `fetch`), comet in the status colour.
    let mut grid = star::blank();
    star::draw_star(&mut grid, theme, clock.pulse(3.0));
    comet(&mut grid, theme, color, clock.secs());
    f.render_widget(
        Paragraph::new(star::to_lines(&grid)),
        Rect::new(x0, y0, star_w, star_h),
    );

    let rx = x0 + star_w + GAP;
    let ry = y0 + (star_h - RIGHT_ROWS) / 2;

    f.render_widget(
        Paragraph::new(Span::styled(
            "AEONIX",
            Style::new()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        )),
        Rect::new(rx, ry, right_w, 1),
    );

    let panel = Rect::new(rx, ry + 2, right_w, 3);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .title(Span::styled(
            " STDOUT ",
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ))
        .padding(Padding::horizontal(1));
    let inner = block.inner(panel);
    f.render_widget(block, panel);
    f.render_widget(
        Paragraph::new(Span::styled(
            truncate(line, inner.width as usize),
            Style::new().fg(theme.foreground),
        )),
        inner,
    );

    let (glyph, text) = match phase {
        Phase::Running => {
            let frame = (clock.secs() * 12.0) as usize % SPINNER.len();
            (SPINNER[frame], "Running".to_string())
        }
        Phase::Done(outcome) => outcome_text(outcome),
    };
    f.render_widget(
        Paragraph::new(Span::styled(
            truncate(&format!("{glyph} {text}"), right_w as usize),
            Style::new().fg(color),
        )),
        Rect::new(rx, ry + 6, right_w, 1),
    );

    if matches!(phase, Phase::Done(_)) {
        let hint = Style::new().fg(theme.muted);
        f.render_widget(
            Paragraph::new(Span::styled("Press q to exit", hint)),
            Rect::new(rx, ry + 7, right_w, 1),
        );
        f.render_widget(
            Paragraph::new(Span::styled("Press l to view logs", hint)),
            Rect::new(rx, ry + 8, right_w, 1),
        );
    }
}

fn draw_logs(f: &mut Frame, theme: &Theme, state: &mut State) {
    let area = f.area();
    f.render_widget(
        Block::new().style(Style::new().fg(theme.foreground).bg(theme.background)),
        area,
    );

    let State {
        log,
        dropped,
        phase,
        view,
        ..
    } = state;
    let Some(view) = view.as_mut() else { return };

    let color = theme.status(phase.status());
    let label = match phase {
        Phase::Done(outcome) => outcome_text(outcome).1,
        Phase::Running => "Running".to_string(),
    };
    let mut title = format!(" LOGS · {label} · {} lines", log.len());
    if *dropped > 0 {
        title.push_str(&format!(" ({dropped} earlier dropped)"));
    }
    title.push(' ');

    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .title(Span::styled(
            title,
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(Line::from(Span::styled(
            " ↑↓ scroll · PgUp/PgDn page · g/G top/bottom · q back ",
            Style::new().fg(theme.muted),
        )))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    if view.width != inner.width as usize {
        view.rows = wrap_rows(log, inner.width as usize);
        view.width = inner.width as usize;
    }
    let height = inner.height as usize;
    view.page = height.saturating_sub(1).max(1);
    view.max_top = view.rows.len().saturating_sub(height);
    view.top = view.top.min(view.max_top);

    let end = (view.top + height).min(view.rows.len());
    let lines: Vec<Line> = view.rows[view.top..end]
        .iter()
        .map(|(text, kind)| Line::from(Span::styled(text.clone(), style_for(theme, *kind))))
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
}

fn style_for(theme: &Theme, kind: Kind) -> Style {
    match kind {
        Kind::Normal => Style::new().fg(theme.foreground),
        Kind::Command => Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        Kind::Error => Style::new().fg(theme.error),
        Kind::Warning => Style::new().fg(theme.warning),
    }
}

/// Hard-wraps every line to `width` characters. Continuation rows keep the
/// colour of the line they came from.
fn wrap_rows(log: &VecDeque<String>, width: usize) -> Vec<(String, Kind)> {
    let width = width.max(1);
    let mut rows = Vec::new();
    for line in log {
        let kind = classify(line);
        if line.is_empty() {
            rows.push((String::new(), kind));
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        for chunk in chars.chunks(width) {
            rows.push((chunk.iter().collect(), kind));
        }
    }
    rows
}

/// A bright head with a fading tail, circling the star clockwise.
fn comet(grid: &mut star::Grid, theme: &Theme, color: Color, t: f32) {
    const TAIL: [char; 6] = ['●', '•', '•', '∙', '·', '·'];
    let head = t * 1.1;
    for (k, ch) in TAIL.iter().enumerate() {
        let angle = head - k as f32 * 0.13;
        let col = (star::CX as f32 + star::ORBIT_RX * angle.cos()).round() as i32;
        let row = (star::CY as f32 + star::ORBIT_RY * angle.sin()).round() as i32;
        let fade = k as f32 / TAIL.len() as f32;
        // Head is drawn first; `put` never overwrites, so it wins any overlap.
        star::put(grid, col, row, *ch, lerp_color(color, theme.muted, fade));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_long_lines_and_keeps_blank_ones() {
        let log: VecDeque<String> = ["abcdefg".to_string(), String::new(), "xy".to_string()].into();
        let rows: Vec<String> = wrap_rows(&log, 3).into_iter().map(|(t, _)| t).collect();
        assert_eq!(rows, ["abc", "def", "g", "", "xy"]);
    }

    #[test]
    fn classifies_lines() {
        assert!(matches!(classify("$ nix store gc"), Kind::Command));
        assert!(matches!(classify("error: builder failed"), Kind::Error));
        assert!(matches!(classify("warning: dirty tree"), Kind::Warning));
        assert!(matches!(classify("building foo"), Kind::Normal));
    }

    #[test]
    fn progress_lines_update_the_panel_but_not_the_log() {
        let mut state = State::new();
        state.push_line("  [1/3] building".into(), true);
        assert_eq!(state.line, "[1/3] building");
        assert!(state.log.is_empty());
        state.push_line("  real line".into(), false);
        assert_eq!(state.log.len(), 1);
        assert_eq!(state.log[0], "  real line"); // indentation kept
    }

    #[test]
    fn log_is_bounded() {
        let mut state = State::new();
        for i in 0..(MAX_LOG_LINES + 5) {
            state.push_line(format!("line {i}"), false);
        }
        assert_eq!(state.log.len(), MAX_LOG_LINES);
        assert_eq!(state.dropped, 5);
        assert_eq!(state.log[0], "line 5");
    }
}
