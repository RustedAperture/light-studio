# Path tracing experiment log

- **Fast** prioritizes time to a usable preview. Keep Standard, split traversal and Guided.
- **Accurate** prioritizes quality at equal samples. Keep BDPT and the smooth-glass offset.
- **128 spp** is the default. Lower counts are useful for drafts.
- Compare both **time to settle** and **time between updates** before changing either preset.

## Seven switches and all 128 combinations · 2026-12-24

- **Best balance for Fast** was adaptive Russian roulette after the first diffuse bounce. It reduced mean 720p time by 5.3% and raised Guided display RMSE by at most 0.22% relative on the matched 360p scenes.
- **Fastest confirmed** was roulette with temporal radiance caching. It saved another 3.5 ms at 720p but raised Studio display RMSE by 5.4% at 360p.
- **Adopt ID 32 only** for stationary Fast previews with Guided. The first four samples, Accurate and export keep their existing budgets. The sweep used `a91728f` as its baseline. Independent seeds and dim interiors remain untested.

| ID | Switch | 360p recheck ms | 720p ms | Faster pairs out of 64¹ |
|---:|---|---:|---:|---:|
| 0 | Current Fast | 70.16 | 195.16 | — |
| 1 | Near-first traversal with explicit stack | 108.32 | — | 0 |
| 2 | Four-way tree | 72.08 | 198.54 | 46 |
| 4 | Outward-rounded 16-bit bounds | 74.78 | — | 5 |
| 8 | First secondary rays sorted by octant in 8 × 8 tiles | 106.08 | — | 0 |
| 16 | Rebuild secondary tree from posed vertices | 69.96 | 194.03 | 33 |
| 32 | Adaptive Russian roulette | 66.02 | 184.88 | 63 |
| 64 | Reuse indirect radiance on alternate passes | 69.89 | 192.17 | 57 |
| 48 | Rebuild + roulette | 66.07 | 184.29 | — |
| 96 | Roulette + cache | 65.65 | 181.36 | — |
| 127 | All seven | 129.12 | — | — |

¹ For each switch, compare all pairs holding the other six fixed in the initial sweep. Wins include small timing differences. Four-way nodes helped many slower stack configurations but lost against Fast alone. IDs add together. The initial leader was 48 at 65.76 ms. Studio warm-up affected the first control, so use the recheck for decisions.

- Temporary release harness, RX 9070 XT on RADV, 128 spp, fixed seeds, depth two, photon grids off. All 128 masks ran at 640 × 360 on Studio, area and glass. Rechecked 13 in a different order, then nine at 1280 × 720 and on seated glass at 640 × 360. Mean of scene medians using the last three of five trials in the sweep and six in follow-ups.
- Timing includes submission, guides, one final Guided reconstruction and tone map, and a GPU wait. Excludes initial tree preparation, shader compilation, readback and presentation. On seated glass, 48 took 91.67 ms versus 105.48 for 32. CPU rebuild alone added 13.68 ms before upload. A rebuild barely broke even for a single settled image.
- Compare 360p Guided output against the same two-render Mitsuba references below. Fast, 32 and 96 scored mean display RMSE of 0.016540, 0.016551 and 0.016756. The other resolutions and poses have no independent reference. These are implementation results. Sorting changes group size, the new tree uses separate storage, and near-first uses a stack.
- Roulette starts at sample index four. Survive with probability clamped to [0.25, 1] from 1.5 times the maximum weight channel, then divide surviving weight by that probability. Cache hits require matching ID, depth within 1% and normal dot product above 0.98. Caching can correlate noise.

## Mesh traversal and ray coherence · 2026-12-24

**Candidate for the shared mesh builder.** Replace longest-axis median splits with 12 centroid bins per axis. Minimize the sum of child box surface area times triangle count. Require at least 1/16 of the triangles on each side and fall back to the median for degenerate clusters. Keep four triangles per leaf and the current 8 × 4 pixel grouping.

