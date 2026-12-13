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

To pan, drag with the middle mouse button or hold Space and drag in the focused drawing. Scroll or pinch to zoom around the pointer. Use **Reset view** to return to the origin. Drag the divider next to **Project** to resize the panel.

## Draw a floor plan

Try the example with `cargo run --locked -- examples/openings.json`. It contains four walls, three doors and a window. Save a copy first if you want to keep the example unchanged.

Launch with an optional project path, for example `cargo run --locked -- ~/house.json`. Without a path CivilCAD opens `CivilCAD.json` in your home directory. A missing file starts a new model. Use **Save** to write the model. The dot in the toolbar indicates changes since the last save. If the file has changed on disk, saving is blocked to avoid overwriting it.

1. Choose **Wall** (W). Click the first point and then successive endpoints. The **Ortho** toggle (O) starts enabled. Turn it off for **Free angle** drawing and resizing. Points snap to a 100 mm grid and attract to compatible wall endpoints within eight screen pixels. Angles are measured counterclockwise from positive X. Try `examples/angled.json` for a six-wall plan with a diagonal door and window. The background grid adapts to zoom independently. Press Escape to stop.
2. Choose **Select** (V) and click a wall. Change its width and height in **Properties**. **Move** (M) and **Copy** (C) place the wall by its original start point. **Resize** (R) moves its end using the current drawing mode. Turn Ortho off before resizing a diagonal wall. Click to commit or press Escape to cancel. Delete removes the selection.
3. Select **+ Door** or **+ Window** and click along the selected wall. A teal preview marks valid positions. Red indicates an overlap or insufficient clearance. Keep clicking to place more openings. Click the active button again to finish or press Escape to deselect.
4. Expand an opening in **Properties**. Offset measures the distance from the wall's highlighted start point to the opening center. Adjust offset, width, height and window sill in 100 mm increments. **Flip hinge** and **Flip swing** change the plan symbol. **Remove opening** leaves its wall in place.
5. Use **+ Level** to add an empty floor or **Copy to top** to duplicate the active floor with new wall and opening IDs. Both commands place the new floor 3 m above the highest one. Choose **3D** to preview the building. The active floor appears in teal. **Fit building** frames the whole model. Press Escape to restore the plan view.
6. Check the live quantities in **Project**. Under **Export**, choose **Walls** or **Openings** to create `house.walls.csv` or `house.openings.csv` beside the project. Match rows by WallID. Rename an existing export before exporting again.

Doors start at 900 × 2100 mm. Windows start at 1200 × 1200 mm with a 900 mm sill. Leave at least 100 mm of wall above each opening and a positive gap between openings and at both wall ends. Resizing keeps offsets measured from the start. Copying a wall assigns new IDs to the wall and its openings. Swing direction is relative to travel from the wall start toward its end. The 3D preview displays cutouts only.

## Share wall widths across levels

Open `examples/wall-types.json` to try two linked partitions. Select a wall and open **Wall type** under Properties. Choose **New type**, enter a unique name of up to 20 printable ASCII characters and choose **Create and assign**. The type starts with the selected wall’s width. Select another wall and choose the type to apply that width.

**Shared width** shows how many walls will change across all floors. Use − or + to change them together, or choose **Detach · keep width** before changing just one wall. **Rename** updates the type throughout the project. Undo restores the entire change. Copies and split segments retain their type. Height, openings and top constraints remain specific to each wall.

To draw more walls of the same type, select one and press **W**. While drawing, click the type button below the toolbar or press **T** to cycle through the project’s types and the independent 200 mm default. The preview uses the displayed width. You can switch between segments without breaking the chain. With no wall selected, **W** reuses the last drawing choice in this session.

Projects with wall types include a **WallType** column in the wall CSV. Independent walls leave the field blank. Unused types remain available for reassignment.

## Assign wall materials and calculate quantities

