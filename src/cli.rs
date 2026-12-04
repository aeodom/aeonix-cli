use clap::{Parser, Subcommand};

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
