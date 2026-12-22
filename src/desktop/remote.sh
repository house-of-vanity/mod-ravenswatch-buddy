# A host may still be running a pre-migration release. Never scan both roots.
case "${RW_BUDDY_HOME:-}" in
  /*) cd "$RW_BUDDY_HOME/library" || exit 1 ;;
  *)
    case "${XDG_DATA_HOME:-}" in /*) data=$XDG_DATA_HOME ;; *) data=$HOME/.local/share ;; esac
    case "${XDG_STATE_HOME:-}" in /*) state=$XDG_STATE_HOME ;; *) state=$HOME/.local/state ;; esac
    base="$data/ravenswatch-buddy"
    if [ -f "$base/.layout-v1" ] || [ ! -d "$state/ravenswatch-overlay" ]; then
        cd "$base/library" || exit 1
    else
        cd "$state/ravenswatch-overlay" || exit 1
    fi ;;
esac
