# Interactive lighting prototype

- [ ] Run a staged lighting study and move the spotlight.
- [ ] Compare reflections, refraction and bounce behaviour.
- [ ] Capture the viewport and measure matched runs.

**Goal** — Check whether artists can follow moving shadows and reflected colour while dragging a masked light.

**Architecture** — A Rust desktop window presents a wgpu compute texture directly. A shared scene snapshot drives interactive and repeatable benchmark runs. Use egui for controls, glam for transforms and WGSL for analytic ray intersections.

[Agreed design](../specs/2026-12-20-light-study-design.md) · Execute in order using superpowers:executing-plans for native work or superpowers:subagent-driven-development for delegated work.

## Constraints

- Windows and Linux on Vulkan, macOS later. Compute must work without dedicated ray tracing.
- Target 1080p dragging at 60 FPS on an RTX 3070 and 30 FPS on an entry-level gaming GPU.
- This first build tests the renderer. General scene editing, joint controls, camera bookmarks and project persistence follow separately.

## Review focus

- A minimised window must resume without creating zero-sized textures.
- A failed mask import must preserve the previous mask.
- The stencil must leave the sun and sky unaffected if assigned to the spot.
- Moving the light must clear old samples immediately.
- Turning off diffuse bounces must preserve glass and mirror paths.

## 1. Interactive study

- [ ] Create Cargo.toml, .gitignore and src/{main,scene,renderer}.rs plus src/study.wgsl. In scene.rs first test Scene::drag_spot for cursor displacement and test nonzero render extents on minimise and restore.
- [ ] Open a T-pose on a floor with sun, sky and spot. Provide a study pose and coloured block, white sphere, mirror and glass toggle. Map dragging the spotlight handle to a camera-facing plane. Share the movement function with the benchmark.
- [ ] Add src/mask.rs. Test black and white endpoints and invalid PNG replacement before wiring import. Project mask coordinates from the spot. Check an unlit spot leaves the other lights unchanged.
- [ ] Run cargo test --bin light-study scene and cargo test --bin light-study mask. Commit the runnable study after verifying placement and shadows.

## 2. Rendering and measurement

- [ ] Test render settings in renderer.rs for off, 1, 2 and 8 bounces during drag and release. Reset accumulation on scene edits and resolution changes. Use one reduced-resolution bounce during motion when enabled, then progressively average full-resolution samples. Start at two.
- [ ] In study.wgsl trace specular paths separately from diffuse depth. Capture fixed-seed frames with diffuse off and on. Check the mirror shows the pose, glass displaces the background, and the white sphere receives colour. Inspect the first frame after a light move for stale shadows.
- [ ] Add src/benchmark.rs and a release-mode --benchmark run with a fixed pose, mask, warm-up and identical light trajectory at 1920 × 1080. Repeat with and without mirror and glass. Log GPU, driver, internal resolution, FPS and frame times. Exit after the last frame. Add a bounded --capture path for PNG evidence.
- [ ] Run cargo test --bin light-study renderer and the release capture and benchmark. Document commands and observed results in README.md. Commit verified changes. Keep RTX 3070 compute versus hardware ray tracing and entry-level measurements open until run on those devices.
