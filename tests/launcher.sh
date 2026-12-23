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

# Run the remote shell commands locally with a disposable host and separate viewer cache.
mkdir -p "$tmp/bin" "$game/DarkTalesResources/_Cooking/Jd"
printf '%s\n' '{"Jd/sample":"Ui/Heroes/Ability_Dash.png.Texture.dxt"}' > "$game/asset_map.json"
python3 - "$game/DarkTalesResources/_Cooking/Jd/sample" <<'PY'
import struct, sys
texture = bytearray(1800)
texture[20:29] = b"oCTexture"
for offset, value in [(137,40),(141,40),(149,5),(153,1600),(157,1600),(1796,0xaabb2222)]:
    struct.pack_into("<I", texture, offset, value)
open(sys.argv[1], "wb").write(texture)
PY
cat > "$tmp/bin/ssh" <<'SH'
#!/bin/sh
while [ "$#" -gt 2 ]; do shift; done
case "$1" in
    test-host) ;;
    second-host) case "$2" in *'stat -c'*) touch "$REMOTE_STATE/refetched"; exit 1 ;; esac ;;
    *) exit 1 ;;
esac
unset RW_BUDDY_HOME
export XDG_STATE_HOME="$REMOTE_STATE"
exec /bin/sh -c "$2"
SH
chmod +x "$tmp/bin/ssh"
PATH="$tmp/bin:$PATH" REMOTE_STATE="$tmp" RW_BUDDY_HOME="$tmp/client" \
    ./ravenswatch-buddy desktop --source ssh://test-host --check > "$tmp/index"
cache="$tmp/client/devices/test-host"
cmp "${run[0]}" "$cache/recordings/${run[0]##*/}"
art="$tmp/client/cache/artwork/DarkTalesResources/_Cooking/Jd"
cmp "$game/DarkTalesResources/_Cooking/Jd/sample" "$art"/*
PATH="$tmp/bin:$PATH" REMOTE_STATE="$tmp" RW_BUDDY_HOME="$tmp/client" \
    ./ravenswatch-buddy desktop --source ssh://second-host --check > "$tmp/index2"
[[ ! -e "$tmp/refetched" ]]
cmp "$tmp/index" "$tmp/index2"
echo 'Remote recording and artwork lookup passed'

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
