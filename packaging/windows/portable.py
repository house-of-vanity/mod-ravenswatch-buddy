"""Bundle only the desktop entry point, its portable marker and licenses."""
from pathlib import Path
import sys
import zipfile

binary, archive = map(Path, sys.argv[1:])
with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as out:
    out.write(binary, "ravenswatch-buddy.exe")
    out.write(Path(__file__).with_name("Buddy.portable.txt"), "Buddy.portable.txt")
    out.write(archive.parent / "ThirdPartyNotices.txt", "licenses/ThirdPartyNotices.txt")
    out.write("data/germania-one/OFL.txt", "licenses/GermaniaOne-OFL.txt")
