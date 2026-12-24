#!/usr/bin/env bash
# Test yaswitch against a throwaway copy of your configs.
#
# Everything here runs against $SANDBOX/home instead of $HOME, so a broken
# template can only damage a copy. The nested-sway mode opens a real Sway
# session in a window, with its own waybar/kitty/rofi reading sandbox configs.
set -euo pipefail

SANDBOX="${YASWITCH_SANDBOX:-/tmp/yaswitch-sandbox}"
SANDBOX_HOME="$SANDBOX/home"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$REPO_ROOT/target/release/yaswitch"

MARKER=".yaswitch-sandbox"

APPS=(kitty waybar rofi sway btop gtk-3.0 gtk-4.0 ghostty fuzzel nvim)

log() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m warn:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

build() {
    if [[ ! -x "$BIN" || "$(find "$REPO_ROOT/src" -newer "$BIN" -print -quit 2>/dev/null)" ]]; then
        log "building release binary"
        (cd "$REPO_ROOT" && cargo build --release --quiet)
    fi
}

# Deletes only what `init` created: anything without the marker is left alone,
# so a mistyped YASWITCH_SANDBOX cannot take a real directory with it.
remove_sandbox() {
    [[ "$SANDBOX" == /* ]] || die "YASWITCH_SANDBOX must be an absolute path, got '$SANDBOX'"
    [[ -e "$SANDBOX" || -L "$SANDBOX" ]] || return 0
    [[ -d "$SANDBOX" && ! -L "$SANDBOX" ]] || die "$SANDBOX is not a plain directory"
    rmdir -- "$SANDBOX" 2>/dev/null && return 0
    [[ -f "$SANDBOX/$MARKER" ]] \
        || die "$SANDBOX was not created by this script (no $MARKER); check it and remove it yourself"
    rm -rf -- "$SANDBOX"
}

require_sandbox() {
    [[ -d "$SANDBOX_HOME" ]] || die "no sandbox at $SANDBOX_HOME - run '$0 init' first"
}

cmd_init() {
    build
    log "seeding sandbox at $SANDBOX_HOME"
    remove_sandbox
    # Private: the copies would otherwise be readable outside your home.
    mkdir -p -m 700 "$SANDBOX"
    mkdir -p "$SANDBOX_HOME/.config"
    touch "$SANDBOX/$MARKER"

    for app in "${APPS[@]}"; do
        if [[ -e "$HOME/.config/$app" ]]; then
            # -L dereferences symlinks, so dotfile-manager links become real
            # files here and the sandbox can never write back through them.
            cp -rL "$HOME/.config/$app" "$SANDBOX_HOME/.config/$app"
            printf '  copied %s\n' "$app"
        else
            printf '  skipped %s (not present)\n' "$app"
        fi
    done

    # yaswitch owns the wallpaper in the sandbox; a swaybg exec from the real
    # config would sit on top of it and hide what we are trying to look at.
    if [[ -f "$SANDBOX_HOME/.config/sway/config" ]]; then
        sed -i "/exec.*swaybg/d" "$SANDBOX_HOME/.config/sway/config"
        # /etc/sway/config.d/* wires the session into systemd. On the sandbox's
        # private bus there is no user manager, so it only produces noise.
        sed -i "\#^\s*include /etc/sway/config.d/\*#d" "$SANDBOX_HOME/.config/sway/config"
    fi

    redirect_absolute_home_paths

    mkdir -p "$SANDBOX_HOME/.config/yaswitch/themes"
    seed_themes
    write_nested_config

    log "wiring apps up (bootstrap)"
    "$BIN" bootstrap --root "$SANDBOX_HOME"

    # Apply once so the sandbox is already themed. Without this the payload
    # files are placeholders, and a nested session starts with no wallpaper.
    log "applying the first theme"
    "$BIN" apply --root "$SANDBOX_HOME" --no-reload \
        --theme "$SANDBOX_HOME/.config/yaswitch/themes/ink" >/dev/null

    echo
    log "ready. next:"
    printf '  %s doctor           # what got detected\n' "$0"
    printf '  %s diff <theme>     # preview a theme as a unified diff\n' "$0"
    printf '  %s sway             # nested session, see it live\n' "$0"
}

# Configs that reference $HOME by absolute path keep pointing at the real one
# even with HOME redirected, so the sandbox would silently test a mix of both.
# rofi's `@theme "/home/you/.config/rofi/current.rasi"` is the usual culprit.
redirect_absolute_home_paths() {
    local rewritten=0 file

    while IFS= read -r file; do
        if grep -qF "$HOME/" "$file" 2>/dev/null; then
            sed -i "s#$HOME/#$SANDBOX_HOME/#g" "$file"
            printf '  redirected %s\n' "${file#"$SANDBOX_HOME/.config/"}"
            rewritten=$((rewritten + 1))
        fi
    # -size rounds up, so `-1M` would only ever match empty files. Use k units.
    done < <(command find "$SANDBOX_HOME/.config" -type f -size -1024k 2>/dev/null)

    [[ $rewritten -gt 0 ]] && log "$rewritten file(s) referenced your real home by absolute path"
    return 0
}

# Two obviously different themes, so a cycle is impossible to misread.
seed_themes() {
    local themes="$SANDBOX_HOME/.config/yaswitch/themes"

    write_theme "$themes/ink" "Ink" \
        "#1c1c1c" "#262626" "#303030" "#3a3a3a" "#8a8a8a" "#d0d0d0" "#e4e4e4" "#ffffff" \
        "#d75f5f" "#d78700" "#d7af5f" "#87af5f" "#5fafaf" "#5f87d7" "#af87d7" "#875f5f"

    write_theme "$themes/pulp" "Pulp" \
        "#2d1b2e" "#3d2540" "#4f3054" "#644069" "#a98bab" "#f0d8f2" "#f8ecf9" "#ffffff" \
        "#ff5c8a" "#ff9e64" "#ffd75f" "#7ee787" "#56d4dd" "#7aa2f7" "#d183e8" "#9a5c7a"

    make_wallpaper "$themes/ink/wallpaper.png" "30,30,40"
    make_wallpaper "$themes/pulp/wallpaper.png" "45,27,46"
}

write_theme() {
    local dir="$1" name="$2"; shift 2
    local keys=(base00 base01 base02 base03 base04 base05 base06 base07 \
                base08 base09 base0A base0B base0C base0D base0E base0F)
    mkdir -p "$dir"

    {
        printf 'schema_version: 1\n'
        printf 'theme_name: %s\n' "$name"
        printf 'palette:\n'
        local i=0
        for color in "$@"; do
            printf '  %s: "%s"\n' "${keys[$i]}" "$color"
            i=$((i + 1))
        done
        printf 'wallpaper:\n'
        printf '  path: "wallpaper.png"\n'
        printf '  mode: fill\n'
    } > "$dir/theme.yaml"
}

# A flat PNG in one "r,g,b" colour, so the wallpaper visibly changes on cycle
# without shipping binary fixtures.
make_wallpaper() {
    local out="$1" color="$2"

    python3 - "$out" "$color" <<'PY'
import struct, sys, zlib

path, color = sys.argv[1], tuple(int(part) for part in sys.argv[2].split(","))
width = height = 64
raw = b"".join(b"\x00" + bytes(color) * width for _ in range(height))

def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

png = (b"\x89PNG\r\n\x1a\n"
       + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
       + chunk(b"IDAT", zlib.compress(raw))
       + chunk(b"IEND", b""))
open(path, "wb").write(png)
PY
}

write_nested_config() {
    local sway_dir="$SANDBOX_HOME/.config/sway"
    mkdir -p "$sway_dir"

    # Include the copied real config, then add what only makes sense inside a
    # nested window. Bindings must not collide with anything the real config
    # already binds, or sway reports every overwrite as a config warning.
    cat > "$sway_dir/config.nested" <<EOF
include $sway_dir/config

# Nested session additions
output * resolution 1600x900 position 0 0
bindsym Mod4+Shift+n exec $BIN cycle --root $SANDBOX_HOME
bindsym Mod4+Shift+j exec $SANDBOX/debug.sh cycle-json
bindsym Mod4+Shift+d exec $SANDBOX/debug.sh doctor
bindsym Mod4+Shift+Escape exit

exec kitty
EOF

    write_debug_helper

    check_binding_collisions "$sway_dir"
}

# sway turns any overwritten binding into a config warning, which shows up as a
# red error bar over the nested session. Catch that here instead.
# Keybindings inside the session run detached from the terminal, so anything
# they produce has to be appended to the session log to be visible.
write_debug_helper() {
    cat > "$SANDBOX/debug.sh" <<EOF
#!/usr/bin/env bash
# Written by sandbox.sh; runs inside the nested session.
LOG="\${YASWITCH_SANDBOX_LOG:-$SANDBOX/logs/latest.log}"

note() { printf '\n### [%s] %s\n' "\$(date +%H:%M:%S)" "\$*" >> "\$LOG"; }

case "\${1:-}" in
    cycle-json)
        note "cycle --json"
        $BIN cycle --root $SANDBOX_HOME --json >> "\$LOG" 2>&1
        ;;
    doctor)
        note "doctor"
        $BIN doctor --root $SANDBOX_HOME >> "\$LOG" 2>&1
        note "running apps and their HOME"
        for pid in \$(pgrep -x waybar; pgrep -x kitty); do
            printf '  pid %s %s HOME=%s\n' "\$pid" "\$(cat /proc/\$pid/comm)" \\
                "\$(tr '\\0' '\\n' < /proc/\$pid/environ | grep '^HOME=' | cut -d= -f2)" >> "\$LOG"
        done
        note "session bus: \${DBUS_SESSION_BUS_ADDRESS:-none}"
        ;;
esac
EOF
    chmod +x "$SANDBOX/debug.sh"
}

check_binding_collisions() {
    local sway_dir="$1"
    local existing added

    existing="$(grep -oE '^[[:space:]]*bindsym[[:space:]]+[^[:space:]]+' "$sway_dir/config" 2>/dev/null \
        | awk '{print $2}' | sed 's/\$mod/Mod4/g' | sort -u)"
    added="$(grep -oE '^bindsym[[:space:]]+[^[:space:]]+' "$sway_dir/config.nested" \
        | awk '{print $2}' | sort -u)"

    local clash
    clash="$(comm -12 <(printf '%s\n' "$existing") <(printf '%s\n' "$added"))"
    if [[ -n "$clash" ]]; then
        warn "nested bindings collide with your sway config: $(echo "$clash" | tr '\n' ' ')"
        warn "sway will show a config warning bar; pick different keys in write_nested_config"
    fi
}

cmd_doctor() {
    require_sandbox
    build
    "$BIN" doctor --root "$SANDBOX_HOME"
}

cmd_diff() {
    require_sandbox
    build
    # `init` already applied ink, so that one would show nothing.
    local theme="${1:-$SANDBOX_HOME/.config/yaswitch/themes/pulp}"
    "$BIN" apply --theme "$theme" --root "$SANDBOX_HOME" --dry-run --diff
}

cmd_apply() {
    require_sandbox
    build
    local theme="${1:-$SANDBOX_HOME/.config/yaswitch/themes/ink}"
    "$BIN" apply --theme "$theme" --root "$SANDBOX_HOME" --no-reload
}

cmd_cycle() {
    require_sandbox
    build
    "$BIN" cycle --root "$SANDBOX_HOME" --no-reload
}

# Run the nested session.
#
# `dbus-run-session` is not optional: GTK apps claim a well-known name on the
# session bus, and your real waybar already owns `fr.arouillard.waybar`. Sharing
# the bus makes the nested waybar a secondary instance that aborts on reload.
#
# XDG_RUNTIME_DIR is private too: `systemctl --user` finds your user manager
# through it, so an exec line in the copied config could repoint your real
# session's environment. An absolute WAYLAND_DISPLAY still finds your compositor.
run_nested_session() {
    local backend="$1" debug="$2"
    local log_file="$SANDBOX/logs/session-$(date +%H%M%S).log"
    mkdir -p "$SANDBOX/logs"
    mkdir -p -m 700 "$SANDBOX/run"
    local display="${WAYLAND_DISPLAY:-}"
    [[ -z "$display" || "$display" == /* ]] || display="${XDG_RUNTIME_DIR:-}/$display"
    ln -sfn "$log_file" "$SANDBOX/logs/latest.log"

    local sway_args=(-c "$SANDBOX_HOME/.config/sway/config.nested")
    [[ "$debug" == "yes" ]] && sway_args+=(-d)

    {
        printf '### yaswitch sandbox session\n'
        printf '### date    : %s\n' "$(date -Is)"
        printf '### home    : %s\n' "$SANDBOX_HOME"
        printf '### backend : %s\n' "$backend"
        printf '### binary  : %s\n' "$BIN"
        printf '### theme   : %s\n' "$(read_current_theme)"
        printf '### apps    :\n'
        "$BIN" doctor --root "$SANDBOX_HOME" 2>&1 | sed 's/^/###   /'
        printf '###\n'
    } > "$log_file"

    env -u XDG_CONFIG_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME \
        -u DBUS_SESSION_BUS_ADDRESS -u SWAYSOCK \
        XDG_RUNTIME_DIR="$SANDBOX/run" WAYLAND_DISPLAY="$display" \
        HOME="$SANDBOX_HOME" \
        WLR_BACKENDS="$backend" \
        WLR_LIBINPUT_NO_DEVICES=1 \
        XDG_CURRENT_DESKTOP=sway \
        YASWITCH_SANDBOX_LOG="$log_file" \
        dbus-run-session -- sway "${sway_args[@]}" 2>&1 | tee -a "$log_file"
}

read_current_theme() {
    local state="$SANDBOX_HOME/.local/state/yaswitch/cycle_state.json"
    [[ -f "$state" ]] && grep -o '"last_theme": *"[^"]*"' "$state" | head -1 || echo "none applied yet"
}

# Launch a full Sway session in a window. Everything inside reads sandbox
# configs, so applying a theme in here cannot reach the real ones.
cmd_sway() {
    require_sandbox
    build
    command -v sway >/dev/null || die "sway is not installed"
    command -v dbus-run-session >/dev/null || die "dbus-run-session is required (package: dbus)"
    [[ -n "${WAYLAND_DISPLAY:-}" ]] || die "no WAYLAND_DISPLAY; run this from inside your Wayland session"

    local debug=no
    [[ "${1:-}" == "--debug" ]] && debug=yes

    log "starting nested sway"
    printf '    Mod4+Shift+n       cycle theme\n'
    printf '    Mod4+Shift+j       cycle and log the JSON report\n'
    printf '    Mod4+Shift+d       append a doctor snapshot to the log\n'
    printf '    Mod4+Shift+Escape  exit\n'
    printf '    log: %s/logs/latest.log\n\n' "$SANDBOX"

    run_nested_session wayland "$debug"
}

# Same session with no window, for scripted checks and CI.
cmd_headless() {
    require_sandbox
    build
    local debug=no
    [[ "${1:-}" == "--debug" ]] && debug=yes
    run_nested_session headless "$debug"
}

cmd_logs() {
    local latest="$SANDBOX/logs/latest.log"
    [[ -f "$latest" ]] || die "no session log yet - run '$0 sway' first"
    if [[ "${1:-}" == "-f" ]]; then
        tail -f "$latest"
    else
        less -R "$latest" 2>/dev/null || cat "$latest"
    fi
}

cmd_reset() {
    log "removing $SANDBOX"
    remove_sandbox
}

# Sourcing the script exposes the functions without running a command, so the
# helpers above can be exercised directly.
(return 0 2>/dev/null) && return 0

case "${1:-}" in
    init)     shift; cmd_init "$@" ;;
    doctor)   shift; cmd_doctor "$@" ;;
    diff)     shift; cmd_diff "$@" ;;
    apply)    shift; cmd_apply "$@" ;;
    cycle)    shift; cmd_cycle "$@" ;;
    sway)     shift; cmd_sway "$@" ;;
    headless) shift; cmd_headless "$@" ;;
    logs)     shift; cmd_logs "$@" ;;
    reset)    shift; cmd_reset "$@" ;;
    *)
        cat <<EOF
usage: $0 <command>

  init            copy your configs into $SANDBOX_HOME and wire them up
  doctor          show what yaswitch detected in the sandbox
  diff [theme]    preview a theme as a unified diff, writing nothing
  apply [theme]   apply a theme to the sandbox copies
  cycle           advance to the next sandbox theme
  sway [--debug]  open a nested Sway session using the sandbox configs
  headless        same session with no window, for scripted checks
  logs [-f]       read the last session log (-f to follow)
  reset           delete the sandbox

inside the nested session:
  Mod4+Shift+n       cycle theme
  Mod4+Shift+j       cycle and append the JSON report to the log
  Mod4+Shift+d       append a doctor + process snapshot to the log
  Mod4+Shift+Escape  exit

sandbox location: $SANDBOX  (override with \$YASWITCH_SANDBOX)
EOF
        exit 1
        ;;
esac
