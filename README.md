# yaswitch

[![CI](https://github.com/ironlukas1/yaswitch/actions/workflows/ci.yml/badge.svg)](https://github.com/ironlukas1/yaswitch/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-2021-orange)
![Wayland](https://img.shields.io/badge/Wayland-Sway%20%C2%B7%20Hyprland%20%C2%B7%20Niri-blue)
![license](https://img.shields.io/badge/license-MIT-green)

**One command to re-theme your whole Wayland desktop, with rollback if anything fails.**

Linux theming means editing a dozen config files in a dozen formats: terminal, bar,
editor, GTK, compositor. yaswitch keeps one `theme.yaml` (a base16 palette + which apps
to touch), renders each app's config from templates, applies everything as **one
transaction**, and reloads the compositor. If any step fails, every file goes back to
how it was.

```console
$ yaswitch palette --wallpaper ~/Pictures/synthwave.png
palette for ~/Pictures/synthwave.png
  ██████ base00  #130729
  ██████ base01  #1D1A39
  ...
  ██████ base08  #FE6775
  ██████ base0B  #35B335
  ██████ base0D  #276672
$ yaswitch apply --theme ~/.config/yaswitch/themes/synthwave --compositor sway
$ yaswitch cycle            # next theme, bound to a key
```

## Features

- **Transactional apply.** Every write is journaled first; a failure in any adapter
  rolls back all of them. Paths are sandboxed, so a theme can't write outside the
  allowed config roots.
- **Preflight plan + dry run.** See exactly what will change, with a risk level per step,
  before anything is touched (`--dry-run --json`).
- **Palette from your wallpaper.** Decodes PNG / JPEG / WebP, finds the dominant colours,
  and builds a readable dark base16 palette: a background-to-foreground ramp from the
  image's darkest and lightest tones, accents taken from the image near each base16 hue
  (invented only when the image has none), all lifted to stay legible. Deterministic:
  the same image always gives the same palette.
- **Theme cycling** with a generated keyboard shortcut for your compositor.
- **Scriptable.** Every command has `--json` output with stable reason codes.

## Support

| | |
|---|---|
| **Compositors, full** | Sway, Hyprland, Niri |
| **Compositors, safe-skip** | DWL, MangoWM (no live reload: config is written, reload is skipped with a reason code) |
| **Apps** | kitty, Waybar, Neovim, VS Code, GTK |

Details: [`docs/compatibility.md`](docs/compatibility.md).

## Install

Prebuilt binary (x86_64 Linux) from [Releases](https://github.com/ironlukas1/yaswitch/releases), or build it:

```bash
cargo install --git https://github.com/ironlukas1/yaswitch
```

## Quick start

```bash
yaswitch validate-theme examples/themes/minimal
yaswitch apply --theme examples/themes/minimal --dry-run --json   # see the plan
yaswitch apply --theme examples/themes/minimal
yaswitch install-shortcut --compositor sway                       # bind `yaswitch cycle` to a key
```

## A theme

```yaml
schema_version: 1
theme_name: Synthwave
palette:            # base16: base00-07 background → foreground, base08-0F accents
  base00: "#130729"
  base05: "#71B4B8"
  base08: "#FE6775"
  # ...
targets:            # only the apps listed here are touched
  kitty:
    template: kitty.conf.template     # {{base00}} … {{base0F}} placeholders
    destination: kitty.conf
    mode: inject
wallpaper:
  path: wallpaper.png
  mode: fill
```

See [`examples/themes/minimal`](examples/themes/minimal).

## Commands

| command | does |
|---|---|
| `apply --theme <dir> [--compositor <name>] [--target <id>] [--dry-run] [--json]` | apply a theme (or one target of it) |
| `cycle [--compositor <name>] [--dry-run] [--json]` | switch to the next installed theme |
| `palette --wallpaper <image> [--json]` | generate a base16 palette from an image |
| `validate-theme <dir>` | check a theme without applying it |
| `install-shortcut [--compositor sway]` | write a key binding for `cycle` |
| `doctor --json` | where yaswitch keeps its config, state, cache and backups |

More: [`docs/shortcuts.md`](docs/shortcuts.md), [`docs/integration/shortcuts.md`](docs/integration/shortcuts.md).

## Development

```bash
cargo test                      # 80 tests: unit, CLI contract, rollback / failure injection
cargo clippy --all-targets -- -D warnings
```

CI runs fmt, clippy and the tests on every push; pushing a `v*` tag builds and
publishes a release binary.

## License

MIT
