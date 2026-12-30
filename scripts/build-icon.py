"""Builds the Windows icon and notification PNG from resources/brand/*.svg.

Needs Pillow and Microsoft Edge (its headless mode draws each size on its own, so none is a
resampled copy of another). Sizes up to 24 px use zuno-small.svg, drawn for the pixel grid.
"""

import subprocess
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "resources" / "brand"
EDGE = Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
SMALL = 24


def draw(work: Path) -> list[Image.Image]:
    """Every size side by side in one capture, then cut out."""
    page, shot = work / "icons.html", work / "icons.png"
    tags = "".join(
        f'<img src="{(BRAND / ("zuno-small.svg" if size <= SMALL else "zuno.svg")).as_uri()}" '
        f'style="position:absolute;top:0;left:{sum(SIZES[:i])}px;width:{size}px;height:{size}px">'
        for i, size in enumerate(SIZES)
    )
    page.write_text(f'<!doctype html><body style="margin:0">{tags}', encoding="utf-8")
    subprocess.run(
        [
            EDGE, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
            "--default-background-color=00000000", f"--user-data-dir={work / 'edge'}",
            f"--window-size={max(sum(SIZES), 600)},400", f"--screenshot={shot}", page.as_uri(),
        ],
        check=True, capture_output=True, timeout=60,
    )
    sheet = Image.open(shot).convert("RGBA")
    return [sheet.crop((sum(SIZES[:i]), 0, sum(SIZES[:i]) + s, s)) for i, s in enumerate(SIZES)]


def main() -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as work:
        icons = draw(Path(work))
    assert all(icon.getchannel("A").getextrema() == (0, 255) for icon in icons), "an icon came out empty or opaque"
    out = ROOT / "resources" / "windows" / "zuno.ico"
    icons[-1].save(out, sizes=[(s, s) for s in SIZES], append_images=icons[:-1])
    icons[SIZES.index(128)].save(out.with_suffix(".png"))
    print(out)


if __name__ == "__main__":
    main()
