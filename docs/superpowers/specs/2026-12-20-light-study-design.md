# Light Study

A desktop reference tool for traditional and digital artists working out how to shade a drawing. Keep the workflow focused on staging, posing and lighting. Mesh editing and animation are outside the first release.

## Artist checklist

- [ ] Arrange forms and pose the figure.
- [ ] Light the scene and study shadows, colour and reflections.
- [ ] Save a camera view, compare lighting and export a clean reference.
- [ ] Reopen the project on another computer with its masks intact.

## 1. Scene and posing

- Open on a full T-pose, centred with both feet on a shadow-catching floor.
- Add blocks, spheres, cylinders and more mannequins. Drag freely, move along axis arrows or resize.
- Rotate joints directly with rings. Moving a shoulder carries the forearm and hand while preserving the elbow angle.
- Apply human joint limits by default. Each mannequin has its own toggle. Switching it preserves the pose.

## 2. Lighting

- Start with a sun, sky and one spotlight. Adjust each light’s intensity and colour temperature independently.
- Control sun direction and softness separately from sky fill. Add multiple spotlights and area lights.
- Aim spotlights and set their spread. Position, orient and resize area lights.
- Import black-and-white stencil masks. Black blocks light and white transmits it. Move, rotate and resize the stencil. Ship no preset masks.
- Toggle lights and stencils individually without losing settings.

## 3. Reflected light and preview

- Start at two diffuse bounces. Offer one through eight or turn diffuse bounces off.
- While dragging, show one diffuse bounce at reduced resolution if enabled. On release, refine at full resolution and the selected depth.
- Mask the incident light so reflected colour comes from the illuminated areas. With diffuse bounces off, retain direct lighting, shadows, mirror reflections and glass refraction.

## 4. Camera and reference

- Fly through objects without gravity or collision. Hold right-click to look and release to edit.
- Move horizontally with WASD relative to camera heading, even when looking up or down. Space rises and Ctrl descends.
- Switch between perspective and orthographic views. Adjust field of view or orthographic zoom and lock framing during edits.
- Toggle greyscale without changing materials. Hide controls and export the framed view as a clean PNG.

## 5. Surfaces

- Start with neutral matte surfaces. Set base colour and roughness per object, including the floor. Each mannequin shares one material across its parts.
- Check colour transfer with a white sphere above a red floor. Increasing roughness should broaden glossy highlights.
- Offer mirror and clear-glass finishes. Check a reflected pose in a flat mirror and the displaced background through a glass sphere.

## 6. Projects and history

- Store the scene, poses, materials, lights, embedded masks, bounce settings, current camera and named views in one portable file.
- Recall a named view in one click. Restore position, orientation, projection and field of view or orthographic zoom while keeping current scene edits.
- Only Update replaces a saved framing. Flying away leaves it intact.
- Undo and redo each editing drag in one step. Exclude camera navigation and view recall from history.

## 7. Desktop prototype

- Target Windows and Linux first and macOS later. Prototype in Rust with wgpu on Vulkan using GPU compute so dedicated ray tracing is optional.
- Drag a masked spotlight past a posed mannequin with visible reflected colour. Repeat the same movement with a mirror panel and glass sphere in view.
- Compare both runs on an entry-level gaming GPU and an RTX 3070. On the 3070, compare compute and hardware ray tracing before deciding whether to maintain both.
- Target 30 FPS on entry-level hardware and 60 FPS on the 3070 at 1080p during dragging. Reduced internal resolution is allowed. These targets are unmeasured.

### Implementation suggestions

Start with all three lights enabled and aim the spot at the mannequin. Keep the diffuse bounce count separate from the limit on reflection and refraction paths. Reset accumulated samples after edits so old shadows do not linger.

Record GPU, driver, internal resolution and frame times for each run. Check that moving stripes and reflected colour remain readable. Choose the entry-level test card, UI library and project file format during prototyping.
