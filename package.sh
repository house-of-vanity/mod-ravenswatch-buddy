#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
target=x86_64-unknown-linux-musl
cargo build --locked --release --target "$target"
python3 - <<'PY'
from pathlib import Path
import tarfile
with tarfile.open('target/ravenswatch-buddy-linux-x86_64.tar.gz', 'w:gz') as archive:
    archive.add('target/x86_64-unknown-linux-musl/release/ravenswatch-buddy', arcname='ravenswatch-buddy')
    for path in ['README.md', 'launch.sh', 'docs/piper.png', 'docs/playtesting.md']:
        archive.add(path)
    for path in sorted(Path('mod/RavenswatchOverlay').iterdir()):
        if path.suffix in {'.lua', '.toml'} and not path.name.startswith('.'):
            archive.add(path)
PY
