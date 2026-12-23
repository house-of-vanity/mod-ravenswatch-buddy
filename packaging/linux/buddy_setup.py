"""SteamOS user installation. No root privileges or third-party Python packages."""
import argparse
import contextlib
import fcntl
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

SOURCE = Path(__file__).resolve().parent
sys.path.insert(0, str(SOURCE))
import steam_art
import launch_options

NAME = steam_art.NAME
DATA = Path(os.environ.get("XDG_DATA_HOME", ""))
if not DATA.is_absolute():
    DATA = Path.home() / ".local/share"
CLI = Path.home() / ".local/bin/ravenswatch-buddy"
APP = Path.home() / "Applications/ravenswatch-buddy"
ENTRY = DATA / "applications/ravenswatch-buddy.desktop"
STATE = APP / ".buddy-install.json"
PENDING = APP / ".steam-requested"
FILES = (
    "ravenswatch-buddy", "viewer.sh", "steam.sh",
    "install.sh", "uninstall.sh", "buddy_setup.py", "steam_art.py", "launch_options.py",
    "README.md", "CHANGELOG.md", "licenses/ThirdPartyNotices.txt", "licenses/GermaniaOne-OFL.txt",
    *("artwork/" + name for name in steam_art.ART),
)


def dialog(*args):
    result = subprocess.run(["kdialog", "--title", NAME, *args], text=True, stdout=subprocess.PIPE)
    if result.returncode == 1:
        raise SystemExit(0)
    result.check_returncode()
    return result.stdout.strip()


def select(paths, prompt, gui):
    if len(paths) == 1:
        return paths[0]
    if not paths or not gui:
        raise ValueError(prompt)
    options = [item for p in paths for item in (str(p), str(p))]
    return Path(dialog("--menu", prompt, *options))