| Scene | Main | 12 bins | Saved | 12 bins + 32 × 1 | Full search |
|---|---:|---:|---:|---:|---:|
| Studio 360p | 87.5 | 77.5 | 11.5% | 77.0 | 74.3 |
| Area light 360p | 69.2 | 56.6 | 18.1% | 55.9 | 55.4 |
| Glass 360p | 104.8 | 86.7 | 17.2% | 84.6 | 84.3 |
| Studio 720p | 219.1 | 182.9 | 16.5% | 188.5 | 179.3 |
| Area light 720p | 184.6 | 157.9 | 14.5% | 165.4 | 155.3 |
| Glass 720p | 284.0 | 241.3 | 15.0% | 253.0 | 236.8 |
| Seated 360p | 170.8 | 115.8 | 32.2% | 104.4 | 112.8 |
| Two figures 360p | 182.8 | 136.8 | 25.1% | 145.3 | 134.4 |

- Milliseconds for 128 Fast passes, RX 9070 XT, Vulkan release, main at `5781a64`. Same sampling and trace timing boundaries as the ray budget test below. Temporary harness, median of the last four of seven runs per cell. The full centroid search at 360p for the three original scenes came from the first screen. Timings exclude mesh construction. Seated and two-figure cases use the glass scene with a posed BodyChan and optionally a second BodyKun.
- Across 3,916,800 pixels in eight raw RGB comparisons, six pixels differed. Peak absolute channel change after the display curve was 0.00219 or less. Triangle order can affect ties. This measures agreement with main. No new Mitsuba reference was generated.
- Median BodyChan load including tree construction across nine runs was 9.83 ms on main, 18.87 ms with bins and 61.95 ms for full search. Bins increased mesh records from 213,516 to 220,012 (+3%). Seated pose update took 0.69 → 0.75 ms. Large imported models may cost more to open.
- The 32 × 1 layout helped some small images but regressed every 720p scene with bins. The 4 × 8, 16 × 2 and 2 × 16 alternatives, sample sorting, sign-based slab tests and smaller leaves offered no compelling general win. Keep the simpler current layout.
- Only Fast was timed. The builder is shared by other modes. Check large imported scenes, overlapping triangles and other GPUs before drawing broader conclusions.

## Fast ray budget · 2026-12-24

**Earlier baseline before ID 32.** For the stationary native Fast viewport with Guided, trace every camera sample. Starting at sample index 4, pick one continuation per four passes after the second diffuse surface. Hash the block number to vary the chosen pass. Multiply only the surviving tail by four. The first four samples keep their original energy. At 128 spp, 35 passes can take this deeper path. Glass and mirror events do not consume diffuse depth.

Keep neighbouring pixels together and skip terminal sky visibility when the sky is black. Switching between Fast and full tracing restarts history so PNG export cannot inherit preview samples. Accurate, motion, direct light and other denoisers use their previous budgets.

| Size | Scene | Trace before → after | Saved | With Guided before → after | M camera samples/s¹ |
|---|---|---:|---:|---:|---:|
| 640 × 360 | Studio | 103.7 → 92.0 ms | 11.2% | 103.9 → 88.6 ms | 320 |
| 640 × 360 | Area light | 81.7 → 67.6 ms | 17.3% | 84.7 → 70.4 ms | 436 |
| 640 × 360 | Glass stress | 124.2 → 103.4 ms | 16.7% | 127.9 → 106.8 ms | 285 |
| 1280 × 720 | Studio | 254.3 → 215.4 ms | 15.3% | 257.7 → 220.6 ms | 548 |
| 1280 × 720 | Area light | 221.8 → 184.3 ms | 16.9% | 228.8 → 189.4 ms | 640 |
| 1280 × 720 | Glass stress | 335.6 → 283.9 ms | 15.4% | 351.2 → 292.8 ms | 415 |

¹ Release build on RX 9070 XT, RADV Vulkan, split traversal, default depth 2, 128 spp, fixed sample indices 0–127, study shapes and comparison scenes with photon grids disabled. A temporary harness measured 128 undisplayed passes with one final GPU wait. This includes CPU submission, guide writes and accumulation. It excludes readback, filtering, tone mapping and presentation. Throughput divides pixels × 128 by that time. Guided uses the existing adaptive display schedule and GPU waits. Both omit the window. The two timings are separate trials. Studio timings fell during warm-up, so use the last two of five repetitions in each order (AB and BA), median of four per cell.

