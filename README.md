# Light Study

A desktop lighting reference for 2D artists. Pose a mannequin and study how the lighting changes as you move a spotlight.

- [ ] Start in **Studio** or choose **Colour study** for a red block and white sphere.
- [ ] Add objects, move them by dragging and use the colour swatch to study reflected light.
- [ ] Open **Lighting** to aim a light, soften its shadows or add a stencil.
- [ ] Open **Materials** to edit colour, roughness, mirrors and glass.

## Save and reopen projects

- **Save** (Ctrl+S) writes a single `.lightstudy` file. Use **Save as** (Ctrl+Shift+S) to keep a separate version.
- **Open** (Ctrl+O) loads a project. You can also drop it onto the window or use `cargo run --release -- --project Evening.lightstudy`.
- **New** (Ctrl+N) starts a fresh scene. New, Open and closing the window prompt you to save any unsaved edits.

Projects preserve both stages, surface materials, mannequin poses and limits, lights, stencil pixels, optics, bounces, camera framing, lock, guide visibility, greyscale and named views. Undo history stays in the current session.

The Basic Human and BodyChan / BodyKun meshes and credits travel with the project. Older CGTrader rigs require the matching local OBJ files. Projects have a 32 MiB limit. A failed load keeps the current scene intact.

## Stage objects

- Use **+ Block**, **+ Sphere** or **+ Cylinder**. Clear **Mannequin** for a still life.
- Click a shape or use the object list. Drag its surface to move across the view. Drag the red X, green Y or blue Z arrowhead for one axis. The blue arrow controls world depth.
- Drag or type the position and size values. Resizing keeps the base at its current height. **Floor** places the object on the ground.
- Use the swatch to edit colour or tint. **Deselect** hides the arrows.
- **Undo** and **Redo** cover object edits, including a whole drag. Studio and Colour study keep separate objects and histories. Lights and the mannequin are shared.
- Shapes stay aligned with the world axes.

## Materials

- Choose the floor, mannequin or an object in **Materials**. Click a primitive in the viewport to select it without moving it.
- **Standard** uses a base colour. Roughness 0 gives sharp highlights and 1 is matte. Try a red floor under a white sphere and compare 0 and 2 diffuse bounces.
- **Mirror** and **Glass** share a tint and roughness setting. Start at 0 for a sharp reflection or clear glass. Switching back to Standard restores the painted colour and roughness.
- Each mannequin has one material. Both stages share the floor and mannequin. **Reset material** restores neutral matte shading.
- **Mirror + glass** on Stage adds the demo props. Reflections and refraction work at zero diffuse bounces.

New saves use project version 2. Version 1 files open with their original matte colours.

## Lighting

- Start with **Sun**, **Sky** and **Spot 1**. Click a light’s name to edit intensity and colour temperature (2,000–12,000 K). The checkbox switches it off and keeps its settings.
- Set the sun’s azimuth around the stage, elevation above the horizon and softness in degrees. Zero softness makes sharp shadows. Sky provides independent fill.
- Add up to eight local lights in any combination of **+ Spot** and **+ Area**. Drag a numbered circle or rectangle to move it parallel to the camera. Type or drag the X, Y and Z fields for precise placement.
- Turn on **Show aim handle** and drag the crosshair, or change the aim target coordinates. **Reset aim** points back to the centre of the figure’s starting position.
- Set the spot’s full cone angle with **Spread**. For area lights, change the panel width, height and roll. Larger panels soften shadows while keeping total power constant.
- Select a spot and drop a PNG onto the window. Black blocks its beam and white transmits it. Adjust the stencil’s offset, scale and rotation. Uncheck **Stencil** to bypass it or drop another image to replace it. Each spotlight has its own mask.

Intensity uses relative units. Colour temperature approximates blackbody colour. The area panels emit from one side and their outlines are viewport guides.

## Frame a reference

