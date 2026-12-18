"""Per-user Windows setup and launcher for the shared RSMM mod."""
import base64
import configparser
import ctypes
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import winreg

import rsmm_setup as rsmm

ROOT = Path(__file__).resolve().parent
STATE = ROOT / "install.json"
BACKUP = ROOT / "rollback.json"
LOCAL = Path(os.environ["LOCALAPPDATA"])


def steam_game():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as key:
            steam = Path(winreg.QueryValueEx(key, "SteamPath")[0])
    except OSError:
        return ""
    libraries = {steam}
    for path in (steam / "steamapps/libraryfolders.vdf", steam / "config/libraryfolders.vdf"):
        if path.is_file():
            for value in re.findall(r'^\s*"(?:path|\d+)"\s*"([^"]+)"', path.read_text(
                    encoding="utf-8", errors="replace"), re.MULTILINE | re.IGNORECASE):
                libraries.add(Path(value))
    games = {p.resolve() for lib in libraries if lib.is_absolute()
             for p in (lib / "steamapps/common/Ravenswatch",)
             if (p / "Ravenswatch.exe").is_file()}
    return str(games.pop()) if len(games) == 1 else ""


def defaults(app, output):
    state = app / "overlay/install.json"
    previous = json.loads(state.read_text()) if state.exists() else {}
    profiles = rsmm.profiles(Path(os.environ["APPDATA"]))
    config = configparser.ConfigParser(interpolation=None)
    config["paths"] = {
        "game": previous.get("game") or os.getenv("RW_BUDDY_GAME_DIR") or steam_game(),
        "profile": previous.get("profile") or (str(profiles[0]) if len(profiles) == 1 else ""),
    }
    with output.open("w", encoding="utf-16") as f:
        config.write(f, space_around_delimiters=False)


def manager():
    override = os.getenv("RSMM_CLI")
    candidates = [Path(override)] if override else [
        LOCAL / "dev.rsmm.desktop/cli/current/rsmm.exe",
        LOCAL / "Ravenswatch Mod Manager/rsmm.exe",
    ]
    for path in candidates:
        if path.is_absolute() and path.is_file() and path.suffix.lower() == ".exe":
            return path
    raise ValueError("Install and open Ravenswatch Mod Manager once, or set RSMM_CLI to rsmm.exe.")


def game_open(game):
    # Compare paths so an unrelated installation doesn't block this profile.
    shell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    script = ("$game = Get-Process -Name Ravenswatch -ErrorAction SilentlyContinue | "
              "Where-Object { !$_.Path -or $_.Path -eq $env:BUDDY_EXE }; "
              "if ($game) { exit 1 }; exit 0")
    result = subprocess.run([shell, "-NoProfile", "-NonInteractive", "-Command", script],
                            env=dict(os.environ, BUDDY_EXE=str(game / "Ravenswatch.exe")),
                            timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
    return result.returncode != 0


def check_game(cli, game, profile):
    report = json.loads(rsmm.command(cli, game, profile, "doctor", "--game-dir", game,
                                    "--json", "--only", "exe-hash"))
    checks = [r for s in report.get("sections", []) for r in s.get("results", [])]
    if not checks or not report.get("ok") or any(r.get("code") == "patterns.stale" for r in checks):
        raise ValueError("RSMM cannot verify this game build. Update Ravenswatch and RSMM, "
                         "then run Doctor. You can install the viewer on its own.")


def backup(before):
    # Inno may roll back its own files after RSMM has applied the mod.
    saved = {str(path): base64.b64encode(data).decode() if data is not None else None
             for path, data in before.items()}
    BACKUP.write_text(json.dumps(saved))


def rollback():
    for path, data in json.loads(BACKUP.read_text()).items():
        if data is None:
            Path(path).unlink(missing_ok=True)
        else:
            Path(path).write_bytes(base64.b64decode(data))


def setup(game, profile, state, output=None):
    if not game.is_absolute() or not (game / "Ravenswatch.exe").is_file():
        raise ValueError("Select the folder containing Ravenswatch.exe.")
    if not profile.is_absolute() or not profile.is_dir():
        raise ValueError("Select the existing active profile folder from RSMM.")
    game, profile = game.resolve(), profile.resolve()
    if state and (Path(state["game"]) != game or Path(state["profile"]) != profile):
        raise ValueError("Uninstall the existing overlay before changing game or profile.")
    if (game / "mods").is_junction() or (game / "mods").is_symlink():
        raise ValueError("The game's mods folder must not be a link or junction.")
    cli = manager()
    if output:
        check_game(cli, game, profile)
    files = rsmm.apply(ROOT, cli, game, profile, state.get("mod_files", []),
                       remove=not output, is_running=lambda: game_open(game),
                       backup=backup if output else None)
    if output:
        new = dict(game=str(game), profile=str(profile), mod_files=files)
        try:
            (output / "install.json").write_text(json.dumps(new))
        except OSError:
            rollback()
            raise


def launch(game):
    binary = ROOT.parent / "ravenswatch-buddy.exe"
    library = Path(os.getenv("XDG_STATE_HOME") or LOCAL) / "ravenswatch-overlay"
    library.mkdir(parents=True, exist_ok=True)
    with (library / "launch.log").open("w") as log:
        if not game_open(game):
            if (game.parent.parent / "appmanifest_2071280.acf").is_file():
                os.startfile("steam://rungameid/2071280")
            else:
                subprocess.Popen([game / "Ravenswatch.exe"], cwd=game)
        subprocess.run([binary, "overlay", "--game", game, "--record"], check=True,
                       stdout=log, stderr=log, creationflags=subprocess.CREATE_NO_WINDOW)


def main():
    action, *args = sys.argv[1:]
    if action == "defaults":
        defaults(*map(Path, args[:2]))
        return
    if action == "rollback":
        rollback()
        return
    path = Path(args[2]) / "overlay/install.json" if action == "install" else STATE
    state = json.loads(path.read_text()) if path.exists() else {}
    if action == "launch":
        launch(Path(state["game"]))
    elif action == "remove":
        setup(Path(state["game"]), Path(state["profile"]), state)
    elif action == "install":
        setup(Path(args[0]), Path(args[1]), state, Path(args[3]))
    else:
        raise ValueError("Unknown setup action")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        detail = str(error)
        if isinstance(error, subprocess.CalledProcessError) and error.stderr:
            detail = error.stderr.strip()[-1200:]
        if sys.argv[1] == "launch":
            ctypes.windll.user32.MessageBoxW(None, detail + "\nCheck Buddy's launch.log.",
                                             "Ravenswatch Buddy", 0x10)
        else:
            Path(sys.argv[-1]).write_text(detail, encoding="utf-8")
        sys.exit(1)