Select a wall with a named type, open **Core material** and choose **New material**. Enter a unique name and optionally a whole-number density in kg/m³. Choose **Create and assign** to update all walls of this type across the project. Other types can reuse the same material. **Edit** updates the material everywhere it is used. Choose **Unassigned** to clear the assignment for just the current type.

Open **Wall material takeoff** in Level quantities to see the current level grouped by material. **All levels · materials CSV** writes `.materials.csv` beside the project with one row per level and material. Walls without a material appear under Unassigned. Missing densities leave mass blank.

The calculation deducts through-openings in proportion to each layer’s thickness and multiplies the net volume by density before rounding. A material used on both faces counts once per wall. Slabs and wall intersection corrections are excluded. The density in `examples/materials.json` is illustrative.

## Build a compound wall

Try `examples/compound-walls.json`. Select a partition and expand **3 layers · 290 mm** under Core material. The example has a 250 mm masonry core with 30 mm and 10 mm plaster layers. Changes apply to every wall of this type.

- **+ Left** and **+ Right** add a 10 mm outer layer. Sides are relative to the drawing direction. The list runs from the core outward.
- Click a side to switch it, use **−** and **+** for 5 mm changes, or **×** to remove the layer. The minimum layer is 5 mm, minimum core is 50 mm and maximum overall width is 1,000 mm.
- Click the material under a layer to cycle through available materials. For a new finish, use **Core material → New material → Add to library only** first.
- Zoom in to see internal boundaries on the floor plan. A3 plan exports include them too. The wall centreline stays fixed as the overall width changes. Compound walls must run in the same direction to join. Section cuts show the layers. The 3D preview shows the overall wall only.

## Place reference grids

Open `examples/grids.json` or press **G** in a plan. Click to place numbered vertical axes. Press **R** or choose **Horizontal** to place lettered axes. Escape ends placement. In Grid mode the Project panel lists all axes. Choose **Move** and click a new position, or **Delete** to remove an axis. Undo and redo apply to grid changes.

Reference grids appear on every floor plan and A3 plan sheet. While drawing, points snap to nearby axes or their intersections. Nearby wall endpoints take priority. Grid positions are shared by all levels. Moving a grid leaves existing walls and dimensions in place. Check labels for overlap on closely spaced axes.

## Measure and annotate a plan

Open `examples/dimensions.json` or choose **Measure** (D) in a plan. Click two points to read the distance, then press Escape to discard the measurement or click a third time to position a permanent aligned dimension. The grid interval is 100 mm. Labels show metres rounded to the nearest millimetre. The displayed precision does not change the snap interval.

For a specific wall, select it and choose **Dimension wall**, then click to place the label. A snapped wall endpoint follows its wall when it moves or changes length. If both ends match the same wall, both anchors follow that wall. Other shared corners use the first matching wall on the level. Free grid points stay fixed. Deleting a referenced wall deletes its dimensions. Copying a whole level rebinds dimensions to the copied walls.

Choose **Measure** to move or flip annotation lines, remove individual dimensions, or export the project’s `.dimensions.csv`. The signed offset is positive to the left of the direction from the first point to the second. Measurements update with the model. Editing a length changes geometry once and leaves the wall free to move in later edits.

## Set a wall length

Select a wall and press **L**, or choose **Set wall length · mm** under a wall dimension in **Measure**. Type whole millimetres. The drawing previews the new endpoints and measurements. Press Enter to apply, Escape to cancel, Backspace to correct a digit or Delete to clear the value. Undo restores the entire edit.

The wall start and bearing stay fixed. Other wall ends at the same corner move with the edited end. Adjacent walls can rotate. An opening that no longer fits or a wall that would collapse prevents the edit. If the requested length cannot fit the 100 mm grid along the current bearing, the editor suggests a nearby length. Angled lengths are rounded to whole millimetres.

Check the junction warning before pressing Enter. A partition ending midway along another wall can become disconnected, changing room counts and slab areas. Try previewing 16000 mm on wall 6 in `examples/dimensions.json` to see this case.

