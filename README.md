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

The mannequin measures 40% from crown to hip joints and 60% from hip joints to soles. Add `--t-pose` to the capture command for the initial pose.

Capture mode opens the posed study with optics enabled, saves the window after 128 samples and exits. Add `--mask path.png` to include a mask. Black blocks light and white transmits it. Masks are resampled to 256 × 256 using luminance.

The fixed camera faces a spotlight movement plane. The light stays aimed at the figure. Dragging uses half resolution per axis and one diffuse bounce unless disabled. Releasing returns to the selected depth and refines up to 128 samples at viewport resolution capped at 3840 × 2160.

The sun and spot cast hard shadows. Glass refracts viewing rays but blocks direct shadow rays. The prototype does not simulate focused light through glass. Live samples can be noisy.

## Local measurement

Linux Wayland, RX 9070 XT, Mesa 26.3.2 RADV, Vulkan compute. The driver emitted a non-conformance warning. The benchmark moves a striped spotlight over the same pose for 30 warm-up and 180 measured frames per configuration. A 960 × 540 preview fills a 1920 × 1080 rectangle inside a 2523 × 1368 window.

| Scene | Mean compute including submit and wait | Mean window interval | Window p95 | Window FPS |
| --- | ---: | ---: | ---: | ---: |
| Matte | 0.682 ms | 4.168 ms | 4.180 ms | 239.9 |
| Mirror and glass | 0.984 ms | 4.168 ms | 4.324 ms | 239.9 |

Window timing measures application frame intervals during scripted movement. Compute timing excludes presentation. Windows, the RTX 3070 hardware comparison and entry-level GPUs remain untested.

[Design](docs/superpowers/specs/2026-12-20-light-study-design.md) · [GNU GPL v3.0](LICENSE)
