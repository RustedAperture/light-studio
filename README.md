# Light Studio

A desktop lighting reference for 2D artists. Pose a mannequin and study how the lighting changes as you move a spotlight.

- [ ] Choose **Builder** to reshape the starting square floor.
- [ ] Add objects, move them by dragging and use the colour swatch to study reflected light.
- [ ] Open **Lighting** to aim a light, soften its shadows or add a stencil.
- [ ] Open **Materials** to edit colour, roughness, reflective finishes and glass.

## Run Light Studio

Light Studio opens the native GPUI editor by default. On Linux, use Wayland, Vulkan and Rust 1.100.1. GPUI Kit draws the controls. A separate Vulkan device presents the viewport beneath them. Its worker keeps the latest edit, renders a smaller preview during interaction and refines the image when you stop.

```sh
cargo run --locked --release
```

- Append `-- --project Evening.lightstudy --workspace lighting` to start with an existing project and its light controls.
- Choose a starting workspace with `--workspace scene`, `pose`, `build`, `lighting`, `materials`, `camera` or `project`.
- Try `-- --workspace pose --model bodykun --seated` for a new scene. An existing project supplies its own model, pose and lighting.
- Use `--compute` to start in compute mode or `--ray-query` to require hardware ray queries. The renderer prefers a GPU over software Vulkan.
- Drag over a surface or empty space to orbit. Middle-drag or Alt-drag to orbit over handles. Right-drag to look, use WASD to fly and scroll to zoom.
- Click a figure or shape to select it. Ctrl-click extends the selection. Choose **Move** for arrows, plane squares and the white center circle. Choose **Rotate** for axis arcs, the white view ring and free trackball inside. Hold Shift for precision or Ctrl to toggle snapping. Choose **Scale** for size handles. Drag the grip to reposition the tool bar. Its reset icon offers **Move**, **Rotation** and **Scale** independently.
- Drag a window by its title bar or resize it from an edge. Both gestures snap to nearby windows. Pin it to keep it in place across workspaces. Click the active workspace icon to reopen closed windows.
- Select a numbered light and drag its arrows to move it. In **Lighting**, double-click a local light to rename it. Use **Detach** for independent rotation. In **Emission**, the last colour or Kelvin edit wins. Drag a number to adjust it or click to type.
- In **Scene**, switch a rigged figure to **Pose**, select a joint dot and drag a coloured ring or adjust the matching axis. Locked axes become available when you switch off **Joint limits**. Use **Move** for position, ground collision and floor placement. Select a 2D plane to import an image.
- Beside **Pose**, use **+** to save the current pose or the pencil to update one. Press Enter to save or Escape to cancel. The pose library is shared across projects and compatible figures. Deleting a pose leaves the figure as it is.
- Choose **Builder** to edit the floor outline, walls and objects. Click empty space to clear the tool and selection, then drag empty space to orbit. Right-click the floor for **Floor colour**. In **Object** mode, right-click empty grid space to place an item or right-click an item to resize it. Drag a coloured ring to rotate the selection. The angle follows the current snap increment. Right-click a wall and choose **Add windows** or **Add doors**. Drag a corner to resize an opening. **Done** returns to Builder and **Scene** restores the camera.
- In **Materials**, pick the floor, a figure, a shape or a window pane. Start with a preset or edit the individual layers. The colour picker also works with lights, gels and wall paint.
- New perspective cameras use a 36 × 24 mm sensor. Set **Focal length** in mm, change either sensor dimension or enter an **Aspect ratio** such as 16:9 to preserve the diagonal. Older projects retain their framing until you select **Enable physical camera**.
- Use **Aperture** for depth of field and **EV compensation** for brightness. Shift-click a surface to focus. **Sharp preview** affects the viewport only. Lens blur uses Standard rendering. Under **Camera → Exposure**, turn off **Auto exposure** to set **Shutter speed** and **ISO**. Enter seconds or a fraction such as `1/125`. Doubling the time doubles exposure without adding motion blur. Manual trim is independent of auto compensation.
- In **Camera**, choose **Point** and drag the crosshair to set the pivot. Lock the camera to keep the framing while adjusting exposure and tone mapping.
- In **Saved views**, enter a unique name and press Enter or click **Save**. Click a name to recall its framing. The circular arrows update a view. Save the project to keep your views.
- Open **Project** from the folder in the left sidebar. Drag **Samples** or click the number and enter a power of two from 1 to 4,096. ReSTIR pauses adaptive sampling and preserves your preference.
- **Export** shows the actual PNG dimensions. When viewport sampling finishes, click **Export PNG**. Cancel while sampling or wait for the file in `references/`.
- Ctrl+N, Ctrl+O, Ctrl+S and Ctrl+Shift+S manage projects. If you edit during a save, press Ctrl+S again to include those changes. Undo with Ctrl+Z and redo with Ctrl+Y or Ctrl+Shift+Z.
- On Wayland, `--capture study.png` requires grim 1.5 or later and compositor support for capturing an individual window. The Nix shell includes grim. Use **Export PNG** for the rendered image alone.

### Deprecated egui editor

The egui/eframe editor is deprecated and planned for removal. Use GPUI for new work. Default Linux and Windows builds exclude egui and eframe. Both editors still use the same project format.

For X11 or to compare the original editor, opt in to the legacy build.

