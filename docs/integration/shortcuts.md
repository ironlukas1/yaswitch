# Shortcut integration

`yaswitch install-shortcut` writes
`~/.config/yaswitch/shortcuts/sway-cycle.conf`, which contains:

```conf
bindsym Mod1+Tab exec yaswitch pick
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

If nothing opens:

1. Run `yaswitch pick` in a terminal and read the error.
2. Run `yaswitch list`. If it is empty, run `yaswitch install-themes`.
3. If it works in a terminal but not from the key, Sway cannot find the binary.
   Use its full path in the binding.

## What updates live

kitty, waybar, Sway, btop, ghostty and neovim change immediately. rofi, fuzzel
and GTK apps show the theme the next time they start.

If a reload fails, the report marks that app `RELOAD_FAILED`. Its config is
already correct, so restarting the app is enough.
