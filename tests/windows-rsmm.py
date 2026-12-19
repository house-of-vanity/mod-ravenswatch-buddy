"""Import and lint the Windows ZIP with RSMM, without applying mods or running a game."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
MOD = "RavenswatchOverlay"
archive = ROOT / f"target/{MOD}.zip"
parser = argparse.ArgumentParser()
mode = parser.add_mutually_exclusive_group(required=True)
mode.add_argument("--source", type=Path, help="RSMM checkout containing src/rsmm")
mode.add_argument("--cli", type=Path, help="installed rsmm.exe")
args = parser.parse_args()

with tempfile.TemporaryDirectory(prefix="Buddy RSMM ") as temp:
    profile = Path(temp) / "Профиль 1"
    game = Path(temp) / "Game"
    profile.mkdir()
    game.mkdir()
    env = dict(os.environ, RSMM_MODS_DIR=str(profile), RSMM_GAME_DIR=str(game),
               PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1")
    if args.source:
        env["PYTHONPATH"] = str(args.source.resolve() / "src")
        importer = [sys.executable, "-m", "rsmm.cli.json_bridge"]
        lint = [sys.executable, "-m", "rsmm.cli.lint"]
    else:
        importer = [args.cli.resolve(), "json"]
        lint = [args.cli.resolve(), "lint"]

    result = subprocess.run([*importer, "install-local-mod", archive], env=env, cwd=temp,
                            stdout=subprocess.PIPE, check=True, timeout=60)
    reply = json.loads(result.stdout)
    if not reply.get("ok") or reply.get("slug") != MOD:
        raise RuntimeError(f"Unexpected RSMM import result: {reply}")
    expected = {p.name for p in (ROOT / "mod" / MOD).glob("*.lua")}
    expected.update({"config_schema.toml", "manifest.toml"})
    with zipfile.ZipFile(archive) as payload:
        if sorted(payload.namelist()) != sorted(f"{MOD}/{name}" for name in expected):
            raise RuntimeError("Unexpected Windows mod payload")
        if payload.read(f"{MOD}/rolls.lua") != (ROOT / "mod" / MOD / "rolls.lua").read_bytes():
            raise RuntimeError("The standard mod must retain replacement tracking")
        if payload.read(f"{MOD}/roll_probe.lua") != (ROOT / "packaging/windows/inactive.lua").read_bytes():
            raise RuntimeError("Standard telemetry must omit the private reroll cost probe")
        for name in expected:
            if (profile / MOD / name).read_bytes() != payload.read(f"{MOD}/{name}"):
                raise RuntimeError(f"RSMM import changed {name}")
    subprocess.run([*lint, MOD], env=env, cwd=temp, check=True, timeout=60)