## Offset a parallel wall

Select a wall, press **P** and type the centreline distance in whole millimetres. A teal preview shows the copy and a temporary dimension. Choose **Side** (F) to switch between left and right relative to the wall direction. Choose **Openings** (B) to include doors and windows. The default is a solid wall on the left. Click **Copy** or press Enter to place the new wall. Escape cancels.

The copy keeps the host level and top constraint and receives fresh wall and opening IDs. Its endpoints must fit the model grid. The tool blocks overlapping parallel wall bodies. Check intersections with other walls and openings before accepting. In `examples/storeys.json`, offset the north wall 3000 mm to its right to divide the floor into two rooms.

## Trim or extend to another wall

Select the wall to modify and press **T** or choose **Trim (T)**. Hover over a target wall to preview the resulting length. Teal indicates a valid target. Red indicates a blocked edit. For crossing walls, press **F** to switch which end is trimmed. Click to apply or press Escape to cancel.

Try `examples/junction.json`. Select the horizontal partition (wall 10), press T and click the sloping wall on the left. The partition extends to 15.50 m and closes the fourth room. Undo restores the gap.

The target stays fixed. The selected centreline must meet the finite target segment. When the crossing falls between grid points, the endpoint advances to the first grid point along the same bearing that reaches the centreline and lies inside the target. This can leave a small overlap. A junction through a door or window is blocked. Moving the start adjusts opening offsets to retain their positions to the nearest millimetre. Check warnings about other junctions before applying.

## Split a wall

Select a wall and press **X** or choose **Split**. Move the pointer along its centreline to preview both lengths. Click a teal marker to split. A red marker means the cut touches a door or window. Press Escape to cancel. Angled walls can split only at interior grid points on their existing bearing.

The start piece keeps its ID. The end piece receives a new ID and becomes selected. Each opening keeps its ID and moves to the appropriate host with its offset measured from the new start, rounded to the nearest millimetre. Both pieces retain the original level constraint. A dimension spanning the original wall continues to measure its outer ends. To drive the length of an individual piece, select that piece and press **L**.

## Join straight wall segments

Select the wall whose ID and direction you want to keep. Press **J** or choose **Join (J)**, then hover over the adjacent segment. Check the combined length and click the teal target. Escape cancels the edit.

The two walls must form a straight line, share one endpoint, and match in type, width, height and top constraint. The join preserves opening positions to the nearest millimetre and keeps doors swinging in their original direction. Dimensions follow the outer endpoints. If a dimension refers to the shared endpoint, the join is blocked until that reference is removed.

## Export scaled A3 sheets

Use **Export A3 plans · PDF** in the Project panel. CivilCAD writes a sibling file ending in `.plans.pdf` with one landscape A3 sheet per level. Each sheet automatically fits a standard scale to the plan and its dimensions. The title block shows the level elevation, drawing scale, scale bar and sheet number. Choose actual size (100%) when printing. Check room and dimension labels for overlap before issuing a drawing. An existing export must be renamed before repeating the export.

## Review enclosed rooms

Open `examples/rooms.json` and choose **Rooms** below the elevation controls. Click a coloured region or its entry in the sidebar to inspect its area and perimeter. Labels hide when there is insufficient space. Press Escape to return to editing. Under **Export**, choose **Rooms** for a project-wide `.rooms.csv` file.

Measurements follow wall centrelines and include wall thickness up to that line. They do not represent clear floor area. Closed loops, crossing partitions, T-junctions and nested loops are detected on each level. Openings do not break boundaries. Gaps between wall endpoints can prevent detection. Room numbers are regenerated from geometry and may change after edits.

## Name and number rooms

Open `examples/named-rooms.json`, choose **Rooms**, and select a space. Use **Name room** or **Edit room**, enter a room number and a name, then choose **Apply**. **Clear** removes the label while keeping the boundaries. Numbers are unique per level and accept up to 10 letters, digits, dots, hyphens or underscores, starting with a letter or digit. Names accept up to 24 printable ASCII characters and cannot start with =, +, - or @.

