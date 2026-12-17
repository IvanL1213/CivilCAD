"""Render the Rune export tests with Poppler and check A3 content and ordering."""
import os
from pathlib import Path
import re
import subprocess
import tempfile


def check(path, titles):
    info = subprocess.check_output(["pdfinfo", path], text=True)
    assert re.search(rf"Pages:\s+{len(titles)}\b", info), info
    assert "(A3)" in info, info
    pages = subprocess.check_output(["pdftotext", path, "-"], text=True).split("\f")
    renders = []
    for number, title in enumerate(titles, 1):
        page = pages[number - 1]
        assert title in page and f"A-{700 + number}" in page, page
        assert "Not to scale" in page, page
        # One pixel per millimetre. Exclude the frame and title block.
        image = subprocess.check_output([
            "pdftoppm", "-gray", "-singlefile", "-f", str(number),
            "-scale-to-x", "420", "-scale-to-y", "297", path,
        ])
        magic, size, depth, pixels = image.split(b"\n", 3)
        assert (magic, size, depth) == (b"P5", b"420 297", b"255")
        drawing = b"".join(pixels[y*420+15:y*420+405] for y in range(15, 250))
        assert min(drawing) < 235, (path, number, "blank drawing")
        renders.append(drawing)
    print(path.name, len(renders), "A3 pages")
    return renders


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(
            ["cargo", "test", "--locked", "viewport::ribbon::tests::export_"],
            env={**os.environ, "CIVILCAD_PDF_TEST_DIR": directory},
            check=True,
        )
        root = Path(directory)
        saved = check(root / "saved.pdf", ["Frame overview", "Footings below", "Corner joint"])
        assert len(set(saved)) == 3
        fit = check(root / "fit.pdf", ["Crossing beams"])
        window = check(root / "window.pdf", ["Crossing beams"])
        assert fit != window
        check(root / "title.pdf", ["Café (北)"])