- Point inside the viewport. Hold right-click to look and release it to edit. **WASD** follows your horizontal heading. **Space** rises and **Ctrl** descends. You can fly through objects.
- **Home** restores the initial view. **Lock** prevents flight and reframing while you edit the scene.
- **Perspective** uses vertical field of view. **Orthographic** uses the visible height in scene units. Lower the height to zoom in.
- Under **Saved views**, enter a unique name and click **Save**. Click a name to recall its framing or **Update** to replace it. Save the project to keep the views. Camera changes stay out of object undo.
- **Greyscale** changes the displayed values without editing materials. **Hide guides** removes viewport handles and the status label.
- After 128 samples, **Export PNG** saves the current rendered view without overlays to `references/` in the working directory. The panel shows the saved path. The command-line `--capture` option still includes the interface.

## Run

On Linux with Nix flakes and Vulkan drivers, run `direnv allow` once per checkout or use `nix develop` for the pinned Rust toolchain and desktop libraries. To launch directly, use `nix develop -c cargo run --release`. Without Nix, install stable Rust, a native linker and Vulkan drivers.

```sh
cargo run --release
cargo run --release -- --mask stripes.png
cargo run --release -- --capture study.png
cargo run --release -- --direct --capture direct.png
cargo run --release -- --benchmark
```

Only installed local mannequins appear in the picker. If neither is installed, the bundled BaseMesh appears automatically. Add `--t-pose` to the capture command for the initial pose.

Capture mode opens the posed study with optics enabled, saves the window after 128 samples and exits. Add `--mask path.png` to include a mask. Black blocks light and white transmits it. Masks are resampled to 256 × 256 using luminance.

Dragging uses half resolution per axis and one diffuse bounce unless disabled. Releasing returns to the selected depth and refines up to 128 samples at viewport resolution capped at 3840 × 2160.

Spotlights cast hard shadows. Glass refracts viewing rays. Shadows approximate tinted transmission along straight rays, without focused caustics. Live samples can be noisy.

## Local mannequins

Choose **Female**, **Male**, **BodyChan** or **BodyKun** in the scene panel, or launch with `cargo run --release -- --model male`. Female appears first when available. Each figure keeps its own pose and joint limits during the session. The benchmark continues to use BaseMesh.

### BodyChan and BodyKun

The supplied *BodyChan - BodyKun Posable Drawing Figures* file was identified by the contributor as CC0 1.0. To install both locally, run this from the project root with the path to your copy.

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/bake_humans.py -- "/path/to/BodyChan - BodyKun Posable Drawing Figures.blend"
```

Restart Light Study and start a new scene. The converter writes `models/bodychan.lsh` and `models/bodykun.lsh`. It maps the deform bones and skin weights to the 15 pose controls and two collarbones, straightens the arms into a T-pose and blends the segmented waist and hip seams. Fingers and toes follow their hands and feet. Blender’s IK controls and scripts stay in the source file.

### Basic Human

The app uses local conversions of [Basic Human Female](https://sketchfab.com/3d-models/basic-human-female-aa64062267dc4324a04dfdd15f2d2c42) and [Basic Human Male](https://sketchfab.com/3d-models/basic-human-male-598d1d1866df48f999fabadb017429d1) by [DNC44](https://sketchfab.com/DNC44), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The conversion triangulates each mesh, normalises its height and maps the supplied skin weights to 15 controls and two automatic collarbones. Fingers and toes follow the hands and feet.

Put the original FBX downloads `basic-human-female.zip` and `basic-human-male.zip` in the same directory. From the project root, run this once with Blender 5.3.1, replacing the final argument with that directory.

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/bake_humans.py -- "$HOME/Downloads"
```

Restart the app. The converted `models/female.lsh` and `models/male.lsh` take priority over the matching OBJ and start in their original T-pose. You can copy these files to another installation with the credit above. Blender is only needed for conversion.

### CGTrader fallback

