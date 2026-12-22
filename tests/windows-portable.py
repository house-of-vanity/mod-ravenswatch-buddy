"""Exercise the tagged Windows ZIP in isolation, including a folder move."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
import zipfile

root = Path(__file__).resolve().parents[1]
version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
archive = root / "target" / f"ravenswatch-buddy-desktop-{version}-windows-x86_64.zip"
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
if Path(f"{archive}.sha256").read_text() != f"{digest}  {archive.name}\n":
    raise RuntimeError("Portable ZIP checksum mismatch")

expected = [
    "Buddy.portable.txt",
    "licenses/GermaniaOne-OFL.txt",
    "licenses/ThirdPartyNotices.txt",
    "ravenswatch-buddy.exe",
]
with tempfile.TemporaryDirectory(prefix="Buddy portable ") as tmp:
    folder = Path(tmp) / "Desktop Buddy"
    with zipfile.ZipFile(archive) as payload:
        if sorted(payload.namelist()) != expected or any(not f.file_size for f in payload.infolist()):
            raise RuntimeError("Unexpected portable ZIP contents")
        payload.extractall(folder)

    # PE32+ Subsystem field at optional header + 68. Windows GUI is 2.
    image = (folder / "ravenswatch-buddy.exe").read_bytes()
    subsystem = int.from_bytes(image[60:64], "little") + 24 + 68
    if image[subsystem:subsystem + 2] != b"\x02\x00":
        raise RuntimeError("Portable viewer would open a console")

    installed = Path(tmp) / "installed"
    env = dict(os.environ, RW_BUDDY_HOME=str(installed), XDG_STATE_HOME=str(installed), LOCALAPPDATA=str(installed))

    def run(*args, check=True):
        return subprocess.run([folder / "ravenswatch-buddy.exe", *args], env=env, cwd=tmp,
                              capture_output=True, check=check, timeout=30)

    if run("overlay", "--help", check=False).returncode == 0:
        raise RuntimeError("Portable app exposed the overlay command")
    sample = folder / "Data/recordings/sample.jsonl"
    sample.parent.mkdir(parents=True)
    sample.write_text(json.dumps({"version": 1, "elapsed_ms": 0, "snapshot": {
        "status": "fresh", "data": {"hero_name": "Merlin", "level": 1, "chapter": 0}}}) + "\n")
    if run("--check").stdout.count(b"sample Recorded Merlin") != 1 or sample.exists():
        raise RuntimeError("Legacy portable library migration failed")
    if not (folder / "Data/library/recordings/sample.jsonl").is_file():
        raise RuntimeError("Missing portable recording")
    folder = folder.rename(Path(tmp) / "Другая папка")
    if b"sample Recorded Merlin" not in run("--check").stdout:
        raise RuntimeError("Portable app lost its library after being moved")
    if installed.exists():
        raise RuntimeError("Portable app wrote to the installed library")
