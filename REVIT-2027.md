# CivilCAD workflow coverage against Revit 2027

The target is full workflow parity. The comparison is incomplete. This is a working inventory, and no discipline has passed a complete side-by-side acceptance test.

Use [Autodesk’s feature overview](https://www.autodesk.com/products/revit/features) for the main disciplines, [Revit 2027 release documentation](https://help.autodesk.com/cloudhelp/2027/ENU/Revit-WhatsNew/files/GUID-C81929D7-02CB-4BF7-A637-9B98EC9EB38B.htm) for version-specific work, and [multi-discipline coordination](https://help.autodesk.com/cloudhelp/2027/ENU/Revit-Collaborate/files/GUID-6324F0AF-48A7-4669-B1F7-D0B37440A29C.htm) for linked-model review. Release notes alone cannot establish coverage.

| Area | CivilCAD evidence | Remaining examples |
| --- | --- | --- |
| Building model | Opening, wall-type, compound-layer, room and slab examples. Model validation, persistence and history tests. | Roofs, ceilings, curtain systems, stairs, railings, ramps and site modelling |
| Structure | Frame, columns and isolated footing examples. Tests for column constraints, beam hosts, copied floors, connected deletions and undo. | Wall and pile foundations, sloped and curved framing, trusses, reinforcing, steel detailing and analytical models |
| Reusable elements | Shared wall types and project material library | Parametric family editing, loading and nesting, instance and type parameters across categories |
| Documentation | Aligned dimensions, reference grids, sections, elevations, A3 PDF output, room and column schedules | Project browser, named views, templates, crop regions, reusable title blocks, sheet composition, revision management |
| Coordination | Checks within each level for parallel wall overlap, framing, openings and misplaced room labels. CSV issue list. | Linked models, configurable category pairs, cross-level tests, issue assignment and synchronisation |
| Exchange | IFC4 export read by IfcOpenShell on the example set. Check geometry, quantities and relationships with the command below. | IFC import and round-trip editing, RVT/RFA interoperability, DWG exchange, georeferencing |
| Collaboration | Local file change detection | Worksets, ownership, central models, synchronisation and cloud collaboration |
| Mechanical, electrical and plumbing | No working discipline system yet | Connectors, routing, circuits, spaces, zoning, sizing and schedules |
| Analysis, visualisation and automation | Orthographic orbit, four corner presets, top and bottom views, floor and element isolation, and shaded, hidden-line and X-ray styles | Below-model orbit, perspective, rendering, energy and daylight analysis, programming interfaces and visual scripting |

The [isolated foundation workflow](https://help.autodesk.com/cloudhelp/2027/ENU/RevitLT-StructEng/files/GUID-887EAFE1-12D3-4F63-B906-732723B0B367.htm) has plan placement, column and grid subsets, presets and bottom elevations. Direct 3D placement and persistent elevation tags remain open. The IFC check verifies pad volumes, placement and column relationships.

[Autodesk’s view navigation guide](https://help.autodesk.com/cloudhelp/2027/ENU/RevitLT-DocumentPresent/files/GUID-A3F4A7B5-225F-46D2-99D3-4C9771282DCA.htm) describes Shift + middle drag and an object or model pivot. Rune gesture tests use `examples/frame.json` to check pan, orbit around a column selected in plan, preset recovery and return to plan. Orbit stays above the horizon. A ViewCube remains open.

[Autodesk’s selection guide](https://help.autodesk.com/cloudhelp/2027/ENU/Revit-GetStarted/files/GUID-8601938A-D791-4295-9383-63942B16EA1E.htm) covers single selection, highlighting, cycling and selection sets. The `select_in_3d` tests exercise single selection of visible walls, slabs, columns, beams and footings, Properties, undo and selection transfer to plan. The `hover_cycle` tests use `examples/slab.json` to preview a slab behind a wall, cycle in both directions and commit with a click. The picker prioritises exact hits over edges within three logical points. Multiple selection, selection of individual doors and windows, linked elements and plan-view cycling remain open.

## Verification

Run `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo fmt --check`. Run `uv run --no-project --with ifcopenshell python scripts/check_ifc.py` for independent IFC checks. The script exports each example into a temporary directory and checks its schema, unique identifiers and element geometry. It also checks specific opening volumes, materials and support relationships.

For each workflow, keep a reproducible example, check failure cases, confirm save and reopen, and inspect the relevant plan, section, 3D and export outputs. Record independent application results separately. An internal test passing does not establish matching behaviour in Revit.
