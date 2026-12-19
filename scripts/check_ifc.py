"""Run with uv run --with ifcopenshell scripts/check_ifc.py after cargo test."""
import math
from pathlib import Path
import os
import subprocess
import tempfile

import ifcopenshell
import ifcopenshell.geom
import ifcopenshell.util.shape
import ifcopenshell.validate


def check(path):
    model = ifcopenshell.open(str(path))
    assert model.schema == "IFC4"
    logger = ifcopenshell.validate.json_logger()
    ifcopenshell.validate.validate(model, logger)
    assert not logger.statements, (path, logger.statements[:2])
    roots = model.by_type("IfcRoot")
    assert len({item.GlobalId for item in roots}) == len(roots)
    settings = ifcopenshell.geom.settings()
    volumes = {}
    for obj in model.by_type("IfcElement"):
        shape = ifcopenshell.geom.create_shape(settings, obj)
        volume = ifcopenshell.util.shape.get_volume(shape.geometry)
        assert math.isfinite(volume) and volume > 0, (path, obj, volume)
        volumes[obj.id()] = volume
    if path.stem == "railings":
        flight, = model.by_type("IfcStairFlight")
        rails = {r.Tag: r for r in model.by_type("IfcRailing")}
        assert set(rails) == {"ST21-Left", "ST21-Right"}
        for tag, y in [("ST21-Left", 3.49), ("ST21-Right", 2.51)]:
            rail = rails[tag]
            assert rail.PredefinedType == "GUARDRAIL"
            connection, = rail.ConnectedFrom
            assert connection.RelatingElement == flight
            shape = ifcopenshell.geom.create_shape(settings, rail)
            vertices = ifcopenshell.util.shape.get_vertices(shape.geometry)
            assert math.isclose(vertices[:, 2].min(), 3 / 17, abs_tol=1e-6)
            assert math.isclose(vertices[:, 2].max(), 3.95, abs_tol=1e-6)
            assert math.isclose(vertices[:, 1].min(), y - 0.025, abs_tol=1e-6)
            assert math.isclose(vertices[:, 1].max(), y + 0.025, abs_tol=1e-6)
            # Each tread carries two balusters with their tops cut to the rail.
            expected = 4.48 * 0.05**2 + 32 * 0.032**2 * (0.9 + 1.5 / 17)
            assert math.isclose(volumes[rail.id()], expected, abs_tol=1e-6)
    if path.stem == "stairs":
        assert not model.by_type("IfcRailing")
        flight, = model.by_type("IfcStairFlight")
        assert flight.PredefinedType == "STRAIGHT"
        assert (flight.NumberOfRisers, flight.NumberOfTreads) == (17, 16)
        assert math.isclose(flight.RiserHeight, 3 / 17, abs_tol=1e-8)
        assert math.isclose(flight.TreadLength, 0.28)
        shape = ifcopenshell.geom.create_shape(settings, flight)
        assert math.isclose(max(shape.geometry.verts[2::3]), 3 * 16 / 17, abs_tol=1e-6)
        slabs = {s.Tag: s for s in model.by_type("IfcSlab")}
        assert math.isclose(volumes[slabs["20"].id()], (85.8 - 4.48 * 1.1) * 0.25, abs_tol=1e-5)
        assert math.isclose(volumes[slabs["22"].id()], 85.8 * 0.2, abs_tol=1e-5)
    if path.stem == "gable":
        walls = {w.Tag: w for w in model.by_type("IfcWall")}
        wall = walls["3"]
        shape = ifcopenshell.geom.create_shape(settings, wall)
        assert math.isclose(max(shape.geometry.verts[2::3]), 3 + 4/math.sqrt(3), abs_tol=1e-6)
        expected = 7.8 * 0.2 * (3 + 2.05/math.sqrt(3))
        assert math.isclose(volumes[wall.id()], expected, abs_tol=1e-5)
        net = 11 * 0.2 * (3 + 0.1/math.sqrt(3)) - (1.3**2 + 2*0.9*2.1) * 0.2
        assert math.isclose(volumes[walls["1"].id()], net, abs_tol=1e-5)
    if path.stem == "roof":
        roof, = model.by_type("IfcRoof")
        assert roof.PredefinedType == "HIP_ROOF"
        assert math.isclose(volumes[roof.id()], 12.1 * 8.9 * 0.2, abs_tol=1e-5)
        shape = ifcopenshell.geom.create_shape(settings, roof)
        elevations = shape.geometry.verts[2::3]
        assert math.isclose(min(elevations), 3 - 0.45 / math.sqrt(3), abs_tol=1e-6)
        assert math.isclose(max(elevations), 3.2 + 4 / math.sqrt(3), abs_tol=1e-6)
    if path.stem == "footings":
        pads = model.by_type("IfcFooting")
        assert len(pads) == 6
        for pad in pads:
            assert pad.PredefinedType == "PAD_FOOTING"
            assert math.isclose(volumes[pad.id()], 1.35, abs_tol=1e-5)
            assert len(pad.ConnectedTo) == 1
            assert pad.ConnectedTo[0].RelatedElement.is_a("IfcColumn")
            shape = ifcopenshell.geom.create_shape(settings, pad)
            elevations = shape.geometry.verts[2::3]
            assert math.isclose(min(elevations), -0.5) and max(elevations) == 0
    if path.stem == "angled-box":
        # The saved box shows just the crossing. The exchange model must
        # include both 10 m spans cut at the support faces and all columns.
        assert len(model.by_type("IfcColumn")) == 4
        expected = {"5": 10 - 0.4 / 0.8, "6": 10 - 0.4 / 0.6}
        for beam in model.by_type("IfcBeam"):
            length = expected.pop(beam.Tag)
            assert math.isclose(volumes[beam.id()], length * 0.3 * 0.5, abs_tol=1e-5)
        assert not expected
    if path.stem == "beam-ends":
        expected = {"8": (-4.8 + 0.0127, -0.2 - 0.025), "9": (0.2 - 0.05, 4.8)}
        for beam in model.by_type("IfcBeam"):
            left, right = expected.pop(beam.Tag)
            shape = ifcopenshell.geom.create_shape(settings, beam)
            x = ifcopenshell.util.shape.get_vertices(shape.geometry)[:, 0]
            assert math.isclose(min(x), left, abs_tol=1e-6)
            assert math.isclose(max(x), right, abs_tol=1e-6)
            assert math.isclose(volumes[beam.id()], (right - left) * 0.15, abs_tol=1e-6)
        assert not expected
    if path.stem == "frame":
        assert len(model.by_type("IfcRelConnectsElements")) == 14
        # Four 5 m bays meet the 400 mm faces, three 6 m bays the 600 mm faces.
        clear_volume = (4 * 4.6 + 3 * 5.4) * 0.3 * 0.5
        for beam in model.by_type("IfcBeam"):
            shape = ifcopenshell.geom.create_shape(settings, beam)
            vertices = ifcopenshell.util.shape.get_vertices(shape.geometry)
            axis = max((0, 1), key=lambda i: max(vertices[:, i]) - min(vertices[:, i]))
            ends = sorted(vertices[:, axis])
            supports = [rel.RelatingElement for rel in beam.ConnectedFrom]
            assert len(supports) == 2
            bounds = []
            for column in supports:
                shape = ifcopenshell.geom.create_shape(settings, column)
                points = ifcopenshell.util.shape.get_vertices(shape.geometry)[:, axis]
                bounds.append((min(points), max(points)))
            left, right = sorted(bounds)
            assert math.isclose(ends[0], left[1], abs_tol=1e-6)
            assert math.isclose(ends[-1], right[0], abs_tol=1e-6)
        for kind, count, volume in [("IfcBeam", 7, clear_volume), ("IfcColumn", 6, 5.184)]:
            objects = model.by_type(kind)
            assert len(objects) == count
            assert math.isclose(sum(volumes[o.id()] for o in objects), volume, abs_tol=1e-5)
    if path.stem == "compound-walls":
        layers = model.by_type("IfcMaterialLayerSet")[0].MaterialLayers
        assert [layer.Material.Name for layer in layers] == ["Plaster", "Masonry", "Plaster"]
        assert [layer.LayerThickness for layer in layers] == [0.03, 0.25, 0.01]
    if path.stem == "precision":
        wall = next(w for w in model.by_type("IfcWall") if w.Tag == "1")
        shape = ifcopenshell.geom.create_shape(settings, wall)
        vertices = ifcopenshell.util.shape.get_vertices(shape.geometry)
        for axis, (low, high) in enumerate([(-1.987, 2.048), (-1.583, -1.383), (0, 3)]):
            assert math.isclose(min(vertices[:, axis]), low, abs_tol=1e-6)
            assert math.isclose(max(vertices[:, axis]), high, abs_tol=1e-6)
        assert math.isclose(volumes[wall.id()], 4.035 * 0.2 * 3, abs_tol=1e-6)
    if path.stem == "openings":
        assert len(model.by_type("IfcRelVoidsElement")) == 4
        assert len(model.by_type("IfcRelFillsElement")) == 4
        wall = next(w for w in model.by_type("IfcWall") if w.Tag == "1")
        net = (11 * 3 - 2 * 0.9 * 2.1 - 1.3 * 1.3) * 0.2
        assert math.isclose(volumes[wall.id()], net, abs_tol=1e-5)
    print(path.name, len(volumes), "solids")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        subprocess.run(
            ["cargo", "test", "--locked", "ifc::tests::export_examples"],
            env={**os.environ, "CIVILCAD_IFC_TEST_DIR": folder},
            check=True,
        )
        files = sorted(Path(folder).glob("*.ifc"))
        assert files
        for path in files:
            check(path)
