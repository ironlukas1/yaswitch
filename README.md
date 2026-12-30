# yaswitch

Turn a wallpaper into 16 Base16 colors and render your Wayland dotfiles from templates.

[![CI](https://github.com/ironlukas1/yaswitch/actions/workflows/ci.yml/badge.svg)](https://github.com/ironlukas1/yaswitch/actions/workflows/ci.yml)
[MIT license](LICENSE)

![Example wallpaper with a coral sunset over a teal grid](examples/themes/minimal/wallpaper.png)

```sh
yaswitch palette --wallpaper examples/themes/minimal/wallpaper.png
```

For the wallpaper above, yaswitch picks `#130729` for the background,
`#71B4B8` for the foreground and `#FE6775` for the first accent. Try your own
PNG, JPEG or WebP to see all 16 swatches in the terminal. Add `--json` for a
`wallpaper_hash` and a `colors` array ordered from `base00` to `base0F`.

**What changes on your desktop?** `apply` writes the files you specify. You choose
how to load them. The CLI doesn't set your wallpaper, reload a compositor or
restart apps. You can try it without touching your live configs.

## Install

### Cargo

```sh
cargo install --locked --git https://github.com/ironlukas1/yaswitch.git
```

This installs the binary from the default branch. For the examples below, use
a checkout or the release archive.

### Linux x86_64 binary

Download the archive and checksum from [GitHub Releases](https://github.com/ironlukas1/yaswitch/releases/tag/v0.1.0).
Run these commands in the download directory with `~/.local/bin` on your `PATH`.

```sh
sha256sum -c yaswitch-v0.1.0-x86_64-linux.tar.gz.sha256 &&
  tar -xzf yaswitch-v0.1.0-x86_64-linux.tar.gz &&
  cd yaswitch-v0.1.0-x86_64-linux &&
  install -Dm755 yaswitch ~/.local/bin/yaswitch
```

### Build from source

```sh
git clone https://github.com/ironlukas1/yaswitch.git
cd yaswitch
cargo build --release --locked
install -Dm755 target/release/yaswitch ~/.local/bin/yaswitch
```

### Arch Linux

[packaging/PKGBUILD](packaging/PKGBUILD) is a local `yaswitch-git` recipe.
It builds the tip of the upstream default branch, so the Git source uses
`SKIP` for its checksum. Review the recipe, then run `cd packaging && makepkg -si`
from the checkout.

## Try it with kitty

From the checkout or extracted archive, run this in Bash. It copies the
[example theme](examples/themes/minimal) into a fresh directory. The absolute
path matters for writes.

```bash
theme=$(mktemp -d)
cp -R examples/themes/minimal/. "$theme/"
yaswitch palette --wallpaper "$theme/wallpaper.png"
yaswitch validate-theme "$theme"
yaswitch apply --theme "$theme" --compositor hyprland --dry-run --json
yaswitch apply --theme "$theme" --target kitty
cat "$theme/kitty.conf"
```

If you have kitty, run `kitty --config "$theme/kitty.conf"` to preview the
result in a new window. The checkout uses the wallpaper colors for the
background, foreground and cursor. The v0.1.0 archive ships a grayscale
example. Edit `base00` and `base05` in `theme.yaml` and rerun `apply` to try
your own colors.

## Write a theme

- Start with [theme.yaml](examples/themes/minimal/theme.yaml). Each directory
  needs exactly one `theme.yaml` or `theme.json`, schema version 1, a name,
  all 16 hex colors, at least one target and a wallpaper path and mode
  (`fill`, `fit` or `center`). Copy colors from `palette` into the manifest
  yourself. `apply` uses the saved values.
- Each target names a template and a destination. Relative paths start at the
  theme directory. Use exact placeholders like `{{base00}}` and `{{base0D}}`.
  Destinations must be inside the theme or yaswitch's config, state or cache
  directories. Run `yaswitch doctor --json` to see the XDG paths.
- `inject` appends or replaces a block between `# yaswitch:begin` and
  `# yaswitch:end`. Use `overwrite` for a dedicated generated file if the
  format rejects `#` comments, such as JSON.
- `validate-theme` checks the manifest. `apply --dry-run --json` lists actions,
  risk levels and reason codes. Neither renders the templates or checks every
  destination. Writes are atomic per file. A later template or write failure
  can leave earlier files changed.

## Wayland and app support

| Compositor | What the CLI does |
| --- | --- |
| Sway, Hyprland, Niri | Plans a reload. No reload command runs. |
| DWL, MangoWM | Reports `SKIP_RELOAD_UNSUPPORTED` and still writes the files. |

Use `--compositor` with `apply` or `cycle` to override session detection.
Accepted values are `sway`, `hyprland`, `niri`, `dwl` and `mangowm`. The
fallback is Sway.

**Apps** use the same text renderer. The bundled example targets kitty. The
source also defines adapters for Waybar, Neovim, GTK and VS Code, but the CLI
needs your templates and paths for each app. Targets named `vscode` or
`vscode-insiders` get restart advice in the JSON report.

## Cycle themes

Put themes in separate directories under `~/.config/yaswitch/themes/` (or
`$XDG_CONFIG_HOME/yaswitch/themes/`). `yaswitch cycle --json` selects the next
valid directory in sorted order and renders it. To update the same file on
each cycle, set `destination: ../../kitty.conf` in each theme and include
`~/.config/yaswitch/kitty.conf` from kitty (adjust for XDG paths).

**`cycle --dry-run` advances the saved selection** even though it skips
target writes.

`yaswitch install-shortcut --compositor sway` writes a Mod1+Tab binding.
Include the generated file yourself. See [shortcut examples](docs/integration/shortcuts.md)
for Sway, Hyprland and Niri.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
```
