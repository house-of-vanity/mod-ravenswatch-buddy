"""Collect notices from the same Cargo registry sources used for a release build."""
import json
from pathlib import Path
import subprocess
import sys


def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--locked", "--offline",
                                    "--features", "desktop"], text=True)


def licenses(package):
    root = Path(package["manifest_path"]).parent
    files = [p for p in root.iterdir() if p.is_file() and p.name.lower().startswith(
        ("license", "licence", "notice", "copying", "copyright"))]
    if package["name"] == "epaint_default_fonts":
        files.extend(root.glob("fonts/*.txt"))
    if package["name"] == "zstd-sys":
        files.append(root / "zstd/LICENSE")
    # Some workspace crates omit the repository's license from their crates.io archive.
    repo = package.get("repository") or ""
    if not files or package["name"] == "epaint_default_fonts":
        for name in ("egui", "image_dds", "profiling", "objc2", "clipboard-win"):
            if "/" + name in repo:
                files.extend(Path("packaging/licenses").glob(name + "*.txt"))
        if package["name"] == "dispatch":
            files.append(Path("packaging/licenses/objc2.txt"))
    if not files:
        raise SystemExit(f"Review missing notices for {package['name']}")
    return sorted(files)


def main(target, dest):
    metadata = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
    listing = cargo("tree", "--target", target, "--edges", "normal", "--prefix", "none")
    selected = {tuple(line.split()[:2]) for line in listing.splitlines()}
    notices = {Path("packaging/licenses/ovilli.txt").read_text(encoding="utf-8").strip():
               ["Reference for game telemetry: Ravenswatch Mod Manager v6.3.0 (MIT)"]}
    packages = []
    for package in metadata["packages"]:
        name = package["name"]
        version = "v" + package["version"]
        if not package["source"] or (name, version) not in selected:
            continue
        label = f"{name} {version}"
        packages.append(f"{label}  {package['license']}")
        for path in licenses(package):
            text = path.read_text(encoding="utf-8").strip()
            notices.setdefault(text, []).append(label)
    if len(packages) != len(selected) - 1:
        raise SystemExit("Dependency list did not match the Cargo tree")
    with Path(dest).open("w", encoding="utf-8") as out:
        print("Third-party dependencies", *sorted(packages), sep="\n", file=out)
        for text, labels in notices.items():
            print("\n" + "-" * 72, ", ".join(sorted(labels)), "", text, sep="\n", file=out)


if __name__ == "__main__":
    main(*sys.argv[1:])
