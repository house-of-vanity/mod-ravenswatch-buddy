"""Build the RSMM payload from scripts and manifests, never local settings."""
import argparse
from pathlib import Path
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument("--standard", action="store_true", help="omit SDK-private diagnostics")
standard = parser.parse_args().standard
diagnostics = {"map_probe.lua", "marker_trace.lua", "roll_probe.lua", "sandman.lua", "inventory_probe.lua", "wukong_probe.lua"}

with zipfile.ZipFile("target/RavenswatchOverlay.zip", "w", compression=zipfile.ZIP_DEFLATED) as mod:
    for path in sorted(Path("mod/RavenswatchOverlay").iterdir()):
        if path.suffix == ".lua" or path.name in {"manifest.toml", "config_schema.toml"}:
            source = "packaging/windows/inactive.lua" if standard and path.name in diagnostics else path
            mod.write(source, path.relative_to("mod"))