def write(path, content, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        staged = Path(tmp) / path.name
        staged.write_bytes(content)
        staged.chmod(mode)
        staged.replace(path)


def save(state):
    write(STATE, json.dumps(state, indent=2).encode(), 0o600)


def desktop():
    return (f"[Desktop Entry]\nType=Application\nName={NAME}\n"
            f'Exec="{APP}/viewer.sh"\nIcon={APP}/artwork/icon.png\n'
            "Terminal=false\nCategories=Game;\n").encode()


def install_files(managed):
    if not managed and any((APP / name).exists() for name in FILES):
        raise ValueError(f"Setup would overwrite files in {APP}. Move them aside before setup.")
    for name in FILES:
        if not (SOURCE / name).is_file():
            raise ValueError(f"Missing package file {name}. Extract the whole Linux archive.")
    for name in FILES:
        if (APP / name).parent.is_symlink():
            raise ValueError(f"Unexpected linked installation directory for {name}.")
        executable = name.endswith(".sh") or name == "ravenswatch-buddy"
        write(APP / name, (SOURCE / name).read_bytes(), 0o755 if executable else 0o644)


def remove_files(state):
    config = state.get("steam")
    if config and Path(config) in steam_art.accounts() and state.get("artwork"):
        steam_art.sync(Path(config), APP, ENTRY, remove=True)
    if state.get("desktop") and ENTRY.exists() and ENTRY.read_bytes() == desktop():
        ENTRY.unlink()
    if state.get("cli") and CLI.is_symlink() and CLI.readlink() == APP / "ravenswatch-buddy":
        CLI.unlink()
    for name in FILES:
        path = APP / name
        if not path.parent.is_symlink():
            path.unlink(missing_ok=True)
    PENDING.unlink(missing_ok=True)
    STATE.unlink()
    for folder in (APP / "licenses", APP / "artwork", APP):
        with contextlib.suppress(OSError):
            folder.rmdir()


def game_options():
    return f'"{APP}/ravenswatch-buddy" play -- %command%'


def show_options(line):
    message = ("In Steam open Ravenswatch > Properties > Launch Options.\n"
               "Set this command once. Buddy updates keep the same path. "
               "Keep unrelated options.\n\n" + line)
    if shutil.which("qdbus6"):
        dialog("--yes-label", "Copy launch options", "--no-label", "Done", "--yesno", message)
        if not subprocess.run(["qdbus6", "org.kde.klipper", "/klipper", "setClipboardContents", line],
                              capture_output=True).returncode:
            return
    dialog("--inputbox", "Copy this line into Ravenswatch launch options", line)


def configure_launch(config, remove=False):
    def prompt():
        return subprocess.run([
            "kdialog", "--title", NAME, "--yes-label", "Steam is closed",
            "--no-label", "Set up manually", "--yesno",
            "Choose Steam → Exit, then confirm to update Ravenswatch launch options. "
            "Reopen Steam afterwards. Custom launch commands are left alone."
        ]).returncode == 0
    try:
        return launch_options.configure(config, game_options(), prompt, remove)
    except (OSError, UnicodeError):
        return False


def choose(args):
    opts = dialog("--separate-output", "--checklist", f"Install or update in {APP}\n"
                  "Close the game and viewer before updating.",
                  "desktop", "Desktop application", "on",
                  "steam", "Add desktop application to Steam", "on",
                  "artwork", "Install Steam library artwork", "on",
                  "overlay", "In-game overlay and run recording", "on").splitlines()
    for key in ("desktop", "steam", "artwork", "overlay"):
        setattr(args, key, key in opts)
    if not args.desktop:
        args.steam = args.artwork = False
    if not args.steam:
        args.artwork = False


def setup(args, gui):
    if APP.is_symlink() or any(c in str(APP) for c in '"$%`\\\r\n'):
        raise ValueError("Use a regular home directory without shell or desktop expansion characters.")
    state = json.loads(STATE.read_text()) if STATE.exists() else {}
    if args.sync_artwork:
        if state.get("steam") and Path(state["steam"]) in steam_art.accounts():
            config = Path(state["steam"])
            if state.get("artwork") and steam_art.sync(config, APP, ENTRY):
                PENDING.unlink(missing_ok=True)
        return
    if args.uninstall:
        if not state:
            raise ValueError("No installer-managed Buddy installation found.")
        if gui:
            dialog("--warningyesno", "Remove Buddy? Recordings, saves, "
                   "settings stay in place.\n\n"
                   "Also remove Buddy from Ravenswatch launch options before playing again.")
        configured = False
        if gui and state.get("launch_account"):
            account = Path(state["launch_account"])
            if account in steam_art.accounts():
                configured = configure_launch(account, remove=True)
        remove_files(state)
        msg = "Removed Buddy. Recordings, backups and settings are preserved."
        if not configured and (state.get("profile") or state.get("independent")):
            msg += "\nRemove Buddy from Ravenswatch launch options."
        if state.get("steam"):
            msg += "\nIn Steam, right-click Buddy and select Manage > Remove non-Steam game."
        print(msg)
        if gui:
            dialog("--msgbox", msg)
        return

    if gui:
        choose(args)
    if not (args.overlay or args.desktop):
        raise ValueError("Select the desktop application or the overlay.")
    if args.desktop and ENTRY.exists() and ENTRY.read_bytes() != desktop():
        raise ValueError(f"Existing shortcut differs. Check {ENTRY} before continuing.")
    config = None
    if args.steam or (gui and args.overlay):
        configs = steam_art.accounts()
        if args.account:
            configs = [p for p in configs if p.parent.name == args.account]
        if configs or not gui:
            config = select(configs, "Choose the signed-in Steam account. Start Steam first. "
                            "For terminal setup use --account ID.", gui)
        else:
            args.steam = args.artwork = False

    if state.get("profile") and not state.get("independent"):
        raise ValueError("Remove the previous installation with its original installer first.")
    install_files(state.get("installed"))
    state["installed"] = True
    if args.overlay:
        state["independent"] = True
    save(state)
    notes = []
    if args.desktop:
        write(ENTRY, desktop(), 0o755)
        state["desktop"] = True
        try:
            CLI.parent.mkdir(parents=True, exist_ok=True)
            CLI.symlink_to(APP / "ravenswatch-buddy")
            state["cli"] = True
        except FileExistsError:
            pass  # Leave existing user commands alone.
        except OSError as error:
            notes.append(f"Could not add the optional command in {CLI.parent}: {error}")
        save(state)
        notes.append(f"Desktop application installed in {APP}.")
    if args.overlay:
        notes.append("Buddy Bridge installed. Manage preferences in Desktop Buddy.")
    if args.steam:
        state.update(steam=str(config), artwork=args.artwork or state.get("artwork", False))
        save(state)
        try:
            notes.append(steam_art.register(config, APP, ENTRY, PENDING, state["artwork"]))
            if state["artwork"]:
                notes.append("If the artwork is missing, open Buddy from Steam. "
                             "You may need to restart Steam for the artwork to appear.")
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            notes.append(f"Steam integration needs attention. {error}")
    configured = gui and args.overlay and config and configure_launch(config)
    if configured:
        state["launch_account"] = str(config)
        save(state)
        notes.append("Launch Ravenswatch normally in Steam. Buddy starts automatically.")
    elif args.overlay:
        notes.append("One manual step remains. Set the Ravenswatch launch command in Steam. Keep any custom options.")
    print("\n".join(notes))
    if args.overlay:
        line = game_options()
        print(line)
    if gui:
        dialog("--msgbox", "\n\n".join(notes))
        if args.overlay and not configured:
            show_options(line)


def main():
    parser = argparse.ArgumentParser(description="Install Ravenswatch Buddy for this Linux user.")
    parser.add_argument("--desktop", action="store_true", help="install the local run viewer")
    parser.add_argument("--steam", action="store_true", help="add the viewer to Steam")
    parser.add_argument("--account", help="Steam userdata folder number")
    parser.add_argument("--artwork", action="store_true", help="include Steam artwork")
    parser.add_argument("--overlay", "--independent", action="store_true",
                        help="install Buddy Bridge and print Steam launch options")
    parser.add_argument("--uninstall", action="store_true")
    parser.add_argument("--yes", action="store_true", help="uninstall without graphical confirmation")
    parser.add_argument("--sync-artwork", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.steam and not args.desktop or args.artwork and not args.steam:
        parser.error("--steam requires --desktop, --artwork requires --steam")
    gui = len(sys.argv) == 1 or (args.uninstall and not args.yes)
    if gui and not shutil.which("kdialog"):
        parser.error("Use KDE Desktop Mode or run install.sh --help for terminal options.")
    try:
        # Keep two setup windows from modifying the same installation at once.
        lock = os.open(Path.home(), os.O_RDONLY)
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            setup(args, gui)
        finally:
            os.close(lock)
    except (ValueError, OSError, KeyError, subprocess.SubprocessError) as error:
        detail = str(error)
        if isinstance(error, subprocess.CalledProcessError):
            detail = (error.stderr or error.stdout or detail).strip()[-1000:]
        if gui:
            dialog("--error", detail)
        sys.exit(detail)


if __name__ == "__main__":
    main()
