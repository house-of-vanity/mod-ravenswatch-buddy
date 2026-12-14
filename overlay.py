"""Render the RSMM telemetry snapshot in a passive X11 window."""
import argparse
import ctypes as C
import json
import math
from pathlib import Path
import re
import time
import tkinter as tk

DEFAULT_STATE = (
    Path.home() / ".local/share/Steam/steamapps/common/Ravenswatch"
    / "mods/RavenswatchOverlay/.rsmm_state"
)
ESCAPED = {"n": "\n", "t": "\t", "\\": "\\"}


def read_snapshot(path, now):
    try:
        fields = {}
        for line in path.read_text(encoding="utf-8").split("\n"):
            parts = line.split("\t", 2)
            if len(parts) == 3 and parts[0] == "s":
                fields[parts[1]] = re.sub(
                    r"\\(.)", lambda match: ESCAPED.get(match[1], match[1]), parts[2]
                )
        if not {"overlay.meta", "overlay.rows"}.intersection(fields):
            return None, "no overlay data"
        rows = json.loads(fields["overlay.rows"])
        if rows == []:
            return None, "no active snapshot"
        if not isinstance(rows, list) or not isinstance(rows[0], dict):
            return None, "invalid rows"
        heartbeat = json.loads(fields["overlay.meta"])["heartbeat"]
        if type(heartbeat) not in (int, float) or not math.isfinite(heartbeat):
            return None, "invalid heartbeat"
        age = now - heartbeat
        if age < 0:
            return None, "future heartbeat"
        if age >= 8:
            return None, "stale heartbeat"
        return rows[0], "fresh"
    except FileNotFoundError:
        return None, "state file missing"
    except OSError as error:
        return None, f"read failed ({error.strerror})"
    except (ValueError, KeyError, TypeError, OverflowError):
        return None, "invalid or incomplete state"


def number(value, format_spec=",.0f"):
    if isinstance(value, (int, float)):
        return format(value, format_spec)
    return "—"


def render(snapshot):
    seconds = snapshot.get("chapter_seconds")
    clock = "—"
    if isinstance(seconds, (int, float)) and 0 <= seconds < 86400:
        minutes, seconds = divmod(int(seconds + 0.999), 60)
        clock = f"{minutes:02d}:{seconds:02d}"

    hp = number(snapshot.get("hp"))
    max_hp = number(snapshot.get("max_hp"))
    level = number(snapshot.get("level"))
    power = number(snapshot.get("attack_power"), ".2f")
    shards = number(snapshot.get("shards"))
    damage = number(snapshot.get("damage"))
    count = number(snapshot.get("item_registrations", snapshot.get("item_count")))
    return (
        f"Boss wakes in  {clock}    Damage  {damage}\n"
        f"HP {hp}/{max_hp}    Level {level}    Power {power}    Shards {shards}\n"
        f"Item registrations  {count}"
    )


def configure_window(root, gamescope):
    x11 = C.CDLL("libX11.so.6")
    fixes = C.CDLL("libXfixes.so.3")
    display = C.c_void_p
    xid = C.c_ulong
    x11.XOpenDisplay.argtypes = [C.c_char_p]
    x11.XOpenDisplay.restype = display
    x11.XCloseDisplay.argtypes = [display]
    x11.XQueryTree.argtypes = [
        display, xid, C.POINTER(xid), C.POINTER(xid),
        C.POINTER(C.POINTER(xid)), C.POINTER(C.c_uint),
    ]
    x11.XFree.argtypes = [C.c_void_p]
    x11.XInternAtom.argtypes = [display, C.c_char_p, C.c_int]
    x11.XInternAtom.restype = xid
    x11.XChangeProperty.argtypes = [
        display, xid, xid, xid, C.c_int, C.c_int, C.c_void_p, C.c_int
    ]
    fixes.XFixesCreateRegion.argtypes = [display, C.c_void_p, C.c_int]
    fixes.XFixesCreateRegion.restype = xid
    fixes.XFixesSetWindowShapeRegion.argtypes = [
        display, xid, C.c_int, C.c_int, C.c_int, xid
    ]
    fixes.XFixesDestroyRegion.argtypes = [display, xid]

    connection = x11.XOpenDisplay(None)
    if not connection:
        raise RuntimeError("Cannot connect to the X11 display")
    try:
        window = root.winfo_id()
        if gamescope:
            # Tk wraps its client in a separate top-level X11 window.
            tree_root, parent = xid(), xid()
            children, count = C.POINTER(xid)(), C.c_uint()
            if not x11.XQueryTree(connection, window, C.byref(tree_root),
                                  C.byref(parent), C.byref(children), C.byref(count)):
                raise RuntimeError("Cannot locate the HUD window")
            if children:
                x11.XFree(children)
            if parent.value and parent.value != tree_root.value:
                window = parent.value
        else:
            window = int(root.tk.call("wm", "frame", root._w), 16)
        region = fixes.XFixesCreateRegion(connection, None, 0)
        fixes.XFixesSetWindowShapeRegion(connection, window, 2, 0, 0, region)
        fixes.XFixesDestroyRegion(connection, region)
        if gamescope:
            atom = x11.XInternAtom(connection, b"GAMESCOPE_EXTERNAL_OVERLAY", 0)
            cardinal = x11.XInternAtom(connection, b"CARDINAL", 0)
            value = xid(1)
            x11.XChangeProperty(connection, window, atom, cardinal, 32, 0, C.byref(value), 1)
    finally:
        x11.XCloseDisplay(connection)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state", type=Path, default=DEFAULT_STATE)
    parser.add_argument("--gamescope", action="store_true")
    parser.add_argument("--advice", type=Path, help="Local rank output for this run")
    args = parser.parse_args()

    root = tk.Tk(className="RavenswatchOverlay")
    root.withdraw()
    root.overrideredirect(True)
    root.attributes("-topmost", True)
    root.geometry("+16+16")
    label = tk.Label(
        root, bg="#17171d", fg="#f7eedc", font=("sans-serif", 11),
        padx=12, pady=8, justify="left", anchor="w", wraplength=410,
    )
    label.pack()
    if args.advice:
        label.configure(font=("sans-serif", 19), wraplength=1100)

    print(f"Reading RSMM state from {args.state}", flush=True)
    last_status = None

    def refresh():
        nonlocal last_status
        snapshot, status = read_snapshot(args.state, time.time())
        if status != last_status:
            print(f"RSMM telemetry is {status}", flush=True)
            last_status = status
        if snapshot is None:
            root.withdraw()
        else:
            text = render(snapshot)
            if args.advice:
                text = (f"Ravenswatch Buddy   Lv {number(snapshot.get('level'))}   "
                        f"HP {number(snapshot.get('hp'))}/{number(snapshot.get('max_hp'))}   "
                        f"Shards {number(snapshot.get('shards'))}")
                try:
                    advice = args.advice.read_text(encoding="utf-8").strip()
                except (OSError, UnicodeError):
                    advice = ""
                if advice:
                    text += "\n" + advice
            label.configure(text=text)
            if root.state() == "withdrawn":
                root.deiconify()
                root.update_idletasks()
                configure_window(root, args.gamescope)
                print("Showing HUD with fresh RSMM telemetry", flush=True)
        root.after(350, refresh)

    refresh()
    root.mainloop()


if __name__ == "__main__":
    main()
