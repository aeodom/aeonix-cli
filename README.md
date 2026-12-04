# AEONIX

A NixOS-exclusive CLI/TUI for system information, resource monitoring and
NixOS system management.

- **NixOS only.** AEONIX exits immediately on any other system.
- **Terminal-native.** Runs in a terminal or TTY, no desktop environment needed.
- **Single executable, no daemon.**
- **Its own theme.** AEONIX reads one theme file and nothing else.

> The repository (`https://github.com/aeodom/aeonix-cli`) has not been
> published yet. Examples below assume it will be.

A [Nerd Font](https://www.nerdfonts.com/) is needed for the icons.

## Install

Add the flake as an input:

```nix
# flake.nix
inputs.aeonix.url = "github:aeodom/aeonix-cli";
inputs.aeonix.inputs.nixpkgs.follows = "nixpkgs";
```

Then use the NixOS module:

```nix
# configuration.nix
imports = [ inputs.aeonix.nixosModules.default ];

programs.aeonix.enable = true;          # everything
```

or install only the parts you want:

```nix
programs.aeonix.fetch.enable = true;    # only `aeonix fetch`
programs.aeonix.stats.enable = true;    # only `aeonix stats`
programs.aeonix.helper.enable = true;   # only the NixOS management commands
```

| Option | Installs |
|---|---|
| `programs.aeonix.enable` | the full suite: `fetch`, `stats` and all management commands |
| `programs.aeonix.fetch.enable` | `aeonix fetch` only |
| `programs.aeonix.stats.enable` | `aeonix stats` only |
| `programs.aeonix.helper.enable` | `update`, `upgrade`, `build`, `boot`, `test`, `clean`, `blast` only |

It is always a single `aeonix` executable, compiled with just the parts you
enabled. Parts you did not enable are not in the binary and do not show up in
`aeonix --help`. The options combine: `fetch.enable` plus `stats.enable` gives
one `aeonix` with both. `enable` overrides the others, since it already
includes everything.

Or install a package directly:

```nix
environment.systemPackages = [
  inputs.aeonix.packages.${pkgs.stdenv.hostPlatform.system}.default
  # or: .aeonix-fetch, .aeonix-stats, .aeonix-helper
];
```

Try it without installing:

```
nix run github:aeodom/aeonix-cli -- fetch
nix run github:aeodom/aeonix-cli#aeonix-stats -- stats
```

Supported systems: `x86_64-linux`, `aarch64-linux`.

## Commands

### Information

| Command | What it does |
|---|---|
| `aeonix fetch` | Animated star, OS / WM / Shell / Uptime / CPU model, and the terminal's 16 colours. Needs about 55x17. |
| `aeonix stats` | One row: CPU, MEM, SWAP and DISK usage. Disk is always `/`. Needs about 61x3. |

Both are live. Quit with `q`, `Esc` or `Ctrl+C`.

### System management

| Command | Runs |
|---|---|
| `aeonix update` | `sudo nixos-rebuild switch` (does not touch flake inputs) |
| `aeonix update --flake` | `nix flake update`, all inputs |
| `aeonix update --flake <input>` | `nix flake update <input>`, one input |
| `aeonix upgrade` | Update all flake inputs, then `sudo nixos-rebuild switch` |
| `aeonix build` | `sudo nixos-rebuild build` |
| `aeonix boot` | `sudo nixos-rebuild boot` |
| `aeonix test` | `sudo nixos-rebuild test` |
| `aeonix clean` | `sudo nix store gc` (unused store paths; generations are kept) |
| `aeonix blast` | `sudo nix-collect-garbage -d` (also deletes old generations) |

Each command opens a screen with the star, an orbiting comet, and a `STDOUT`
panel that shows the latest line of output. Colours show the state: running
(`active`), success (`success`), error (`error`), interrupted (`warning`).
When the command ends it shows `Press q to exit` and `Press l to view logs`.

**Logs.** `l` opens the command's complete output, so you can see exactly what
went wrong. It starts at the bottom, where failures usually are. Scroll with
`↑`/`↓` (or `j`/`k`), `PgUp`/`PgDn`, and `g`/`G` for top/bottom. Long lines are
wrapped, and lines containing `error` or `warning` are coloured. `q`, `Esc` or
`l` goes back. Live progress redraws (like nix's progress bar) are not kept, so
the log reads as plain lines. Only the most recent 50,000 lines are kept.

- `q` is ignored while a command runs. `Ctrl+C` interrupts it (a second press
  sends SIGTERM).
- Exit codes: `0` success, `1` failure, `130` interrupted.

**Flakes.** The flake is the current directory if it has a `flake.nix`, otherwise
`/etc/nixos`. `update --flake` and `upgrade` need one; the plain rebuild
commands use it when found and otherwise fall back to your normal configuration.
If the flake is not git-managed, AEONIX passes an explicit `path:` reference so
nix does not go looking for a repository. If the flake directory or its
`flake.lock` is not writable, the flake update runs under `sudo`.

**Privileges.** Before the screen opens, AEONIX runs `sudo -v` in your normal
terminal if a step needs sudo. The password is typed into sudo itself; AEONIX
never sees, stores or logs it.

## Theme

AEONIX reads `${XDG_CONFIG_HOME:-~/.config}/aeonix/theme.toml` at launch, so
edits apply the next time you run a command. No rebuild is needed. A missing
file or key uses the default.

```toml
[colors]
primary    = "#89b4fa"
secondary  = "#cba6f7"
background = "#1e1e2e"
foreground = "#cdd6f4"
muted      = "#6c7086"
success    = "#a6e3a1"
error      = "#f38ba8"
warning    = "#f9e2af"
active     = "#89dceb"
```

Values are `#rrggbb` (the `#` is optional). Keys must be inside `[colors]`.

| Role | Used for |
|---|---|
| `primary` | headings, labels, star core |
| `secondary` | icons, star edges, sparkles |
| `background` / `foreground` | base colours (default: your terminal's own) |
| `muted` | borders, secondary text |
| `active` | running state |
| `success` / `error` / `warning` | success, failure, interrupted |

The 16 colour squares in `fetch` use your terminal's own palette, not this theme.

### Noctalia (optional)

Noctalia can generate the theme file for you. This is one-way: Noctalia writes
the file, AEONIX only reads it, and AEONIX has no runtime connection to Noctalia.

1. Copy `templates/noctalia/aeonix-theme.toml` to
   `~/.config/noctalia/templates/aeonix-theme.toml` (the package also installs
   it under `share/aeonix/templates/noctalia/`).
2. In Noctalia: Settings, Color Scheme, Templates, Advanced, enable User templates.
3. Add the entry from `templates/noctalia/user-templates.example.toml` to
   `~/.config/noctalia/user-templates.toml`.

The generated `theme.toml` is overwritten whenever the colour scheme changes,
so keep manual edits in the template.

## Shell completions

The Nix package installs completions for fish, bash and zsh, and they follow
the parts you enabled (a `fetch`-only build only completes `fetch`). NixOS
loads them when your shell is enabled in your config, for example
`programs.fish.enable = true;`. Open a new shell after rebuilding.

To try them without rebuilding, or for other shells:

```
aeonix completions fish | source                      # current fish session
aeonix completions fish > ~/.config/fish/completions/aeonix.fish
```

`aeonix completions <shell>` is hidden from `--help`. Flake input names are
not completed after `update --flake`.

## Logging

Off by default. `AEONIX_LOG=debug aeonix ...` writes to
`${XDG_STATE_HOME:-~/.local/state}/aeonix/aeonix.log`. It never writes to the
screen, which belongs to the interface.

## Development

```
nix develop
cargo test
cargo run -- fetch
```

The cargo features are `fetch`, `stats` and `helper` (all on by default). To
build a subset, for example only `fetch` and `stats`:

```
cargo run --no-default-features --features fetch,stats -- fetch
```

Commit `Cargo.lock`: the Nix package build needs it. Flakes only see
git-tracked files, so `git add` new files before `nix build`.
