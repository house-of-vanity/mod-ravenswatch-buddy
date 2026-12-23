#!/bin/sh
# Steam runs this as a wrapper around its normal Proton command.
set -eu
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ "$#" -eq 0 ]; then
    echo "Usage: $0 GAME_COMMAND [ARG ...]" >&2
    exit 2
fi

binary=${RW_BUDDY_BIN:-"$project_dir/ravenswatch-buddy"}
start_bridge() {
    set -- "$binary" bridge
    if [ -n "${RW_BUDDY_STATE:-}" ]; then
        set -- "$@" --state "$RW_BUDDY_STATE"
    fi
    if [ -n "${STEAM_GAME_DISPLAY_0:-}" ] || [ "${XDG_SESSION_DESKTOP:-}" = gamescope ] || [ "${XDG_CURRENT_DESKTOP:-}" = gamescope ]; then
        # The external overlay belongs on Steam's Xwayland display.
        export RW_BUDDY_INPUT_DISPLAY="${DISPLAY:-}"
        export DISPLAY="${RW_BUDDY_DISPLAY:-:0}"
        set -- "$@" --gamescope
    fi
    printf 'Starting Buddy Bridge on DISPLAY=%s\n' "${DISPLAY:-unset}"
    unset LD_PRELOAD
    exec "$@"
}

case "${XDG_STATE_HOME:-}" in
    /*) state=$XDG_STATE_HOME ;;
    *) state="$HOME/.local/state" ;;
esac
case "${RW_BUDDY_HOME:-}" in
    /*) log_dir="$RW_BUDDY_HOME/logs" ;;
    *) log_dir="$state/ravenswatch-buddy/logs" ;;
esac
log=/dev/null
if mkdir -p "$log_dir" && : > "$log_dir/launch.log"; then
    log="$log_dir/launch.log"
fi
start_bridge >> "$log" 2>&1 &
bridge_pid=$!
cleanup() {
    kill "$bridge_pid" 2>/dev/null || true
    wait "$bridge_pid" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
WINEDLLOVERRIDES="winhttp=n,b${WINEDLLOVERRIDES:+;$WINEDLLOVERRIDES}" "$@"
