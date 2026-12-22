#!/usr/bin/env bash
# Run against a native archive with no game, mod installation or existing library.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
tmp=$(mktemp -d)
mounted=
cleanup() {
    if [[ -n $mounted ]]; then diskutil eject "$mounted" >/dev/null || return 1; fi
    rm -rf "$tmp"
}
trap cleanup EXIT
export HOME="$tmp/home" XDG_STATE_HOME="$tmp/state" RW_BUDDY_HOME="$tmp/buddy"
mkdir -p "$HOME" "$tmp/library/recordings" "$tmp/install"
version=$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)
case $(uname -s) in
    MINGW*)
        # test-setup.ps1 owns the installation and always uninstalls it.
        install=$(cygpath -u "${1:?run tests/test-setup.ps1 on Windows}")
        bin="$install/ravenswatch-buddy.exe"
        notices="$install/licenses"
        ;;
    Darwin)
        archive="ravenswatch-buddy-$version-macos-$(uname -m).dmg"
        (cd target && shasum -a 256 -c "$archive.sha256")
        hdiutil verify "target/$archive" >/dev/null
        volume="$tmp/volume"
        mkdir "$volume"
        if diskutil image attach --help >/dev/null 2>&1; then
            diskutil image attach --nobrowse --readOnly --mountPoint "$volume" "target/$archive" >/dev/null
        else
            hdiutil attach -nobrowse -readonly -mountpoint "$volume" "target/$archive" >/dev/null
        fi
        mounted=$volume
        [[ $(readlink "$volume/Applications") == /Applications ]]
        [[ -s "$volume/.background.tiff" ]]
        cmp "$volume/.VolumeIcon.icns" "$volume/Ravenswatch Buddy.app/Contents/Resources/AppIcon.icns"
        target/dmg-env/bin/python - "$volume/.DS_Store" <<'PY'
from ds_store import DSStore
import sys

with DSStore.open(sys.argv[1], "r") as store:
    assert store["."]["icvp"]["backgroundImageAlias"]
    assert store["Ravenswatch Buddy.app"]["Iloc"] == (157, 184)
    assert store["Applications"]["Iloc"] == (483, 184)
PY
        app="$tmp/install/Ravenswatch Buddy.app"
        ditto "$volume/Ravenswatch Buddy.app" "$app"
        diskutil eject "$mounted" >/dev/null
        mounted=
        codesign --verify --strict "$app"
        [[ $(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist") == "$version" ]]
        bin="$app/Contents/MacOS/ravenswatch-buddy"
        notices="$app/Contents/Resources"
        [[ $(find "$notices" -name '*.icns' | wc -l) -eq 1 ]]
        ;;
    Linux)
        archive="ravenswatch-buddy-$version-linux-x86_64.tar.gz"
        (cd target && sha256sum -c "$archive.sha256")
        tar -xzf "target/$archive" -C "$tmp/install"
        bin="$tmp/install/ravenswatch-buddy"
        notices="$tmp/install/licenses"
        [[ -x "$tmp/install/launch.sh" ]]
        [[ -x "$tmp/install/Install Ravenswatch Buddy.desktop" ]]
        python3 -B tests/installer.py "$tmp/install" -q
        export RSMM_MODS_DIR="$tmp/profile"
        python3 - "$tmp/install/RavenswatchOverlay.zip" <<'PY'
import os
from pathlib import Path
import sys
import zipfile

root = Path("mod/RavenswatchOverlay")
expected = {str(f.relative_to("mod")) for f in root.glob("*.lua")}
expected.update({"RavenswatchOverlay/manifest.toml", "RavenswatchOverlay/config_schema.toml"})
with zipfile.ZipFile(sys.argv[1]) as mod:
    assert sorted(mod.namelist()) == sorted(expected)
    assert mod.testzip() is None
    if "RSMM_SRC" not in os.environ:
        mod.extractall(os.environ["RSMM_MODS_DIR"])
if "RSMM_SRC" in os.environ:
    sys.path.insert(0, os.environ["RSMM_SRC"])
    from rsmm.cli import json_bridge
    assert Path(json_bridge.MODS_DIR).resolve() == Path(os.environ["RSMM_MODS_DIR"]).resolve()
    sys.exit(json_bridge.main(["install-local-mod", sys.argv[1]]))
PY
        mod="$RSMM_MODS_DIR/RavenswatchOverlay"
        grep -Fxq "version = \"$version\"" "$mod/manifest.toml"
        for f in mod/RavenswatchOverlay/*.lua mod/RavenswatchOverlay/*.toml; do
            cmp "$f" "$mod/${f##*/}"
        done
        [[ ! -e "$mod/.rsmm_state" ]]
        ;;
    *) exit 2 ;;
esac
[[ -s "$notices/GermaniaOne-OFL.txt" && -s "$notices/ThirdPartyNotices.txt" ]]
cd "$tmp"
[[ $("$bin" --version) == "ravenswatch-buddy $version" ]]
printf '%s\n' '{"version":1,"elapsed_ms":0,"snapshot":{"status":"fresh","data":{"hero_name":"Merlin","level":1,"chapter":0}}}' > library/recordings/sample.jsonl
"$bin" desktop --source "$tmp/library" --check | grep -F 'sample Recorded Merlin'
cd "$repo"
bash tests/smoke.sh "$bin"
if [[ $(uname -s) == Linux && -n ${DISPLAY:-} ]]; then
    cd "$tmp/install"
    mkdir tests
    cp "$repo/tests/piper.json" tests/
    bash "$repo/tests/launcher.sh"
fi
