#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ ${1:-} == --macos ]]; then
    cargo build --locked --release --features desktop
    app="target/Ravenswatch Buddy.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp target/release/ravenswatch-buddy "$app/Contents/MacOS/"
    icons=target/AppIcon.iconset
    mkdir -p "$icons"
    for size in 16 32 128 256 512; do
        sips -z "$size" "$size" data/app-icon-macos.png --out "$icons/icon_${size}x${size}.png" >/dev/null
        pixels=$((size * 2))
        sips -z "$pixels" "$pixels" data/app-icon-macos.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$icons" -o "$app/Contents/Resources/AppIcon.icns"
    cp data/germania-one/OFL.txt "$app/Contents/Resources/GermaniaOne-OFL.txt"
    python3 - "$app" <<'PY'
from pathlib import Path
import plistlib
import sys
info = dict(
    CFBundleExecutable="ravenswatch-buddy",
    CFBundleIdentifier="local.ravenswatch.buddy",
    CFBundleName="Ravenswatch Buddy",
    CFBundleIconFile="AppIcon.icns",
    CFBundlePackageType="APPL",
    NSHighResolutionCapable=True,
    NSBluetoothAlwaysUsageDescription="Buddy uses connected game controllers for navigation.",
)
(Path(sys.argv[1]) / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
PY
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    exit
fi
target=x86_64-unknown-linux-gnu
cargo build --locked --release --features desktop --target "$target"
python3 - "$target" <<'PY'
from pathlib import Path
import sys
import tarfile
with tarfile.open('target/ravenswatch-buddy-linux-x86_64.tar.gz', 'w:gz') as archive:
    archive.add(f'target/{sys.argv[1]}/release/ravenswatch-buddy', arcname='ravenswatch-buddy')
    archive.add('data/germania-one/OFL.txt', arcname='licenses/GermaniaOne-OFL.txt')
    for path in ['README.md', 'launch.sh']:
        archive.add(path)
    for path in sorted(Path('mod/RavenswatchOverlay').iterdir()):
        if path.suffix == '.lua' or path.name in {'manifest.toml', 'config_schema.toml'}:
            archive.add(path)
PY
