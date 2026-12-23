# Light Studio interface design

## Consistency checklist

- [ ] Keep the subject visible between movable windows.
- [ ] Put selection on the left and adjustments on the right.
- [ ] Keep settings in a stable order, even when presets change.
- [ ] Use amber for the active choice and a circled question mark for help.
- [ ] Check the layout at wide, compact and phone widths.

The [approved HTML mockup](materials.html) is the visual reference. Open it locally to inspect spacing, states and interactions. The [Environment mockup](environment-grid.html) records the chosen view and includes an earlier comparison. See also the [Lighting and Camera mockup](lighting-camera.html). These mockups record the design discussion. V2 uses metric controls for rooms.

## Workspace behaviour

Use a single compact title row with pin and close aligned to the title. Size rows around the 13 px body text and leave 3 px between controls.

The viewport fills the available space. A floating vertical rail at the upper left switches between Environment, Lighting, Materials and Camera. Give each line icon a readable name and a hover label. Keep the active icon outlined in amber. Switching workspaces preserves the scene and camera.

| Area | Default content | Interaction |
| --- | --- | --- |
| Left window | Scene in Environment and Materials, Lights in Lighting | Select a row to change the right window. Keep the active row visible. |
| Right window | Adjustments for the selected item | Use the item name in the header. Show precise values alongside direct manipulation. |
| Floating windows | Drag the title bar or resize from an edge | Snap within 12 px of another window, the left tabs or the application boundary. Leave an 8 px gap. |
| Pinned windows | Pin beside Close | Lock size and position and stay visible across workspaces. Unpin to move again. |
| Object editing | Inline sizing in the object context menu, gizmo on the selection | Keep arrows and rings available together. |

Fit windows to their contents. Drag by the title bar. Within 12 px, align matching edges or leave 8 px between neighbours. Move each window independently. Close them independently. Reset layout restores positions without changing scene data. On narrow screens, put the inspector below the subject and scroll inside the inspector. Keep the header accessible. The mockup's comparison controls, helper captions and sample scene are for review.

## Visual reference

| Element | Specification |
| --- | --- |
| Panels | Charcoal `#212124` at 96% opacity, 11 px corners, 1 px white inset at 10%, soft shadow at 0 5 20 px with `#150b0338` |
| Text | System sans, 13 px body and semibold headers, 12 px labels, 12 px monospace numeric fields |
| Colours | Primary `#f4f2ef`, secondary `#d3d0cf`, input well `#171719`, dividers `#ffffff20` |
| Selection | Fill `#60472d`, text `#ffcc89`, accent `#ffc374`, active rail outline `#f3b466` |
| Spacing | 12–14 px outer inset, 6–10 px panel padding, 6 px control gaps, 6 px button corners |
| Icons | Rounded strokes, 1.65 units on a 24-unit grid. Use 21 px rail icons and 16 px inline icons. |
| Widths | Scene about 146–210 px, material inspector 260–342 px. Adjust to protect the subject. |
| Sliders | 4 px dark track, warm fill, 11 px round thumb, right-aligned editable number. Use a swatch for colour and a switch for binary values. |

## Materials

Start with the selected surface and preset. Keep base colour, metalness, roughness and dielectric IOR first. Hide dielectric IOR for full metals. Allow Custom and the seven named presets. Offer reset and undo for preset changes.

Keep this order from top to bottom. **Diffuse → Anisotropy → Transmission → Subsurface scattering → Clear coat → Fuzz → Geometry → Emission.** Expand effects in place. Preserve other expanded sections, hidden values and the user's scroll position where possible. Presets may open relevant sections without moving them.

Place specialised controls under Advanced within their owning section. Each property has a circled **?** beside its name. Open a small text box beside the control, with the section, property and description. Dismiss it with Close, Escape or an outside click. Provide the same help in the full inventory.

Use the [34-property inventory](../material-controls.md), [help copy](../material-tooltips.txt) and [legacy preset reference](../material-presets.json). The mockup embeds a snapshot. Its slider bounds and sample values are illustrative and do not specify renderer behaviour.


## Environment views

- Open room building in **Isometric**. Draw walls and place objects directly on the floor grid.
- Offer **Wall detail** on a selected wall for straight-on door and window placement and sizing.
- Return to the same room view with the edits and grid settings intact.

Start in isometric view. Left-drag empty space in Object mode to orbit the floor’s area centroid. Put the Snap switch, label and increment dropdown in one row at the top right and start the movable Objects window below it. On narrow screens move Undo and Redo above the toolbar. Keep the bottom bar to Floor, Wall and Object. Outdoor mode hides Wall.

Right-click a wall in Isometric to open its menu. Offer Edit wall, Windows, Doors and Delete wall. In Floor mode, a corner takes priority over a wall beneath it. On touchscreens, tap an existing wall in Wall mode.

### Grid size and snapping

- **Grid size** sets both visible line spacing and the snap increment for walls, doors, windows and objects.
- **Snap** toggles movement and rotation snapping together. Turning it off keeps the grid visible and retains both increments.
- The global dropdown pairs Grid size with Rotation. Choose Free, 1°, 5°, 15°, 30°, 45° or 90°. Free leaves grid snapping available. Angles are measured from the start of each drag.
- Use **Quick picks** with two rows, Grid size above Rotation. Highlight both selections and show both values when collapsed. Start rotation snapping at 15°.
- Changing grid size leaves existing geometry in place. The mockup starts at 0.5 m with snapping on.

