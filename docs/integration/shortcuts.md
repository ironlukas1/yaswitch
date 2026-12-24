# Shortcut integration

`yaswitch install-shortcut` writes
`~/.config/yaswitch/shortcuts/sway-cycle.conf`, which contains:

```conf
bindsym --no-repeat Mod4+Shift+t exec yaswitch pick
```

It does not edit your Sway config; you add the include line yourself
([setup](../shortcuts.md)). Running it again overwrites the generated file, so
put your own bindings in your Sway config.

## Other bindings

```conf
# next theme, without a picker
bindsym $mod+Shift+n exec yaswitch cycle

# one specific theme
bindsym $mod+Shift+m exec yaswitch apply --theme ~/.config/yaswitch/themes/nord
```

## The picker

`yaswitch pick` opens a Quickshell overlay. Without Quickshell it uses fuzzel,
then rofi. Closing it without choosing changes nothing.

Pressing the shortcut again closes the overlay, except in the first second, so an
impatient double press does not. Keep `--no-repeat` in your own binding, or holding
the keys opens and closes it in a loop.

If an app could not be reloaded, or none is wired up yet, a notification says so.

If nothing opens:

1. Run `yaswitch pick` in a terminal and read the error.
2. Run `yaswitch list`. If it is empty, run `yaswitch install-themes`.
3. If it works in a terminal but not from the key, Sway cannot find the binary.
   Use its full path in the binding.

## What updates live

kitty, waybar, Sway, btop, ghostty and neovim change immediately. rofi, fuzzel
and GTK apps show the theme the next time they start, though the desktop's
light/dark preference switches at once.

If a reload fails, the report marks that app `RELOAD_FAILED`. Its config is
already correct, so restarting the app is enough.
