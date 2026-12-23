# Physical camera implementation plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task by task. Steps use checkboxes for tracking.

- [ ] Prove aperture priority and EV compensation first.
- [ ] Add sensor dimensions, focal length and consistent framing.
- [ ] Trace lens rays and support click focus and sharp preview.
- [ ] Verify brightness, projection and blur on rendered images.

**Goal** — Let artists choose depth of field with aperture and set brightness with EV compensation.

**Architecture** — Keep the existing linear HDR accumulation independent of display gain. Share one projection between the viewport, picking and export. Sample a circular aperture in the perspective renderer.

**Tech stack** — Rust, GPUI, wgpu and WGSL. Paths below are relative to the project root.

**Spec** — The four approved decisions are recorded below, including the final preference for aperture priority.

## Global constraints

- Use a static scene, ideal lens and relative ISO. Omit shutter controls, motion, noise simulation and equipment profiles.
- Default new perspective scenes to 36 × 24 mm, f/4, ISO 100, 0 EV and depth of field on. Proposed defaults are aperture priority, the current equivalent focal length (36.92 mm) and 5 m focus for the default camera.
- Preserve old scenes and saved views at their existing framing, sharpness and exposure. Keep orthographic views sharp.
- Keep manual ISO independent of the meter. No absolute sensitivity claim.

## Review focus

| Risk | Check |
|---|---|
| Meter cancels EV compensation or applies aperture twice | Task 1, fixed uniform patch |
| Display edit silently restarts sampling during a drag | Tasks 1 and 4, sample counts |
| An older project changes framing or brightness on load | Task 2, saved views and legacy fields |
| Picking shifts when the sensor and window differ | Task 2, frame edges and bars |
| Sharp preview leaks into export or reuse makes sharp highlights | Tasks 3 and 4, out-of-focus points |

## 1. Aperture priority and EV compensation

**Files** — src/display.rs, src/display.wgsl, src/renderer.rs, src/scene.rs, src/native.rs, src/native/ui.rs, src/native/ui/camera.rs, src/inspector.rs.

- [ ] Start with a parameterized neutral-patch test. At f/2, f/4 and f/8, expect 0.09, 0.18 and 0.36 linear output at −1, 0 and +1 EV respectively for each aperture. Add a +⅓ EV case with multiplier 2^(1/3). Require ≤1% relative error.
- [ ] Reuse the existing 16 × 16 geometric-mean meter on unexposed linear radiance. In aperture priority use gain = (0.18 / metered luminance) × 2^EV. Keep the existing black-frame guard. Never meter the compensated result.
- [ ] Treat automatic exposure as an unbounded compensating multiplier. The aperture and ISO factors cancel during metering. Apply EV exactly once through Display.stops. Keep white balance normalized. A real scene can re-meter differently when blur redistributes highlights, so test invariance on a uniform target.
- [ ] Make EV compensation the prominent brightness control in aperture priority. Keep ISO available in manual mode. Reuse the auto flag where compatible and preserve existing manual exposure trim at zero by default.
- [ ] In manual mode disable metering. Use gain = (ISO / 100) × (4 / f-number)² × 2^trim. At zero trim verify ISO 100 → 200 doubles output, and f/4 ISO 100 matches f/8 ISO 400 within 1%. Check black input and switching back to aperture priority.
- [ ] Keep EV, ISO and mode in display state. In Scene::same_render compare effective ray settings. Ensure display-only drags avoid the renderer moving-state reset. At the sample cap, remap without tracing. Below it, continue from the existing count. Check unchanged raw HDR at the cap and refreshed export settings.

## 2. Sensor, framing and saved projects

**Files** — src/camera_model.rs, src/project.rs, src/native/ui.rs, src/native/ui/camera.rs, src/native/input.rs, src/native/worker.rs, src/native/wayland.rs, src/native.rs, src/history.rs.

