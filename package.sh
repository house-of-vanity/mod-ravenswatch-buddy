#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
target=x86_64-unknown-linux-musl
if [[ $(uname -s) == Darwin && -z ${CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER:-} ]]; then
    host=$(rustc -vV | sed -n 's/^host: //p')
    linker="$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld"
    if [[ -x "$linker" ]]; then
        export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER="$linker"
    fi
fi
cargo build --locked --release --target "$target"
python3 - <<'PY'
from pathlib import Path
import tarfile
with tarfile.open('target/ravenswatch-buddy-linux-x86_64.tar.gz', 'w:gz') as archive:
    archive.add('target/x86_64-unknown-linux-musl/release/ravenswatch-buddy', arcname='ravenswatch-buddy')
    archive.add('data/germania-one/OFL.txt', arcname='licenses/GermaniaOne-OFL.txt')
    for path in ['README.md', 'launch.sh']:
        archive.add(path)
    for path in sorted(Path('mod/RavenswatchOverlay').iterdir()):
        if path.suffix in {'.lua', '.toml'} and not path.name.startswith('.'):
            archive.add(path)
PY