```sh
cargo run --locked --release --no-default-features --features legacy --bin light-studio-legacy
```

## Floating workspaces

- Use the upper-left icons to switch between **Builder**, **Scene**, **Lighting**, **Materials** and **Camera**.
- Select on the left and adjust on the right. Drag a title bar to move a window. Nearby windows align within 12 px with an 8 px gap. Pin a window to lock it in place across workspaces.
- Click the active workspace icon to reopen closed windows. Use **Project → Appearance → Reset window layout** to restore their positions and sizes.
- Open **Project** for project actions, rendering settings and PNG export. Undo and Redo sit above the viewport.

## Save and reopen projects

- **Save** (Ctrl+S) writes a single `.lightstudy` file. Use **Save as** (Ctrl+Shift+S) to keep a separate version.
- **Open** (Ctrl+O) loads a project. You can also drop it onto the window or use `cargo run --release -- --project Evening.lightstudy`.
- **New** (Ctrl+N) starts a fresh scene. New, Open and closing the window prompt you to save any unsaved edits.

Projects preserve both stages, surface materials, mannequin poses and limits, lights, stencil pixels, optics, bounces, camera framing, lock, guide visibility, greyscale and named views. Undo history stays in the current session.

BodyChan and BodyKun travel with the project, including both meshes and their credits. Version 5 projects also embed plane images, imported panoramas and the sample target. Projects have a 64 MiB limit. A failed load keeps the current scene intact.

## Build a room

- Open **Builder**. Clear the selection and tool, then left-drag empty space to orbit around the floor’s area centroid. **Scene** restores the camera.
- Choose **Floor → New outline** and click each corner. The moving node follows Snap. Edge labels show metres and a dotted guide previews closure. Close it on the first corner. Drag a corner or an edge midpoint to reshape it. Right-click a corner to remove it.
- Choose **Wall** and drag between two points or click each end. Drag the wall face or centre handle to move the wall. Drag an endpoint to resize it. Escape cancels a pending wall or an active drag. Middle-drag to orbit while drawing. Right-click the wall to edit it, add windows or doors, or remove it. Use **Wall colour** for the side facing the camera. Orbit to edit the other side. In Wall detail, drag across the wall to cut an opening, then drag its corners to resize it.
- **Outdoor** hides walls and the ceiling. Switching back to Indoor restores them.
- In **Object**, right-click the grid to add an item. Drag arrows to move, arcs to rotate and squares to scale. Right-click a selection for size controls.
- **Snap** shares grid spacing across floor, wall and placement tools. Choose a separate rotation increment in the same menu.

## Environment objects

- Older files with two object lists can switch between them in **Project**. Both lists are saved together.
- Use **Objects → +** to add a Box, Sphere, Cylinder, 2D plane, BodyChan or BodyKun.
- Click a shape or use the object list. Drag the white center circle to move across the view. Drag the red X, green Y or blue Z arrowhead for one axis. The native editor uses Blender-style Z-up. From the front, +X points right, +Y points away and +Z points up. Existing projects keep their positions and orientations.
- In **Move**, drag a coloured square to move on the other two axes. The blue square keeps height fixed. Hold Shift before dragging an arrow for the same plane constraint. Handles facing directly into the view can disappear. Orbit to see them.
- During a drag, hold Shift for fine movement or Ctrl to toggle grid snapping. Press X, Y or Z to constrain the move, or Shift with the axis key to exclude that axis. Release or press Enter to confirm. Escape or right-click cancels.
- Drag or type the position and size values. The coloured axis labels show which dimensions change together. A sphere shares one diameter across X, Y and Z. A cylinder shares X and Y, with Z for height. Resizing keeps the base at its current height. Check **Ignore ground collision** to lower a shape through the floor. This is also available under **Move**. The floor stays visible.
- Use the swatch to edit colour or tint. Click empty space to hide the arrows.
- **Undo** (Ctrl+Z) and **Redo** (Ctrl+Shift+Z or Ctrl+Y) cover objects, figures, poses, materials, lights, masks, bounce settings and saved view edits. Each drag takes one step. History keeps the last 100 edits. Flying and recalling views stay out of history.
- Turn on **Ground plane** in **Builder** to hide the boundary. Turn it off to restore the previous outline. Right-click the floor in Floor mode to change its colour.
- Planes are two-sided rectangles with no thickness. Set width and height, then drag or type the X, Y and Z rotations in degrees. The other shapes stay aligned with the world axes.
- Select a plane and choose **Import PNG / JPEG / HDR / EXR** or drop an image on the window in Environment or Materials. Import fits the aspect ratio and sets the base colour to white. The picture receives light and casts shadows, including PNG cutouts. Adjust its colour using the swatch. Use **Remove image** to clear it. HDR and EXR planes can use any aspect ratio. Their linear RGB values are stored in RGBE, without normalising exposure. The image acts as a surface texture with no emission. EXR alpha is ignored.
- Plane images keep up to 2,048 pixels on the longest side, with a combined 32 MiB budget for decoded RGBA pixels across both stages.

## Materials