- [ ] Test old scene and named-view fixtures before changing defaults. Keep the old FOV-based projection and viewport aspect for records without physical settings until explicitly converted. Preserve the existing auto flag and stops. Check the project unit converter, which currently identifies camera objects by the fov key.
- [ ] Store sensor width and height and focal length in mm, aperture as an f-number and axial focus in metres. Validate finite positive values. Round-trip projects and saved views without scaling mm fields or losing focus. Keep navigation undo behaviour intact.
- [ ] Derive ratio from dimensions. Editing one dimension keeps the other fixed. For a ratio edit a:b, multiply (a,b) by old diagonal / hypot(a,b). Test 36 × 24 → 37.7101 × 21.2119 at 16:9, then back to 3:2. Test portrait ratios and invalid inputs.
- [ ] Use focal length for scroll zoom and numeric entry. Derive each field angle as 2 atan(sensor dimension / (2 × focal length)). Replace the physical camera’s old 10° minimum, which blocks 200 mm. Show both angles read-only.
- [ ] Fit the active sensor rectangle inside the viewport. Use the same fitted rectangle for presentation, overlays, picking and drag scaling. Ignore clicks in the bars. Fit export within the requested resolution preserving the sensor ratio and exclude bars from the meter and file.
- [ ] For 24, 50, 85 and 200 mm, project known landmarks independently with x = width_px × (0.5 + f × X / (sensor_width × Z)) and the analogous inverted y. Compare CPU projection, picked ray and rendered locations within 1 pixel. Check resized windows, changed sensor size, constant diagonal FOV after ratio edits and matching export framing.

## 3. Focus and depth of field

**Files** — src/camera_model.rs, src/native/input.rs, src/native/ui/camera.rs, src/native/worker.rs, src/renderer.rs, src/study.wgsl, src/walks.wgsl, src/reuse.wgsl, src/enhanced.wgsl.

- [ ] Test a centre and off-axis hit on the same plane. Set focus from dot(hit − eye, forward) in metres using the central picking ray. Leave orbit pivot and focus unchanged on a miss. Allow direct distance entry.
- [ ] Pass lens radius f/(2N) and focus distance to the shader in scene units using METRES_PER_UNIT. Account for any local scene scaling. Keep Rust and WGSL uniform offsets aligned.
- [ ] For each jittered unit ray d, target eye + d × focus / dot(d, forward). Offset the origin uniformly over the pupil using normalized camera axes and aim at the target. Use two independent deterministic lens dimensions per pixel and sample, stable on queued replay. Average lens samples without multiplying aperture area into HDR.
- [ ] Keep the existing constant framing as focus changes. This ideal thin-lens approximation omits focus breathing and close-up magnification corrections. Use the same projection convention in the analytic blur test.
- [ ] Bypass incompatible pinhole light projection and reuse with a complete camera-path fallback while the pupil is open. Verify direct light, glass, highlights and background against the reference path. Keep the sharp path available for orthographic views and editing.
- [ ] Make sharp preview transient. Set the preview radius to zero without changing exposure mode, aperture or saved lens state. Export from the original scene with a fresh lens accumulation whenever preview rays differ. Verify toggling back restores blur. Reset samples on changed active rays, including focus and aperture, but preserve them for inactive focus edits.

## 4. Rendered accuracy and handoff

**Files** — src/transport_check.rs, src/display.rs, src/display.wgsl, src/native/worker.rs, docs/camera-tooltips.txt.

- [ ] Exercise the actual display shader on a neutral flat field. Read floating-point colour after gain and before curve, clipping and sRGB via a check-only output using the same mapping code. Raw read_linear is pre-gain and cannot verify EV. Repeat Task 1 across preview and export with denoising off.
- [ ] Render isolated small bright targets at 1, 2 and 4 m with focus at 2 m. Use a dark background, fixed camera and resolved blur. For focal length f, aperture N, focus D and target depth z in consistent units, expect blur diameter = (f²/N) × |1/z − 1/D| × output width / sensor width in pixels.
- [ ] At 50 mm, f/4 and 3600 pixels across 36 mm, expect 31.25, 0 and 15.625 pixels respectively before pixel filtering. Compare the measured spread to a sharp reference, subtracting source and pixel-filter variance. For a uniform disk use diameter = 4 × horizontal standard deviation. Check both axes and require error ≤ max(1 pixel, 5% of predicted diameter).
- [ ] Repeat at f/8 for half the blur diameter and at a second focal length and sensor size. Keep EV fixed in aperture priority. Verify manual paired exposures separately. Use deterministic samples and double the sample budget to confirm stability before judging borderline results.
- [ ] Run focused tests with `cargo test --locked --bin light-studio physical_camera` using that name on the new tests. Check the test count. Add a focused camera check to the existing transport harness and run it on compute and ray-query where supported. Leave the full suite to CI.
- [ ] Update tooltips and capture a matched f/4 versus f/8 comparison at 0 EV plus a +1 EV example. Record measured errors, backend availability and any performance cost of the fallback. Run council once after implementation is complete.
