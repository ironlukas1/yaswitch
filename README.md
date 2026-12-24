# yaswitch

> One palette, applied to every app on the desktop, live, from one shortcut.

A theme switcher for **Sway / swayfx** on Arch-family Linux. Press a shortcut,
pick a theme, and yaswitch writes its palette into each app's config and
reloads the apps that can reload. A theme is a palette and a wallpaper.

## Install

On Arch, with the [PKGBUILD](packaging/arch/PKGBUILD):

```bash
git clone https://github.com/ironlukas1/yaswitch
cd yaswitch/packaging/arch && makepkg -si
```

Or build it with cargo and put the binary somewhere Sway has on its `PATH`:

```bash
cargo build --release
sudo install -m755 target/release/yaswitch /usr/local/bin/
```

The picker needs one of `quickshell`, `fuzzel` or `rofi`.

## Set up

1. Connect your apps. This adds one marked include line to each app's config:

   ```bash
   yaswitch bootstrap
   ```

2. Install the starter themes:

   ```bash
   yaswitch install-themes
   ```

3. Generate the shortcut:

   ```bash
   yaswitch install-shortcut
   ```

4. Add this line to your Sway config and reload Sway:

   ```conf
   include ~/.config/yaswitch/shortcuts/sway-cycle.conf
   ```

5. If your Sway config starts its own wallpaper program, such as
   `exec swaybg -i ...`, remove that line. Otherwise your old wallpaper usually
   covers the theme's at the next login.

6. Press **Super+Shift+T** and pick a theme.

If you already use Super+Shift+T, skip steps 3 and 4 and
[bind another key](docs/shortcuts.md).

## Your own themes

Make one from a picture:

```bash
yaswitch new --wallpaper ~/Pictures/forest.jpg --name forest
```

A clearly light picture gives a light theme, any other picture a dark one.

Or write `~/.config/yaswitch/themes/<name>/theme.yaml` yourself:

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

A theme never names the apps it applies to. The registry in
[`src/apps/registry.rs`](src/apps/registry.rs) does, so every theme reaches
every app.

## Supported apps

| App | What gets themed | Reload |
| --- | --- | --- |
| kitty | full 16-colour palette, cursor, tabs, borders | `SIGUSR1`, live |
| waybar | bar background, modules, workspace states, tooltips | `SIGUSR2`, live |
| rofi | window, input bar, list, selection states | next launch |
| sway | window borders and the wallpaper | live over IPC |
| btop | full generated btop theme | `SIGUSR2`, live |
| gtk-3 | colour definitions and base widget colours | restart, best effort |
| gtk-4 | same, plus the desktop light/dark preference | preference live, colours on restart |
| ghostty | full 16-colour palette, cursor, selection | `SIGUSR2`, live |
| fuzzel | every colour in `[colors]` | next launch |
| neovim | a generated `yaswitch` colorscheme | `SIGUSR1`, live |

An app counts as installed when its directory under `~/.config` exists; the
others are safe-skipped, not errors. `--root` runs never touch the light/dark
preference, because it is desktop-wide.

If your `gtk.css` is a complete theme with its own fixed colours, GTK apps show a
mix of both themes ([why](docs/testing.md#per-app-caveats)).

## Commands

| Command | What it does |
| --- | --- |
| `yaswitch pick` | choose a theme visually and apply it |
| `yaswitch cycle` | apply the next theme |
| `yaswitch apply --theme <path>` | apply one theme |
| `yaswitch list` | show installed themes and the active one |
| `yaswitch doctor` | show what is installed and connected |

`yaswitch --help` lists the rest. To see changes without writing anything:

```bash
yaswitch apply --theme <path> --dry-run --diff
```

## Safety

- Your own configs are edited only by `bootstrap`, inside a marked block (btop:
  one `color_theme` setting). Everything else goes into files yaswitch owns.
- All files change together: if one write fails, the rest are rolled back.
- A failed reload does not undo a theme; restart that app to see it.

To try it on a copy of your configs first, see [docs/testing.md](docs/testing.md).

## More

- [Shortcuts](docs/shortcuts.md)
- [Shortcut integration details](docs/integration/shortcuts.md)
- [Testing](docs/testing.md)
- [Release checklist](docs/release-readiness.md)

[MIT licence](LICENSE)