- Choose the floor, mannequin or an object in **Materials**. Click a primitive in the viewport to select it without moving it.
- Every surface has the same controls. Pick its **Base colour** and lower **Roughness** for sharper reflections. Drag a number for fine adjustments or click to type. **Reset material** restores a matte surface.
- **Advanced → Separate diffuse roughness** lets matte scattering vary independently of the reflection and glass roughness. Turn it off to link them again.
- **Metalness** mixes in a tinted mirror. For a mirror, use white, reflectivity and specular strength at 1, roughness at 0. At roughness 1 the reflection spreads broadly and remains visible.
- **Specular strength** controls surface highlights, mirror reflections, clear coat and glass reflections. Zero turns them off. Light trapped inside glass can still reflect internally.
- **Translucency** sends the remaining light through the surface. For clear glass, set white, translucency 1, reflectivity 0, roughness 0 and **Index of refraction** 1.5. Increase roughness to frost it. Use 1.333 for water.
- **Transmission tint** controls how strongly the base colour filters light in glass, shadows and caustics. Use 0 for clear transmission, 1 for the original strength, or up to 16 for a stronger tint. Longer paths through a solid pick up more colour.
- **Light absorption** darkens the pigment while preserving surface reflections and clear coat. For glossy black plastic, try absorption 1, reflectivity 0, specular strength 1 and roughness 0.12. Use **Specular strength** to dim the highlights themselves.
- In glass and subsurface scattering, longer paths lose more light. At absorption 0.5, untinted glass passes about 90% through 0.1 scene units and 37% through one unit before surface losses. The slider maps to optical density per unit as `a / (1 − a)`, with 1 treated as fully absorbing. Glass planes and floors use a virtual thickness of 0.1 units at normal incidence. Existing projects keep their slider values, so older materials can look different.
- **Subsurface scattering** has independent **Intensity** and **Depth**. Intensity sets the fraction of diffuse light that scatters beneath the surface. Reflections and transmitted light keep their share. Depth sets the mean path length in scene units. Either at zero turns scattering off. Try depth 0.05, intensity 0.5 and a contrasting **Underlayer**. **Match base** links the colours again.
- A bright local source behind a scattering material can show through as a soft, tinted glow. This approximation uses the distance to the back face and fades with thickness. Use a nonzero source radius and increase scattering depth for stronger backlighting.
- Backlight a plane for thin translucent fabric. Light spreads sideways and reaches the camera from either face. The floor spreads light on its top face only.
- **Clear coat** adds a glossy layer. Its **Colour** filters the underlying material and emission. Its **IOR** controls the surface reflection and refraction through the coating. Raising **Coat roughness** softens its highlights and blurs both reflections and transmitted light underneath. With coat strength at zero, only base roughness applies. For polished latex, start with a dark saturated base, roughness 0.88, specular strength 1, coat strength 1, coat roughness 0.12 and reflectivity and translucency 0. Try large softboxes. This approximation follows the layered dielectric approach in [OpenPBR](https://help.maxon.net/r3d/houdini/en-us/Content/html/Material%2BOpenPBR.html).

Older projects load with their active base colour or optical tint and roughness. Mirror and Reflective migrate to full reflectivity, Glass to full translucency. Projects using the retired Female and Male rigs are unsupported.

## Lighting

- Start with **Sun**, **Sky** and **Spot 1**. Click a light’s name to edit placement and dimensions in **Properties** or intensity and colour temperature (2,000–12,000 K) in **Emission**. Switching a light off keeps its settings. Open **Light colour** and drag the gradient or type a temperature in the field on its right. Both use 100 K steps. The picker opens on **HSLA**. The last edit sets the colour. Double-click a local light to rename it. Sun and Sky have fixed names.
- Under **Sky**, choose **Desert** for the included panorama, **Studio** for the plain backdrop or **Import HDR / EXR** for a 2∶1 equirectangular image. Drop an HDR or EXR on the Lighting tab to change the sky. In Environment or Materials a selected plane gets the image instead. Rotate the environment to align landmarks and reflections.
- **Sky → Backdrop scale** changes the apparent size of the panorama from 0.25× to 3×. Try 0.6× when a room looks too large. The camera, scene, illumination and reflection directions stay fixed. This changes the framing of the background image, so reflected features may no longer line up with it.
- The skybox provides background, reflections and directional fill. The engine preserves the panorama’s relative brightness by default and stores up to 2,048 × 1,024 pixels in RGBE. Use Sky intensity to adjust brightness. The direct Sun is independent.
- New scenes use [Klippad Dawn 2](https://polyhaven.com/a/klippad_dawn_2) by Greg Zaal via Poly Haven, [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
- New scenes start with a 100,000 lux sun, about 20,000 lux of horizontal sky fill from Desert and 0 EV compensation. Auto exposure meters lit surfaces and falls back to the panorama when no lit surfaces are sampled. Set the sun’s azimuth around the stage, elevation above the horizon and softness in degrees. Zero softness makes sharp shadows. Sky provides independent fill.
- Use **+** to add up to eight Spot, Area or Point lights. Ctrl-click local lights to select several and use the trash button to delete them together. Select a light and use the axis arrows to move it. Type or drag the X, Y and Z fields for precise placement.
- **Detach** keeps the light’s position and orientation. In manual mode use X, Y and Z to rotate it. **Link aim** reconnects to a manual point along the beam. **Reset aim** points at the default target.
- **Point** shines in every direction and has no aim target. Set position, colour, intensity, source visibility and radius. A larger radius softens shadows. Increasing **Sharpness** concentrates the glow toward the centre of the sphere from every viewing angle. A radius of zero gives a point source with hard shadows.
- Choose a mannequin or shape under **Light Aim → Target** to keep a spot or area light pointed at it as it moves. Projects remember the link. Deleting the target leaves the light pointed at the last position.
- Select **Manual point**, drag the **Show aim handle** crosshair or edit the target coordinates to stop following. **Reset aim** points back to the centre of the figure’s starting position.
- For spots and area lights, **Orbit around aim target** moves the light while keeping it pointed at the target. **Distance** sets the radius in scene units. **Altitude** tilts the orbit from −90° below to +90° overhead. **Azimuth** turns around the target from −Y at 0° toward +X at 90°. Dragging the light or target updates these values.
- Set the spot’s full cone angle with **Spread**. **Source radius** controls the visible disc, its reflection and shadow softness. At zero the light still illuminates the scene as a point source with no visible disc. Increase **Sharpness** for a crisper cone edge.
- Set an area light’s width, height and roll. **Sharpness** narrows its beam toward a straight projection. **Edge falloff** starts at 0.50 and dims the edges of the panel to mimic a softbox. At fixed flux, the centre brightens to offset the dimmer edges.
- Turn on **Ring stencil** for a circular emitter. **Diameter** shares the panel width. **Ring width** sets the lit fraction of the radius. Falloff feathers both edges. High sharpness makes the ring pattern clearer on a nearby surface.
- **Show source** makes the emitting face visible directly to the camera. Position yourself in the beam to see it. Turn this off to hide the face while keeping the light and its reflections. A zero-radius spot has no visible disc.
- Select a spot and drop a PNG onto the window. Black blocks its beam and white transmits it. Adjust the stencil’s offset, scale and rotation. Uncheck **Stencil** to bypass it or drop another image to replace it. Each spotlight has its own mask.

Output uses the source-specific units in [Engine validation](#engine-validation). Colour temperature approximates blackbody colour. Area panels default to one-sided emission. Click a numeric value to type or drag it to adjust the value.

## Frame a reference

- **Camera → Orbit → Surface** circles the nearest surface at the centre of the view. Each drag picks a fresh pivot and keeps it fixed until release. When looking at empty sky, the camera uses the selection depth if available. **Selection** circles the selected object instead.
- Choose **Camera → Orbit → Point** to place a pivot. Drag its gold crosshair or edit X, Y and Z. **Aim** centres the target. Orbit preserves the framing and distance in both projections. Saved views and projects remember custom points.
- Point inside the viewport. Hold right-click to look and release it to edit. **WASD** follows your horizontal heading. **Space** rises and **Ctrl** descends. You can fly through objects.
- Adjust **Fly speed** for fine positioning or faster travel. Scroll over the viewport to change perspective field of view or orthographic height.
- **Home** restores the initial view. **Lock** prevents flight and reframing while you edit the scene.
- **Perspective** uses vertical field of view. **Orthographic** uses the visible height in scene units. Lower the height to zoom in.
- Under **Saved views**, enter a unique name and click **Save**. Click a name to recall its framing or **Update** to replace it. Save the project to keep the views. Camera changes stay out of object undo.
- **Greyscale** changes the displayed values without editing materials. **Hide guides** removes viewport handles and the status label.
- After the chosen number of samples, **Export PNG** saves the current rendered view without overlays to `references/` in the working directory. The panel shows the saved path. The command-line `--capture` option still includes the interface.

## Run

On Linux with Nix flakes and Vulkan drivers, run `direnv allow` once per checkout or use `nix develop` for the pinned Rust toolchain and desktop libraries. To launch directly, use `nix develop -c cargo run --release`. Without Nix, install stable Rust, a native linker and Vulkan drivers.

```sh
cargo run --release
cargo run --release -- --mask stripes.png
cargo run --release -- --capture study.png
cargo run --release -- --direct --capture direct.png
cargo run --release -- --benchmark --compute
cargo run --release -- --benchmark --ray-query
```

On Windows, install stable Rust with the Visual Studio C++ build tools and a current GPU driver, then run `cargo build --locked --release`. Launch `target\release\light-studio.exe` from the project root.

To build the Windows x64 editor on Linux, run the following from the repository root. The build uses Nix, zsh, rustup with Rust 1.100.1, jq, curl and Wine. The first run needs network access for missing dependencies.

```sh
nix develop --offline -c zsh tools/build-windows.zsh
```

The script uses pinned MinGW tools and Cargo’s normal release settings. The executable is `x86_64-pc-windows-gnu/release/light-studio.exe` under `CARGO_TARGET_DIR` (default `target`). Copy just the executable to Windows. The Vulkan renderer and GPUI shaders are embedded.

On the first build, Wine runs a small shader compiler against the GPUI source selected by `Cargo.lock`. The script verifies the compiler DLL by SHA-256 and caches the 16 compiled shaders under the Cargo target directory. Set `GPUI_SHADERS_DIR` to matching precompiled shaders to skip Wine. For the optional NVIDIA build, set `CUDA_INCLUDE` and `OPTIX_INCLUDE` to the Windows header directories on Linux and append `--features optix`. Both builds write the same executable path.

Both Linux-built releases ran on Windows 11 with an RTX 3070 Ti. The standard capture and the OptiX editor’s before-and-after lighting screenshots matched the earlier Windows-built MinGW version pixel for pixel. The separate `--optix-check --ray-query` run reduced linear RGB error against the 64-sample reference. The earlier Windows build also saved a Linux project that reopened on Linux with its lighting and camera edits intact. MSVC remains untested.

See the [path tracing experiment log](docs/path-tracing.md) for preset decisions and the repeatable Fast viewport benchmark.

Open **Project → Rendering → Path tracing**. **Off** keeps direct light, reflections and glass. **Fast** (default) traces fresh paths using Standard. **Accurate** uses ReSTIR BDPT for more work per sample, including light through glass. Fast can give a cleaner view in the same time. Depth of field falls back to Fast. The project stores zero bounces when off. The method and previous nonzero bounce count last for the session. Other methods remain available from the command line.

**Unified** (`--unified`) traces one fresh camera path per pixel and adds BDPT’s glass lighting on visible surfaces. It skips neighbour replay and full-size path history. A single rough solid can use a direct light connection. Smooth or overlapping glass uses photon projection. As with BDPT, a translucent floor disables these connections. Adaptive sampling pauses in Unified, and depth of field uses Standard in the native editor.

**ReSTIR PT** reuses paths from neighbouring pixels. **ReSTIR BDPT** also traces caustics onto visible surfaces. All reuse modes are experimental and can use more time and GPU memory. Launch with `--restir-pt` or `--restir-bdpt` to select one. Use `--workspace project` to open the rendering controls.

**ReSTIR PT Enhanced** (`--restir-pt-enhanced`) is Light Studio’s adaptation for stationary accumulation. It alternates reciprocal pixel pairs with same-pixel reuse. At a diffuse primary hit it combines a fresh continuation and a previous reservoir, checks visibility and projected footprints, and traces only the selected continuation. Repeated seeds in a 5×5 neighbourhood reduce the influence of history. Every eighth pass starts fresh. Camera and scene changes discard history.

Direct lighting is sampled fresh. Glass, scattering and other unsupported primary paths use fresh transport. Picture planes can change visibility stochastically, so scenes containing them disable reconnection. The two reservoirs use 96 bytes per pixel in total (about 190 MiB at 1080p or 759 MiB at 4K). Lower the viewport cap if needed. Fast remains the default.

Run `--enhanced-check --ray-query` or `--enhanced-check --compute` without a window. This compares Standard, ReSTIR PT, ReSTIR BDPT, Enhanced, Unified and Selective at eight passes. The studio test uses BodyChan and two shapes. The area test adds a mirror and glass under an area light. The stress test keeps the mirror and glass under default lighting. Rare bright paths can dominate the stress test at eight samples, so it reports energy drift without applying the 1.5% limit used for the other scenes. Floor caustic photons are disabled. BDPT, Unified and Selective can still project light through glass, so error against Standard includes differences in lighting. Times include per-pass synchronization and exclude shader warmup, readback and presentation. Linear RGB RMSE and summed RGB energy use one deterministic sequence against Standard passes 33–160. The three batches measure timing variation only. Add `--optix-check` to `--enhanced-check` on the NVIDIA build to measure final filtering for each mode. Filter timings include driver setup, transfers and a readback for comparison. Compare both elapsed time and error when choosing a mode.

The native enhanced check also reports Guided rows for each selectable method at eight passes, plus four, twelve and sixteen passes for Standard and Enhanced. These use the median of five warmed batches with filtering and display mapping on every pass, synchronized at the end of each batch. Rates count accumulated pixel estimates and exclude presentation. The check also validates smaller motion previews and compares same-size studio exports with unfiltered output.

Run `--matrix-check --ray-query` to compare 32 configurations in each scene at 640×360. Tests 1–16 use split traversal and 17–32 repeat them with standard ray queries. Each block of four tests runs Standard, Unified, Selective and the five-strategy router in that order. The four blocks use no add-ons, adaptive sampling, glossy denoising and both. Eight full passes and fourteen adaptive passes each schedule eight camera estimates per pixel on average. The router can skip stable pixels. Glass photon work runs on every pass in the bidirectional modes.

Times include guide collection and, where applicable, two filtering stages. Render-only FPS is 1000 divided by batch milliseconds. `samples/s` counts accumulated pixel estimates including reuse. `fresh/s` excludes neighbour reuse and stable skips, counting camera paths launched, including reconnection attempts. An untimed replay counts reused estimates. These rates exclude presentation, setup and readback.

Run `--routing-check --ray-query` for the three stationary scenes at 640×360. Standard, Selective and Five use the original traversal. The remaining rows use hardware for primary figure hits and photon paths, then compute for secondary and visibility rays. With `--compute` those rows use compute throughout. Split is uniform sampling. Reuse and Router test Selective and five-way routing, with Grouped and Combined testing the same decisions in a separate dispatch. Route counts are fresh, neighbour, attempted reconnection, projected photon and skipped. Adaptive spends two full passes and half a pass thereafter, so 8 and 14 passes average 5 and 8 samples. Guided collects geometry and variance. Variance and Glossy include two filter passes on stationary history, with Glossy adding roughness and hit distance. These are local experiments without motion reprojection or a trained sampler. Times use the median of three synchronized renders plus the median of five warm filter executions where applicable.

**Viewport** limits the height of the rendered scene. The interface stays at the window’s native resolution. At 3440 × 1440, choosing 1080p renders 2580 × 1080 with the same framing. The cap never enlarges a smaller viewport. Movement previews halve each dimension again. Images stay within 2160 rows and the 3840 × 2160 pixel budget.

**Export** defaults to the viewport size. Choose a separate size up to 4K to render a PNG at that resolution with the same aspect ratio. A different size or adaptive preview requires a full render. You can cancel it in Project. The editor keeps displaying the last completed image until export finishes.

**Denoise** starts on **Guided** in the native editor. Both path tracing presets filter each displayed pass using variance, surface identity, depth, normals, roughness and hit distance. This adds about 80 bytes per pixel (158 MiB at 1080p). Choose **Off** to see raw samples. Switching Guided on or off restarts sampling. Guided falls back to Spatial for direct lighting and Standard with adaptive sampling. Still profiling keeps denoising off. **Spatial** filters nearby colours during rendering. **OptiX AI** filters the final stationary image on a background worker in the NVIDIA-enabled Windows build. It uses the first CUDA device, with a CPU transfer in each direction. The original accumulation stays intact. If the driver rejects filtering, Light Studio shows the error and switches to Spatial. **Adaptive sampling** lets stable pixels take fewer samples after the first 32 passes, with one revisit per eight passes. It can miss rare highlights. It applies to stationary views with path reuse off. Adaptive sampling starts off. PNG exports remain unfiltered and fully sampled.

**Hardware ray tracing** selects the intersection backend independently. Switching restarts sample accumulation and keeps the scene and camera intact. The choice stays active across projects until you quit. Hardware ray tracing starts on when the adapter supports it. Otherwise Light Studio uses compute. Pass `--compute` to start with it off or `--ray-query` to require Vulkan ray queries.

**Show FPS** displays the viewport frame rate beside the sample count or Preview label. It starts off each launch. At the sample target the renderer stops and the counter keeps the last active reading. Hide guides hides both counters.

Hardware ray tracing defaults to split traversal. Primary figure hits and photon paths use Vulkan ray queries. Secondary and visibility rays use compute. At 512 or more scene shapes the renderer keeps full hardware traversal and culls groups of objects before the analytic tests. The toggle is disabled if the current GPU or driver lacks support. The full-screen benchmark exits automatically.

New scenes start with BodyChan in a T-pose. Choose BodyKun in **Object Properties** or launch with `--model bodykun`. Add `--t-pose` to the capture command for the initial pose.

Capture mode opens the posed study with a block and sphere, saves the window at the selected sample count and exits. Add `--mask path.png` to include a mask. Black blocks light and white transmits it. Masks are resampled to 256 × 256 using luminance.

**Rendering → Samples** selects powers of two from 1 to 4,096. The default is 128. Dragging uses half resolution per axis and one diffuse bounce unless disabled. Releasing returns to the selected depth and refines up to the chosen sample count at viewport resolution capped at 3840 × 2160.

On an opaque floor, glass mannequins, spheres, cylinders and blocks can focus sunlight and local lights into bright patterns called caustics. Light can pass through multiple solids, even with diffuse bounces off. Each crossing uses the refractive indices on both sides. In overlapping volumes, the last solid entered takes priority until the ray leaves it.

Choose **Rendering → Floor caustics area** to change the square centred on the floor origin. Projects save this size. The default is 10.75 × 10.75 m. Outside the square, glass shadows use a straight-line approximation.

Each size preserves 64 grid cells per scene unit. Doubling the side length from 10.75 to 21.51 m increases grid and photon storage from about 6.3 to 13 MiB. The grid is allocated only for solid glass over an opaque floor. Smaller areas reduce memory use and the work of clearing the grid each frame. The renderer traces up to 18 steps per path and uses fewer rays during motion. Very thin gaps, coincident faces and open meshes can give inaccurate results.

## Mannequins

BodyChan and BodyKun are built into the app. Each figure keeps its own pose, joint limits and material. The benchmark uses BodyKun in its default T-pose.

- Choose **Objects → +** in Scene or Builder. Add up to eight figures, subject to GPU capacity.
- Use the visibility switch to hide an item from the viewport, lighting and exports. Ctrl-click to select several rows or objects. Click empty space to deselect. Trash deletes the selection in one undo step.
- Choose **Model** and adjust **Height** in metres. The standing height scales the whole figure regardless of pose.
- Enable **Move** in Object Properties to drag an axis arrow. You can also enter X, Y and Z offsets or reset its position. The placement stays the same when switching models or poses.

### Import an OBJ or FBX

- In the native editor, click **Import object…** below the Scene object list or drop an OBJ or FBX onto the window.
- OBJ files and FBX files without a skin load as static objects. All mesh parts move together. Export OBJ with Y up. The importer keeps that file convention and the editor displays Z up. Objects start at 1 m tall. Adjust **Height**, position, rotation and the shared material in Object Properties.
- Imported objects use the same eight slots as figures. External materials and texture files are not loaded. Skinned FBX files open in Pose mode.
- In **Object Properties → Pose**, pick a dot or choose the original bone name from **Joint**. Rotate the rings or edit the three angles. **Reset pose** restores the bind pose.
- **Hand posing** shows recognized Mixamo fingers on both hands. Hiding them keeps their rotations. Mixamo collarbones follow arm elevation and can also be rotated directly.

The project embeds the entire source file, including hidden skeleton nodes and animation data. Consider what the FBX contains before sharing a project. Deleting a figure leaves its model in the project’s model picker. The 64 MiB project limit includes the encoded source files.

The editor renders skinned meshes with the figure material and supports direct bone rotation. It does not run rig scripts, solve IK, play animation clips or apply the bundled human pose library and limits to imported bones. Use a single skin per mesh with weights on every vertex. The import limit is 500,000 triangles and 4,096 skeleton nodes, subject to GPU capacity.

### Optional CGTrader mannequins

Download either or both models and save the OBJ files at the paths below.

- [Female Mannequin](https://www.cgtrader.com/free-3d-models/character/woman/female-mannequin-b8c7b948-add1-47c9-a89a-cabfb1353ad9) → `models/female.obj` (**CG Female**)
- [Male Mannequin](https://www.cgtrader.com/free-3d-models/character/man/male-mannequin-47bd7b36-d645-4a0c-9813-0f9f42c8d0f6) → `models/male.obj` (**CG Male**)

Start the app from the project root. These unrigged figures support movement and materials. Projects reference each OBJ by name, so you’ll need the matching file on any other computer where you open the project.

### Rebuild the bundled models

The source is *BodyChan - BodyKun Posable Drawing Figures*, supplied as [CC0 1.0](assets/BODY_FIGURES_LICENSE.txt). To regenerate the two assets, run this from the project root with Blender 5.3.1 and your copy of the source file.

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/bake_humans.py -- "/path/to/BodyChan - BodyKun Posable Drawing Figures.blend"
```

The converter writes `assets/bodychan.lsh` and `assets/bodykun.lsh`. It maps the deform bones and skin weights to the 15 pose controls and two collarbones, straightens the arms into a T-pose and blends the segmented waist and hip seams. Fingers and toes follow their hands and feet. Blender’s IK controls and scripts stay in the source file. Recompile Light Studio to use the new files.

### Pose a mannequin

Choose **T-pose**, **Wave**, **Seated**, **Balance** or **Spear** under **Object Properties → Pose**. Add saves the current joints under a name. Edit updates a named pose from the current joints. Delete removes it from the menu. These actions apply to built-ins too. The library is shared across projects on this device. Existing figures keep their own poses. For repeatable captures, use e.g. `cargo run --release -- --model bodychan --balance --capture balance.png`. The other study flags are `--seated` and `--spear`.

- **Seated** checks the bent legs, the elbow resting on the raised knee and the hand near the cheek. No seat prop is included.
- [**Balance**](https://www.posemaniacs.com/tools/viewer/poses/01HQDFKPCBXQWMN63S1VQMQVK1) checks the palms, overhead shoulder and raised knee.
- [**Spear**](https://www.posemaniacs.com/tools/viewer/poses/01HM418K96514ZRAKKEJQN7NFP) checks the staggered stance and raised arms. Hands have fixed fingers and there is no spear prop.

1. Choose **Pose** and select a dot or choose a joint by name.
2. Drag the red X, green Y or blue Z ring around the joint. Each ring follows its joint axis. Drag along the line when a ring appears edge-on. Use the matching slider for precise angles. The elbow’s Z control turns the palm around the forearm axis.
3. Use **Reset joint** for one joint or **Reset pose** to return to the supplied stance.
4. Choose **Move** to hide the handles while keeping the pose.

Each bundled mannequin has 15 editable joints. Both collarbones follow arm movement automatically. Dual quaternion skinning helps preserve volume at bent joints. Wrist limits reduce sideways movement near full flexion. Joint limits are approximate. Re-enabling limits preserves existing angles and lets you move back into range. Extreme rotations can pinch the mesh, and feet can pass through the floor. Ground collision applies to placement only. Joint posing and object-to-object collisions are unconstrained.

## Stationary project benchmark

- Open a saved 128-sample project with `cargo run --locked --release -- --compute --profile-still 32 --project "scene.lightstudy"`. Use `--ray-query` for hardware traversal or `64` for the larger camera workgroup.
- Keep the fullscreen viewport still. After 16 warmup samples the profiler restarts accumulation, times 128 samples through GPU completion, prints a `STILL` JSON line and exits. Use the same viewport, GPU, build and project across trials.
- On Windows place both `tools/profile-still` scripts beside `light-studio.exe` in a writable directory. Open `profile-still.cmd`, select the project and let all 12 runs finish. The CSV contains timing, setup and a raw output fingerprint. The project and rendered pixels stay local.
- Compare medians separately for each backend. Camera width stays eight. Height changes from four to eight while photon, scattering, resume and ordering passes stay fixed. GPU pass times are milliseconds per sample. The remainder includes editor work, setup, transfers, waits and presentation between samples. It cannot isolate presentation time.
- The profiler requires Vulkan timestamps and path reuse off. Verify fingerprints within a backend before comparing speed. A change can indicate a rendering difference or a different order of floating-point photon accumulation.

## Optional NVIDIA denoiser

On Windows, set `CUDA_INCLUDE` to the directory containing `cuda.h` and `OPTIX_INCLUDE` to the directory containing `optix.h`. Build with `cargo build --locked --release --features optix`. Tested with CUDA 12.9 headers and [OptiX 8.1 headers](https://github.com/NVIDIA/optix-dev/tree/v8.1.0). The NVIDIA driver supplies the runtime. Standard native builds retain Off, Guided and Spatial.

Run `light-studio.exe --optix-check --ray-query` for a windowless comparison of an eight-sample image and its denoised copy against a 64-sample reference. The reported time includes driver setup and image transfers. Rendering still uses Vulkan.

## Experimental OptiX tracing comparison

Use the Windows denoiser prerequisites above with CUDA 12.9 `nvcc` on PATH and build with `--features optix-trace`. Run `light-studio.exe --trace-check` headlessly on a single NVIDIA GPU (CUDA device 0, Vulkan ray queries required). Linux builds of this feature run only the Vulkan reference. This experiment does not change the interactive renderer.

The check sends the same 1024×1024 primary rays through the bundled BodyChan mesh in camera and permuted order. It compares hit status and distance within 0.1 mm. Timings are medians of 15 CPU wall-clock measurements from submission through synchronization after one warmup. Vulkan uses the app’s indexed, instanced mesh. OptiX uses a single unindexed triangle acceleration structure. Setup, uploads, readback, shading and UI are excluded. Differences include driver overhead and cannot predict frame rates.

## BodyKun benchmark

Both renderers use the [bundled BodyKun model](#rebuild-the-bundled-models). Run `cargo run --release -- --benchmark --compute` or replace `--compute` with `--ray-query`. Each pass moves a striped spotlight over the same T-pose with sun and sky, using 30 warm-up frames and 180 measured frames.

### Engine validation

- Run `cargo run --release --locked -- --reuse-check --compute` or use `--ray-query` to compare standard and experimental rendering, including pose and lighting edits, room geometry and caustics.

- Run `cargo run --release --locked -- --camera-check --compute` or use `--ray-query` for relative exposure, HDR reuse, focal length and thin-lens blur checks.
- Run `cargo run --release --locked -- --transport-check --compute` or use `--ray-query`. The process exits after the checks and writes PNGs and linear RGBA32F samples under `references/<backend>/`. Alpha holds the sample count.
- Use `--benchmark --headless --ray-query` or `--benchmark --headless --compute` to run three render-only passes without a window or display server. The older `--transport-check --benchmark` combination runs the same headless benchmark. Matte, optics and frosted glass use the same pose and moving light. Timings include CPU submission and waiting for completion.
- On Windows, keep `tools/benchmark.ps1` beside this version of `light-studio.exe`. Run `.\benchmark.ps1` from an existing PowerShell session or background runner. It uses the current console and writes timestamped logs beside the executable. Use `-Backend compute` for compute. Older executables ignore `--headless` and can open fullscreen. The benchmark still loads the GPU.
- Project version 11 stores lengths in cm. The internal mesh coordinate basis maps the 2.12-unit reference figure to 190 cm. Version 10 retains the lighting rig, camera and saved views. Relative light intensities reset to calibrated defaults. Earlier versions reset lighting and framing. Keep a copy for older builds.
- Linear RGB uses sRGB primaries and luminance weights 0.2126, 0.7152 and 0.0722. Custom colours and gels accept linear triples or sRGB hex strings. Only the source is luminance-normalised. A gel absorbs light.
- The sun uses direct normal lux and full angular diameter. Points use lumens, spots use on-axis candela and panels use lumens or luminance in cd/m². Surface emission uses cd/m². An uncalibrated HDR sky retains its relative scale. Avoid adding a second sun to an HDR panorama that already contains one.
- The floor photon pass targets solid glass under the sun and analytic lamps. Sky and glowing surfaces contribute through camera paths. Straight transparent shadows, thin sheets and the floor reconstruction remain approximations.
- The rough-surface lookup estimates [Turquin's multiple scattering correction](https://blog.selfshadow.com/publications/turquin/ms_comp_final.pdf#page=4) from single-scatter escape fractions. This restores energy approximately without modelling each microscopic bounce. The camera display pass applies manual or auto exposure, white balance, tone mapping and sRGB encoding to the accumulated frame.

### Historical measurement before the transport changes

Tested on Linux Wayland with an RX 9070 XT, Mesa 26.3.2 RADV and Vulkan. The driver emitted a non-conformance warning. The 960 × 540 preview was displayed at 1920 × 1080 inside a 5120 × 1440 window.

| Renderer | Scene | Mean render | Render p95 | Mean window interval | Window p95 | Window FPS |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Compute | Matte | 1.537 ms | 1.705 ms | 4.166 ms | 4.215 ms | 240.0 |
| Compute | Mirror and glass | 1.610 ms | 1.754 ms | 4.167 ms | 4.191 ms | 240.0 |
| Vulkan ray queries | Matte | 1.535 ms | 2.355 ms | 4.175 ms | 4.198 ms | 239.5 |
| Vulkan ray queries | Mirror and glass | 2.000 ms | 2.205 ms | 4.167 ms | 4.182 ms | 240.0 |

Render times include submission and waiting for GPU completion. Window intervals include presentation. The Windows x64 executable opened a multi-figure project under Wine. RTX 3070 and entry-level GPU measurements remain open.

[Rendering papers and sources](SOURCES.md) · [UI design and mockups](docs/ui/design.md) · [Original design](docs/superpowers/specs/2026-12-20-light-study-design.md) · [GNU GPL v3.0](LICENSE)
