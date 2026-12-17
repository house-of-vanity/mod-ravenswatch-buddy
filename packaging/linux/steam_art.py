"""Read Steam's shortcut IDs. All shortcut writes go through SteamOS."""
from pathlib import Path
import shutil
import struct
import subprocess
import time

NAME = "Ravenswatch Buddy"
ART = {"portrait.jpg": "p.jpg", "landscape.jpg": ".jpg", "hero.jpg": "_hero.jpg",
       "icon.png": "_icon.png"}


def shortcuts(file):
    if not file.exists():
        return []
    data = file.read_bytes()
    pos = 0

    def string():
        nonlocal pos
        end = data.index(b"\0", pos)
        result = data[pos:end].decode(errors="replace")
        pos = end + 1
        return result

    def table(depth):
        nonlocal pos
        if depth > 8:
            raise ValueError("Invalid shortcut nesting")
        fields = {}
        while pos < len(data):
            kind = data[pos]
            pos += 1
            if kind == 8:
                return fields
            key = string().lower()
            if kind == 0:
                value = table(depth + 1)
            elif kind == 1:
                value = string()
            elif kind == 2:
                value, = struct.unpack_from("<I", data, pos)
                pos += 4
            else:
                raise ValueError("Unsupported Steam shortcut field")
            fields[key] = value
        if depth == 0:
            return fields
        raise ValueError("Incomplete Steam shortcut file")

    try:
        entries = table(0)["shortcuts"].values()
        if not all(isinstance(e, dict) and isinstance(e.get("appid"), int)
                   and isinstance(e.get("exe"), str) for e in entries):
            raise ValueError("Incomplete Steam shortcut entry")
        return entries
    except (ValueError, KeyError, AttributeError, struct.error) as error:
        raise ValueError("Cannot read Steam shortcuts. Retry after Steam finishes saving.") from error


def accounts():
    home = Path.home()
    for base in (home / ".local/share/Steam", home / ".steam/steam", home / ".steam/root"):
        users = base / "userdata"
        if users.is_dir():
            return sorted(p / "config" for p in users.iterdir()
                          if p.name.isdigit() and p.name != "0" and (p / "config").is_dir())
    return []


def find_id(config, app, desktop):
    for entry in shortcuts(config / "shortcuts.vdf"):
        exe = entry.get("exe", "").strip('"')
        if exe in {str(app / "viewer.sh"), str(app / "ravenswatch-buddy"), str(desktop)}:
            return entry["appid"]
        if entry.get("appname") == NAME:
            raise ValueError(f"A different {NAME} shortcut exists. Check its target in Steam.")
    return None


def sync(config, app, desktop, remove=False):
    appid = find_id(config, app, desktop)
    if not appid:
        return False
    grid = config / "grid"
    if not remove:
        grid.mkdir(exist_ok=True)
    for source, suffix in ART.items():
        dest = grid / f"{appid}{suffix}"
        src = app / "artwork" / source
        if remove:
            if dest.is_file() and src.exists() and dest.read_bytes() == src.read_bytes():
                dest.unlink()
        elif not any(dest.with_suffix(ext).exists() for ext in (".png", ".jpg", ".jpeg", ".webp")):
            # Do not replace custom artwork.
            shutil.copyfile(src, dest)
    return True


def register(config, app, desktop, pending, artwork):
    def ready():
        if artwork:
            return sync(config, app, desktop)
        return bool(find_id(config, app, desktop))

    if ready():
        pending.unlink(missing_ok=True)
        return "Found the Steam shortcut."
    helper = shutil.which("steamos-add-to-steam") or shutil.which("holo-add-to-steam")
    if not helper:
        return f"Add {app / 'viewer.sh'} as a non-Steam game in Steam."
    if not pending.exists():
        subprocess.run([helper, str(desktop)], check=True, timeout=30)
        pending.write_text("Steam shortcut requested\n")
    for _ in range(12):
        time.sleep(0.25)
        if ready():
            pending.unlink(missing_ok=True)
            return "Steam shortcut confirmed."
    return ("Steam shortcut requested. Check Library > Non-Steam. "
            "If missing, right-click the installed desktop entry and choose Add to Steam.")
