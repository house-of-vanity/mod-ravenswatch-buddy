#!/usr/bin/env bash
# Run from a staged Linux bundle with an X11 display.
set -euo pipefail
: "${DISPLAY:?An X11 display is required}"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/state" "$tmp/ravenswatch-overlay/launch.log" "$tmp"/ravenswatch-overlay/recordings/*.jsonl; rmdir "$tmp/ravenswatch-overlay/recordings" "$tmp/ravenswatch-overlay" "$tmp"' EXIT
export RW_BUDDY_STATE="$tmp/state" RW_BUDDY_RECORD=1 XDG_STATE_HOME="$tmp"
export STEAM_GAME_DISPLAY_0=:1 RW_BUDDY_DISPLAY="$DISPLAY"
python3 - <<'PY'
import json, os, time
with open('tests/piper.json') as f:
    data = json.load(f)['data']
with open(os.environ['RW_BUDDY_STATE'], 'w') as f:
    print('s\toverlay.rows\t' + json.dumps([data]), file=f)
    print('s\toverlay.meta\t' + json.dumps(dict(heartbeat=int(time.time()))), file=f)
PY
./launch.sh bash -ec '
    [[ $WINEDLLOVERRIDES == winhttp=n,b* ]]
    sleep 1
    xwininfo -name "Ravenswatch Buddy" | grep "Map State: IsViewable"
    xprop -name "Ravenswatch Buddy" GAMESCOPE_EXTERNAL_OVERLAY | grep "= 1"
    : > "$RW_BUDDY_STATE"
    sleep 1
    xwininfo -name "Ravenswatch Buddy" | grep "Map State: IsUnMapped"
'
run=("$tmp"/ravenswatch-overlay/recordings/*.jsonl)
grep -q '"offer_count":2' "${run[0]}"
grep -q '"status":"inactive"' "${run[0]}"
./ravenswatch-buddy replay "${run[0]}" --instant | cmp - "${run[0]}"
echo 'Launcher and recording passed'
