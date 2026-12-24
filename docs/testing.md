# Testing yaswitch without risking your configs

yaswitch writes into real config directories, so every change should be tried
against a copy first. `scripts/sandbox.sh` builds that copy and gives you three
levels of confidence, cheapest first.

## The safety model

Two properties do most of the work:

1. **yaswitch owns whole files.** Each app gets a `yaswitch.*` payload file that
   is rewritten in full on every apply. Your own config is edited exactly once,
   by `yaswitch bootstrap`, to add an include line inside a marker block.
2. **Writes are sandboxed and transactional.** Only the registry's app
   directories are writable, and a batch that fails anywhere is rolled back in
   full — including deleting files that did not exist beforehand.

`--root <dir>` rebases everything onto a fake `$HOME`. With it set, the real
`~/.config` is not reachable at all; `tests/e2e_sandbox_isolation.rs` asserts
this by snapshotting the real config directory around a sandboxed run.

## Level 1 — diff, write nothing

```bash
./scripts/sandbox.sh init            # copy your configs into /tmp/yaswitch-sandbox
./scripts/sandbox.sh diff            # unified diff of every file a theme would change
```

`init` and `reset` only delete a directory that `init` created, which they
recognise by its `.yaswitch-sandbox` marker file.

`init` copies with `cp -rL`, so dotfile-manager symlinks become plain files and
nothing in the sandbox can write back through them.

The same preview is available anywhere:

```bash
yaswitch apply --theme <path> --dry-run --diff        # against your real configs
```

## Level 2 — apply to the sandbox, inspect per app

```bash
./scripts/sandbox.sh apply /tmp/yaswitch-sandbox/home/.config/yaswitch/themes/pulp
```

Then check individual apps against the sandbox copies, without a session:

```bash
SBX=/tmp/yaswitch-sandbox/home/.config
kitty --config $SBX/kitty/kitty.conf                  # a themed terminal window
rofi -config $SBX/rofi/config.rasi -show drun
sway --validate -c $SBX/sway/config                   # config parses
env HOME=/tmp/yaswitch-sandbox/home btop
```

## Level 3 — a nested Sway session

```bash
./scripts/sandbox.sh sway
```

This opens a full Sway session **in a window**, with `$HOME` pointed at the
sandbox. Its waybar, kitty and rofi all read sandbox configs. Inside:

- `Mod4+Shift+n` cycles to the next theme and everything rethemes live
- `Mod4+Shift+j` cycles and appends the JSON report to the session log
- `Mod4+Shift+d` appends a doctor snapshot plus every running waybar/kitty and
  its `$HOME` — the fastest way to see which session an app belongs to
- `Mod4+Shift+Escape` exits the nested session
- every binding from your real sway config still works

The nested config only *adds* bindings. Rebinding a key your real config already
uses makes sway report an overwrite warning, which it displays as a red error bar
across the session; `init` checks for that collision and warns if you introduce
one.

### Debugging a session

Everything the session prints is tee'd to `/tmp/yaswitch-sandbox/logs/`, with a
header recording the sandbox home, backend, binary and current theme.

```bash
./scripts/sandbox.sh logs        # read the last session
./scripts/sandbox.sh logs -f     # follow it live from another terminal
./scripts/sandbox.sh sway --debug   # add sway's own debug logging
```

### Why the nested session gets its own DBus bus

GTK apps claim a well-known name on the session bus — waybar takes
`fr.arouillard.waybar`. If the nested session shares your real bus, the nested
waybar starts as a *secondary* instance of the one already running. It renders
fine, but on SIGUSR2 reload it takes GApplication's "forward my command line to
the primary instance" path and aborts:

```text
GLib-GIO:ERROR:gapplicationimpl-dbus.c:851:g_application_impl_command_line:
assertion failed: (object_id != 0)
Bail out!
```

So the session runs under `dbus-run-session`, giving it a private bus. This is
also why notification errors (`org.freedesktop.DBus.Error.ServiceUnknown`)
disappear.

