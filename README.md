# CivilCAD

## Run the desktop app

Install Rust with [rustup](https://rustup.rs/). On Ubuntu, install the graphics development libraries before building.

```sh
sudo apt-get install libfontconfig-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libvulkan1
```

On Linux, the app needs a Vulkan driver. On Windows, install the Visual Studio Build Tools with the C++ desktop workload. On macOS, install the Xcode Command Line Tools with `xcode-select --install`.

```sh
cargo run --locked --release
```

To pan, drag with the middle mouse button or hold Space and drag in the focused drawing. Scroll or pinch to zoom around the pointer. Use **Reset** to return to the origin. The drawing uses the full width of the window.

## Use the ribbon

CivilCAD uses [Rune](https://github.com/anomalyco/rune) for the desktop window, controls and drawing canvas. The black-and-white ribbon keeps **File**, **Save**, **Undo**, **Redo** and **Select** in the same place on every tab. **File** starts a new project (⌘/Ctrl N), opens one (⌘/Ctrl O) or saves under another name (⌘/Ctrl ⇧ S). Scroll horizontally over a long group of tools, or use the mouse wheel over the ribbon.

| Tab | Tools |
| --- | --- |
| Draw | Walls, wall type presets, hosted doors and windows |
| Structure | Columns, beams, footings, automatic framing and column schedule |
| Modify | Align, move, copy, resize, offset, set length, trim, split, join and delete |
| Materials | Core materials, finish layers and level takeoffs |
| Annotate | Measure, aligned dimensions and reference axes |
| Levels | Floors, underlays, elevation, wall constraints and quantities |
| Rooms | Room labels, boundary review, slabs and schedules |
| View | Elevations, sections and model review |
| Export | IFC4 model, CSV schedules and A3 PDF sheets |

Selecting a wall, column, beam, footing or room opens **Properties** on the right. A temporary wall dimension appears if the wall has no dimension yet. Choose **Modify → Set length** to edit it or **Annotate → Dimension wall** to place a permanent annotation. Properties floats over the right edge of the drawing, so opening or closing it never moves the model. Click a number between **−** and **+** to type an exact value, then press Enter. Escape keeps the old value.

The bar above the drawing holds the level switch and says what the next click does. While a tool is active it also shows **Done · Esc**. Escape goes back one step at a time: it drops the pending point, then leaves the tool, then clears the selection.

The bottom bar switches between **Plan**, **3D** and **Elevation**. These buttons stay put, and the options beside them belong to the current view. In a plan they are **Ortho**, **Snaps** and the drawing step. **Fit** and the zoom percentage are on the right. Click the percentage to return to 100% zoom. Snaps controls attraction to geometry and axes. Use the millimetre picker beside **Snaps** to choose a drawing step from 1 to 1,000 mm. The default is 100 mm. Turning off Snaps leaves this step active. Typed dimensions use whole millimetres regardless of the step. Open `examples/precision.json` to inspect a 4.035 m × 3.027 m plan. Choose the direction for elevations and section cuts under **View**, or beside the view switch while an elevation is open. In 3D, choose a viewing corner and toggle **Level only**. Use **Plan** or Escape to return.

Use the dropdowns to select one preset, item or report at a time. On systems without native Rune menus, click the next-option arrow to cycle. Under **Export**, select a schedule or sheet set, then choose **Export CSV** or **Export PDF**. The IFC4 button exports the complete model directly.

The bottom bar shows CivilCAD’s CPU and resident RAM use, sampled once per second. CPU usage of 100% represents one core. CSV and PDF exports go to the system Downloads folder. Repeated exports add a number to the filename. A message over the drawing confirms each export and offers **Show in folder**. Confirmations disappear after eight seconds. Problems stay until you dismiss them.

Switching tabs keeps your selection. Select a wall in the plan to enable wall editing. White buttons indicate active tools.

## Connect two levels with a straight stair

Open `examples/stairs.json`. In **3D**, toggle **Level only** to see the flight, then turn it off and switch to **Top** to inspect the opening. Open section **S10** for the stair profile.

1. Choose **Draw → Stair** on the lower level. If this is the highest level, use **Add level above** to create the destination.
2. Set width, tread depth and maximum rise. The preview uses the next level’s elevation to calculate equal risers. The upper floor serves as the last step.
3. Click the centre of the first riser and point uphill. Click again to set the direction. Ortho constrains the heading. The tread depth and riser count determine the length.
4. Select the flight in plan or 3D to edit dimensions, reverse direction, reposition or toggle the upper slab opening. Escape cancels repositioning. Changing the level gap recalculates the flight and opening.

The opening must lie strictly within one upper room without touching another hole. Inspect the opening status in Properties. If a cut cannot be made, the slab remains solid there. Room areas stay unchanged. Slab quantities, sections, plans and IFC4 use the cut geometry.

This covers straight runs and level-driven riser calculation from [Autodesk’s Revit 2027 stairs tutorial](https://help.autodesk.com/view/RVT/2027/ENU/?guid=GUID-842A4DB6-4CA1-4ECD-9009-962769FFB19C). The model uses a stepped underside. Landings, multi-run stairs and headroom checks are still open. Dimensions are modelling inputs without code compliance checks.

### Add railings to stairs

Open `examples/railings.json` and choose **3D → Level only** or section **S10**. For a new flight, **Draw → Stair** starts with railings on both sides. Choose **Left**, **Right** or **None** in the ribbon. Left and right are relative to walking up the stair. Reversing a flight moves a single-sided rail to the other physical edge.

Select a flight or its railing in plan or 3D and open **Properties → Railings**. Choose open posts or two balusters per tread. Set the rail height above the line through the tread nosings and the inset from each tread edge to the rail centre. The rail follows edits to the flight and its levels. Choose **Flight** to return to the stair controls.

CivilCAD supports the tread-mounted portion of [Autodesk’s Revit 2027 stair railing workflow](https://help.autodesk.com/view/RVT/2027/ENU/?guid=GUID-1BE1E53A-4123-4068-B6EF-FFC64DE6A813). Railings share the host stair’s selection and history. IFC4 exports each side as an IfcRailing connected to the IfcStairFlight. Older flights start without railings. Stringer mounting, free-standing rails, opening perimeter guards and custom profiles remain open. These presets have no compliance checks.

## Model a roof by footprint

Open `examples/roof.json` and switch to **3D** or open section **S10** to inspect a hip roof. To create one in plan, choose **Draw → Roof**, set the shape, pitch and overhang, then click opposite corners of a rectangle at least 500 mm wide and deep. **Use wall extents** takes the bounding rectangle of all walls on the current level. The base defaults to the tallest wall height or 3 m on an empty level.

Select a roof edge or ridge in plan, or a face in 3D. In **Properties**, switch between hip, gable, shed and flat forms. X and Y indicate the ridge direction for gables and the direction of rise for sheds. Adjust the base height at the footprint, vertical thickness and overhang. Surface area includes the sloping overhang. Volume uses vertical thickness. Roofs appear on plan, elevation, section and 3D sheets and export as IFC4 roof solids.

Footprints are axis-aligned rectangles. Wall extents are sampled at placement. Moving walls later leaves the roof footprint in place.

### Attach wall tops

Open `examples/gable.json` and select the roof in **3D**. Change the pitch and watch the gable ends follow it. In **Properties**, use **Detach** to restore the previous wall heights or level constraints. **Attach** links all eligible unlinked walls in one undoable edit. For a single wall, select it and use **Attach top** to choose a roof or detach it.

CivilCAD implements part of Autodesk’s [Attach Walls to Other Elements](https://help.autodesk.com/cloudhelp/2027/ENU/RevitLT-ArchDes/files/GUID-ED60CE62-B955-45E9-9D7D-00F1552D858C.htm) workflow. It supports wall tops and same-level roofs. The full wall width must fit beneath the roof and the lowest point must clear the highest opening by 100 mm. Roof edits that would break a link are rejected. Deleting the roof or moving a wall outside its coverage releases the link. Copying a level preserves links to the copied roof.

The wall CSV retains the original constraint height and reports gross and net volumes from the sloping profile. Material totals apportion that volume by layer width. IFC4 exports the shaped walls with opening voids. The attachment itself stays in the CivilCAD project.

## Model structural columns

Open the two-level example with `cargo run --locked -- examples/columns.json`. The ground floor has six rectangular columns and a saved section. **Fit** on the bottom bar frames the active floor, grids and visible underlay.

1. Select a size under **Structure** and choose **Column**, or press **K** to use the current size. Click to place column centres and press Escape to finish. **Place at grids** fills all horizontal and vertical grid intersections in one undo step, skipping occupied positions. The limit is 400 intersections per operation.
2. Select a column to change its dimensions or top constraint. Use **M** to move, **C** to copy, **R** to rotate 90° or Delete to remove it. **Copy aligned to level above** keeps its centre and assigns a new ID. Columns on the same floor cannot overlap each other.
3. A new column extends to the next level when the gap is 100–20,000 mm. Moving either level updates its height. **Unlink top** keeps the current height and enables manual editing. On the highest floor, a new column starts at 3 m.
4. In **Levels**, switch to Upper and choose **Below** to trace the ground floor. The grey outlines provide snaps to wall ends and column centres. Only the active floor is editable. Underlays are temporary and excluded from exports.
5. Choose **Structure → Column schedule** to review all levels. Click a heading to sort and a row to locate the instance and edit its properties. **Export → Columns** exports all instances to Downloads with coordinates, dimensions, constraints and volumes. Columns also appear in 3D, elevations, sections and drawing sheets.

Columns are axis-aligned geometric elements. They do not define room boundaries, reduce slab quantities or perform structural analysis.

## Frame a floor

Try `cargo run --locked -- examples/frame.json`. Choose **Structure → Beam** (B) and click two columns. Keep clicking to chain spans or press Escape to finish. **Frame columns** connects neighbours along common X and Y axes on the active floor. Existing pairs and supports below 500 mm are skipped. Undo removes a whole batch.

A new beam is 300 mm wide and 500 mm deep. Select its outline between supports and use Properties to edit the section. Beams follow moved supports and sit at the lower column top. Deleting a supporting column removes its connected beams in the same undo step. **Copy to top** remaps the connections. Beam ends meet the column faces crossed by the centreline. Moving, resizing or rotating a column updates both the geometry and the quantities. A skew beam uses a flat cut on each face and can overhang a corner. **Export → Beams** includes the centre-to-centre span and gross volume alongside the cut length and cut volume shown in Properties. In the frame example, B8 spans 5 m between centres and measures 4.6 m between faces.

If touching columns or crossed cuts leave no usable beam, **View → Review model** flags the join. The beam keeps its centre-to-centre geometry in views and exports until the supports are corrected. Its cut quantities stay blank.

### Adjust beam ends

Choose **Structure → New beam cutbacks** to set the start and end gaps for subsequent beam chains and automatic framing in this session. Both default to 12.7 mm. Existing beams keep their settings. Beams from earlier files start flush.

Select a beam and click **Join cutbacks** in Properties. The start and end labels identify the supporting columns. Positive values shorten the beam along its axis. Negative values extend it and can overlap a support. Values use 0.1 mm increments up to 20,000 mm in either direction. **Flush** sets both fields to zero. Choose **Apply** to commit.

In 3D, select multiple beams to adjust them together. Leave a field blank to keep each beam’s current value. If any beam would collapse, the whole edit is rejected. Undo reverts a batch in one step.

Try `examples/beam-ends.json`. B8 has a 12.7 mm start gap and a 25 mm end gap. B9 extends 50 mm into its first support.

## Place isolated footings

Try `cargo run --locked -- examples/footings.json`. Choose **Structure → Footing** and select a width, depth and thickness preset. Click in the plan for a single pad. **At columns** or **At grids** previews a batch. Click columns or grid lines to toggle targets, then press Enter to place or Escape to cancel. Occupied positions are skipped. Undo reverses the whole batch.

A centred pad links to an existing column and follows it. Select the pad outside the column outline to edit its size, detach it, or read its bottom elevation. Deleting a column leaves its footing freestanding. Use M to move a freestanding pad or C to copy a pad. The pad top follows the level. **Export → Footings** writes dimensions, elevations, host IDs and volumes to CSV. These are geometric presets only.

## Review and exchange

Choose **View → Review model** to check each level for overlapping parallel walls, columns or beams obstructing openings, beams intersecting without shared supports, columns crossing beam interiors and unassigned room labels. Select a row to locate the issue. **Export → Model issues** exports the report. These geometric checks exclude cross-level clashes and structural analysis.

**Export → IFC4 model** writes the current model to Downloads as `project.model.ifc`. The export contains storeys, wall types and material layers, walls and opening relationships, simple door and window panels, slab geometry, columns, beams and their connections. Rooms carry names and gross areas without space solids. Identifiers for persistent elements are based on the project path and element IDs. Moving the project changes these identifiers. Use the native JSON file for editing. IFC import is pending.

## Draw a floor plan

Try the example with `cargo run --locked -- examples/openings.json`. It contains four walls, three doors and a window. Save a copy first if you want to keep the example unchanged.

Launch with an optional project path, for example `cargo run --locked -- ~/house.json`. Without a path CivilCAD opens `CivilCAD.json` in your home directory. A missing file starts a new model. Use **Save** to write the model. **Edited** beside the file name indicates changes since the last save. Closing the window, starting a new project or opening another one asks before discarding them. If the file has changed on disk, saving is blocked to avoid overwriting it. Use **File → Save as** to keep your version.

1. Choose **Wall** (W). Click the first point and then successive endpoints. **Chain** starts on. Turn it off to pick two points per wall. Changing this option preserves the current start point. **New start** discards the pending segment and keeps Wall active. Neither control changes walls already placed. The **Ortho** toggle (O) starts enabled. Turn it off for free-angle drawing and resizing. Points snap to the selected drawing grid and attract to compatible wall endpoints within eight screen pixels. When drawing, resizing, moving, copying or measuring, a triangle marks the exact midpoint of a wall on the active floor or visible underlay. Endpoints take precedence at the same location. Half-millimetre midpoints are skipped. Use **Measure** to attach a dimension to the midpoint on the active floor. Angles are measured counterclockwise from positive X. Try `examples/angled.json` for a six-wall plan with a diagonal door and window. The background grid adapts to zoom independently. Press Escape to stop.
2. Choose **Select** (V) and click a wall. Change its width and height in **Properties**. **Move** (M) and **Copy** (C) place the wall by its original start point. **Resize** (R) moves its end using the current drawing mode. Turn Ortho off before resizing a diagonal wall. Click to commit or press Escape to cancel. Delete removes the selection.
3. Select **Draw → Door** or **Window** and click any wall. An outline marks the opening. A cross indicates an overlap or insufficient clearance. Keep clicking to place more openings. Click the active button again or press Escape to finish.
4. Choose an opening by ID in **Properties**. Offset measures the distance from the wall's highlighted start point to the opening center. Adjust offset, width, height and window sill in 100 mm increments, or click a value to type it. **Flip hinge** and **Flip swing** change the plan symbol. **Remove opening** leaves its wall in place.
5. Use **+ Level** to add an empty floor or **Copy to top** to duplicate the active floor with new wall, opening and column IDs. Both commands place the new floor 3 m above the highest one. Choose **3D** to preview the building. The active floor appears brighter. Drag in 3D or hold Shift and drag the middle mouse button to orbit. Middle drag alone pans. Select a column, footing, beam or wall in plan before opening 3D to orbit around its centre. With no selection the pivot is the centre of the visible model. Use the view picker to restore a fitted isometric view or choose **Top** for a north-up overhead view. **Bottom** shows undersides with south up. Drag to pan in Bottom view, or select another preset to resume orbiting. **Level only** isolates the floor you choose in **Levels**. **Fit** frames visible geometry. Press Escape to restore the plan view.
6. Check the live quantities in **Levels**. Under **Export**, choose **Walls** or **Openings** to create `house.walls.csv` or `house.openings.csv` in Downloads. Match rows by WallID.

Doors start at 900 × 2100 mm. Windows start at 1200 × 1200 mm with a 900 mm sill. Leave at least 100 mm of wall above each opening and a positive gap between openings and at both wall ends. Resizing keeps offsets measured from the start. Copying a wall assigns new IDs to the wall and its openings. Swing direction is relative to travel from the wall start toward its end. The 3D preview displays cutouts only.

In **3D**, open **View → Visual style** and choose **Hidden line** for monochrome edges with surfaces behind the model concealed. Choose **X-ray** for translucent surfaces and visible edges behind them, or **Shaded** for opaque surfaces. Your current selection and view angle carry between styles.

In **3D**, hover over a wall, column, beam, footing or slab to see its outline, ID and level. When several elements overlap, keep the pointer still and press Tab to preview the next element or Shift+Tab to go back. The status bar shows your position in the list. A click selects the previewed element and opens **Properties**. Drag to orbit around the selection. Property edits update the model in place. **Show in plan** centres the selected wall or structural member for plan editing. Commands that need a plan point, such as Move, switch to plan automatically. Click empty space or press Escape to deselect. A second Escape returns to plan.

### Inspect a group in 3D

1. Ctrl-click or Command-click to add elements. Shift-click removes them. Use Ctrl+A or Command+A to select all elements in the 3D view. In **Properties**, choose **Only** beside a category to narrow the selection.
2. **Zoom to selection** fits the whole selection at the current angle. Under **Temporary visibility**, leave **Selection** active to target those instances, or choose **Categories** to include all currently displayed instances of the same categories.
3. **Isolate** keeps the targets visible while you inspect individual members. Choose **End isolation**, click empty space or press Escape to leave isolation. **Hide** removes the targets from the view until you use **Show hidden** in the bottom bar or leave 3D. **Fit** frames the remaining geometry.

These filters affect 3D display and picking only. Project files, schedules and exports keep the complete model.

### Cut a 3D section box

Select an element in plan or a group in 3D and choose **Selection box** in Properties. The box includes 100 mm of space around the selection. Nearby elements are cut at the box faces. Only visible portions can be picked.

Drag a square handle to move one face. In **View → Section box → Edit**, choose an axis for exact limits in metres, rounded to 1 mm. X and Y follow the box axes through the project origin. Z stays at project elevation. Top and Bottom views show only X and Y face handles. **Fit** brings all faces back into view.

Drag the round handle to turn the box about its vertical centreline. For an exact angle, choose **Rotate** in the same menu. Positive angles run counterclockwise from project X. **Reset rotation** returns to project axes. With one wall or beam selected, choose **Align and fit to selection** to frame it along its length. Try **View → Home** in `examples/angled-box.json` to inspect two crossing beams.

Toggle **Box handles** in the bottom bar for an unobstructed view. **Clear box** restores full extents and keeps temporary visibility settings. Saving a 3D view remembers the box and reopens it with handles hidden. Try **View → Corner joint** from the saved view menu in `examples/views.json`. The box affects the 3D view only. Schedules and exports retain the full model.

### Save and reopen a 3D view

Open `examples/views.json` and choose **View → Home** for the whole frame. Use the view menu to switch to **Footings below**. The same menu opens saved views from plan.

In 3D, adjust the angle, zoom, pan, visual style and level. Choose **View → Save view** (or **Save as**), enter a unique name and choose **Apply**. **Set as Home** makes the view available in one click on the View tab. **Include visibility** records which existing elements are hidden or outside your isolation. New elements remain visible. Save the project to keep your views on disk.

Use **Edit** to rename the current view, change Home or delete the view. Turn on **Update view** to replace its framing and display settings. Undo and redo cover these edits.

## Share wall widths across levels

Open `examples/wall-types.json` to try two linked partitions. Select a wall and open **Wall type** under Properties. Choose **New type**, enter a unique name of up to 20 printable ASCII characters and choose **Create and assign**. The type starts with the selected wall’s width. Select another wall and choose the type to apply that width.

**Shared core width** shows how many walls will change across all floors. Use − or + to change them together, or choose **Detach** before changing just one wall. **Rename** updates the type throughout the project. Undo restores the entire change. Copies and split segments retain their type. Height, openings and top constraints remain specific to each wall.

To draw more walls of the same type, select one and press **W**. While drawing, click the type button on **Draw** or press **T** to cycle through the project’s types and the independent 200 mm default. The preview uses the displayed width. You can switch between segments without breaking the chain. With no wall selected, **W** reuses the last drawing choice in this session.

Projects with wall types include a **WallType** column in the wall CSV. Independent walls leave the field blank. Unused types remain available for reassignment.

## Assign wall materials and calculate quantities

Select a wall with a named type, open **Materials** and choose **New material**. Enter a unique name and optionally a whole-number density in kg/m³. Choose **Create and assign** to update all walls of this type across the project. Other types can reuse the same material. **Edit** updates the material everywhere it is used. Choose **Unassigned** to clear the assignment for just the current type.

Open **Materials** to see the current level grouped by material. **Export → Materials** writes `.materials.csv` in Downloads with one row per level and material. Walls without a material appear under Unassigned. Missing densities leave mass blank.

The calculation deducts through-openings in proportion to each layer’s thickness and multiplies the net volume by density before rounding. A material used on both faces counts once per wall. Slabs and wall intersection corrections are excluded. The density in `examples/materials.json` is illustrative.

## Build a compound wall

Try `examples/compound-walls.json`. Select a partition and open **Materials** to see **3 layers · 290 mm**. The example has a 250 mm masonry core with 30 mm and 10 mm plaster layers. Changes apply to every wall of this type.

- **+ Left** and **+ Right** add a 10 mm outer layer. Sides are relative to the drawing direction. The list runs from the core outward.
- Choose a finish and use **Flip side** to switch it, use **−** and **+** for 5 mm changes, or **Remove** to delete the layer. The minimum layer is 5 mm, minimum core is 50 mm and maximum overall width is 1,000 mm.
- Pick the material for the selected finish. For a new finish, use **Core material → New material → Add to library only** first.
- Zoom in to see internal boundaries on the floor plan. A3 plan exports include them too. The wall centreline stays fixed as the overall width changes. Compound walls must run in the same direction to join. Section cuts show the layers. The 3D preview shows the overall wall only.

## Place reference grids

Open `examples/grids.json` or press **G** in a plan. Click to place numbered vertical axes. Press **R** or choose **Horizontal** to place lettered axes. Escape ends placement. Choose a grid from **Annotate → Edit annotation**. Choose **Move** and click a new position, or **Remove** to delete an axis. Undo and redo apply to grid changes.

Reference grids appear on every floor plan and A3 plan sheet. While drawing, points snap to nearby axes or their intersections. Nearby wall endpoints take priority. Grid positions are shared by all levels. Moving a grid leaves existing walls and dimensions in place. Check labels for overlap on closely spaced axes.

## Align elements in plan

Choose **Modify → Align** or press **A**. Click a grid, wall or beam axis. Hover over a target to preview its new outline and displacement, then click to apply. Pick more targets against the same reference, press **A** for a new reference, or finish with **Esc**. Undo reverses one target at a time.

The **wall preference** menu offers **Wall centreline**, **Wall face**, **Core face** and **Core centre**. Pick near the desired side for a face. The dashed guide shows the reference. Change the preference after picking it to align a different part of the target wall. The reference stays fixed. CivilCAD remembers the preference until you close the app. When a wall covers a grid, pick the grid beyond the wall.

- Parallel walls move with their openings. For a crossing wall, click near the end to trim. If the reference is beyond the wall, the nearer end extends. Doors and windows keep their world positions to the nearest millimetre when resizing.
- A column moves with its linked footing. Moving a parallel beam moves both supporting columns, their linked footings and connected framing. Click a freestanding footing to move it independently.
- Lines extend beyond their visible ends. Align rejects off-grid intersections, overlapping parallel walls, blocked supports, cuts through hosted openings and collapsed dimensions. Check junctions after moving walls. Align makes a one-time edit unless you enable a grid lock.

### Lock alignment to a grid

In **Modify → Align**, pick a grid and turn on **Lock to grid** before clicking the targets. Click an already aligned element to lock it in place. The setting applies to the current reference. Save the project to retain the constraints.

Use **Annotate → Edit annotation** to choose that grid and **Move** it. Locked wall centrelines, faces, core references and ends, column centres, parallel beam axes and freestanding pads follow the grid across storeys. A beam moves both supports and their attached footings. A blocked move leaves the grid and all targets unchanged.

Select an element and use **Unlock grid** in Properties to release its constraint, or choose the grid under **Annotate** and use **Unlock all**. Removing a grid releases its targets without moving them. Undo restores the constraints. Locking to a wall or beam as the reference is unavailable.

### Inspect grid locks in plan

Open `examples/grid-locks.json`, choose **Fit**, then **Locks** on the bottom bar. In Select mode the toggle appears only on levels containing grid or dimension constraints. Hover over a lock to highlight the element and its grid. Click the marker to select the element and unlock it in Properties. When moving a grid, the affected targets on the current level appear automatically.

Markers are view aids and stay out of exported drawings. In a crowded plan, zoom in to separate nearby markers.

## Measure and annotate a plan

Open `examples/dimensions.json` or choose **Measure** (D) in a plan. With Ortho on, the second point aligns horizontally or vertically with the first. Press **O** for a diagonal measurement. Click two points to read the distance, then press Escape to discard the measurement or click a third time to position a permanent aligned dimension. The grid interval follows the drawing step. Labels show metres rounded to the nearest millimetre. The displayed precision does not change the snap interval.

For a specific wall, select it and choose **Dimension wall**, then click to place the label. On walls with doors or windows choose **Overall length**, **Opening centres** or **Opening edges** before placing. The last two create a row ordered from the start of the wall. One Undo removes the placement. Open `examples/opening-dimensions.json` to try a row across three openings. Editing an opening in Properties updates the dimensions that reference it. Removing the opening removes those spans. New openings require a new row. Opening spans are measured values and do not drive edits or locks.

A snapped wall endpoint follows its wall when it moves or changes length. If both ends match the same wall, both anchors follow that wall. Other shared corners use the first matching wall on the level. Free grid points stay fixed. Deleting a referenced wall deletes its dimensions. Copying a whole level rebinds dimensions to the copied walls.

Open `examples/midpoints.json` to try two midpoint dimensions. Click **4.000 m** to change the spacing between wall centres. Click **3.000 m** to set the half length of the left wall. The wall start stays fixed and the other end moves by twice the change in half length.

**Measure** and **Chain** attach to a wall midpoint when the triangle appears on the active level. A reference to an underlay stays fixed. With Snaps off, clicking the middle of a wall does not create a midpoint reference. Referenced midpoints must remain on whole millimetres. Before splitting or joining a host, select the dimension in **Annotate** and choose **Detach midpoint**. This fixes both midpoint references in place. Unlock the dimension or release EQ first if needed.

Use **Annotate** to move, flip or remove dimensions. Choose **Export → Dimensions** to write the project’s `.dimensions.csv`. The signed offset is positive to the left of the direction from the first point to the second. Measurements update with the model.

### Place a dimension chain

Open `examples/chain.json`, choose **Annotate → Chain** and click the top ends of the five walls. For a centre-to-centre chain, pick the triangles halfway along the walls instead. The first two picks set the direction. You can fill in points out of order along that line. Repeated and off-line picks are ignored. **Backspace** removes the last pick.

Press **Enter** or **Place**, then click above the walls to set the common offset. During placement, **Backspace** resumes picking. **Esc** cancels the draft. Each span becomes a separate permanent dimension with its own wall references. Undo removes the whole placement in one step.

### Lock a permanent dimension

In **Annotate → Edit annotation**, choose a dimension and click **Lock**. You can also click the padlock beside a dimension in plan when its wall or annotation is selected. Use **Locks** on the bottom bar to reveal locked dimensions. Click the closed padlock to release one.

A wall with a locked length can move without changing its length. With two walls, moving one referenced endpoint translates the other wall to preserve spacing. This can move a chain of walls in the same undo step. A fixed anchor stays in place. CivilCAD rejects edits that conflict with a locked distance or grid, including a grid move that would force an invalid length. It uses exact model coordinates even when the displayed length is rounded.

Moving or flipping the label keeps its lock. Removing the dimension or deleting its host removes the lock. Fixed-to-fixed measurements have no movable target. After moving a wall, check junctions with other walls that have no spacing constraint.

## Edit wall spacing

Open `examples/spacing.json`. In Select, click the left **4.000 m** label or choose its dimension in **Annotate → Set spacing**. Type **5000** to preview moving the middle wall. The right wall follows to preserve its locked 4 m gap. Press **F** to move the left wall instead. **Enter** or **Apply** commits the preview in one undo step. **Esc** cancels.

The moving wall and its openings translate along the measured direction. A fixed point stays put. CivilCAD checks the 1 mm model grid, other locks and parallel wall overlaps, and warns when a wall junction will separate. Unlock a locked dimension before editing it. Clicking an unlocked dimension between the ends of one wall opens the length tool.

### Equalize a row of walls

After placing the chain in `examples/chain.json`, press **Esc** and click any of the four dimension values. **Equal gaps** previews four 4 m gaps across the original 16 m span. Both outer references stay in place. **Back** restores your previous spacing input. **Apply** or **Enter** moves the interior walls once. **Apply & lock all** also fixes each distance, so a later translation carries the other walls along. Undo restores the positions and locks together.

CivilCAD follows unlocked collinear spans sharing the same endpoint references in either direction, including spans drawn separately. The option requires an unambiguous row, an exact division on the model grid and no conflicting constraints. Locks remain independent. Moving an outer wall after locking translates the row without resizing the gaps.

### Keep a row equally spaced

Choose **Keep equal** in the Equal gaps preview to link the spans. Each plan label shows **EQ** and the gap. **Apply & lock all** fixes the individual distances instead.

Open `examples/equality.json` and click any **EQ 4.000 m** label. Type **5000** and press **Enter** to resize the four gaps to 5 m each. The middle wall stays put. Choose another reference from the **Anchor** menu to change which wall stays put. Changing the anchor is an independent undoable edit. Moving the anchor translates the row. Moving another reference redistributes the row around the anchor when the resulting steps fit the 1 mm grid.

**Annotate → Release EQ** keeps the dimensions and positions. Deleting a member dimension or its host releases that group. Copying a level gives it an independent group. Conflicting locks, fixed points, off-grid steps and overlaps can prevent resizing. The grouping applies to collinear endpoint dimensions. In **Annotate**, choose an EQ dimension and set **EQ + value**, **EQ only** or **Value only**. The entire group uses that setting on screen and in PDF plans. Changing the labels leaves the constraint and numeric dimension schedule intact.

For a less crowded drawing, select an EQ dimension in **Annotate** and choose **Tick and line**, **Tick only** or **Hide interior**. The setting applies to the row in plan and on PDF sheets. Both outside witness lines and their ticks remain visible. Tick only uses a short extension on each side of the dimension line.

### Label the entire row with a formula

In **Annotate**, select an EQ dimension and choose **Formula…** from the label menu. Choose a metre or millimetre preset or type a pattern such as `{n} bays @ {gap} m`. The preview uses the current model. **Apply** aligns the row at the selected span’s offset and puts one label at the centre in both the plan and PDF. **Move** and **Flip** now affect the whole row. Click the formula to resize the gaps. Choose a standard label to return to individual values.

The pattern accepts up to 64 printable ASCII characters. Use `{n}` for the number of gaps, `{gap}` and `{total}` for metres or `{gap_mm}` and `{total_mm}` for millimetres. Include the unit in the pattern. Values are rounded for display after computing the total from geometry. The [Revit 2027 equality formula workflow](https://help.autodesk.com/cloudhelp/2027/ENU/Revit-Model/files/GUID-C929BD9A-6C9E-417C-9D26-F45DE94841A7.htm) uses dimension types. CivilCAD stores the pattern on each aligned EQ row.

## Set a wall length

Select a wall and press **L**, or choose **Set length** under a wall dimension in **Annotate**. Type whole millimetres. The drawing previews the new endpoints and measurements. Press Enter to apply, Escape to cancel, Backspace to correct a digit or Delete to clear the value. Undo restores the entire edit.

The wall start and bearing stay fixed. Other wall ends at the same corner move with the edited end. Adjacent walls can rotate. An opening that no longer fits or a wall that would collapse prevents the edit. If the requested length cannot fit the 1 mm grid along the current bearing, the editor suggests a nearby length. Angled lengths are rounded to whole millimetres.

Check the junction warning before pressing Enter. A partition ending midway along another wall can become disconnected, changing room counts and slab areas. Try previewing 16000 mm on wall 6 in `examples/dimensions.json` to see this case.

## Offset a parallel wall

Select a wall, press **P** and type the centreline distance in whole millimetres. A white preview shows the copy and a temporary dimension. Choose **Side** (F) to switch between left and right relative to the wall direction. Choose **Openings** (B) to include doors and windows. The default is a solid wall on the left. Click **Apply** or press Enter to place the new wall. Escape cancels.

The copy keeps the host level and top constraint and receives fresh wall and opening IDs. Its endpoints must fit the model grid. The tool blocks overlapping parallel wall bodies. Check intersections with other walls and openings before accepting. In `examples/storeys.json`, offset the north wall 3000 mm to its right to divide the floor into two rooms.

## Trim or extend to another wall

Select the wall to modify and press **T** or choose **Trim / extend**. Hover over a target wall to preview the resulting length. A valid target turns white. A blocked target dims and the hint explains why. For crossing walls, press **F** to switch which end is trimmed. Click to apply or press Escape to cancel.

Try `examples/junction.json`. Select the horizontal partition (wall 10), press T and click the sloping wall on the left. The partition extends to 15.50 m and closes the fourth room. Undo restores the gap.

The target stays fixed. The selected centreline must meet the finite target segment. When the crossing falls between grid points, the endpoint advances to the first grid point along the same bearing that reaches the centreline and lies inside the target. This can leave a small overlap. A junction through a door or window is blocked. Moving the start adjusts opening offsets to retain their positions to the nearest millimetre. Check warnings about other junctions before applying.

## Split a wall

Select a wall and press **X** or choose **Split**. Move the pointer along its centreline to preview both lengths. Click a white marker to split. A dim marker means the cut touches a door or window. Press Escape to cancel. Angled walls can split only at interior grid points on their existing bearing.

The start piece keeps its ID. The end piece receives a new ID and becomes selected. Each opening keeps its ID and moves to the appropriate host with its offset measured from the new start, rounded to the nearest millimetre. Both pieces retain the original level constraint. A dimension spanning the original wall continues to measure its outer ends. To drive the length of an individual piece, select that piece and press **L**.

## Join straight wall segments

Select the wall whose ID and direction you want to keep. Press **J** or choose **Join**, then hover over the adjacent segment. Check the combined length and click the white target. Escape cancels the edit.

The two walls must form a straight line, share one endpoint, and match in type, width, height and top constraint. The join preserves opening positions to the nearest millimetre and keeps doors swinging in their original direction. Dimensions follow the outer endpoints. If a dimension refers to the shared endpoint, the join is blocked until that reference is removed.

## Import a DXF plan

Choose **Draw → Import DXF** to place a 2D reference on the active level. The view fits the drawing automatically. Turn on **Snaps** to trace endpoints with the wall tool. **Replace DXF** and **Remove DXF** affect only this level and support Undo. Saving embeds the reference in the project. Plan PDFs and DXF exports include it, while 3D views and quantities use only modelled elements.

You can also open a drawing with `cargo run --locked -- path/to/plan.dxf`. Save creates a separate `plan.import.json` beside the source, adding a number if needed. The original DXF stays unchanged.

- CivilCAD reads model-space lines, lightweight and classic polylines, arcs, circles, basic text and uniformly scaled, rotated block inserts. Curves become short segments and text is displayed horizontally. Check text placement and formatting before issuing drawings.
- Coordinates use the DXF insertion units and round to the nearest millimetre. Unitless files use millimetres. Geometry must fit within ±10 km of the origin on both axes.
- Paper space, external references, block arrays, mirrored or non-uniformly scaled inserts, hatches and native dimension objects are skipped. For complex drawings, export a flattened XY plan and explode unsupported objects in the source CAD application first.

## Export an editable DXF plan

Select a level and choose **Export → DXF plan**. CivilCAD saves `<project>.plan.dxf` in Downloads. Each export uses the current level and keeps the project origin, with one drawing unit per millimetre at 1:1. Use Zoom Extents if your viewer opens on a detail.

The [dxf-rs](https://github.com/ixmilia/dxf-rs) exporter writes AutoCAD 2007 ASCII DXF with separate layers for walls, material interfaces, detail lines, grids, rooms and dimensions. Dimensions are editable lines and text with the displayed units preserved. They do not update when geometry changes. Use the PDF export for sheet borders, title blocks, sections and elevations.

## Export scaled A3 sheets

Open **Export → Project → Title block** to enter the project name, client and contact details, consultant, suitability code and issue status. Choose a PNG or JPEG for either logo. CivilCAD embeds both images in the project, fitting each within 800 × 400 pixels and flattening transparency onto white. Select **Apply** and save the project. Undo restores the previous title block.

Add revisions oldest first. Each needs a unique code. The latest five appear on plans, sections, elevations and 3D sheets, including separate PDFs. The last row supplies the current revision, date and initials for all drawings in the project. Empty fields stay blank. Room schedules use their own tabular layout.

Use **Export → Plans**. CivilCAD writes a file in Downloads ending in `.plans.pdf` with one landscape A3 sheet per level. Each sheet automatically fits a standard scale to the plan and its dimensions. Plans, elevations, sections and 3D views share a right-hand title block with notes, drawing number and sheet position. Scaled drawings include a key and a metric scale bar. The north arrow on plans points along the model’s positive Y axis. Choose actual size (100%) when printing. Check room and dimension labels for overlap before issuing a drawing.

### Save a mixed PDF sheet set

Open `examples/views.json` and choose **Export → A3 sheets → Sheet sets → Frame review → Export PDF** to write a four-page `.sheet-set.pdf` in Downloads.

Choose **New**, enter a name and add plans, elevations, saved sections and named 3D views. Use **Up** and **Down** to change print order or **Sort by number** to reset it. **Apply** keeps the set in the project. Save the project to use it again after reopening. **Edit** also lets you duplicate or delete a set. Esc cancels draft edits.

Each view occupies one page. Drawing references follow the current model, while page numbers follow the set order. Sections and elevations share a scale within the set. Deleting a source removes its page from every set. Undo restores it. If the last page disappears, edit the empty set to add views before exporting again.

### Navigate drawing references

Open the PDF viewer’s bookmarks panel to jump between drawings in print order. In a mixed set, click a section reference on a plan to open the matching section. Click a level label on an elevation or section to return to that level’s plan. Labels stay printable when the target drawing is absent, with no link.

Keep individual PDFs together under their original filenames. Links between files use relative filenames and some viewers block them. Use a combined PDF for sharing when the recipient’s viewer is unknown.

### Write a separate PDF for each drawing

In the sheet set editor, **Output** defaults to **One PDF**. Choose **PDFs · page order** or **PDFs · project name** for a preset. Choose **PDFs · custom rule** to enter a pattern. The preview shows the first filename. **Apply** stores the rule with the set. Save the project to keep it between sessions.

Use `{project}` for the project filename without its extension and `{set}` for the set name. Include at least one of `{page}`, `{number}` or `{name}`. Add text and separators in any order. For example, `{page}_{number}_{name}-Draft` produces `001_A-703_Corner joint-Draft.pdf` for the first drawing in Frame review.

**Export PDF** creates a new folder under Downloads for each run. CivilCAD replaces path separators and reserved punctuation with hyphens, shortens long filenames and adds a numeric suffix to prevent overwrites. Each file keeps the same drawing scale and sheet position as the combined set.

### Export 3D views to PDF

Under **Export → A3 sheets**, select an option and choose **Export PDF**. The files go to Downloads. Repeated exports keep earlier files.

- **Current 3D · fit** centres all visible geometry on one page, including any active section box and temporary visibility filters.
- **Visible 3D window** preserves the drawing area's aspect ratio, zoom and pan. This uses a PDF clipping path. Off-screen paths can remain in the file, so cropping is unsuitable for redaction.
- **Saved 3D views** combines named views into one PDF. All views are included by default. For a custom order, open the view count menu, choose **Clear selection**, then add the views in page order. Pick a numbered view to remove it. The selection lasts for the session. Each page fits its saved geometry. Open a saved view and export the visible window to reproduce its camera framing.

3D sheets are vector illustrations labelled **Not to scale**. They omit selections, handles and interface controls. Shaded, hidden-line and X-ray views use print-friendly greys on white. PDF titles use Helvetica. Unsupported characters display as question marks, with the original name retained for text extraction. To check the exported pages with Poppler, run `python3 scripts/check_3d_pdf.py`. For additional bookmark and link checks, run `uv run --no-project --with pymupdf python scripts/check_3d_pdf.py --links`.

## Review enclosed rooms

Open `examples/rooms.json` and choose **Rooms** on the **Rooms** tab. Click a shaded region or its ribbon entry to inspect its area and perimeter. Labels hide when there is insufficient space. Press Escape to return to editing. Under **Export**, choose **Rooms** for a project-wide `.rooms.csv` file.

Measurements follow wall centrelines and include wall thickness up to that line. They do not represent clear floor area. Closed loops, crossing partitions, T-junctions and nested loops are detected on each level. Openings do not break boundaries. Gaps between wall endpoints can prevent detection. Room numbers are regenerated from geometry and may change after edits.

## Name and number rooms

Open `examples/named-rooms.json`, choose **Rooms**, and select a space. Use **Name room** or **Edit label**, enter a room number and a name, then choose **Apply**. **Clear** removes the label while keeping the boundaries. Numbers are unique per level and accept up to 10 letters, digits, dots, hyphens or underscores, starting with a letter or digit. Names accept up to 24 printable ASCII characters and cannot start with =, +, - or @.

Each label is associated with a point inside its room. When walls change, the label follows the room enclosing that point. Check labels after moving or splitting boundaries. If a point lands on a boundary, loses its enclosure or shares one room with another label, the label appears under **Review**. Restore the boundary, remove the unused label, or select an unnamed room and choose **Assign here**.

Room names and numbers appear on plan tags where space allows and in the room CSV. Records marked **Review** have blank quantities so the total area is counted only once. Copying a level also copies its labels.

## Review the room schedule

Choose **Room schedule** on **Rooms**. The table opens across all levels. Filter to the current level or by status, then click a column heading to sort. Click again to reverse the order. Totals follow the displayed rows. **Review** includes both conflicted rooms and unplaced labels. Unplaced labels have no area or perimeter and do not count as rooms.

Press **Ctrl+F** to search by room number, displayed room name or level. Search ignores capitalization and works together with the level and status filters. Clear the search field to see all matches again. Totals and both visible exports follow the results. PDF headers show up to 40 characters of the search.

Click a room row to open its floor plan, select the space and edit its label. Unplaced rows open the corresponding floor for review. **Visible rows → CSV** saves the filtered, sorted rows to `.room-view.csv`. The regular Rooms CSV remains project-wide. Table filters and sorting last for the current session.

**Visible rows → A3 PDF** writes the same filtered rows in display order to `.room-view.pdf` in Downloads. The landscape sheets start at A-601 and repeat the column headers. Level subtotals and a grand total follow the detail rows. Areas use wall centrelines and are summed before rounding.

## Create a floor slab

Choose **+ Slab under all rooms** to add a 200 mm slab with its top at the active level elevation. The slab covers every enclosed centreline region on the level, including enclosed inner loops. Its area updates when walls move. Adjust thickness in 25 mm steps from 50 to 1,000 mm. **Export → Slabs** lists the project’s slabs, elevations, areas and volumes. If no closed region remains, the slab stays in the project with zero area and a boundary warning. Closing the plan restores its geometry.

The current model allows one automatic slab per level. Stairs can cut the slab within a single room. Independent outlines and multi-storey shafts remain unsupported. Open `examples/slab.json` to inspect a 250 mm slab under four rooms.

## Inspect and print building elevations

Open `examples/storeys.json` and choose **Elevation** on the bottom bar, then pick a direction beside it. Each view looks toward the building from that compass direction. The active storey appears brighter. Level lines show absolute heights. Use **Fit** after changing heights. Press Escape to return to the plan.

**Export → Elevations** writes a separate `.elevations.pdf` in Downloads. Sheets A-201 through A-204 share a scale. Print at 100%. Doors and windows are flat symbols on the host face. The elevations hide geometry behind nearer walls and slabs. Sections and elevations use black outlines, grid bubbles, bay dimensions and signed level markers. Diagonal hatching identifies material crossed by the section plane. Closely spaced labels and dimensions may be omitted to avoid overlap.

## Cut a building section

Open `examples/compound-sections.json` and select **S11** to see a window cut through an angled compound wall. Zoom in on the sill and head. The layers widen with the angle of the cut and stop at the opening. **S12** crosses a partition at right angles. **Export → Saved sections** prints the two views at the same scale, with teal bands for outer layers. The shades distinguish adjacent layers and do not identify materials.

Choose a direction under **View** and click **Cut section**. Move the white guide over the plan and click to place the vertical plane. **N** and **S** use the Y coordinate. **E** and **W** use X. Cut wall cores and slabs appear white. Outer layers alternate between dark and light gray. Try **E** at X = −1.3 m in `examples/storeys.json` to cut through a window and see the sill and head.

Use **Export → Current section** while the section is open. The sheet records the side, coordinate and scale, with dark fill on cut material. Escape restores the plan. Cuts are axis-aligned. Choose **Save section** to keep the position and direction, then save the project. Choose a saved cut by its S number under **View** and click **Open**. **Remove** deletes the view and its plan marker. Undo and redo include saved views.

Open `examples/sections.json` to see two saved sections. **Export → Saved sections** creates a `.sections.pdf` with one common scale and sheets numbered from A-301. The plan PDF references the corresponding sheet for each cut within the drawing frame. Removing a view renumbers subsequent sheets while retaining their S numbers. Regenerate both PDFs together after changes. Check nearby marker labels for overlap.

## Rename a level

Choose a floor in **Levels**, click **Rename**, enter a name and press Enter or choose **Apply**. Apply a blank name to restore automatic numbering. Names are unique regardless of case. Use up to 20 printable ASCII characters. Automatic names such as “Level 2” are reserved, and names cannot begin with =, +, - or @.

Names appear in the Levels tab, plan and elevation views, sections and PDF sheets. With at least one named level, CSV schedules append a **LevelName** column and retain the original numerical level references. Newly copied floors receive automatic names. Rename, reset and undo leave wall constraints and elevations intact.

## Coordinate floor elevations and wall heights

Open the two-storey example with `cargo run --locked -- examples/storeys.json`. Select a floor in **Levels** and use the elevation buttons to move it in 100 mm increments. Negative elevations are supported. Floors must stay in ascending order. Removing an empty, unreferenced level renumbers higher levels and keeps their elevations unchanged.

Select a wall and choose **To next level**, or use **Extend all to next level** for every wall on that floor. Moving either floor now adjusts the linked wall heights. CivilCAD disables changes that would leave less than 100 mm above an opening or exceed the 20 m wall-height limit. Unlinking keeps the current height. Copies made with **Copy to top** have fixed heights because there is no level above them.

Wall schedules report the base elevation in metres and the top level for linked walls. Opening schedules include both the host level elevation and the absolute bottom of each opening in metres. Sill height remains relative to the host level in millimetres.

**File compatibility** — CivilCAD reads version 1 and 2 projects with the original 3 m level spacing. It assigns IDs to version 1 elements and preserves version 2 IDs. Version 3 files retain their elevations and constraints. Version 4 files retain automatic slabs. Version 5 files retain aligned dimensions. Version 6 files retain saved section views. Version 7 files retain project-wide reference grids. Version 8 files retain optional level names. Version 9 files retain room labels. Version 10 files retain shared wall types. Earlier projects open with independent wall widths. Version 11 files retain materials. Older files start with unassigned materials. Version 12 files retain compound layers. Earlier wall types open with a single core. Version 13 adds structural columns. Version 14 adds supported beams. Version 15 adds isolated footings. Version 16 adds named 3D views and an optional Home view. Version 17 adds signed beam end cutbacks. Version 18 adds section boxes in saved 3D views. Version 19 adds section box rotation. Earlier boxes have zero rotation. Version 20 adds named PDF sheet sets. Version 21 adds optional filename rules. Earlier sets default to one combined PDF. Version 22 adds persistent grid locks. Version 23 adds dimension locks. Version 24 adds anchored equality constraints. Version 25 stores plan coordinates in millimetres. Version 26 adds wall midpoint references. Version 27 adds opening references. Version 28 adds roofs. Version 29 adds wall-to-roof links. Version 30 adds straight stair flights. Version 31 adds optional stair railings. Saving writes version 34 with project title block data and embedded logos. Previously saved fixed points remain fixed. CivilCAD converts older plan coordinates on load and preserves physical sizes. Older dimensions start unlocked. Older projects start with empty collections for missing categories. Keep a separate copy if you need to open a project in an earlier build.

Undo (Z), redo (Y) and save (S) work while the drawing has focus. Undo retains up to 100 edits per session. Gross wall quantities count each segment independently, including overlaps. The orthographic 3D preview supports a full horizontal turn and a tilt of 1° to 89° above the horizon. Slabs and overlapping levels can still show incorrect occlusion. CivilCAD uses its own JSON format and cannot open RVT files.

## Build a GitHub release

1. Once the workflow is on the default branch, open **Actions → Release → Run workflow**.
2. Download the packages from the workflow run, or open the draft under **Releases** and publish it when ready.

The workflow builds Linux x86-64 on Ubuntu 24.04, macOS for Apple Silicon, and Windows x86-64. Extract the archive and open `civilcad`, `CivilCAD.app`, or `civilcad.exe`. The macOS build uses ad-hoc signing. The macOS build is not notarized, and the Windows executable is unsigned. Your OS may show a security prompt when you open a downloaded build.

The release tag comes from the version in `Cargo.toml`. Bump that version and update `Cargo.lock` before creating the next release.
