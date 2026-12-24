# Keyboard Shortcut Integration

All shortcuts invoke the same CLI/core apply path:

```bash
yaswitch apply --theme ~/.config/yaswitch/themes/<theme> --json
```

## Sway

Install helper file:

```bash
yaswitch install-shortcut
```

Then include the generated file in your sway config:

```ini
include ~/.config/yaswitch/shortcuts/sway-cycle.conf
```

Generated cycle binding (Right Alt + Tab):

```ini
bindsym Mod1+Tab exec yaswitch cycle
```

Bind a specific theme:

```ini
bindsym $mod+Shift+t exec yaswitch apply --theme ~/.config/yaswitch/themes/minimal
```

## Reload behaviour

A shortcut-triggered apply reloads what it can and reports the rest:

- kitty and waybar are signalled and update in place.
- sway is reloaded over `$SWAYSOCK`.
- rofi picks up the new theme on its next launch.
- btop and GTK apps need a restart; the report carries
  `SKIP_RELOAD_UNSUPPORTED` with a note rather than failing.

A reload that fails is reported as `RELOAD_FAILED` on that action only. The
apply itself still succeeds, because the config files on disk are already
correct.

## Testing a binding safely

Point the same command at a sandbox before wiring it to a key:

```bash
yaswitch apply --theme <path> --root /tmp/yaswitch-sandbox/home --dry-run --diff
```

See `docs/testing.md`.
