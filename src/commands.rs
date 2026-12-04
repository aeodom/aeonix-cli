//! Turns each management command into a `Job`.

use std::{
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use crate::{
    privilege,
    runner::{Job, Step},
};

const FALLBACK_FLAKE_DIR: &str = "/etc/nixos";

/// `aeonix update` / `aeonix update --flake [input]`
pub fn update(flake: Option<Option<String>>) -> Job {
    match flake {
        None => rebuild("switch"),
        Some(input) => match find_flake() {
            Some(dir) => Job::Steps(vec![flake_update_step(&dir, input.as_deref())]),
            None => no_flake(),
        },
    }
}

/// `aeonix upgrade`: update every flake input, then rebuild and switch.
pub fn upgrade() -> Job {
    match find_flake() {
        Some(dir) => Job::Steps(vec![
            flake_update_step(&dir, None),
            Step::sudo(
                "nixos-rebuild",
                &rebuild_args("switch", Some(flake_ref(&dir).as_str())),
            ),
        ]),
        None => no_flake(),
    }
}

/// `aeonix build` / `boot` / `test` (and the rebuild half of plain `update`).
/// Uses a flake if one is found; otherwise the ordinary configuration.
pub fn rebuild(action: &str) -> Job {
    let flake = find_flake().map(|dir| flake_ref(&dir));
    Job::Steps(vec![Step::sudo(
        "nixos-rebuild",
        &rebuild_args(action, flake.as_deref()),
    )])
}

/// `aeonix clean`: collect unused store paths, keep every generation.
pub fn clean() -> Job {
    Job::Steps(vec![Step::sudo("nix", &["store", "gc"])])
}

/// `aeonix blast`: collect garbage and delete old generations.
pub fn blast() -> Job {
    Job::Steps(vec![Step::sudo("nix-collect-garbage", &["-d"])])
}

fn rebuild_args(action: &str, flake_ref: Option<&str>) -> Vec<String> {
    let mut args = vec![action.to_string()];
    if let Some(flake_ref) = flake_ref {
        args.push("--flake".to_string());
        args.push(flake_ref.to_string());
    }
    args
}

/// Nix treats a directory as a git flake if it finds a repository in it or in
/// any parent. For flakes that are not git-managed we pass an explicit `path:`
/// reference instead, so nix never goes looking for (or trips over the
/// ownership of) an unrelated repository.
fn flake_ref(dir: &Path) -> String {
    if is_git_managed(dir) {
        dir.to_string_lossy().into_owned()
    } else {
        format!("path:{}", encode_path(dir))
    }
}

fn is_git_managed(dir: &Path) -> bool {
    dir.ancestors().any(|d| d.join(".git").exists())
}

/// Percent-encodes everything except unreserved characters and `/`, as
/// required inside a `path:` flake reference.
fn encode_path(path: &Path) -> String {
    let mut out = String::new();
    for &byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Runs inside the flake directory so it works across nix versions. Uses sudo
/// only when the directory or its lock file is not writable by the user
/// (typically a root-owned /etc/nixos).
fn flake_update_step(dir: &Path, input: Option<&str>) -> Step {
    let mut args = vec!["flake".to_string(), "update".to_string()];
    if let Some(input) = input {
        args.push(input.to_string());
    }
    let lock = dir.join("flake.lock");
    let writable = privilege::is_writable(dir) && (!lock.exists() || privilege::is_writable(&lock));
    let step = if writable {
        Step::new("nix", &args)
    } else {
        Step::sudo("nix", &args)
    };
    step.in_dir(dir)
}

/// The current directory if it holds a flake, else `/etc/nixos` if it does.
fn find_flake() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok();
    find_flake_in(cwd.as_deref(), Path::new(FALLBACK_FLAKE_DIR))
}

fn find_flake_in(cwd: Option<&Path>, fallback: &Path) -> Option<PathBuf> {
    cwd.filter(|dir| dir.join("flake.nix").is_file())
        .map(Path::to_path_buf)
        .or_else(|| {
            fallback
                .join("flake.nix")
                .is_file()
                .then(|| fallback.to_path_buf())
        })
}

fn no_flake() -> Job {
    Job::Error {
        line: format!("No flake.nix in the current directory or {FALLBACK_FLAKE_DIR}"),
        reason: "no flake found".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aeonix-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn prefers_cwd_over_fallback() {
        let cwd = scratch("cwd");
        let fallback = scratch("fallback");
        fs::write(cwd.join("flake.nix"), "").unwrap();
        fs::write(fallback.join("flake.nix"), "").unwrap();
        assert_eq!(find_flake_in(Some(cwd.as_path()), &fallback), Some(cwd));
    }

    #[test]
    fn falls_back_when_cwd_has_no_flake() {
        let cwd = scratch("empty-cwd");
        let fallback = scratch("only-fallback");
        fs::write(fallback.join("flake.nix"), "").unwrap();
        assert_eq!(find_flake_in(Some(cwd.as_path()), &fallback), Some(fallback));
    }

    #[test]
    fn none_when_no_flake_anywhere() {
        let cwd = scratch("nothing-a");
        let fallback = scratch("nothing-b");
        assert_eq!(find_flake_in(Some(cwd.as_path()), &fallback), None);
    }

    #[test]
    fn rebuild_args_with_and_without_flake() {
        assert_eq!(rebuild_args("build", None), ["build"]);
        assert_eq!(
            rebuild_args("switch", Some("path:/etc/nixos")),
            ["switch", "--flake", "path:/etc/nixos"]
        );
    }

    #[test]
    fn non_git_flakes_get_an_explicit_path_ref() {
        let plain = scratch("nogit");
        assert_eq!(flake_ref(&plain), format!("path:{}", plain.display()));
    }

    #[test]
    fn git_flakes_keep_the_plain_directory() {
        let repo = scratch("withgit");
        fs::create_dir(repo.join(".git")).unwrap();
        assert_eq!(flake_ref(&repo), repo.to_string_lossy().into_owned());
        // A subdirectory of a repository counts as git-managed too.
        let sub = repo.join("hosts");
        fs::create_dir(&sub).unwrap();
        assert_eq!(flake_ref(&sub), sub.to_string_lossy().into_owned());
    }

    #[test]
    fn path_refs_are_percent_encoded() {
        assert_eq!(encode_path(Path::new("/home/a b/#x")), "/home/a%20b/%23x");
    }
}