Each label is associated with a point inside its room. When walls change, the label follows the room enclosing that point. Check labels after moving or splitting boundaries. If a point lands on a boundary, loses its enclosure or shares one room with another label, the label appears under **Rooms to review**. Restore the boundary, remove the unused label, or select an unnamed room and choose **Assign here**.

Room names and numbers appear on plan tags where space allows and in the room CSV. Records marked **Review** have blank quantities so the total area is counted only once. Copying a level also copies its labels.

## Review the room schedule

Choose **Room schedule** in Project. The table opens across all levels. Filter to the current level or by status, then click a column heading to sort. Click again to reverse the order. Totals follow the displayed rows. **Review** includes both conflicted rooms and unplaced labels. Unplaced labels have no area or perimeter and do not count as rooms.

Press **Ctrl+F** to search by room number, displayed room name or level. Search ignores capitalization and works together with the level and status filters. Use the × in the search field to clear the query. Totals and both visible exports follow the results. PDF headers show up to 40 characters of the search.

Click a room row to open its floor plan, select the space and edit its label. Unplaced rows open the corresponding floor for review. **Export visible CSV** saves the filtered, sorted rows to `.room-view.csv`. The regular Rooms CSV remains project-wide. Table filters and sorting last for the current session.

**Export A3 PDF** writes the same filtered rows in display order to `.room-view.pdf` beside the model. The landscape sheets start at A-601 and repeat the column headers. Level subtotals and a grand total follow the detail rows. Areas use wall centrelines and are summed before rounding. Move an existing export before printing again.

## Create a floor slab

Choose **+ Slab under all rooms** to add a 200 mm slab with its top at the active level elevation. The slab covers every enclosed centreline region on the level, including enclosed inner loops. Its area updates when walls move. Adjust thickness in 25 mm steps from 50 to 1,000 mm. **Slab CSV** lists the project’s slabs, elevations, areas and volumes. If no closed region remains, the slab stays in the project with zero area and a boundary warning. Closing the plan restores its geometry.

The current model allows one automatic slab per level. It does not support independent slab outlines or shaft openings. Open `examples/slab.json` to inspect a 250 mm slab under four rooms.

## Inspect and print building elevations

Open `examples/storeys.json` and choose **N**, **E**, **S** or **W** under **Elevation** in the Project panel. Each view looks toward the building from that compass direction. The active storey is teal. Level lines show absolute heights. Use **Fit building** after changing heights. Press Escape to return to the plan.

**Export A3 elevations · PDF** writes a separate `.elevations.pdf` beside the project. Sheets A-201 through A-204 share a scale. Print at 100%. Doors and windows are flat symbols on the host face. The elevations hide geometry behind nearer walls and slabs. Closely spaced level labels may be omitted to avoid overlap.

## Cut a building section

Open `examples/compound-sections.json` and select **S11** to see a window cut through an angled compound wall. Zoom in on the sill and head. The layers widen with the angle of the cut and stop at the opening. **S12** crosses a partition at right angles. **Export saved sections · PDF** prints the two views at the same scale, with teal bands for outer layers. The shades distinguish adjacent layers and do not identify materials.

Open a saved section and choose **Rename**. Enter a unique name of up to 24 printable ASCII characters. Use **Apply** or Enter to save it, or clear the field to restore the section number. The name appears in Project, on plan markers and in exported drawings. The section reference and sheet number stay the same when you rename it.

In **Section**, choose the side you are looking from. Move the amber guide over the plan and click to place the vertical plane. **N** and **S** use the Y coordinate. **E** and **W** use X. Cut wall cores and slabs appear amber. Outer layers alternate between orange and pale yellow. The surfaces beyond the plane retain their elevation colours. Try **E** at X = −1.3 m in `examples/storeys.json` to cut through a window and see the sill and head.

