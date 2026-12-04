//! TEMPORARY: proves the shared infrastructure works end to end (theme,
//! terminal session, tick loop, animation). Deleted when `fetch` lands.

use std::time::Duration;

use color_eyre::Result;
use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::{
    animation::{lerp_color, Clock},
    event::{is_quit, Event, Events},
    terminal::Session,
    theme::Theme,
};

pub async fn run(theme: Theme) -> Result<()> {
    let mut term = Session::start()?;
    let mut events = Events::new(Duration::from_millis(33));
    let clock = Clock::new();

    // Diagnostic: shows which theme file was looked up and what primary resolved to.
    let path = crate::theme::config_path();
    let found = path.as_ref().is_some_and(|p| p.exists());
    let info = format!(
        "theme: {} [{}]  primary = {:?}",
        path.as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "no config dir".into()),
        if found { "found" } else { "NOT FOUND" },
        theme.primary,
    );

    loop {
        term.draw(|f| {
            let area = f.area();
            f.render_widget(
                ratatui::widgets::Block::new().style(Style::new().bg(theme.background)),
                area,
            );
            let color = lerp_color(theme.muted, theme.primary, clock.pulse(2.0));
            let title = Line::from(Span::styled(
                "✦ AEONIX",
                Style::new().fg(color).add_modifier(Modifier::BOLD),
            ));
            f.render_widget(
                Paragraph::new(title).alignment(Alignment::Center),
                Rect::new(area.x, area.y + area.height / 2, area.width, 1),
            );
            if area.height > 5 {
                f.render_widget(
                    Paragraph::new(Span::styled(info.as_str(), Style::new().fg(theme.muted)))
                        .alignment(Alignment::Center),
                    Rect::new(area.x, area.y + area.height / 2 + 2, area.width, 1),
                );
            }
            if area.height > 2 {
                f.render_widget(
                    Paragraph::new(Span::styled("q to quit", Style::new().fg(theme.muted)))
                        .alignment(Alignment::Center),
                    Rect::new(area.x, area.y + area.height - 1, area.width, 1),
                );
            }
        })?;

        match events.next().await {
            Some(Event::Key(key)) if is_quit(&key) => break,
            None => break,
            _ => {}
        }
    }
    Ok(())
}
