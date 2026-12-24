#!/usr/bin/env bash
# Prove that applying a theme changes a real, running desktop.
#
# Starts a headless Sway with its own HOME, XDG directories and D-Bus, runs
# waybar and kitty in it, applies themes, and reads pixels back with grim. With
# quickshell and wtype it also presses the shortcut and picks a theme by keyboard.
# Your own session is never contacted: every process starts from `env -i`.
#
#   scripts/desktop-test.sh [screenshot-dir]
set -euo pipefail

# shellcheck source=scripts/sandbox.sh
source "$(dirname "${BASH_SOURCE[0]}")/sandbox.sh"

for tool in cargo dbus-daemon grim jq kitty python3 sway swaybg swaymsg waybar; do
    command -v "$tool" >/dev/null || die "missing tool: $tool"
done

SHOTS="${1:-}"
[[ -z "$SHOTS" ]] || { mkdir -p "$SHOTS" && SHOTS="$(realpath "$SHOTS")"; }

build

# Not $TMPDIR: socket paths are limited to 108 bytes.
WORK="$(mktemp -d -p /tmp)"
PIDS=()
FAILED=0

cleanup() {
    local status=$? pid i
    trap - EXIT
    trap '' INT TERM HUP
    # Newest first, so clients leave before sway and sway before the bus.
    for ((i = ${#PIDS[@]} - 1; i >= 0; i--)); do
        pid="${PIDS[$i]}"
        kill "$pid" 2>/dev/null || true
        for _ in {1..30}; do
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.1
        done
        kill -KILL "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    done
    rm -rf -- "$WORK"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

HOME_DIR="$WORK/home"
CONF="$HOME_DIR/.config"
THEMES="$CONF/yaswitch/themes"
mkdir -p "$CONF"/{sway,waybar,kitty} "$THEMES" "$HOME_DIR"/.local/state "$HOME_DIR"/.cache "$WORK/logs"
mkdir -m 700 "$WORK/run"
# The generated shortcut runs plain `yaswitch`.
mkdir "$WORK/bin"
ln -s "$BIN" "$WORK/bin/yaswitch"

# Software rendering keeps pixels identical on every machine.
SESSION=(env -i
    PATH="$WORK/bin:$PATH" LANG=C.UTF-8 SHELL=/bin/sh
    HOME="$HOME_DIR"
    XDG_RUNTIME_DIR="$WORK/run"
    XDG_CONFIG_HOME="$CONF"
    XDG_STATE_HOME="$HOME_DIR/.local/state"
    XDG_CACHE_HOME="$HOME_DIR/.cache"
    XDG_CURRENT_DESKTOP=sway
    DBUS_SESSION_BUS_ADDRESS="unix:path=$WORK/run/bus"
    GSETTINGS_BACKEND=memory
    LIBGL_ALWAYS_SOFTWARE=1
    WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
    SWAYSOCK="$WORK/run/sway.sock")

in_session() { "${SESSION[@]}" "$@"; }

# start <name> <command...>: run in the background and record the PID.
start() {
    local name="$1"; shift
    "${SESSION[@]}" "$@" >"$WORK/logs/$name.log" 2>&1 &
    PIDS+=("$!")
}

# wait_for <what> <seconds> <command...>
wait_for() {
    local what="$1" tries=$(($2 * 10)); shift 2
    while ! "$@" >/dev/null 2>&1; do
        ((tries-- > 0)) || { tail -n 20 "$WORK"/logs/*.log >&2; die "timed out waiting for $what"; }
        sleep 0.1
    done
}

ok() { printf '  \033[1;32mok\033[0m    %s\n' "$*"; }
bad() { printf '  \033[1;31mFAIL\033[0m  %s\n' "$*" >&2; FAILED=1; }

# check <what> <command...>
check() {
    local what="$1"; shift
    if "$@" >/dev/null; then ok "$what"; else bad "$what"; fi
}

pixel() { in_session grim -t ppm -g "$1 1x1" - | tail -c 3 | od -An -tx1 | tr -d ' \n'; }

# expect_pixel <what> <x,y> <rrggbb>: poll, because reloads are asynchronous.
expect_pixel() {
    local got=""
    for _ in {1..50}; do
        got="$(pixel "$2")"
        [[ "$got" == "$3" ]] && { ok "$1 is #$3"; return; }
        sleep 0.1
    done
    bad "$1 at $2: expected #$3, got #$got"
}

# expect_theme <a|b> <screenshot-name>
expect_theme() {
    local wall base border
    case "$1" in
        a) wall=204060 base=101820 border=33cc66 ;;
        b) wall=a06020 base=f0e0d0 border=cc2288 ;;
    esac
    expect_pixel "theme $1: wallpaper" "$WALL_AT" "$wall"
    expect_pixel "theme $1: waybar background" "$BAR_AT" "$base"
    expect_pixel "theme $1: kitty background" "$KITTY_AT" "$base"
    expect_pixel "theme $1: focused window border" "$BORDER_AT" "$border"
    [[ -z "$SHOTS" ]] || in_session grim "$SHOTS/$2.png"
}

apply_theme() {
    local report
    report="$(in_session "$BIN" apply --theme "$THEMES/$1" --json)" || { bad "apply $1 failed"; return; }
    check "apply $1: --json is one report with no rejected reload" \
        jq -se 'length == 1 and all(.. | strings; . != "RELOAD_FAILED")' <<<"$report"
}

active_theme() { in_session "$BIN" list --json | jq -r '.[] | select(.active) | .slug'; }

expect_active() {
    local got
    got="$(active_theme)"
    check "yaswitch list marks $1 active (got '${got:-none}')" test "$got" = "$1"
}

window_exists() { in_session swaymsg -t get_tree | jq -e '.. | objects | select(.app_id? == "kitty")'; }

log "creating synthetic configs in $WORK"
write_theme "$THEMES/a" "A" \
    "#101820" "#182430" "#203040" "#405060" "#8090a0" "#d0d8e0" "#e0e8f0" "#ffffff" \
    "#e05050" "#e09050" "#e0d050" "#50e050" "#50d0d0" "#33cc66" "#c050e0" "#905030"
write_theme "$THEMES/b" "B" \
    "#f0e0d0" "#e0d0c0" "#d0c0b0" "#a09080" "#605040" "#302010" "#201008" "#000000" \
    "#b01010" "#b06010" "#a09010" "#109010" "#109090" "#cc2288" "#8010b0" "#603010"
make_wallpaper "$THEMES/a/wallpaper.png" "32,64,96"
make_wallpaper "$THEMES/b/wallpaper.png" "160,96,32"

cat >"$CONF/sway/config" <<'EOF'
output HEADLESS-1 resolution 1280x720 position 0 0
output * bg #000000 solid_color
default_border pixel 8
gaps outer 60
EOF
cat >"$CONF/kitty/kitty.conf" <<'EOF'
background #000000
update_check_interval 0
EOF
cat >"$CONF/waybar/config" <<'EOF'
{"layer": "top", "position": "top", "height": 40, "modules-left": ["sway/workspaces"]}
EOF
cat >"$CONF/waybar/style.css" <<'EOF'
window#waybar { background-color: #000000; }
EOF
# No service directories: nothing can be D-Bus activated and outlive the test.
cat >"$WORK/bus.conf" <<EOF
<busconfig>
  <type>session</type>
  <listen>unix:path=$WORK/run/bus</listen>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF

log "starting headless sway, waybar and kitty"
start dbus dbus-daemon --config-file="$WORK/bus.conf" --nofork
wait_for "the D-Bus socket" 5 test -S "$WORK/run/bus"
start sway sway -c "$CONF/sway/config"
wait_for "sway" 10 in_session swaymsg -t get_version

display=("$WORK"/run/wayland-*[0-9])
SESSION+=(WAYLAND_DISPLAY="$(basename "${display[0]}")")

start waybar waybar
WAYBAR_PID="${PIDS[-1]}"
start kitty kitty sleep 600
KITTY_PID="${PIDS[-1]}"
wait_for "the kitty window" 20 window_exists

read -r X Y W H < <(in_session swaymsg -t get_tree |
    jq -r '[.. | objects | select(.app_id? == "kitty")][0].rect | "\(.x) \(.y) \(.width) \(.height)"')
WALL_AT="20,400"
BAR_AT="900,20"
KITTY_AT="$((X + W / 2)),$((Y + H / 2))"
BORDER_AT="$((X + 3)),$((Y + H / 2))"

log "before: both apps show their own colours"
expect_pixel "waybar background" "$BAR_AT" 000000
expect_pixel "kitty background" "$KITTY_AT" 000000

log "bootstrap"
check "bootstrap succeeds" in_session "$BIN" bootstrap
check "sway config still parses" in_session sway -C -c "$CONF/sway/config"

log "apply theme a"
apply_theme a
expect_theme a 1-apply-a

log "apply theme b"
apply_theme b
expect_theme b 2-apply-b
expect_active b

log "cycle twice: b -> a -> b"
check "cycle succeeds" in_session "$BIN" cycle
expect_theme a 3-cycle-a
check "cycle succeeds" in_session "$BIN" cycle
expect_theme b 4-cycle-b

log "cycle continues from an applied theme: a -> b"
apply_theme a
check "cycle succeeds" in_session "$BIN" cycle
expect_theme b 5-apply-a-then-cycle

log "generated shortcut"
check "install-shortcut succeeds" in_session "$BIN" install-shortcut
SHORTCUT="$CONF/yaswitch/shortcuts/sway-cycle.conf"
check "it binds a key" grep -q '^bindsym ' "$SHORTCUT"
printf 'include %s\n' "$SHORTCUT" >>"$CONF/sway/config"
check "sway -C accepts the include on its own" in_session sway -C -c "$SHORTCUT"
check "sway -C accepts the config that includes it" in_session sway -C -c "$CONF/sway/config"

press() { in_session wtype "$@"; }

# The overlay dims the wallpaper, and takes the keyboard before its first frame.
overlay_is_open() { [[ "$(pixel "$WALL_AT")" != "$1" ]]; }

if command -v quickshell >/dev/null && command -v wtype >/dev/null; then
    log "Super+Shift+T, Right, Enter: a -> b"
    check "install-themes succeeds" in_session "$BIN" install-themes
    check "sway loads the shortcut" in_session swaymsg reload
    # Headless sway has no keyboard, and clients miss keys sent as one appears.
    start keyboard wtype -s 600000
    apply_theme a
    expect_theme a 6-before-picker

    press -M logo -M shift -k t -m shift -m logo
    wait_for "the picker" 30 overlay_is_open 204060
    sleep 0.5
    [[ -z "$SHOTS" ]] || in_session grim "$SHOTS/7-picker.png"
    press -k Right
    press -k Return
    expect_theme b 8-picked-b
    expect_active b

    # From the first theme instead of the active one, Left would wrap to the last.
    log "it opens on the active theme: Super+Shift+T, Left, Enter: b -> a"
    press -M logo -M shift -k t -m shift -m logo
    wait_for "the picker" 30 overlay_is_open a06020
    press -k Left
    press -k Return
    expect_theme a 9-picked-a
    expect_active a
else
    log "skipping the picker: it needs quickshell and wtype"
fi

log "nothing was restarted"
check "waybar still runs as PID $WAYBAR_PID" test "$(cat "/proc/$WAYBAR_PID/comm" 2>/dev/null)" = waybar
check "kitty still runs as PID $KITTY_PID" test "$(cat "/proc/$KITTY_PID/comm" 2>/dev/null)" = kitty

[[ "$FAILED" == 0 ]] || die "the desktop test failed"
log "all checks passed in ${SECONDS}s"
