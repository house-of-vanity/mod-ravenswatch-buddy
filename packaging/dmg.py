# Finder layout in points. The arrow sits midway between the two icons.
from pathlib import Path

app = Path(defines["app"])
files = [str(app)]
symlinks = {"Applications": "/Applications"}
icon = str(app / "Contents/Resources/AppIcon.icns")
background = str(app.parent / "forest.tiff")
window_rect = ((160, 140), (640, 384))
icon_locations = {app.name: (157, 184), "Applications": (483, 184)}
icon_size = 108
text_size = 13
format = "UDZO"
compression_level = 9
