#!/bin/sh
# Steam may only persist the new shortcut after the installer has exited.
set -eu
cd -- "$(dirname -- "$0")"
python3 -IB buddy_setup.py --sync-artwork || :
exec ./ravenswatch-buddy
