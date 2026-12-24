# Shortcut Quick Reference

See full integration snippets in `docs/integration/shortcuts.md`.

Canonical apply command:

```bash
yaswitch apply --theme ~/.config/yaswitch/themes/minimal --json
```

Cycling command:

```bash
yaswitch cycle --json
```

Visual picker (what the generated shortcut opens):

```bash
yaswitch pick
```

Install generated shortcut include file:

```bash
yaswitch install-shortcut
```

Preview before binding anything to a key:

```bash
yaswitch apply --theme ~/.config/yaswitch/themes/minimal --dry-run --diff
```

This workflow is CLI-only (no visible GUI window).
