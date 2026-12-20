"""Render the Rune export tests with Poppler and check A3 content and ordering."""
import os
from pathlib import Path
import re
import subprocess
import tempfile
import argparse
from urllib.parse import unquote


def check(path, titles, references=None, position=None):
    info = subprocess.check_output(["pdfinfo", path], text=True)
    assert re.search(rf"Pages:\s+{len(titles)}\b", info), info
    assert "(A3)" in info, info
    pages = subprocess.check_output(["pdftotext", path, "-"], text=True).split("\f")
    renders = []
    for number, title in enumerate(titles, 1):
        page = pages[number - 1]
        ref = references[number - 1] if references else 700 + number
        assert title in page and f"A-{ref}" in page.splitlines(), page
        index, total = position or (number, len(titles))
        assert f"SHEET {index} OF {total}" in page, page
        assert ("Not to scale" if ref >= 701 else "SCALE 1:") in page, page
        # One pixel per millimetre. Exclude the frame and title block.
        image = subprocess.check_output([
            "pdftoppm", "-gray", "-singlefile", "-f", str(number),
            "-scale-to-x", "420", "-scale-to-y", "297", path,
        ])
        magic, size, depth, pixels = image.split(b"\n", 3)
        assert (magic, size, depth) == (b"P5", b"420 297", b"255")
        drawing = b"".join(pixels[y*420+15:y*420+350] for y in range(28, 277))
        assert min(drawing) < 235, (path, number, "blank drawing")
        renders.append((drawing, pixels))
    print(path.name, len(renders), "A3 pages")
    return renders


def witness_graphics(root):
    import pymupdf as pdf

    for index, (full, short, ticks) in enumerate([(5, 0, 5), (2, 3, 5), (2, 0, 2)]):
        with pdf.open(root / f"witness-{index}.pdf") as doc:
            # Compare geometry in model metres at the scale printed on this sheet.
            scale = re.search(r"SCALE\s+1:(\d+)", doc[0].get_text())
            assert scale, "Missing drawing scale"
            unit = 1000 * 72 / (25.4 * int(scale[1]))
            strokes = [p["rect"] for p in doc[0].get_drawings() if p["color"]]

            def matching(w, h):
                return [r for r in strokes if abs(r.width - unit * w) < 0.1
                        and abs(r.height - unit * h) < 0.1]

            lines = matching(0, 1.5)
            assert len(lines) == full
            assert abs(max(r.x0 for r in lines) - min(r.x0 for r in lines) - 16 * unit) < 0.1
            assert len(matching(0, 0.24)) == short
            assert len(matching(0.18, 0.18)) == ticks
            assert len(matching(4, 0)) == 4


def navigation(root, separate, refs):
    import pymupdf as pdf

    with pdf.open(root / "mixed.pdf") as combined:
        assert not combined.is_repaired
        outline = combined.get_toc()
        assert [(level, title.split()[0], page) for level, title, page in outline] == [
            (1, f"A-{ref}", i) for i, ref in enumerate(refs, 1)
        ]
        assert "3D · Corner joint" in outline[0][1]
        for i, target in enumerate([None, 2, 1, 1]):
            with pdf.open(separate[i]) as single:
                assert not single.is_repaired
                for page in [combined[i], single[0]]:
                    links = page.get_links()
                    if target is None:
                        assert not links
                        continue
                    link, = links
                    marker = "S7 S / A-301" if i == 1 else "Ground"
                    assert link["from"].x1 < 354 * 72 / 25.4, link
                    assert marker in page.get_textbox(link["from"]), link
                    if page.parent is combined:
                        assert link["kind"] == pdf.LINK_GOTO and link["page"] == target
                    else:
                        assert link["kind"] == pdf.LINK_GOTOR and link["page"] == 0
                        assert unquote(link["file"]) == separate[target].name, link
    print("Checked bookmark order, marker hit areas and local and sibling destinations")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--links", action="store_true", help="Check navigation with PyMuPDF")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(
            ["cargo", "test", "--locked", "viewport::ribbon::tests::export_"],
            env={**os.environ, "CIVILCAD_PDF_TEST_DIR": directory},
            check=True,
        )
        root = Path(directory)
        for name, marker, number in [("both", 4, 4), ("eq", 4, 0), ("value", 0, 4)]:
            path = root / f"equality-{name}.pdf"
            check(path, ["FLOOR PLAN"], [101])
            labels = subprocess.check_output(["pdftotext", path, "-"], text=True)
            assert labels.count("EQ") == marker and labels.count("4.000 m") == number, labels
        jambs = root / "jambs.pdf"
        check(jambs, ["FLOOR PLAN"], [101])
        labels = subprocess.check_output(["pdftotext", jambs, "-"], text=True)
        for span in ("1.450", "2.550", "1.400", "2.150", "1.650"):
            assert f"{span} m" in labels, labels
        assert labels.count("0.900 m") == 2, labels
        midpoint = root / "midpoints.pdf"
        check(midpoint, ["FLOOR PLAN"], [101])
        values = subprocess.check_output(["pdftotext", midpoint, "-"], text=True)
        assert "3.179 m" in values and "4.004 m" in values, values
        formula = root / "formula.pdf"
        check(formula, ["FLOOR PLAN"], [101])
        text = subprocess.check_output(["pdftotext", formula, "-"], text=True)
        assert text.count("4 x 5000 = 20000 mm") == 1 and "EQ 5.000 m" not in text, text
        assert "Metres unless noted" in text
        for i in range(3):
            check(root / f"witness-{i}.pdf", ["FLOOR PLAN"], [101])
        if args.links:
            witness_graphics(root)
        check(root / "roof-section.pdf", ["Section S10"], [301])
        bare = check(root / "stair-section.pdf", ["Section S10"], [301])
        guarded = check(root / "rail-section.pdf", ["Section S10"], [301])
        assert bare[0][0] != guarded[0][0]
        check(root / "gable.pdf", ["North", "East", "South", "West"], [201, 202, 203, 204])
        saved = check(root / "saved.pdf", ["Frame overview", "Footings below", "Corner joint"])
        assert len({drawing for drawing, _ in saved}) == 3
        fit = check(root / "fit.pdf", ["Crossing beams"])
        window = check(root / "window.pdf", ["Crossing beams"])
        assert fit[0][0] != window[0][0]
        check(root / "title.pdf", ["Café (北)"])
        titles = ["Corner joint", "Ground", "Section S7", "South"]
        refs = [703, 101, 301, 203]
        combined = check(root / "mixed.pdf", titles, refs)
        separate = sorted(root.glob("Review_Frame review_*.pdf"))
        assert len(separate) == len(titles)
        for number, (title, ref) in enumerate(zip(titles, refs), 1):
            single = check(separate[number - 1], [title], [ref],
                           position=(number, len(titles)))
            assert single[0] == combined[number - 1], (title, "render changed")
        if args.links:
            navigation(root, separate, refs)
