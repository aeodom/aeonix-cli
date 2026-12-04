//! Detection of the values shown by `aeonix fetch`.

use std::{env, fs};

use sysinfo::System;

pub struct Info {
    pub os: &'static str,
    pub wm: String,
    pub shell: String,
    pub cpu: String,
}

impl Info {
    pub fn gather() -> Self {
        Self {
            os: "NixOS",
            wm: detect_wm(),
            shell: detect_shell(),
            cpu: cpu_model(),
        }
    }
}

pub fn uptime_string() -> String {
    format_uptime(System::uptime())
}

pub fn format_uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, (secs % 86_400) / 3_600, (secs % 3_600) / 60);
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{secs}s")
    }
}

fn non_empty_env(key: &str) -> Option<String> {
    env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn detect_wm() -> String {
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return "Hyprland".into();
    }
    if env::var_os("NIRI_SOCKET").is_some() {
        return "niri".into();
    }
    if env::var_os("SWAYSOCK").is_some() {
        return "sway".into();
    }
    for key in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Some(v) = non_empty_env(key) {
            // XDG_CURRENT_DESKTOP can be a colon-separated list.
            if let Some(first) = v.split(':').next().filter(|s| !s.is_empty()) {
                return first.to_string();
            }
        }
    }
    "TTY".into()
}

const SHELLS: &[&str] = &[
    "bash", "zsh", "fish", "nu", "nushell", "sh", "dash", "ksh", "tcsh", "csh", "xonsh",
    "elvish", "ion", "osh", "pwsh",
];

/// `$SHELL` is the login shell, not the one running us, so walk up the
/// parent chain (through `cargo run`, `nix run`, ...) to the first known shell.
fn detect_shell() -> String {
    let mut pid = std::process::id();
    for _ in 0..16 {
        let Some(ppid) = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| parse_ppid(&s))
        else {
            break;
        };
        if ppid <= 1 {
            break;
        }
        if let Ok(raw) = fs::read_to_string(format!("/proc/{ppid}/comm")) {
            let name = clean_comm(raw.trim());
            if SHELLS.contains(&name.as_str()) {
                return name;
            }
        }
        pid = ppid;
    }
    non_empty_env("SHELL")
        .and_then(|s| s.rsplit('/').next().map(str::to_string))
        .unwrap_or_else(|| "unknown".into())
}

/// `/proc/<pid>/stat` looks like `pid (comm) S ppid ...`, and comm may itself
/// contain spaces or parentheses, so parse from the last `)`.
fn parse_ppid(stat: &str) -> Option<u32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// Nix wrappers show up as `.fish-wrapped`; /proc truncates comm to 15 chars,
/// so match on the `-wrapp` prefix.
fn clean_comm(name: &str) -> String {
    let n = name.trim_start_matches('.');
    match n.find("-wrapp") {
        Some(i) => n[..i].to_string(),
        None => n.to_string(),
    }
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cpu_model() -> String {
    let mut sys = System::new();
    sys.refresh_cpu_all();
    let brand = sys.cpus().first().map(|c| normalize(c.brand())).unwrap_or_default();
    if !brand.is_empty() {
        return brand;
    }
    if let Ok(text) = fs::read_to_string("/proc/cpuinfo") {
        for line in text.lines() {
            if let Some((key, value)) = line.split_once(':') {
                if key.trim() == "model name" {
                    let name = normalize(value);
                    if !name.is_empty() {
                        return name;
                    }
                }
            }
        }
    }
    "Unknown".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_formats() {
        assert_eq!(format_uptime(5), "5s");
        assert_eq!(format_uptime(125), "2m");
        assert_eq!(format_uptime(3 * 3600 + 12 * 60), "3h 12m");
        assert_eq!(format_uptime(2 * 86_400 + 3600 + 60), "2d 1h 1m");
    }

    #[test]
    fn ppid_survives_odd_comm() {
        assert_eq!(parse_ppid("123 (my (weird) name) S 45 1 1 0"), Some(45));
        assert_eq!(parse_ppid("garbage"), None);
    }

    #[test]
    fn nix_wrapper_names() {
        assert_eq!(clean_comm(".fish-wrapped"), "fish");
        assert_eq!(clean_comm(".nushell-wrappe"), "nushell");
        assert_eq!(clean_comm("zsh"), "zsh");
    }
}