| 640 × 360 | Raw linear RMSE | Guided linear RMSE | Guided display RMSE |
|---|---:|---:|---:|
| Studio | 0.018807 → 0.019162 | 0.018244 → 0.018342 | 0.007166 → 0.007199 |
| Area light | 0.015457 → 0.015477 | 0.014866 → 0.014870 | 0.020889 → 0.020915 |
| Glass stress | 1.074574 → 1.074581 | 1.070157 → 1.070154 | 0.021483 → 0.021506 |

Same Mitsuba references and curve as below. Display error rose by 0.000023–0.000034. Guided before/after display RMSE at 720p was 0.00069–0.00101. We had no matched 720p Mitsuba reference. Sharing one choice across the image can cause correlated noise, especially with short, incomplete groups or scenes lit primarily by indirect light. Test interiors and independent seeds before extending this to other modes.

### Alternatives screened at 360p

- Deferred triangle normals, opaque shadow shortcuts, branch consolidation and leaf loops preserved raw pixels. Gains stayed under 2% and some loops slowed down.
- Spatial order plus skipping black sky alone saved up to 9% with identical raw pixels on these scenes.
- Zero diffuse bounces saved 19–39% but raised Studio display RMSE from 0.00717 to 0.01817. One bounce produced 0.00816. Mixing depths still biased brightness.
- A throughput cutoff of 0.08 discarded real energy. Reweighting retained paths kept mean RGB within 0.001% of baseline in the final three 360p images.
- Continuing half the first diffuse paths with spatial order was faster (97/63/98 ms in the initial screen), but nearly doubled the area-light image change. Keeping half instead of one quarter after the second surface was gentler and slower.
- The release GPU check below verifies scheduling, first-four equivalence and export isolation. It does not regenerate the temporary variant sweep.

## Fast viewport refinement · 2026-12-24

**Decision.** Keep every camera estimate and skip reconstruction and tone mapping between visible updates. Present the first pass after each edit. Then target 12 ms of work per update using the previous group’s elapsed time. Grow by at most 2×, cap at eight passes, and stop at the requested sample count. The 12 ms target is a heuristic. A single pass can take longer.

Only stationary native Fast with Guided uses this schedule. Motion previews, Accurate, direct lighting, other filters and PNG export retain their previous paths. Fewer intermediate frames are visible. The renderer still updates variance and surface guides on every pass.

| Size | Scene | Every pass | 8 ms target¹ | 12 ms target | Time saved | Updates |
|---|---|---:|---:|---:|---:|---:|
| 640 × 360 | Studio | 122.9 ms | 103.2 ms | 102.9 ms | 16.3% | 19 |
| 640 × 360 | Area light | 103.5 ms | 85.2 ms | 84.6 ms | 18.2% | 19 |
| 640 × 360 | Glass stress | 152.9 ms | 128.3 ms | 127.7 ms | 16.5% | 19 |
| 1280 × 720 | Studio | 287.4 ms | 263.3 ms | 256.7 ms | 10.7% | 25 |
| 1280 × 720 | Area light | 259.3 ms | 232.0 ms | 229.0 ms | 11.7% | 24 |
| 1280 × 720 | Glass stress | 395.9 ms | 366.0 ms | 351.3 ms | 11.3% | 34 |

¹ The 8 ms column comes from an earlier sweep. Savings compare the selected 12 ms schedule with every-pass display in the same run. Updates count filtered outputs for the selected schedule. Both sweeps used an AMD RX 9070 XT with RADV and the native release profile.

**Why 12 ms?** The 8 ms target took 65 updates in 720p glass stress versus 34 at 12 ms. Fixed groups of 16 finished in 340.3 ms versus 351.3 ms for adaptive, but only gave nine updates. We chose more feedback during refinement. At 360p the fixed schedule saved less than 2 ms in every scene. All 432 runs across both sweeps matched their respective final filtered baselines exactly.

