# Shortcuts

Generate the picker shortcut:

```bash
yaswitch install-shortcut
```

Add this line to your Sway config and reload Sway:

```conf
include ~/.config/yaswitch/shortcuts/sway-cycle.conf
```

The generated file binds Super+Shift+T to the picker:

```conf
bindsym --no-repeat Mod4+Shift+t exec yaswitch pick
```

## Using another key

Leave out the include line and put your own binding in your Sway config:

```conf
bindsym --no-repeat $mod+F9 exec yaswitch pick
```

Other commands you can bind, and what happens if the picker does not open:
[integration details](integration/shortcuts.md).
