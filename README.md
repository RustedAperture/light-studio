# Light Study

A desktop lighting reference for 2D artists. Pose a mannequin and study how the lighting changes as you move a spotlight.

- [ ] Start in **Studio** or choose **Colour study** for a red block and white sphere.
- [ ] Add objects, move them by dragging and use the colour swatch to study reflected light.
- [ ] Open **Lighting** to aim a light, soften its shadows or add a stencil.
- [ ] Open **Materials** to edit colour, roughness, reflective finishes and glass.

## Save and reopen projects

- **Save** (Ctrl+S) writes a single `.lightstudy` file. Use **Save as** (Ctrl+Shift+S) to keep a separate version.
- **Open** (Ctrl+O) loads a project. You can also drop it onto the window or use `cargo run --release -- --project Evening.lightstudy`.
- **New** (Ctrl+N) starts a fresh scene. New, Open and closing the window prompt you to save any unsaved edits.

Projects preserve both stages, surface materials, mannequin poses and limits, lights, stencil pixels, optics, bounces, camera framing, lock, guide visibility, greyscale and named views. Undo history stays in the current session.

BodyChan and BodyKun travel with the project, including both meshes and their credits. Version 5 projects also embed plane images, imported panoramas and the sample target. Projects have a 64 MiB limit. A failed load keeps the current scene intact.

## Stage objects

- Use **+ Block**, **+ Sphere**, **+ Cylinder** or **+ Plane**. Clear **Mannequins** for a still life.
- Click a shape or use the object list. Drag its surface to move across the view. Drag the red X, green Y or blue Z arrowhead for one axis. The blue arrow controls world depth.
- Drag or type the position and size values. Resizing keeps the base at its current height. **Floor** places the object on the ground. Check **Ignore ground collision** to lower a shape through the floor. This is also available under **Move mannequin**. The floor stays visible.
- Use the swatch to edit colour or tint. **Deselect** hides the arrows.
- **Undo** (Ctrl+Z) and **Redo** (Ctrl+Shift+Z or Ctrl+Y) cover objects, figures, poses, materials, lights, masks, bounce settings and saved view edits. Each drag takes one step. History keeps the last 100 edits. Flying and recalling views stay out of history.
- Studio and Colour study have separate objects. They share the figures, lights, floor and history.
- Planes are two-sided rectangles with no thickness. Set width and height, then drag or type the X, Y and Z rotations in degrees. The other shapes stay aligned with the world axes.
- Select a plane and choose **Import PNG / JPEG** or drop an image on the window in Stage or Materials. Import fits the aspect ratio and sets the base colour to white. The picture receives light and casts shadows, including PNG cutouts. Adjust its colour using the swatch. Use **Remove image** to clear it.
- Plane images keep up to 2,048 pixels on the longest side, with a combined 32 MiB budget for decoded RGBA pixels across both stages.

## Materials

- Choose the floor, mannequin or an object in **Materials**. Click a primitive in the viewport to select it without moving it.
- **Standard** uses a base colour. Roughness 0 gives sharp highlights and 1 is matte. Try a red floor under a white sphere and compare 0 and 2 diffuse bounces.
- **Reflective** and **Glass** share a tint and roughness setting. Start at 0 for a sharp reflection or clear glass. Switching back to Standard restores the painted colour and roughness.
- Each mannequin has one material. Choose a figure by number in **Materials**. **Reset material** restores neutral matte shading.
- For glass, drag **Index of refraction** or click its number and type a value from 1 to 4. Compare 1.333 for water with 1.5 for glass. Solid glass absorbs more colour over longer paths. A glass plane acts as a thin sheet. Even black glass transmits about 5% of light over one scene unit, with more transmission through thinner objects.
- Drag a material number for adjustments of 0.00001 or click to type. Roughness, absorption and scattering sliders give more travel to low values.
- **Light absorption** on Reflective darkens both the reflection and the light returning from below it. Zero keeps the full response, even for a black tint. One absorbs all light.
- **Subsurface scattering** sets the average distance between scattering events in scene units. Solids use up to eight internal events. Start around 0.05 and increase samples to reduce grain.
- **Underlayer** changes the colour beneath the reflective coating. It becomes visible as you raise scattering. **Match tint** links it back to the surface tint.
- To simulate a translucent sheet, select a plane, set **Reflective**, raise scattering and aim a light at its back. Light spreads sideways and reaches the camera from either face without adding geometry. The floor spreads light on its top face only.
- **Reflective + glass** on Stage adds the demo props. Reflections and refraction work at zero diffuse bounces.

Older projects keep the studio backdrop and open Mirror materials as Reflective with scattering off. Projects using the retired Female and Male rigs are unsupported.

## Lighting

