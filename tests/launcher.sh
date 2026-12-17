#!/usr/bin/env bash
# Run from a staged Linux bundle with an X11 display.
set -euo pipefail
: "${DISPLAY:?An X11 display is required}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
unset RW_BUDDY_STATE RW_BUDDY_GAME_DIR STEAM_COMPAT_INSTALL_PATH
export HOME="$tmp/home" XDG_STATE_HOME="$tmp"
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
grep -q 'Buddy screenshots disabled:' "$tmp/ravenswatch-overlay/launch.log"
[[ ! -e "$RW_BUDDY_SCREENSHOTS" ]]
run=("$tmp"/ravenswatch-overlay/recordings/*.jsonl.zst)
./ravenswatch-buddy replay "${run[0]}" --instant > "$tmp/replay"
grep -q '"offer_count":2' "$tmp/replay"
grep -q '"status":"inactive"' "$tmp/replay"
echo 'Launcher and recording passed'

# Run the remote shell commands locally with a disposable host and separate viewer cache.
mkdir -p "$tmp/bin" "$game/DarkTalesResources/_Cooking/Jd"
printf '%s\n' '{"Jd/sample":"Ui/Heroes/Ability_Dash.png.Texture.dxt"}' > "$game/asset_map.json"
printf 'sample' > "$game/DarkTalesResources/_Cooking/Jd/sample"
cat > "$tmp/bin/ssh" <<'SH'
#!/bin/sh
while [ "$#" -gt 2 ]; do shift; done
[ "$1" = test-host ] || exit 1
export XDG_STATE_HOME="$REMOTE_STATE"
exec /bin/sh -c "$2"
SH
chmod +x "$tmp/bin/ssh"
PATH="$tmp/bin:$PATH" REMOTE_STATE="$tmp" XDG_STATE_HOME="$tmp/client" \
    ./ravenswatch-buddy desktop --source ssh://test-host --check > "$tmp/index"
cache="$tmp/client/ravenswatch-overlay/remote/test-host"
cmp "${run[0]}" "$cache/recordings/${run[0]##*/}"
cmp "$game/DarkTalesResources/_Cooking/Jd/sample" "$cache/.art/DarkTalesResources/_Cooking/Jd/sample"
echo 'Remote recording and artwork lookup passed'
