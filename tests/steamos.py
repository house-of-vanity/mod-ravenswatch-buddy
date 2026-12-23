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
    buddy = home / 'Applications/ravenswatch-buddy/ravenswatch-buddy'
    assert buddy.is_file()
    if sys.platform == 'linux':
        exe = home / 'SD Card/Ravenswatch.exe'
        exe.parent.mkdir()
        exe.write_bytes(b'unknown build')
        env['RW_BUDDY_HOME'] = str(home / 'isolated')
        run = subprocess.run([buddy, 'play', '--', '/bin/sh', '-c',
                              'test "$1" = "two words" && exit 37', 'test', 'two words', exe],
                             env=env, capture_output=True, timeout=10)
        assert run.returncode == 37, run.stderr
        assert b'Unsupported Ravenswatch build' in run.stderr
        assert (home / 'isolated/config/bridge-compatibility').read_bytes() == b'unsupported'
        assert not list(home.rglob('*.jsonl*'))
        assert exe.read_bytes() == b'unknown build'
    entry.write_bytes(entry.read_bytes()[:-3076])
    assert subprocess.run([*cmd, entry], env=env).returncode != 0
