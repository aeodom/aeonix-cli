//! Input and animation ticks delivered over one async channel. A helper thread
//! reads the keyboard and emits `Tick` at a fixed rate, so screens can
//! `select!` on this alongside other channels (e.g. subprocess output).

use std::{
    thread,
    time::{Duration, Instant},
};

use crossterm::event::{self, Event as CtEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

#[derive(Debug, Clone, Copy)]
pub enum Event {
    Tick,
    Key(KeyEvent),
}

pub struct Events {
    rx: UnboundedReceiver<Event>,
}

impl Events {
    pub fn new(tick: Duration) -> Self {
        let (tx, rx) = unbounded_channel();
        thread::spawn(move || {
            let mut next = Instant::now() + tick;
            loop {
                let timeout = next.saturating_duration_since(Instant::now());
                match event::poll(timeout) {
                    Ok(true) => match event::read() {
                        Ok(CtEvent::Key(key)) if key.kind == KeyEventKind::Press => {
                            if tx.send(Event::Key(key)).is_err() {
                                break;
                            }
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    },
                    Ok(false) => {}
                    Err(_) => break,
                }
                let now = Instant::now();
                if now >= next {
                    if tx.send(Event::Tick).is_err() {
                        break;
                    }
                    next += tick;
                    if next < now {
                        next = now + tick; // fell behind, don't burst
                    }
                }
            }
        });
        Self { rx }
    }

    pub async fn next(&mut self) -> Option<Event> {
        self.rx.recv().await
    }
}

pub fn is_ctrl_c(key: &KeyEvent) -> bool {
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

/// `q`, `Esc` or `Ctrl+C`.
pub fn is_quit(key: &KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) || is_ctrl_c(key)
}
