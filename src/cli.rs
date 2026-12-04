use clap::{Parser, Subcommand};
use clap_complete::Shell;

#[derive(Debug, Parser)]
#[command(name = "aeonix", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Commands are compiled in per cargo feature: `fetch`, `stats`, and `helper`
/// (the NixOS management commands).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print a shell completion script (fish, bash, zsh, ...)
    #[command(hide = true)]
    Completions {
        /// The shell to generate completions for
        shell: Shell,
    },
    /// Show system information
    #[cfg(feature = "fetch")]
    Fetch,
    /// Show live resource usage
    #[cfg(feature = "stats")]
    Stats,
    /// Rebuild and switch, or update flake inputs with --flake
    #[cfg(feature = "helper")]
    Update {
        /// Update flake inputs instead of rebuilding. Without a value, updates
        /// all inputs; with a value, updates only that input.
        #[arg(long, value_name = "INPUT", num_args = 0..=1)]
        flake: Option<Option<String>>,
    },
    /// Update all flake inputs, then rebuild and switch
    #[cfg(feature = "helper")]
    Upgrade,
    /// Run `nixos-rebuild build`
    #[cfg(feature = "helper")]
    Build,
    /// Run `nixos-rebuild boot`
    #[cfg(feature = "helper")]
    Boot,
    /// Run `nixos-rebuild test`
    #[cfg(feature = "helper")]
    Test,
    /// Collect unused store paths (`nix store gc`)
    #[cfg(feature = "helper")]
    Clean,
    /// Collect garbage and delete old generations (`nix-collect-garbage -d`)
    #[cfg(feature = "helper")]
    Blast,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[cfg(feature = "helper")]
    #[test]
    fn fish_completions_list_subcommands() {
        let mut out = Vec::new();
        clap_complete::generate(Shell::Fish, &mut Cli::command(), "aeonix", &mut out);
        let script = String::from_utf8(out).unwrap();
        assert!(script.contains("upgrade"));
        assert!(!script.contains("completions"), "hidden command leaked");
    }
}
