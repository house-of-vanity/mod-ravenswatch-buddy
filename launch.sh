#!/bin/sh
# Steam runs this as a wrapper around its normal Proton command.
set -eu
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ "$#" -eq 0 ]; then
    echo "Usage: $0 GAME_COMMAND [ARG ...]" >&2
    exit 2
fi

binary=${RW_BUDDY_BIN:-"$project_dir/ravenswatch-buddy"}
start_overlay() {
    if [ -x "$binary" ]; then
        set -- "$binary" overlay
        if [ -n "${RW_BUDDY_STATE:-}" ]; then
            set -- "$@" --state "$RW_BUDDY_STATE"
        fi
    else
        set -- python3 "$project_dir/overlay.py"
    fi
    if [ -n "${STEAM_GAME_DISPLAY_0:-}" ] || [ "${XDG_SESSION_DESKTOP:-}" = gamescope ] || [ "${XDG_CURRENT_DESKTOP:-}" = gamescope ]; then
        # The external overlay belongs on Steam's Xwayland display.
        export RW_BUDDY_INPUT_DISPLAY="${DISPLAY:-}"
        export DISPLAY="${RW_BUDDY_DISPLAY:-:0}"
        set -- "$@" --gamescope
    fi
    printf 'Starting Ravenswatch HUD on DISPLAY=%s\n' "${DISPLAY:-unset}"
    unset LD_PRELOAD
    exec "$@"
}

log_dir="${XDG_STATE_HOME:-$HOME/.local/state}/ravenswatch-overlay"
if mkdir -p "$log_dir" && : > "$log_dir/launch.log"; then
    start_overlay >> "$log_dir/launch.log" 2>&1 &
else
    start_overlay &
fi
overlay_pid=$!
recorder_pid=
cleanup() {
    kill "$overlay_pid" 2>/dev/null || true
    if [ -n "$recorder_pid" ]; then
        kill "$recorder_pid" 2>/dev/null || true
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
if [ "${RW_BUDDY_RECORD:-0}" = 1 ] && [ -x "$binary" ] && mkdir -p "$log_dir/recordings"; then
    (
        unset LD_PRELOAD
        umask 077
        set -- record "$log_dir/recordings/$(date +%Y%m%d-%H%M%S)-$$.jsonl"
        if [ -n "${RW_BUDDY_STATE:-}" ]; then
            set -- "$@" --state "$RW_BUDDY_STATE"
        fi
        exec "$binary" "$@"
    ) >> "$log_dir/launch.log" 2>&1 &
    recorder_pid=$!
fi
WINEDLLOVERRIDES="winhttp=n,b${WINEDLLOVERRIDES:+;$WINEDLLOVERRIDES}" "$@"
