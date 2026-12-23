# Native window drawing probe

Build this isolated crate with `cargo build --locked --release` from this folder.
Use Rust 1.100.1 or newer. On NixOS the
editor shell also needs pkg-config and Fontconfig development files for GPUI.
The local trial used Rust 1.99.1 with the drop_guard and trim_prefix_suffix
features enabled only on gpui and gpui_platform_linux respectively.

Run the release binaries sequentially, in order eg/gp/fl, gp/fl/eg, fl/eg/gp.
Each exits after 60 warmup callbacks and 300 measured callbacks. Keep windows
visible on the same monitor, with equal sizes and scaling. The animated area
is 960 × 540 logical pixels. Confirm the actual surface size with the compositor.

- **interval** measures wall time between consecutive draw callback starts,
  including scheduling and refresh limits. It cannot measure presented FPS.
- **encode** measures wall time inside the shared drawing loop, including
  the framework's per-rectangle calls. Frameworks defer different amounts
  of work. Layout, final batching, GPU completion and presentation are outside it.
- The workload draws 3,683 rectangles per callback. It exercises basic drawing,
  without text, widget layout, GPUI Kit or a shared path-tracing texture.

For a separate contention test, point UI_PROBE_KEEP_RUNNING at an existing
temporary file. Launch one probe, let it warm up, then run Light Studio with
`--benchmark --headless --compute` in another process. Remove the file to
close the probe after its current block. Compare the renderer's mean times
with runs without any probe. This measures concurrent workloads on the desktop,
not the cost of compositing a renderer texture in the editor.