- Start with **Sun**, **Sky** and **Spot 1**. Click a light’s name to edit intensity and colour temperature (2,000–12,000 K). The checkbox switches it off and keeps its settings.
- Under **Sky**, choose **Desert** for the included panorama, **Studio** for the plain backdrop or **Import HDR / EXR** for a 2∶1 equirectangular image. Drop an HDR or EXR directly onto the window to import it. Rotate the environment to align landmarks and reflections.
- The skybox provides background, reflections and directional fill. The app normalises the panorama’s average brightness and stores up to 2,048 × 1,024 pixels in RGBE. Use Sky intensity to adjust brightness. The direct Sun is independent.
- New scenes use [Klippad Dawn 2](https://polyhaven.com/a/klippad_dawn_2) by Greg Zaal via Poly Haven, [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
- Set the sun’s azimuth around the stage, elevation above the horizon and softness in degrees. Zero softness makes sharp shadows. Sky provides independent fill.
- Add up to eight local lights in any combination of **+ Spot** and **+ Area**. Drag a numbered circle or rectangle to move it parallel to the camera. Type or drag the X, Y and Z fields for precise placement.
- Turn on **Show aim handle** and drag the crosshair, or change the aim target coordinates. **Reset aim** points back to the centre of the figure’s starting position.
- Set the spot’s full cone angle with **Spread**. Increase **Source radius** for softer shadows or use zero for a point source. Increase **Sharpness** for a crisper cone edge.
- Set an area light’s width, height and roll. **Sharpness** narrows its beam toward a straight projection. **Edge falloff** dims the edges of the panel to mimic a softbox.
- Turn on **Ring stencil** for a circular emitter. **Diameter** shares the panel width. **Ring width** sets the lit fraction of the radius. Falloff feathers both edges. High sharpness makes the ring pattern clearer on a nearby surface.
- **Show source** makes the emitting face visible directly to the camera. Position yourself in the beam to see it. Turn this off to hide the face while keeping the light and its reflections. A zero-radius spot uses a small visible disc.
- Select a spot and drop a PNG onto the window. Black blocks its beam and white transmits it. Adjust the stencil’s offset, scale and rotation. Uncheck **Stencil** to bypass it or drop another image to replace it. Each spotlight has its own mask.

Intensity uses relative units. Colour temperature approximates blackbody colour. The area panels emit from one side and their outlines are viewport guides.

## Frame a reference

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
cargo run --release -- --benchmark
cargo run --release -- --benchmark --ray-query
```

On Windows, install stable Rust with the Visual Studio C++ build tools and a current GPU driver, then run `cargo build --locked --release`. Launch `target\release\light-study.exe` from the project root.

Scroll down to **Rendering** in any tab and toggle **Hardware ray tracing**. Switching restarts sample accumulation and keeps the scene and camera intact. The choice stays active across projects until you quit. Each launch starts in compute mode unless you pass `--ray-query` for a capture or benchmark.

**Show FPS** displays the viewport frame rate beside the sample count or Preview label. It starts off each launch. At the sample target the renderer stops and the counter keeps the last active reading. Hide guides hides both counters.

Hardware ray tracing uses experimental Vulkan ray queries for mannequin triangles. The other shapes use the same analytic intersections in both modes. The toggle is disabled if the current GPU or driver lacks support. The full-screen benchmark exits automatically.

New scenes start with BodyChan in a T-pose. Choose BodyKun in **Stage** or launch with `--model bodykun`. Add `--t-pose` to the capture command for the initial pose.

Capture mode opens the posed study with optics enabled, saves the window at the selected sample count and exits. Add `--mask path.png` to include a mask. Black blocks light and white transmits it. Masks are resampled to 256 × 256 using luminance.

**Rendering → Samples** selects powers of two from 1 to 4,096. The default is 128. Dragging uses half resolution per axis and one diffuse bounce unless disabled. Releasing returns to the selected depth and refines up to the chosen sample count at viewport resolution capped at 3840 × 2160.

On a **Standard** floor, glass mannequins, spheres, cylinders and blocks can focus sunlight and local lights into bright patterns called caustics. Light can pass through multiple solids, even with diffuse bounces off. Each crossing uses the refractive indices on both sides. In overlapping volumes, the last solid entered takes priority until the ray leaves it.

Choose **Rendering → Floor caustics area** to change the square centred on the floor origin. Projects save this size. New and older projects default to 12 × 12 units. Outside the square, glass shadows use a straight-line approximation.

Each size preserves 128 grid cells per unit. Doubling the side length from 12 to 24 increases grid memory from about 27 to 108 MiB. The grid is allocated only for solid glass over a Standard floor. Smaller areas reduce memory use and the work of clearing the grid each frame. The renderer traces up to 18 steps per path and uses fewer rays during motion. Very thin gaps, coincident faces and open meshes can give inaccurate results.

## Mannequins

BodyChan and BodyKun are built into the app. Each figure keeps its own pose, joint limits and material. The benchmark continues to use BaseMesh.

- In **Stage**, click **+ Add** beside **Mannequins**. Up to eight figures can share a scene, depending on GPU storage. You can use the same model more than once.
- Use the numbered list to select a figure. **Visible** hides one figure and **Remove** deletes it. Clear **Mannequins** to hide the whole group.
- Drag **Scale** or enter **Standing height** in scene units. The height refers to the standing model, so sitting down keeps its proportions.
- Enable **Move mannequin** in Stage to drag the white centre or an axis tip. You can also enter X, Y and Z offsets, drop the figure to the floor or reset its position. The placement stays the same when switching models or poses.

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

The converter writes `assets/bodychan.lsh` and `assets/bodykun.lsh`. It maps the deform bones and skin weights to the 15 pose controls and two collarbones, straightens the arms into a T-pose and blends the segmented waist and hip seams. Fingers and toes follow their hands and feet. Blender’s IK controls and scripts stay in the source file. Recompile Light Study to use the new files.

### Pose a mannequin

Choose **T-pose**, **Wave**, **Seated**, **Balance** or **Spear** in the scene panel. Selecting a preset replaces the current pose. For repeatable captures, use e.g. `cargo run --release -- --model bodychan --balance --capture balance.png`. The other study flags are `--seated` and `--spear`.

- **Seated** checks the bent legs, the elbow resting on the raised knee and the hand near the cheek. No seat prop is included.
- [**Balance**](https://www.posemaniacs.com/tools/viewer/poses/01HQDFKPCBXQWMN63S1VQMQVK1) checks the palms, overhead shoulder and raised knee.
- [**Spear**](https://www.posemaniacs.com/tools/viewer/poses/01HM418K96514ZRAKKEJQN7NFP) checks the staggered stance and raised arms. Hands have fixed fingers and there is no spear prop.

1. Turn on **Pose joints** and select a dot or choose a joint by name.
2. Drag the red X, green Y or blue Z ring around the joint. Each ring follows its joint axis. Drag along the line when a ring appears edge-on. Use the matching slider for precise angles. The elbow’s Y control turns the palm around the forearm axis.
3. Use **Reset joint** for one joint or **Reset pose** to return to the supplied stance.
4. Turn off **Pose joints** to hide the handles while keeping the pose.

Each bundled mannequin has 15 editable joints. Both collarbones follow arm movement automatically. Dual quaternion skinning helps preserve volume at bent joints. Wrist limits reduce sideways movement near full flexion. Joint limits are approximate. Re-enabling limits preserves existing angles and lets you move back into range. Extreme rotations can pinch the mesh, and feet can pass through the floor. Ground collision applies to placement only. Joint posing and object-to-object collisions are unconstrained.

## Benchmark asset

[BaseMesh Rigged](https://blendswap.com/blend/3500) by Ben Simonds, rigged by Siarhei Chekolian, is [CC0](assets/BLENDSWAP_LICENSE.txt). The bundled mesh contains two fixed poses derived from the original rig weights. Each pose has 12,864 triangles and a bounding volume hierarchy for ray tracing.

To regenerate the asset, extract BaseMeshRig.blend from the linked ZIP and run from the repository root with Blender 5.3.1. The application itself runs without Blender.

```sh
blender -b --factory-startup --disable-autoexec /path/to/BaseMeshRig.blend --python-exit-code 1 -P tools/bake_mannequin.py
```

## Local measurement

Tested on Linux Wayland with an RX 9070 XT, Mesa 26.3.2 RADV and Vulkan. The driver emitted a non-conformance warning. Each run moved the same striped spotlight over the BaseMesh pose with sun and sky, using 30 warm-up frames and 180 measured frames per configuration. The preview rendered at 960 × 540 and filled a 1920 × 1080 display at 60 Hz.

| Renderer | Scene | Mean render | Render p95 | Mean window interval | Window p95 | Window FPS |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Compute | Matte | 1.628 ms | 1.691 ms | 16.679 ms | 17.111 ms | 60.0 |
| Compute | Mirror and glass | 1.693 ms | 1.735 ms | 16.677 ms | 17.127 ms | 60.0 |
| Vulkan ray queries | Matte | 0.561 ms | 0.585 ms | 16.686 ms | 16.837 ms | 59.9 |
| Vulkan ray queries | Mirror and glass | 0.753 ms | 0.770 ms | 16.675 ms | 16.726 ms | 60.0 |

Render times include submission and waiting for GPU completion. Window intervals include presentation. The Windows x64 executable opened a multi-figure project under Wine. Native Windows, RTX 3070 and entry-level GPU measurements remain open.

[Design](docs/superpowers/specs/2026-12-20-light-study-design.md) · [GNU GPL v3.0](LICENSE)