### Floor and enclosure

- Start with a square Builder outline shared by both views. **Ground plane** in Builder temporarily hides the boundary and preserves its shape.

- The pointer previews the next node using Snap. Show every edge length in metres, including the live segment. Draw a dotted closing guide without a measurement.
- Right-click the floor or a wall face for colour. Share floor colour with Materials. The wall picker edits the camera-facing side. Orbit to reach the other side.
- Choose **New outline** and click each corner. Click the first point again or choose **Close outline** to finish a simple polygon. Allow angled edges and recesses. Reject crossing edges.
- Drag a corner to move it. Drag a **+** on an edge to insert one. Right-click a corner while drawing or editing to delete it. For a closed outline, also offer Delete corner after selection. Keep at least three corners and reject edits that cross edges.
- Closing a floor creates no walls. Draw each wall independently with the Wall tool. Editing the floor leaves existing walls in place.
- Choose Edit wall from the wall menu. Drag an endpoint to resize or rotate it, or the centre handle to move it. Each opening keeps its relative position and width along the wall.
- Delete wall or the Delete key removes the selected wall and all its doors and windows. Undo restores them together. Done or Escape leaves wall editing.
- Choose Windows or Doors from the wall menu to open Wall detail. Drag on empty wall space to add an opening. Reopen the menu from the wall title or by right-clicking the wall. Done returns to the previous view. Allow multiple openings of either kind. Keep them inside the wall and prevent overlap.
- Drag an opening to move it. Doors slide along the floor. Drag a top corner to change door width and height, or a bottom corner to change width. Windows move and resize freely.
- The Delete door or Delete window button, or the Delete key, removes only the selected opening. Undo restores it. Shortening a wall scales all openings along its length. If lowering the ceiling would cut off an opening, scale the openings vertically to fit.
- Walls, ground and ceiling are 15 cm thick. Centre walls, door leaves and window panes on the drawn wall line. Extend the ground down and the ceiling up to preserve the clear room height.
- Use one wall height for the room. The optional ceiling sits at that height and stays translucent while editing.
- Outdoor mode keeps the floor and objects, hides the enclosure and removes indoor tools. Returning indoors restores the enclosure.
- Use concise control labels and live measurements. Omit repeated instructions and tool subtitles.

### Lighting

- Use a dark source list with a switch and colour preview on each row. Keep the temperature value in Emission.
- Add Spot, Area or Point from **+**. Ctrl-click local lights to delete them together. Sun and Sky can be switched off.
- **Properties** groups position, aim, orbit and dimensions. **Emission** groups light output, colour, gel and beam controls.
- As in the [interactive lighting mockup](lighting-layout.html), double-click a local light to rename it. Select Manual point under Light Aim to edit Target position.

### Objects

- Click empty space to clear selection. Ctrl-click toggles individual items. Trash deletes the selection as one undoable edit. Switch an item off to exclude it from rendering.
- Use matching amber **Build room** and **Return to scene** buttons. Use Model and Pose dropdowns, Height in metres and a single Move/Pose control. Saved poses are shared locally across projects, including edits and deletions of built-ins.
- Place **Build room** first in Scene. Group the numbered rows on a dark background. Align **+** with the Objects heading and offer the same six choices as Builder.
- On the grid, show **Add object** only on empty space. Right-click and hover to choose Box, Sphere, Cylinder, 2D plane, BodyChan or BodyKun. Place one item at the original click position, respecting Snap.
- Right-click an object or its list entry to show size fields with minus and plus buttons directly above Undo and Delete. Place a circular reset arrow beside the object name with “Reset size & angle” as its tooltip and accessible label. Escape or an outside click dismisses the menu.
- In Object mode on touchscreens, tap the grid or an item to open its menu.
- Give each item a numbered name. Select it on the grid or in the object list. Highlight the matching row and attach the gizmo to the selection.
- Drag to move the selected item. Delete removes the selected items. Undo restores the previous arrangement.
- Keep the same objects across Isometric, Indoor and Outdoor views.
- Open submenus beside their parent. Flip them inward near an edge. Allow direct numeric entry. Each minus or plus click changes dimensions by 0.1 scene units or figure scale by 5 percentage points.
- Adjust box width, depth and height independently in scene units. Use diameter for spheres, diameter and height for cylinders, and width and height for planes. Scale figures proportionally as a percentage. Keep the base anchored.
- Keep the object menu 196 px wide with 24 px size controls. Place Undo and Delete side by side below the divider.
- Reset size and angle preserves position. Each typed edit, counter click or gizmo drag is one undo step.

### Object gizmo

- Centre the gizmo on the selected box or figure. Keep the axes aligned to the world as the object rotates. Use the arrows and rings directly, without separate mode buttons.
- Use red X (`#ff6e67`), green Y (`#6be196`, height) and blue Z (`#5fafff`, depth). Label each arrow tip.
- Drag an arrow along its projected direction to move on that axis alone. Apply grid snapping to movement when enabled.
- Drag a ring to rotate about its matching axis. The X ring lies in YZ, Y in XZ and Z in XY. Dim other handles and show the angle during a drag.
- Show all six handles over the actual object geometry. Reset view restores the initial angle and zoom.
