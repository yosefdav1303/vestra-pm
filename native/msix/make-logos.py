"""Writes the MSIX logo assets from the app icon (native/assets/icon.png)."""
import sys
from pathlib import Path
from PIL import Image

source = Image.open(sys.argv[1]).convert("RGBA")
out = Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)

def square(size, name):
    source.resize((size, size), Image.LANCZOS).save(out / name)

square(44, "Square44x44Logo.png")
square(150, "Square150x150Logo.png")
square(50, "StoreLogo.png")
wide = Image.new("RGBA", (310, 150), (0, 0, 0, 0))
icon = source.resize((120, 120), Image.LANCZOS)
wide.paste(icon, ((310 - 120) // 2, (150 - 120) // 2), icon)
wide.save(out / "Wide310x150Logo.png")
print("logos written to", out)
