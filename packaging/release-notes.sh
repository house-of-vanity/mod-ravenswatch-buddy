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

- **SteamOS / Linux x86-64** — Open \`ravenswatch-buddy-$version-linux-x86_64.desktop\` in Desktop Mode. Exit Steam if prompted and reopen it after setup. Follow the [Steam setup instructions](https://github.com/pegasd/mod-ravenswatch-buddy/blob/v$version/README.md#install-on-steamos) to enable the overlay and automatic recording.
- **Mac with Apple silicon** — Open \`ravenswatch-buddy-$version-macos-arm64.dmg\` and drag **Ravenswatch Buddy** into **Applications**. The viewer is ad-hoc signed and has not been notarized.
- **Windows x64 installer** — Run \`ravenswatch-buddy-setup-$version-windows-x86_64.exe\` and select Desktop Buddy, the overlay or both. Follow the [Windows setup instructions](https://github.com/pegasd/mod-ravenswatch-buddy/blob/v$version/README.md#windows-setup) to select the game folder and play through **Ravenswatch with Buddy**.

Windows support is experimental. Windows Setup is unsigned. Compare the SHA-256 hash of your download with its entry in \`SHA256SUMS\`.

Save backups are opt-in. [Restoring a save on Linux](https://github.com/pegasd/mod-ravenswatch-buddy/blob/v$version/README.md#save-and-restore) replaces the whole profile, including permanent progression. Buddy keeps a recovery copy.
EOF
