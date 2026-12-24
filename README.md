# yaswitch

> **One-liner:** one palette, applied to every app on the desktop, safely and in one keystroke.

A theme switcher for **Sway on CachyOS**. A theme is a palette and a wallpaper;
yaswitch knows where each app keeps its config and rewrites all of them
transactionally, with rollback if anything fails.

## Scope

Deliberately narrow: **Sway / swayfx**, on Arch-family Linux, for this set of apps.

| App | What gets themed | Reload |
| --- | --- | --- |
| kitty | full 16-colour palette, cursor, tabs, borders | `SIGUSR1`, live |
| waybar | bar background, modules, workspace states, tooltips | `SIGUSR2`, live |
| rofi | window, input bar, list, selection states | next launch |
| sway | window borders and the wallpaper | `swaymsg reload`, live |
| btop | full generated btop theme | `SIGUSR2`, live |
| gtk-3 | colour definitions and base widget colours | restart, best effort |
| gtk-4 | same, plus the desktop light/dark preference | preference live, colours on restart |
| ghostty | full 16-colour palette, cursor, selection | `SIGUSR2`, live |
| fuzzel | every colour in `[colors]` | next launch |
| neovim | a generated `yaswitch` colorscheme | `SIGUSR1`, live |

An app counts as installed when its directory under `~/.config` exists; the
others are safe-skipped, not errors. `--root` runs never touch the light/dark
preference, because it is desktop-wide.

## A theme

```yaml
schema_version: 1
theme_name: Pulp
palette:
  base00: "#2d1b2e"   # background
  base01: "#3d2540"
  # ... through base0F, base16-style
wallpaper:
  path: "wallpaper.png"
  mode: fill
```

That is the whole format. A theme never names the apps it applies to — the
compiled-in registry in [`src/apps/registry.rs`](src/apps/registry.rs) decides
that, so every theme reaches every app automatically.

## Getting started

```bash
cargo build --release

yaswitch doctor        # what is installed and what is wired up
yaswitch bootstrap     # one-time: add an include line to each app's config
yaswitch apply --theme ~/.config/yaswitch/themes/pulp
```

`bootstrap` is the only command that edits a config you wrote, and it does so
inside a marker block:

```conf
# yaswitch:begin
include yaswitch.conf
# yaswitch:end
```

Everything after that only rewrites the `yaswitch.*` files that yaswitch owns.

## Cycling

Drop theme directories in `~/.config/yaswitch/themes/`, then:

```bash
yaswitch cycle                 # advance to the next theme
yaswitch install-shortcut      # generate a sway keybinding include
```

## Try it without touching your configs

```bash
./scripts/sandbox.sh init      # copy your configs to /tmp/yaswitch-sandbox
./scripts/sandbox.sh diff      # preview a theme as a unified diff
./scripts/sandbox.sh sway      # nested Sway session using the copies
```

See [docs/testing.md](docs/testing.md). Any command also takes `--root <dir>` to
treat that directory as `$HOME`, and `--dry-run --diff` to show what would change
without writing.

## Commands

```text
yaswitch apply --theme <path> [--only <app>] [--dry-run] [--diff] [--no-reload] [--json]
yaswitch cycle [--dry-run] [--diff] [--no-reload] [--json]
yaswitch bootstrap [--only <app>] [--dry-run] [--diff]
yaswitch doctor [--json]
yaswitch validate-theme <path>
yaswitch install-shortcut
yaswitch palette --wallpaper <path> [--json]
```

All of them accept `--root <dir>`.

## Safety

- yaswitch owns whole files; your configs are edited once, inside markers.
- Writes go through a journalled transaction with automatic rollback.
- Only registry app directories are writable; anything else is
  `PATH_OUTSIDE_ALLOWED_ROOT`.
- A concurrent apply is refused with `TRANSACTION_LOCK_BUSY` rather than
  interleaved.
- Failed reloads never fail an apply — the files are already correct.

## Documentation

- Testing and the sandbox: [docs/testing.md](docs/testing.md)
- Shortcuts: [docs/shortcuts.md](docs/shortcuts.md)
- Integration snippets: [docs/integration/shortcuts.md](docs/integration/shortcuts.md)
