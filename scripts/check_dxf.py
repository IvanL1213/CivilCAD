"""Run with python3 scripts/check_dxf.py after installing ezdxf."""
import os
from pathlib import Path
import subprocess
import tempfile

import ezdxf


def check(path):
    doc = ezdxf.readfile(path)
    audit = doc.audit()
    assert not audit.errors and not audit.fixes, (
        path, [item.message for item in audit.errors + audit.fixes]
    )
    assert doc.dxfversion == "AC1021" and doc.units == 4, path
    model = doc.modelspace()
    assert len(model), path
    for entity in model:
        assert entity.dxf.layer in doc.layers, path
        if entity.dxftype() == "LINE":
            assert entity.dxf.start != entity.dxf.end, path
        elif entity.dxftype() == "TEXT":
            assert entity.dxf.height > 0 and entity.dxf.text.strip(), path
    print(f"{path.name} passed ({len(model)} entities)")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        doc = ezdxf.new("R2010", units=2)
        for name in ("Boundary", "Legacy", "Notes", "Curves", "Hidden", "Paper"):
            doc.layers.add(name)
        model = doc.modelspace()
        model.add_lwpolyline([(0, 0), (10, 0), (10, 5), (0, 5)], close=True,
                             dxfattribs={"layer": "Boundary"})
        model.add_polyline2d([(0, 0), (1, 2), (3, 4)], dxfattribs={"layer": "Legacy"})
        model.add_text("Entry", height=0.5, dxfattribs={"layer": "Notes"})
        model.add_circle((4, 4), 1, dxfattribs={"layer": "Curves"})
        model.add_arc((2, 2), 1, 350, 40, dxfattribs={"layer": "Curves"})
        block = doc.blocks.new("Symbol", base_point=(1, 0))
        block.add_line((1, 0), (6, 0))
        model.add_blockref("Symbol", (10, 5), dxfattribs={"layer": "Symbols", "rotation": 90})
        doc.layers.get("Hidden").off()
        model.add_line((0, 0), (1, 1), dxfattribs={"layer": "Hidden"})
        doc.layout().add_line((0, 0), (1, 1), dxfattribs={"layer": "Paper"})
        doc.saveas(Path(folder) / "external.dxf")
        subprocess.run(
            ["cargo", "test", "--locked", "dxf"],
            cwd=Path(__file__).resolve().parents[1],
            env={**os.environ, "CIVILCAD_DXF_TEST_DIR": folder, "CIVILCAD_DXF_FIXTURE": folder},
            check=True,
        )
        files = sorted(set(Path(folder).glob("*.dxf")) - {Path(folder) / "external.dxf"})
        assert files, "No DXF samples produced"
        for file in files:
            check(file)
