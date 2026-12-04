//! Runs management steps as child processes and streams their output.
//!
//! stdout and stderr are merged. Output is split on `\n` *and* `\r` (nix
//! redraws progress lines with `\r`), ANSI escapes are stripped, and each
//! non-empty segment is sent as one `Msg::Line`. Each step runs in its own
//! process group so an interrupt reaches the whole tree, like a terminal
//! Ctrl+C would (raw mode means the terminal never sends SIGINT itself).

use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

use crate::privilege;

use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
};

#[derive(Debug, Clone)]
pub struct Step {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// Runs through sudo, so credentials are requested before the UI starts.
    pub privileged: bool,
}

impl Step {
    pub fn new<S: AsRef<str>>(program: &str, args: &[S]) -> Self {
        Self {
            program: program.to_string(),
            args: args.iter().map(|a| a.as_ref().to_string()).collect(),
            cwd: None,
            privileged: false,
        }
    }

    /// Runs `program` through `sudo`, or directly when already root.
    pub fn sudo<S: AsRef<str>>(program: &str, args: &[S]) -> Self {
        let step = Self::new(program, args);
        if privilege::is_root() {
            return step;
        }
        let mut full = vec![step.program];
        full.extend(step.args);
        Self {
            program: "sudo".to_string(),
            args: full,
            cwd: None,
            privileged: true,
        }
    }

    pub fn in_dir(mut self, dir: &Path) -> Self {
        self.cwd = Some(dir.to_path_buf());
        self
    }

    pub fn display(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failed(String),
    Interrupted,
}

impl Outcome {
    pub fn exit_code(&self) -> i32 {
        match self {
            Outcome::Success => 0,
            Outcome::Failed(_) => 1,
            Outcome::Interrupted => 130,
        }
    }
}

#[derive(Debug)]
pub enum Msg {
    /// `progress` lines were ended by a lone `\r` (a redraw, like nix's
    /// progress bar): worth showing live, but not worth keeping in a log.
    Line { text: String, progress: bool },
    Done(Outcome),
}

pub struct Handle {
    pub rx: UnboundedReceiver<Msg>,
    /// Each message is one interrupt request: the first sends SIGINT, any
    /// later one sends SIGTERM.
    pub ctl: UnboundedSender<()>,
}

pub enum Job {
    /// Run one after another, stopping at the first failure.
    Steps(Vec<Step>),
    /// Nothing to run: show this failure straight away.
    Error { line: String, reason: String },
}

/// Must be called from inside the tokio runtime.
pub fn spawn(job: Job) -> Handle {
    let (tx, rx) = unbounded_channel();
    let (ctl, ctl_rx) = unbounded_channel();
    tokio::spawn(async move {
        let outcome = match job {
            Job::Steps(steps) => run_steps(steps, &tx, ctl_rx).await,
            Job::Error { line, reason } => {
                let _ = tx.send(Msg::Line {
                    text: line,
                    progress: false,
                });
                Outcome::Failed(reason)
            }
        };
        let _ = tx.send(Msg::Done(outcome));
    });
    Handle { rx, ctl }
}

async fn run_steps(
    steps: Vec<Step>,
    tx: &UnboundedSender<Msg>,
    mut ctl: UnboundedReceiver<()>,
) -> Outcome {
    for step in steps {
        if ctl.try_recv().is_ok() {
            return Outcome::Interrupted;
        }
        let _ = tx.send(Msg::Line {
            text: format!("$ {}", step.display()),
            progress: false,
        });
        tracing::debug!(command = %step.display(), "starting step");

        let mut cmd = Command::new(&step.program);
        cmd.args(&step.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        if let Some(dir) = &step.cwd {
            cmd.current_dir(dir);
        }
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => return Outcome::Failed(format!("cannot start {}: {err}", step.program)),
        };
        let pid = child.id();

        let mut pumps = Vec::new();
        if let Some(out) = child.stdout.take() {
            pumps.push(tokio::spawn(pump(out, tx.clone())));
        }
        if let Some(err) = child.stderr.take() {
            pumps.push(tokio::spawn(pump(err, tx.clone())));
        }

        let mut signals = 0u32;
        let status = loop {
            tokio::select! {
                status = child.wait() => break status,
                Some(()) = ctl.recv() => {
                    signals += 1;
                    if let Some(pid) = pid {
                        let sig = if signals == 1 { libc::SIGINT } else { libc::SIGTERM };
                        signal_group(pid, sig);
                    }
                }
            }
        };
        // Make sure every line is delivered before reporting the result.
        for pump in pumps {
            let _ = pump.await;
        }

        if signals > 0 {
            return Outcome::Interrupted;
        }
        match status {
            Ok(s) if s.success() => {}
            Ok(s) => {
                return Outcome::Failed(match s.code() {
                    Some(code) => format!("exited with code {code}"),
                    None => "terminated by a signal".to_string(),
                })
            }
            Err(err) => return Outcome::Failed(format!("waiting for process failed: {err}")),
        }
    }
    Outcome::Success
}

fn signal_group(pid: u32, signal: i32) {
    // SAFETY: kill(2) has no memory-safety preconditions. The child leads its
    // own process group (pgid == pid), so the negative pid signals the group.
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
}

async fn pump<R: AsyncRead + Unpin>(mut reader: R, tx: UnboundedSender<Msg>) {
    let mut buf = [0u8; 4096];
    let mut splitter = LineSplitter::default();
    let mut out = Vec::new();
    loop {
        match reader.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                splitter.feed(&buf[..n], &mut out);
                for (text, progress) in out.drain(..) {
                    let _ = tx.send(Msg::Line { text, progress });
                }
            }
        }
    }
    splitter.finish(&mut out);
    for (text, progress) in out.drain(..) {
        let _ = tx.send(Msg::Line { text, progress });
    }
}