The nested session has its own `$SWAYSOCK`, so `swaymsg` inside it cannot reach
your real session.

`./scripts/sandbox.sh headless` runs the same session with no window, for
scripted checks.

## Automated desktop check

```bash
./scripts/desktop-test.sh                 # about ten seconds
./scripts/desktop-test.sh /tmp/shots      # also keep the screenshots
```

This starts its own headless Sway with synthetic configs, runs waybar and kitty
in it, applies two themes and cycles between them, and reads the wallpaper, bar,
terminal and window border colours back from the screen. It also checks that
neither app was restarted and that the generated shortcut parses. It does not
read your configs or touch your session.

### Why sway is not reloaded

Applying sends `client.*` and `output * bg` directly over `$SWAYSOCK` instead of
running `swaymsg reload`. A config reload re-reads everything: it resets input
state — which breaks holding a modifier while tapping the cycle key — re-runs
`exec_always`, and forces every bar to re-layout. Replaying the directives avoids
all of it and takes roughly 60ms.

This is why the sway template writes literal colours into its `client.*` lines
rather than `$ya_*` variables: sway resolves variables against its *loaded*
config, so replaying a variable would apply the previous theme's colours.

### Holding the cycle key

Each key press spawns a `yaswitch cycle` process. If one arrives while another
is still applying or reloading apps, it waits up to 10s for its turn, so rapid
presses queue instead of being silently dropped.

### How reloads stay inside the sandbox

Reload signals are not sent by name. yaswitch scans `/proc`, matches the process
name **and** `$HOME`, and signals only processes belonging to the run's home. A
sandboxed cycle reloads the nested waybar and leaves your real one alone;
`tests/reload_isolation.rs` asserts exactly that.

Sway commands go through `$SWAYSOCK`, and only if the sway behind it runs with
the same `$HOME`.

## Going live

Once the sandbox looks right:

```bash
yaswitch bootstrap --dry-run --diff   # see the one-time include lines
yaswitch bootstrap                    # add them
yaswitch apply --theme <path>
```

If your dotfiles are in git, commit before the first real run — `git diff` then
shows exactly what yaswitch changed, and `git checkout --` undoes it.

## Per-app caveats

| App | Reload | Notes |
| --- | --- | --- |
| kitty | `SIGUSR1` | Applies to running windows immediately. |
| waybar | `SIGUSR2` | Applies immediately. |
| sway | sway IPC | Colours and wallpaper replayed over `$SWAYSOCK`. |
| rofi, fuzzel | none needed | Read their theme at launch. |
| btop | `SIGUSR2` | `color_theme` is repointed at the generated theme. |
| ghostty | `SIGUSR2` | Applies to running windows immediately. |
| neovim | `SIGUSR1` | Needs the `yaswitch` colorscheme to be active. |
| gtk-3 / gtk-4 | restart | Best effort — see below. gtk-4 also sets the light/dark preference live. |

**GTK theming does not reach Qt apps.** Dolphin, Kate, Ark and the rest of KDE
read `kdeglobals`, not `gtk.css`, so no amount of GTK work will recolour them.
Test GTK with an actual GTK app — Firefox, pavucontrol or nicotine — and note
that GTK apps read `gtk.css` at startup, so launch them *after* a cycle.

**GTK is best effort.** yaswitch appends an `@import` to `~/.config/gtk-*/gtk.css`.
When that file is a full third-party theme, the theme's own `@define-color`
declarations and widget rules compete with yaswitch's, and which one wins
depends on declaration order and selector specificity. Expect partial results
rather than a fully rethemed GTK stack.

The import itself is reached: GTK's parser reports a bad declaration and keeps
going. Verified on this machine, where `gtk-3.0/gtk.css` has a pre-existing GTK 3
error at line 1048 (`border-spacing` is not a GTK 3 property) and waybar still
processed the yaswitch import ~7500 lines later. Note that `Gtk.CssProvider` in a
Python one-liner *does* abort on that first error, so it is a poor way to test
this — check a real GTK app's stderr instead.

GTK 4 parses the generated CSS with no warnings.
