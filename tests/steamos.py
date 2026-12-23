"""Run the shipped desktop entry against an isolated home and scripted KDE choices."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile

with tempfile.TemporaryDirectory() as root:
    home = Path(root) / "Test Player"
    home.mkdir()
    entry = home / "Buddy Installer.desktop"
    shutil.copyfile(sys.argv[1], entry)
    dialog = home / "kdialog"
    dialog.write_text("""#!/bin/sh
case "$*" in
    *--checklist*) echo desktop ;;
    *--msgbox*) ;;
    *) exit 99 ;;
esac
""")
    dialog.chmod(0o755)
    with entry.open() as stream:
        cmd = shlex.split(next(line[5:] for line in stream if line.startswith('Exec=')))
    assert cmd.pop() == '%k'
    env = dict(HOME=str(home), PATH=f"{home}:{os.environ['PATH']}")
    subprocess.run([*cmd, entry.as_uri()], env=env, check=True)
    assert (home / 'Applications/ravenswatch-buddy/ravenswatch-buddy').is_file()
    entry.write_bytes(entry.read_bytes()[:-3076])
    assert subprocess.run([*cmd, entry], env=env).returncode != 0
