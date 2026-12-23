#!/usr/bin/env bash
# Render the same notes for CI previews and published releases.
set -euo pipefail
version=${1:?expected a version without v}
awk -v heading="[$version]" '
    /^## / { if (found) exit; found = ($2 == heading); next }
    /^\[[^]]+\]: / { exit }
    found && (started || NF) { print; started = 1 }
    END {
        if (!started) {
            print "Missing or empty changelog entry for " heading > "/dev/stderr"
            exit 1
        }
    }
' CHANGELOG.md

cat <<EOF

### Installation

- **SteamOS / Linux x86-64** — Extract \`ravenswatch-buddy-$version-linux-x86_64.tar.gz\`. In Desktop Mode, open \`Install Ravenswatch Buddy.desktop\` and select the viewer, overlay or both. Follow the [Steam setup instructions](https://github.com/pegasd/mod-ravenswatch-buddy/blob/v$version/README.md#install-on-steamos) to enable the overlay and automatic recording.
- **Mac with Apple silicon** — Open \`ravenswatch-buddy-$version-macos-arm64.dmg\` and drag **Ravenswatch Buddy** into **Applications**. The viewer is ad-hoc signed and has not been notarized.
- **Windows x64 installer** — Run \`ravenswatch-buddy-setup-$version-windows-x86_64.exe\` and select Desktop Buddy, the overlay or both. Follow the [Windows setup instructions](https://github.com/pegasd/mod-ravenswatch-buddy/blob/v$version/README.md#windows-setup) to select the game folder and play through **Ravenswatch with Buddy**.
- **Windows x64 portable** — Extract \`ravenswatch-buddy-desktop-$version-windows-x86_64.zip\` to a writable folder and run \`ravenswatch-buddy.exe\`. Keep the whole folder together. This edition is for browsing runs and saves only.

Windows support is experimental. Both Windows downloads are unsigned. Compare the SHA-256 hash of your download with its entry in \`SHA256SUMS\`.

Save backups are opt-in. [Restoring a save on Linux](https://github.com/pegasd/mod-ravenswatch-buddy/blob/v$version/README.md#save-and-restore) replaces the whole profile, including permanent progression. Buddy keeps a recovery copy.
EOF
