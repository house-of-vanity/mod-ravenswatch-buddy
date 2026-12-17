# Shared by local capture and remote artwork lookup. Steam writes one VDF key per line.
set -eu
if [ -n "${RW_BUDDY_GAME_DIR:-}" ]; then
    printf '%s\n' "$RW_BUDDY_GAME_DIR"
    exit
fi
if [ -n "${STEAM_COMPAT_INSTALL_PATH:-}" ] && [ -f "$STEAM_COMPAT_INSTALL_PATH/Ravenswatch.exe" ]; then
    printf '%s\n' "$STEAM_COMPAT_INSTALL_PATH"
    exit
fi

libraries() {
    for root in "$HOME/.local/share/Steam" "$HOME/.steam/steam" "$HOME/.steam/root" \
                "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam"; do
        [ -d "$root" ] || continue
        printf '%s\n' "$root"
        for vdf in "$root/steamapps/libraryfolders.vdf" "$root/config/libraryfolders.vdf"; do
            [ -r "$vdf" ] || continue
            awk -F '"' 'tolower($2) ~ /^(path|[0-9]+)$/ && $4 ~ /^\// {print $4}' "$vdf"
        done
    done
}

# Ignore leftover save directories from moved installs. Never guess between live profiles.
libraries | while IFS= read -r library; do
    game="$library/steamapps/common/Ravenswatch"
    [ -f "$game/Ravenswatch.exe" ] || continue
    (CDPATH= cd -P "$game" && pwd -P)
done | sort -u | awk '
    NR == 1 { game = $0 }
    END {
        if (NR == 1) { print game; exit }
        if (NR == 0) print "Ravenswatch installation not found" > "/dev/stderr"
        else print "Multiple Ravenswatch installations. Set RW_BUDDY_GAME_DIR." > "/dev/stderr"
        exit 1
    }'