Place your own [female](https://www.cgtrader.com/free-3d-models/character/woman/female-mannequin-b8c7b948-add1-47c9-a89a-cabfb1353ad9) and [male](https://www.cgtrader.com/free-3d-models/character/man/male-mannequin-47bd7b36-d645-4a0c-9813-0f9f42c8d0f6) OBJ downloads in the working directory as `models/female.obj` and `models/male.obj`. Either file works alone. Restart the app to load them. The models folder is Git-ignored. These assets stay local and are subject to their own licences.

The app fits a rig at load time for these two unweighted OBJ meshes. It skips external materials and frames the named mannequin separately from the backdrop.

### Pose a local mannequin

Choose **T-pose**, **Wave**, **Seated**, **Balance** or **Spear** in the scene panel. Selecting a preset replaces the current pose. For repeatable captures, use e.g. `cargo run --release -- --model female --balance --capture balance.png`. The other study flags are `--seated` and `--spear`.

- **Seated** checks the bent legs, the elbow resting on the raised knee and the hand near the cheek. No seat prop is included.
- [**Balance**](https://www.posemaniacs.com/tools/viewer/poses/01HQDFKPCBXQWMN63S1VQMQVK1) checks the palms, overhead shoulder and raised knee.
- [**Spear**](https://www.posemaniacs.com/tools/viewer/poses/01HM418K96514ZRAKKEJQN7NFP) checks the staggered stance and raised arms. Hands have fixed fingers and there is no spear prop.

1. Turn on **Pose joints** and select a dot or choose a joint by name.
2. Drag the red X, green Y or blue Z ring around the joint. Use the matching slider for precise angles. The elbow’s Y control turns the palm around the forearm axis.
3. Use **Reset joint** for one joint or **Reset pose** to return to the supplied stance.
4. Turn off **Pose joints** to hide the handles while keeping the pose.

Each mannequin has 15 editable joints. Both collarbones follow arm movement automatically. Joint limits are approximate. Re-enabling limits preserves existing angles and lets you move back into range. Extreme rotations can pinch the mesh, and feet can pass through the floor. There is no collision detection.

## Mannequin asset

[BaseMesh Rigged](https://blendswap.com/blend/3500) by Ben Simonds, rigged by Siarhei Chekolian, is [CC0](assets/BLENDSWAP_LICENSE.txt). The bundled mesh contains two fixed poses derived from the original rig weights. Each pose has 12,864 triangles and a bounding volume hierarchy for ray tracing. The local mannequin rig does not apply to this bundled mesh.

To regenerate the asset, extract BaseMeshRig.blend from the linked ZIP and run from the repository root with Blender 5.3.1. The application itself runs without Blender.

```sh
blender -b --factory-startup --disable-autoexec /path/to/BaseMeshRig.blend --python-exit-code 1 -P tools/bake_mannequin.py
```

## Local measurement

Linux Wayland, RX 9070 XT, Mesa 26.3.2 RADV, Vulkan compute. The driver emitted a non-conformance warning. The benchmark moves a striped spotlight over the same pose for 30 warm-up and 180 measured frames per configuration. The BaseMesh run used a 960 × 540 preview scaled to a 1920 × 1080 rectangle inside a 2523 × 1368 window. The scene used the default sun and sky with one masked spotlight.

| Scene | Mean compute including submit and wait | Mean window interval | Window p95 | Window FPS |
| --- | ---: | ---: | ---: | ---: |
| Matte | 1.168 ms | 4.166 ms | 4.191 ms | 240.1 |
| Mirror and glass | 1.147 ms | 4.168 ms | 4.338 ms | 239.9 |

Window timing measures application frame intervals during scripted movement. Compute timing excludes presentation. Windows, the RTX 3070 hardware comparison and entry-level GPUs remain untested.

[Design](docs/superpowers/specs/2026-12-20-light-study-design.md) · [GNU GPL v3.0](LICENSE)