Use **Export A3 section · PDF** while the section is open. The sheet records the side, coordinate and scale, with dark fill on cut material. Rename an existing `.section.pdf` before exporting again. Escape restores the plan. Cuts are axis-aligned. Choose **+ Save section view** to keep the position and direction, then save the project. Reopen a saved cut from the Project panel by its S number. **Remove** deletes the view and its plan marker. Undo and redo include saved views.

Open `examples/sections.json` to see two saved sections. **Export saved sections · PDF** creates a `.sections.pdf` with one common scale and sheets numbered from A-301. The plan PDF references the corresponding sheet for each cut within the drawing frame. Removing a view renumbers subsequent sheets while retaining their S numbers. Regenerate both PDFs together after changes. Check nearby marker labels for overlap.

## Rename a level

Choose a floor in **Project**, click **Rename level**, enter a name and press Enter or choose **Apply**. **Reset** restores automatic numbering. Names are unique regardless of case. Use up to 20 printable ASCII characters. Automatic names such as “Level 2” are reserved, and names cannot begin with =, +, - or @.

Names appear in the project panel, plan and elevation views, sections and PDF sheets. With at least one named level, CSV schedules append a **LevelName** column and retain the original numerical level references. Newly copied floors receive automatic names. Rename, reset and undo leave wall constraints and elevations intact.

## Coordinate floor elevations and wall heights

Open the two-storey example with `cargo run --locked -- examples/storeys.json`. Select a floor in **Project** and use the elevation buttons to move it in 100 mm increments. Negative elevations are supported. Floors must stay in ascending order. Removing an empty, unreferenced level renumbers higher levels and keeps their elevations unchanged.

Select a wall and choose **Extend to next level**, or use **Extend all to next level** for every wall on that floor. Moving either floor now adjusts the linked wall heights. CivilCAD disables changes that would leave less than 100 mm above an opening or exceed the 20 m wall-height limit. Unlinking keeps the current height. Copies made with **Copy to top** have fixed heights because there is no level above them.

Wall schedules report the base elevation in metres and the top level for linked walls. Opening schedules include both the host level elevation and the absolute bottom of each opening in metres. Sill height remains relative to the host level in millimetres.

**File compatibility** — CivilCAD reads version 1 and 2 projects with the original 3 m level spacing. It assigns IDs to version 1 elements and preserves version 2 IDs. Version 3 files retain their elevations and constraints. Version 4 files retain automatic slabs. Version 5 files retain aligned dimensions. Version 6 files retain saved section views. Version 7 files retain project-wide reference grids. Version 8 files retain optional level names. Version 9 files retain room labels. Version 10 files retain shared wall types. Earlier projects open with independent wall widths. Version 11 files retain materials. Older files start with unassigned materials. Version 12 files retain compound layers. Saving writes version 13 with optional section names. Earlier wall types open with a single core. Keep a separate copy if you need to open a project in an earlier build.

Undo (Z), redo (Y) and save (S) work while the drawing has focus. Undo retains up to 100 edits per session. Gross wall quantities count each segment independently, including overlaps. The fixed-angle 3D preview sorts solids approximately and can show incorrect occlusion. CivilCAD uses its own JSON format and cannot open RVT files.

## Build a GitHub release

1. Once the workflow is on the default branch, open **Actions → Release → Run workflow**.
2. Download the packages from the workflow run, or open the draft under **Releases** and publish it when ready.

The workflow builds Linux x86-64 on Ubuntu 24.04, macOS for Apple Silicon, and Windows x86-64. Extract the archive and open `civilcad`, `CivilCAD.app`, or `civilcad.exe`. The macOS build uses ad-hoc signing. The macOS build is not notarized, and the Windows executable is unsigned. Your OS may show a security prompt when you open a downloaded build.

The release tag comes from the version in `Cargo.toml`. Bump that version and update `Cargo.lock` before creating the next release.
