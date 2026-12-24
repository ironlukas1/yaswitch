# Shortcuts

Generate the picker shortcut:

```bash
yaswitch install-shortcut
```

Add this line to your Sway config and reload Sway:

```conf
include ~/.config/yaswitch/shortcuts/sway-cycle.conf
```

The generated file binds Alt+Tab to the picker:

```conf
bindsym --no-repeat Mod1+Tab exec yaswitch pick
```

## Using another key

Alt+Tab is often already taken by window switching. In that case leave out the
include line and put your own binding in your Sway config:

```conf
bindsym --no-repeat $mod+Shift+t exec yaswitch pick
```

Other commands you can bind, and what happens if the picker does not open:
[integration details](integration/shortcuts.md).
