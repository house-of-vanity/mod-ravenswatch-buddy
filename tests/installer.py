"""Exercise the unpacked SteamOS bundle without touching Steam or game data."""
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

PACKAGE = Path(sys.argv.pop(1)).resolve()
sys.path.insert(0, str(PACKAGE))
import steam_art
import launch_options
from unittest.mock import patch


def shortcut(exe, name="Ravenswatch Buddy", appid=3500000001):
    return (b"\x00shortcuts\0\x000\0\x02appid\0" + struct.pack("<I", appid)
            + b"\x01AppName\0" + name.encode() + b"\0\x01Exe\0\""
            + str(exe).encode() + b"\"\0\x00tags\0\x08\x08\x08")


def script(file, body):
    file.write_text("#!/bin/sh\nset -eu\n" + body)
    file.chmod(0o755)


class Setup(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        home = self.home = Path(temp.name) / "Test Player"
        data = home / ".local/share"
        self.app = home / "Applications/ravenswatch-buddy"
        self.desktop = data / "applications/ravenswatch-buddy.desktop"
        self.config = data / "Steam/userdata/42/config"
        self.config.mkdir(parents=True)
        self.game = home / "SD Card/steamapps/common/Ravenswatch"
        (self.game / "DarkTalesResources/_Cooking").mkdir(parents=True)
        (self.game / "Ravenswatch.exe").touch()
        (data / "Steam/steamapps").mkdir()
        (data / "Steam/steamapps/libraryfolders.vdf").write_text(
            f'"path" "{home}/SD Card"\n')
        self.bin = home / "bin"
        self.bin.mkdir()
        self.env = dict(HOME=str(home), PATH=f"{self.bin}:{Path(sys.executable).parent}:/usr/bin:/bin",
                        LC_ALL="C.UTF-8")

    def command(self, *args, script="install.sh", success=True):
        result = subprocess.run([PACKAGE / script, *args], env=self.env, cwd=self.home,
                                text=True, capture_output=True, timeout=20)
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def test_graphical_setup_and_upgrade(self):
        script(self.bin / "kdialog", '''
case "$*" in
    *--checklist*) printf 'desktop\\nsteam\\nartwork\\n' ;;
    *--msgbox*) ;;
    *) exit 99 ;;
esac
''')
        vdf = self.config / "shortcuts.vdf"
        (self.home / "sample").write_bytes(shortcut(self.app / "viewer.sh"))
        script(self.bin / "steamos-add-to-steam", '''
test -f "$1"
echo request >> "$HOME/requests"
cp "$HOME/sample" "$HOME/.local/share/Steam/userdata/42/config/shortcuts.vdf"
''')
        self.command()
        cli = self.home / ".local/bin/ravenswatch-buddy"
        self.assertEqual(cli.readlink(), self.app / "ravenswatch-buddy")
        self.assertIn(str(self.app / "viewer.sh"), self.desktop.read_text())
        self.assertFalse((self.home / "commands").exists())
        self.assertTrue(os.access(self.app / "viewer.sh", os.X_OK))
        self.assertEqual(vdf.read_bytes(), (self.home / "sample").read_bytes())
        grid = self.config / "grid"
        self.assertEqual(sorted(p.name for p in grid.iterdir()),
                         ["3500000001.jpg", "3500000001_hero.jpg", "3500000001_icon.png",
                          "3500000001p.jpg"])
        custom = grid / "3500000001p.jpg"
        custom.write_bytes(b"custom")
        self.command("--desktop", "--steam", "--artwork")
        self.assertEqual((self.home / "requests").read_text(), "request\n")
        self.command("--yes", script="uninstall.sh")
        self.assertEqual(custom.read_bytes(), b"custom")
        self.assertEqual(list(grid.iterdir()), [custom])
        self.assertFalse(self.desktop.exists())
        self.assertTrue(vdf.exists())
        self.assertFalse(cli.is_symlink())

    def test_preserve_existing_command(self):
        cli = self.home / ".local/bin/ravenswatch-buddy"
        cli.parent.mkdir(parents=True)
        cli.write_text("custom")
        self.command("--desktop")
        self.command("--yes", script="uninstall.sh")
        self.assertEqual(cli.read_text(), "custom")

    def test_delayed_artwork(self):
        self.command("--desktop")
        (self.app / ".buddy-install.json").write_text(json.dumps({
            "desktop": True, "steam": str(self.config), "artwork": True}))
        (self.config / "shortcuts.vdf").write_bytes(shortcut(self.app / "viewer.sh"))
        self.command("--sync-artwork")
        self.assertTrue((self.config / "grid/3500000001_hero.jpg").exists())
        (self.config / "shortcuts.vdf").write_bytes(b"\x00shortcuts\0")
        with self.assertRaises(ValueError):
            steam_art.find_id(self.config, self.app, self.desktop)

    def test_independent(self):
        expected = f'"{self.app}/ravenswatch-buddy" play -- %command%'
        for _ in range(2):
            output = self.command("--desktop", "--independent")
            self.assertEqual(output.splitlines()[-1], expected)
        self.assertIn(f'Exec="{self.app}/viewer.sh"', self.desktop.read_text())
        self.assertTrue(os.access(self.app / "ravenswatch-buddy", os.X_OK))
        self.command("--independent", "--native", success=False)
        self.assertFalse((self.home / "commands").exists())
        self.assertFalse((self.game / "mods").exists())
        self.assertFalse((self.game / "winhttp.dll").exists())
        self.command("--sync-artwork", script=self.app / "install.sh")
        self.assertIn("launch options", self.command("--yes", script=self.app / "uninstall.sh"))

    def test_steam_options_are_scoped_and_reversible(self):
        command = f'"{self.app}/ravenswatch-buddy" play -- %command%'
        text = '"UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "1" { "LaunchOptions" "existing" } "2071280" {\r\n\t} } } } } }'
        path = self.config / "localconfig.vdf"
        path.write_bytes(text.encode())
        with patch.object(launch_options, "stopped", return_value=False):
            self.assertFalse(launch_options.configure(self.config, command, lambda: True))
            self.assertEqual(path.read_bytes(),text.encode())
        with patch.object(launch_options, "stopped", return_value=True):
            self.assertTrue(launch_options.configure(self.config, command, lambda: False))
        changed = path.read_bytes().decode()
        self.assertIn(json.dumps(command),changed)
        self.assertIn('"LaunchOptions" "existing"',changed)
        self.assertEqual(changed.count('\r\n'),2)
        self.assertEqual(launch_options.edit(changed,command),changed)
        self.assertIsNone(launch_options.edit(changed,'different'))
        self.assertIsNone(launch_options.edit(changed[:-1],command))
        cleared = launch_options.edit(changed,command,remove=True)
        self.assertNotIn('play --',cleared)
        self.assertEqual(launch_options.edit(cleared,command), changed)

    def test_graphical_independent(self):
        script(self.bin / "kdialog", r'''
case "$*" in
    *--checklist*) printf 'desktop\noverlay\n' ;;

    *--msgbox*|*--yesno*) ;;
    *--inputbox*) ;;
    *) exit 99 ;;
esac
''')
        self.assertIn(f'"{self.app}/ravenswatch-buddy" play -- %command%', self.command())
        self.assertFalse((self.home / "commands").exists())


if __name__ == "__main__":
    unittest.main()