/// Splits a byte stream into lines. `\n` and `\r\n` end a real line; a lone
/// `\r` ends a progress update. ANSI codes are stripped and trailing
/// whitespace trimmed (leading indentation is kept for the log).
#[derive(Default)]
struct LineSplitter {
    carry: Vec<u8>,
    pending_cr: bool,
}

impl LineSplitter {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<(String, bool)>) {
        for &byte in bytes {
            if self.pending_cr {
                self.pending_cr = false;
                if byte == b'\n' {
                    self.emit(false, out); // \r\n
                    continue;
                }
                self.emit(true, out); // lone \r
            }
            match byte {
                b'\n' => self.emit(false, out),
                b'\r' => self.pending_cr = true,
                _ => self.carry.push(byte),
            }
        }
    }

    /// End of stream: an unterminated last line still counts as a line.
    fn finish(&mut self, out: &mut Vec<(String, bool)>) {
        self.pending_cr = false;
        self.emit(false, out);
    }

    fn emit(&mut self, progress: bool, out: &mut Vec<(String, bool)>) {
        if self.carry.is_empty() {
            return;
        }
        let text = strip_ansi(&String::from_utf8_lossy(&self.carry));
        self.carry.clear();
        let text = text.trim_end();
        if !text.is_empty() {
            out.push((text.to_string(), progress));
        }
    }
}

/// Removes CSI and OSC escape sequences and other control characters.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    // Parameters, then one final byte in 0x40..=0x7e.
                    for n in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(n) = chars.next() {
                        if n == '\x07' {
                            break;
                        }
                        if n == '\x1b' {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colour_and_cursor_codes() {
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m text"), "red text");
        assert_eq!(strip_ansi("\x1b[2K\x1b[1Gbuilding"), "building");
        assert_eq!(strip_ansi("\x1b]0;title\x07hello"), "hello");
        assert_eq!(strip_ansi("a\tb"), "a b");
    }

    fn split(chunks: &[&[u8]]) -> Vec<(String, bool)> {
        let mut splitter = LineSplitter::default();
        let mut out = Vec::new();
        for chunk in chunks {
            splitter.feed(chunk, &mut out);
        }
        splitter.finish(&mut out);
        out
    }

    #[test]
    fn newlines_are_real_lines_and_lone_cr_is_progress() {
        assert_eq!(
            split(&[b"10%\r20%\rdone\n"]),
            [("10%".to_string(), true), ("20%".to_string(), true), ("done".to_string(), false)]
        );
    }

    #[test]
    fn crlf_is_one_real_line_even_across_chunks() {
        assert_eq!(split(&[b"a\r\nb\r", b"\nc"]), [
            ("a".to_string(), false),
            ("b".to_string(), false),
            ("c".to_string(), false)
        ]);
    }

    #[test]
    fn keeps_indentation_and_drops_blank_lines() {
        assert_eq!(
            split(&[b"  indented  \n\n   \nnext\n"]),
            [("  indented".to_string(), false), ("next".to_string(), false)]
        );
    }

    #[test]
    fn step_display() {
        assert_eq!(Step::new("nix", &["store", "gc"]).display(), "nix store gc");
    }
}