### Reproduce the schedule comparison

Run on a Vulkan ray-query GPU with the project’s release toolchain.

```sh
cargo test --locked --release --bin light-studio fast_refinement_matches_every_pass -- --ignored --nocapture
```

Each output row lists width, scene, round, schedule, milliseconds and displayed updates. Schedule 0 is adaptive. The other numbers are fixed group sizes following the first single pass. Discard round 0 for timing and take the median of rounds 1–5. Order rotates every round. Each run checks 128 estimates at every pixel, finite values and equality of the filtered floating-point buffers against the first run for that scene and size.

This headless test includes reconstruction, tone mapping and a GPU wait at each update. The real editor also blits, presents and handles input. Its update rate depends on the display and driver. Earlier throughput sweeps waited only at the end of a batch. Compare timings within the same experiment. The schedule test repeats one deterministic sequence to isolate the effect of scheduling.

## Earlier decisions · 2026-12-24

The following results used an RX 9070 XT at 640 × 360. The larger sweeps used temporary research builds. The in-tree matrix check covers the original 32 configurations and uses an internal reference. It does not reproduce the later Mitsuba scores.

| Experiment | What happened | Decision |
|---|---|---|
| 32 combinations | Crossed Standard, Unified, Selective and five-way routing with traversal, sparse sampling and filtering. Full hardware traversal often cost more for nearly identical images. | Use split traversal on supported hardware. |
| 38 entries at 32 ms | Selective + Guided led Studio on display error. Standard + Guided led area light and glass stress. Enhanced + Unified increased display error by 0.9–2.4% versus Unified. | Keep fusion experimental. |
| 74 entries at 16 and 24 ms | Fast beat Accurate on display error at both budgets in all three scenes. BDPT did better at eight estimates per pixel. | Offer Fast and Accurate separately. |
| Wider Guided filter | Doubling the noise standard deviation term from 2 to 4 reduced eight-sample display error for both presets in all scenes. | Use the wider tolerance. Watch fine detail at high counts. |
| 8 versus 128 spp | Fast display RMSE fell 25% in Studio, 32% under area lighting and 9% in glass stress. | Keep 128 as the default. Investigate glass separately. |
| 74 entries at 128 spp | Unfiltered Standard took 130 ms in glass stress versus 139 ms for Fast. Turning off the filter raised area-light display RMSE from 0.02080 to 0.02353. Fusion took 549 ms for a 0.7% display improvement over Fast on glass. | Avoid a blanket filter cutoff or adding fusion to Fast. |
| Four Accurate variants | Moving the ray origin along the outgoing direction after smooth refraction reduced mean glass linear RMSE from 0.7883 to 0.6685 at similar cost. Display error fell only 0.08%. Adding separate subpixel jitter helped glass linear error further but raised area-light linear error by 11%. | Keep only the ray offset, retaining normal clearance at grazing angles. |

### Scoring and glass caveats

- Time-limited tests varied whole pass counts. At 128 spp, 44 configurations sampled every pixel uniformly. The other 30 redistributed or skipped samples. Equal camera counts can still mean different ray counts.
- Use display RGB RMSE for the visible image, linear RGB RMSE for radiance and crops for local detail. Lower is better. RMSE is not a percentage. The previous display curve was `(x / (x + 0.54))^(1/2.2)` per channel.
- The independent reference averaged two 4,096 spp Mitsuba renders per scene. Materials, horizon, glass absorption and path limits were approximate. The three scenes were Studio, area light with mirror and glass, and the same optics under sun, sky and spotlight.
- In glass stress, ten pixels contributed 78% of Accurate’s squared linear error. The worst pixel (423, 318) sees the sun through glass and a mirror. A separate 32,768 spp crop changed its red reference from 471 to 545. The ray offset improved crop linear RMSE by 11.7% on average but won only two of four sequences.

### What to measure next

Check input latency and time to settle during actual window presentation at larger viewport sizes. For future changes record the build, hardware, scenes, sample count, seeds, timing boundaries, reference and reason for keeping or rejecting the change.
