#[cfg(not(any(feature = "fetch", feature = "stats", feature = "helper")))]
compile_error!("enable at least one cargo feature: fetch, stats or helper");

// Shared infrastructure is built ahead of the screens that use it, and some
// of it is unused in builds with only some features.
#[allow(dead_code)]
mod animation;
mod cli;
#[cfg(feature = "helper")]
mod commands;
#[allow(dead_code)]
mod event;
#[cfg(feature = "fetch")]
mod fetch;
#[cfg(feature = "fetch")]
mod info;
mod logging;
#[cfg(feature = "helper")]
mod manage;
#[cfg(feature = "helper")]
mod privilege;
#[cfg(feature = "helper")]
mod runner;
#[cfg(any(feature = "fetch", feature = "helper"))]
mod star;
#[cfg(feature = "stats")]
mod stats;
#[allow(dead_code)]
mod terminal;
#[allow(dead_code)]
mod theme;
#[cfg(any(feature = "fetch", feature = "helper"))]
mod util;

use std::path::Path;

use clap::{CommandFactory, Parser};
use color_eyre::eyre::{bail, Result};

use cli::{Cli, Command};
#[cfg(feature = "helper")]
use runner::Job;
use theme::Theme;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    terminal::install_hooks()?;
    let cli = Cli::parse();
    logging::init();

    // Handled before the NixOS check: the package build runs this in a
    // sandbox that is not NixOS.
    if let Command::Completions { shell } = &cli.command {
        clap_complete::generate(*shell, &mut Cli::command(), "aeonix", &mut std::io::stdout());
        return Ok(());
    }

    ensure_nixos()?;
    tracing::debug!(command = ?cli.command, "starting");

    match cli.command {
        Command::Completions { .. } => Ok(()), // handled above
        #[cfg(feature = "fetch")]
        Command::Fetch => fetch::run(Theme::load()).await,
        #[cfg(feature = "stats")]
        Command::Stats => stats::run(Theme::load()).await,
        #[cfg(feature = "helper")]
        Command::Update { flake } => run_management(commands::update(flake)).await,
        #[cfg(feature = "helper")]
        Command::Upgrade => run_management(commands::upgrade()).await,
        #[cfg(feature = "helper")]
        Command::Build => run_management(commands::rebuild("build")).await,
        #[cfg(feature = "helper")]
        Command::Boot => run_management(commands::rebuild("boot")).await,
        #[cfg(feature = "helper")]
        Command::Test => run_management(commands::rebuild("test")).await,
        #[cfg(feature = "helper")]
        Command::Clean => run_management(commands::clean()).await,
        #[cfg(feature = "helper")]
        Command::Blast => run_management(commands::blast()).await,
    }
}

/// Authenticates first if needed (in the normal terminal, before the UI),
/// then runs the job. The exit code reflects how it ended.
#[cfg(feature = "helper")]
async fn run_management(job: Job) -> Result<()> {
    let job = privilege::authenticate_if_needed(job);
    let outcome = manage::run(Theme::load(), job).await?;
    match outcome.exit_code() {
        0 => Ok(()),
        code => std::process::exit(code),
    }
}

fn ensure_nixos() -> Result<()> {
    if !Path::new("/etc/NIXOS").exists() {
        bail!("AEONIX only runs on NixOS (/etc/NIXOS not found)");
    }
    Ok(())
}
