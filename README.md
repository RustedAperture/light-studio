# Light Study

A desktop lighting reference for 2D artists. This prototype tests a staged scene before general editing, joint controls and saved projects.

- [ ] Start with a T-pose or choose **Colour study** for a posed figure beside a red block and white sphere.
- [ ] Drag the gold handle to move the spotlight. Drop a black-and-white PNG onto the window to mask only that light.
- [ ] Toggle **Mirror + glass** and change diffuse bounces from 0 to 8. Zero keeps reflection and refraction.

## Run

On Linux with Nix flakes and Vulkan drivers, run `direnv allow` once per checkout or use `nix develop` for the pinned Rust toolchain and desktop libraries. To launch directly, use `nix develop -c cargo run --release`. Without Nix, install stable Rust, a native linker and Vulkan drivers.

```sh
cargo run --release
cargo run --release -- --mask stripes.png
cargo run --release -- --capture study.png
cargo run --release -- --direct --capture direct.png
cargo run --release -- --benchmark
```

Without local files, **BaseMesh** is selected and uses the source proportions. Select **Procedural** for the original 40% crown-to-hip and 60% hip-to-sole mannequin. Add `--t-pose` to the capture command for the initial pose.

Capture mode opens the posed study with optics enabled, saves the window after 128 samples and exits. Add `--mask path.png` to include a mask. Black blocks light and white transmits it. Masks are resampled to 256 × 256 using luminance.

The fixed camera faces a spotlight movement plane. The light stays aimed at the figure. Dragging uses half resolution per axis and one diffuse bounce unless disabled. Releasing returns to the selected depth and refines up to 128 samples at viewport resolution capped at 3840 × 2160.

The sun and spot cast hard shadows. Glass refracts viewing rays but blocks direct shadow rays. The prototype does not simulate focused light through glass. Live samples can be noisy.

## Local CGTrader mannequins

Place your own [female](https://www.cgtrader.com/free-3d-models/character/woman/female-mannequin-b8c7b948-add1-47c9-a89a-cabfb1353ad9) and [male](https://www.cgtrader.com/free-3d-models/character/man/male-mannequin-47bd7b36-d645-4a0c-9813-0f9f42c8d0f6) OBJ downloads in the working directory as `models/female.obj` and `models/male.obj`. Either file works alone. Restart the app to load them. The models folder is Git-ignored. These assets stay local and are subject to their own licences.

Choose **Female** or **Male** in the scene panel, or launch with `cargo run --release -- --model male`. The first available figure is selected on startup, with Female first. Both scenes keep the supplied static pose. The loader uses matte shading, skips external materials and frames the named mannequin separately from the backdrop. The built-in benchmark continues to use BaseMesh.

## Mannequin asset

[BaseMesh Rigged](https://blendswap.com/blend/3500) by Ben Simonds, rigged by Siarhei Chekolian, is [CC0](assets/BLENDSWAP_LICENSE.txt). The bundled mesh contains two fixed poses derived from the original rig weights. Each pose has 12,864 triangles and a bounding volume hierarchy for ray tracing. Interactive rig controls are still pending.

To regenerate the asset, extract BaseMeshRig.blend from the linked ZIP and run from the repository root with Blender 5.3.1. The application itself runs without Blender.

```sh
blender -b --factory-startup --disable-autoexec /path/to/BaseMeshRig.blend --python-exit-code 1 -P tools/bake_mannequin.py
```

## Local measurement

Linux Wayland, RX 9070 XT, Mesa 26.3.2 RADV, Vulkan compute. The driver emitted a non-conformance warning. The benchmark moves a striped spotlight over the same pose for 30 warm-up and 180 measured frames per configuration. The BaseMesh run used a 960 × 540 preview scaled to a 1920 × 1080 rectangle. The 1249 × 1368 window clipped its sides, so these timings cover partial presentation.

| Scene | Mean compute including submit and wait | Mean window interval | Window p95 | Window FPS |
| --- | ---: | ---: | ---: | ---: |
| Matte | 1.184 ms | 4.166 ms | 4.279 ms | 240.0 |
| Mirror and glass | 1.138 ms | 4.168 ms | 4.333 ms | 239.9 |

Window timing measures application frame intervals during scripted movement. Compute timing excludes presentation. Windows, the RTX 3070 hardware comparison and entry-level GPUs remain untested.

[Design](docs/superpowers/specs/2026-12-20-light-study-design.md) · [GNU GPL v3.0](LICENSE)
