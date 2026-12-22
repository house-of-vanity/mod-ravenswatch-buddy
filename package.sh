#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
version=$(cargo pkgid --locked | sed 's/.*[#@]//')
grep -Fxq "version = \"$version\"" mod/RavenswatchOverlay/manifest.toml || {
    echo 'Cargo and RSMM versions differ' >&2
    exit 1
}
if [[ -n ${GITHUB_REF_NAME:-} && ${GITHUB_REF_TYPE:-} == tag && $GITHUB_REF_NAME != "v$version" ]]; then
    echo 'Tag and package versions differ' >&2
    exit 1
fi

portable=
if [[ ${1:-} == --macos ]]; then
    target=$(rustc -vV | sed -n 's/^host: //p')
    [[ $target == *-apple-darwin ]] || { echo 'Build the macOS app on macOS' >&2; exit 1; }
    cargo build --locked --release --features desktop
    stage=$(mktemp -d target/macos.XXXXXXXX)
    trap 'rm -rf "$stage"' EXIT
    app="$stage/Ravenswatch Buddy.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp target/release/ravenswatch-buddy "$app/Contents/MacOS/"
    icons="$stage/AppIcon.iconset"
    mkdir -p "$icons"
    for size in 16 32 128 256 512; do
        sips -z "$size" "$size" data/app-icon-macos.png --out "$icons/icon_${size}x${size}.png" >/dev/null
        pixels=$((size * 2))
        sips -z "$pixels" "$pixels" data/app-icon-macos.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$icons" -o "$app/Contents/Resources/AppIcon.icns"
    cp data/germania-one/OFL.txt "$app/Contents/Resources/GermaniaOne-OFL.txt"
    python3 packaging/notices.py "$target" "$app/Contents/Resources/ThirdPartyNotices.txt"
    python3 - "$app" "$version" <<'PY'
from pathlib import Path
import plistlib
import sys
info = dict(
    CFBundleExecutable="ravenswatch-buddy",
    CFBundleIdentifier="local.ravenswatch.buddy",
    CFBundleName="Ravenswatch Buddy",
    CFBundleShortVersionString=sys.argv[2],
    CFBundleVersion=sys.argv[2],
    CFBundleIconFile="AppIcon.icns",
    CFBundlePackageType="APPL",
    NSHighResolutionCapable=True,
    NSBluetoothAlwaysUsageDescription="Buddy uses connected game controllers for navigation.",
)
(Path(sys.argv[1]) / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
PY
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    archive="ravenswatch-buddy-$version-macos-$(uname -m).dmg"
    python3 -m venv target/dmg-env
    target/dmg-env/bin/python -m pip --disable-pip-version-check install -q \
        --only-binary=:all: --require-hashes -r packaging/dmg-requirements.txt
    swift packaging/forest.swift "$stage"
    target/dmg-env/bin/dmgbuild -s packaging/dmg.py -D "app=$PWD/$app" \
        "Ravenswatch Buddy" "$stage/$archive"
    mv "$stage/$archive" "target/$archive"
    rsync -a --delete "$app/" "target/Ravenswatch Buddy.app/"
elif [[ ${1:-} == --windows ]]; then
    target=x86_64-pc-windows-msvc
    [[ $(rustc -vV | sed -n 's/^host: //p') == "$target" ]] || {
        echo 'Build Windows Setup with x64 MSVC Rust on Windows' >&2
        exit 1
    }
    binaries="${CARGO_TARGET_DIR:-target}/$target/release"
    # Preserve console I/O for scripts and the recorder. Launch the viewer as a GUI.
    cargo build --locked --release --features windows-gui --target "$target"
    cp "$binaries/ravenswatch-buddy.exe" "$binaries/BuddyViewer.exe"
    cargo build --locked --release --features desktop --target "$target"
    python -X utf8 packaging/notices.py "$target" target/ThirdPartyNotices.txt
    python -X utf8 packaging/mod.py --standard
    archive="ravenswatch-buddy-setup-$version-windows-x86_64.exe"
    portable="ravenswatch-buddy-desktop-$version-windows-x86_64.zip"
    pwsh -NoProfile -File packaging/windows/build-setup.ps1 "$version" "$binaries" "${archive%.exe}"
    python -X utf8 packaging/windows/portable.py "$binaries/BuddyViewer.exe" "target/$portable"
elif [[ $# == 0 ]]; then
    target=x86_64-unknown-linux-gnu
    cargo build --locked --release --features desktop --target "$target"
    python3 packaging/notices.py "$target" target/ThirdPartyNotices.txt
    python3 packaging/mod.py
    archive="ravenswatch-buddy-$version-linux-x86_64.tar.gz"
    python3 - "$target" "$archive" <<'PY'
from pathlib import Path
import sys
import tarfile

def public(info):
    info.uid = info.gid = 0
    info.uname = info.gname = "root"
    return info

with tarfile.open(f'target/{sys.argv[2]}', 'w:gz') as archive:
    archive.add(f'target/{sys.argv[1]}/release/ravenswatch-buddy', arcname='ravenswatch-buddy', filter=public)
    archive.add('target/ThirdPartyNotices.txt', arcname='licenses/ThirdPartyNotices.txt', filter=public)
    archive.add('data/germania-one/OFL.txt', arcname='licenses/GermaniaOne-OFL.txt', filter=public)
    for path in ['README.md', 'CHANGELOG.md', 'launch.sh']:
        archive.add(path, filter=public)
    archive.add('src/steam.sh', arcname='steam.sh', filter=public)
    archive.add('data/app-icon.png', arcname='artwork/icon.png', filter=public)
    linux = Path('packaging/linux')
    for path in sorted(linux.rglob('*')):
        if path.is_file() and path.suffix in {'.desktop', '.py', '.sh', '.jpg'}:
            archive.add(path, arcname=str(path.relative_to(linux)), filter=public)
    archive.add('target/RavenswatchOverlay.zip', arcname='RavenswatchOverlay.zip', filter=public)
PY
else
    echo "Usage: $0 [--macos|--windows]" >&2
    exit 2
fi
cd target
for file in "$archive" ${portable:+"$portable"}; do
    if [[ $file == *.dmg ]]; then
        shasum -a 256 "$file" > "$file.sha256"
    else
        # Git Bash marks binary files with '*'. Match the Linux release verifier.
        sha256sum "$file" | sed 's/ [*]/  /' > "$file.sha256"
    fi
    echo "Built target/$file"
done
