# Keyboard Shortcut Integration

These bindings render theme files. Load the output from your app and reload
it yourself as needed. Ensure `yaswitch` is on the compositor's `PATH` and
install the theme at the absolute path used by the binding.

To test a theme from a shell before binding it, run

```bash
yaswitch apply --theme "$HOME/.config/yaswitch/themes/minimal" --compositor sway --json
```

## Sway

Install helper file:

```bash
yaswitch install-shortcut --compositor sway
```

Then include generated file in your sway config:

```ini
include ~/.config/yaswitch/shortcuts/sway-cycle.conf
```

Generated cycle binding (Mod1 + Tab):

```ini
bindsym Mod1+Tab exec yaswitch cycle --compositor sway --json
```

```ini
bindsym $mod+Shift+t exec yaswitch apply --theme ~/.config/yaswitch/themes/minimal --compositor sway --json
```

## Hyprland

```ini
bind = SUPER SHIFT, T, exec, yaswitch apply --theme ~/.config/yaswitch/themes/minimal --compositor hyprland --json
```

## Niri

Replace `/home/you` with your home directory. `spawn` passes arguments directly.

```kdl
binds {
  Mod+Shift+T { spawn "yaswitch" "apply" "--theme" "/home/you/.config/yaswitch/themes/minimal" "--compositor" "niri" "--json" }
}
```

## DWL / MangoWM

Bind `yaswitch cycle --compositor dwl --json` or
`yaswitch cycle --compositor mangowm --json` manually. The report includes
`SKIP_RELOAD_UNSUPPORTED` and the target files can still be written.
