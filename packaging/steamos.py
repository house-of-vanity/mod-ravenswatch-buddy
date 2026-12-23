"""Build a self-contained KDE launcher with the offline payload in comment lines."""
import base64
import hashlib
from pathlib import Path
import sys

source, dest = map(Path, sys.argv[1:])
payload = source.read_bytes()
digest = hashlib.sha256(payload).hexdigest()
# KDE expands %k as a path or a file URL. Keep it separate from the Python code.
launch = "; ".join([
    "import base64,hashlib,io,pathlib,subprocess,sys,tarfile,tempfile,urllib.parse as u",
    "p=sys.argv[1]",
    "p=u.unquote(u.urlsplit(p).path) if p.startswith('file:') else p",
    "b=base64.b64decode(b''.join(line[2:] for line in pathlib.Path(p).read_bytes().splitlines() if line.startswith(b'#|')))",
    f"hashlib.sha256(b).hexdigest()=='{digest}' or sys.exit(subprocess.call(['kdialog','--error','Incomplete installer. Download Ravenswatch Buddy again.']) or 1)",
    "t=tempfile.TemporaryDirectory()",
    "tarfile.open(fileobj=io.BytesIO(b),mode='r:gz').extractall(t.name,filter='data')",
    "sys.exit(subprocess.call(['/bin/sh','install.sh'],cwd=t.name))",
])
with dest.open('w', encoding='ascii', newline='\n') as out:
    print('[Desktop Entry]', 'Type=Application', 'Name=Install Ravenswatch Buddy',
          'Comment=Install Desktop Buddy and Buddy Bridge', 'Icon=applications-games',
          'Terminal=false', 'Categories=Game;', f'Exec=python3 -I -c "{launch}" %k',
          sep='\n', file=out)
    encoded = base64.b64encode(payload).decode('ascii')
    for start in range(0, len(encoded), 3072):
        print('#|' + encoded[start:start+3072], file=out)
dest.chmod(0o755)
