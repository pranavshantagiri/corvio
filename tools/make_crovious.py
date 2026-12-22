"""Draw Crovious from art/crovious/perch.svg into the picture the app uses.

    python tools/make_crovious.py

The result is three pictures, one above the other: Crovious himself, then two
maps that say how much of each pixel is his body, wing and throat (red, green
and blue), and his coverts, beak and beak shade. The app uses the maps to
recolour him to fit the theme, smooth edges included. Needs Chrome or Edge and
Pillow.
"""
import pathlib, re, subprocess, sys, tempfile
from PIL import Image, ImageOps

ROOT = pathlib.Path(__file__).resolve().parent.parent
SVG = (ROOT / "art/crovious/perch.svg").read_text(encoding="utf-8")
OUT = ROOT / "crates/corvio-app/assets/crovious.png"
HEIGHT = 400
BROWSERS = [
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
]
# Colour in the drawing: map 1, map 2.
MAPS = {
    "#292D3B": ("#FF0000", "#000000"),
    "#161820": ("#00FF00", "#000000"),
    "#872BE9": ("#0000FF", "#000000"),
    "#1D202B": ("#000000", "#FF0000"),
    "#FFAE36": ("#000000", "#00FF00"),
    "#CD841B": ("#000000", "#0000FF"),
}


def draw(svg, folder):
    browser = next((b for b in BROWSERS if pathlib.Path(b).exists()), None)
    if not browser:
        sys.exit("Chrome or Edge is needed")
    page, shot = folder / "crow.html", folder / "crow.png"
    page.write_text("<style>body{margin:0}svg{display:block}</style>" + svg, encoding="utf-8")
    shot.unlink(missing_ok=True)
    subprocess.run([browser, "--headless", "--disable-gpu", "--hide-scrollbars",
                    f"--user-data-dir={folder / 'profile'}", "--force-device-scale-factor=1",
                    "--default-background-color=00000000", "--window-size=2048,2048",
                    f"--screenshot={shot}", page.as_uri()], check=True, capture_output=True, timeout=60)
    return Image.open(shot).convert("RGBA")


def mapped(n):
    new = lambda m: MAPS.get(m[0].upper(), ("#000000",) * 2)[n]
    return re.sub(r"#[0-9A-Fa-f]{6}", new, SVG)


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
    folder = pathlib.Path(t)
    pictures = [draw(s, folder) for s in (SVG, mapped(0), mapped(1))]
box = pictures[0].getchannel("A").getbbox()
size = (round((box[2] - box[0]) * HEIGHT / (box[3] - box[1])), HEIGHT)
sheet = Image.new("RGBA", (size[0], HEIGHT * 3))
for i, p in enumerate(pictures):
    # Pillow weighs colour by opacity here, so edges stay clean.
    p = ImageOps.mirror(p.crop(box))  # he looks left, at his text box
    sheet.paste(p.resize(size, Image.LANCZOS), (0, HEIGHT * i))
sheet.save(OUT, optimize=True)
print(sheet.size, OUT.stat().st_size, "bytes")
