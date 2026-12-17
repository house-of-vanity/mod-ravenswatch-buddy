#!/bin/sh
set -eu
cd -- "$(dirname -- "$0")"
exec python3 -IB buddy_setup.py --uninstall "$@"
