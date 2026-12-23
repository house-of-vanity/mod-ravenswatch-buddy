#!/usr/bin/env bash
# Run from a staged Linux bundle with an X11 display.
set -euo pipefail
: "${DISPLAY:?An X11 display is required}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
unset RW_BUDDY_HOME RW_BUDDY_STATE RW_BUDDY_GAME_DIR STEAM_COMPAT_INSTALL_PATH
export HOME="$tmp/home" XDG_STATE_HOME="$tmp" XDG_DATA_HOME="$tmp/data"
export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache"
export RW_BUDDY_SCREENSHOTS="$HOME/.screenshots"
steam="$HOME/.local/share/Steam/steamapps"
library="$tmp/SD Card"
game="$library/steamapps/common/Ravenswatch"
mkdir -p "$steam" "$game/mods/RavenswatchOverlay"
printf '"libraryfolders"\n{\n "1"\n {\n "path" "%s"\n }\n}\n' "$library" > "$steam/libraryfolders.vdf"
touch "$game/Ravenswatch.exe"
export TEST_STATE="$game/mods/RavenswatchOverlay/.rsmm_state"
export STEAM_GAME_DISPLAY_0=:1 RW_BUDDY_DISPLAY="$DISPLAY"
python3 - <<'PY'
import json, os, time
with open('tests/piper.json') as f:
    data = json.load(f)['data']
with open(os.environ['TEST_STATE'], 'w') as f:
    print('s\toverlay.rows\t' + json.dumps([data]), file=f)
    print('s\toverlay.meta\t' + json.dumps(dict(heartbeat=int(time.time()))), file=f)
PY
./launch.sh bash -ec '
    [[ $WINEDLLOVERRIDES == winhttp=n,b* ]]
    sleep 1
    xwininfo -name "Ravenswatch Buddy" | grep "Map State: IsViewable"
    xprop -name "Ravenswatch Buddy" GAMESCOPE_EXTERNAL_OVERLAY | grep "= 1"
    : > "$TEST_STATE"
    sleep 1
    xwininfo -name "Ravenswatch Buddy" | grep "Map State: IsUnMapped"
'
grep -q 'Buddy screenshots disabled:' "$tmp/ravenswatch-buddy/logs/launch.log"
[[ ! -e "$RW_BUDDY_SCREENSHOTS" ]]
run=("$tmp"/data/ravenswatch-buddy/library/recordings/*.jsonl.zst)
./ravenswatch-buddy replay "${run[0]}" --instant > "$tmp/replay"
grep -q '"offer_count":2' "$tmp/replay"
grep -q '"status":"inactive"' "$tmp/replay"
echo 'Launcher and recording passed'

# The viewer scans paired recordings offline. A legacy URL must fail without
# starting even a locally installed SSH client.
peer=$(printf 'a%.0s' {1..64})
cache="$tmp/client/paired/$peer/recordings"
mkdir -p "$tmp/bin" "$cache"
cp "${run[0]}" "$cache/"
cat > "$tmp/bin/ssh" <<'SH'
#!/bin/sh
touch "$RW_BUDDY_HOME/ssh-started"
exit 1
SH
chmod +x "$tmp/bin/ssh"
if PATH="$tmp/bin:$PATH" RW_BUDDY_HOME="$tmp/client" ./ravenswatch-buddy desktop --source ssh://test-host --check; then
    exit 1
fi
[[ ! -e "$tmp/client/ssh-started" ]]
RW_BUDDY_HOME="$tmp/client" ./ravenswatch-buddy desktop --source all:// --check > "$tmp/index"
[[ -s "$tmp/index" ]]
echo 'Paired history and legacy URL rejection passed'

# A Deck display failure must not stop recording or change the game's exit status.
export RW_BUDDY_HOME="$tmp/headless"
export RW_BUDDY_DISPLAY=:23456
python3 - <<'PY'
import json, os, time
with open('tests/piper.json') as f:
    data = json.load(f)['data']
with open(os.environ['TEST_STATE'], 'w') as f:
    print('s\toverlay.rows\t' + json.dumps([data]), file=f)
    print('s\toverlay.meta\t' + json.dumps(dict(heartbeat=int(time.time()))), file=f)
PY
code=0
./launch.sh bash -ec 'sleep 2; exit 23' || code=$?
[[ $code -eq 23 ]]
grep -q 'HUD unavailable, continuing recording' "$RW_BUDDY_HOME/logs/launch.log"
files=("$RW_BUDDY_HOME"/library/recordings/*.jsonl.zst)
[[ ${#files[@]} -eq 1 && -s "${files[0]}" ]]
./ravenswatch-buddy replay "${files[0]}" --instant > "$tmp/headless-replay"
grep -q '"offer_count":2' "$tmp/headless-replay"
echo 'Headless capture and game exit status passed'
