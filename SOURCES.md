# Light Studio rendering sources

- [Start with the GPU scheduling papers](#gpu-scheduling-and-traversal) for the stationary renderer.
- [Trace a shading formula to its source](#light-transport-and-materials) when checking image accuracy.
- [Check light units and HDR handling](#light-sources-and-hdr-environments) against the lighting controls.
- [Browse the research backlog](#further-reading) before revisiting an experiment.

## GPU scheduling and traversal

Light Studio queues paths that enter scattering materials, processes their walks in a separate GPU pass, then resumes shading. See [dispatch and buffer setup](src/renderer.rs), [the queue](src/walks.wgsl) and [path state](src/study.wgsl). These references informed the design and comparisons.

- [RenderMan XPU](https://research.pixar.com/docs/2025.HPG.CFKGRSFJBRNSS.pdf) · Pixar, HPG 2025 · [Slides](https://highperformancegraphics.org/untracked/2025/presentations/Pa2_2_RenderManXPU.pdf). See §3.7 for scheduling across devices and the discussion of batching expensive work.
- [Megakernels Considered Harmful](https://research.nvidia.com/publication/2013-07_megakernels-considered-harmful-wavefront-path-tracing-gpus) · Laine, Karras and Aila · [PDF](https://research.nvidia.com/sites/default/files/pubs/2013-07_Megakernels-Considered-Harmful/laine2013hpg_paper.pdf). Why splitting a shader can reduce divergence and register pressure.
- [Cycles kernel scheduling](https://developer.blender.org/docs/features/cycles/kernel_scheduling/) · Blender. Path queues, separate shadow state and when to compact work.
- [The Design and Evolution of Disney’s Hyperion Renderer](https://media.disneyanimation.com/uploads/production/publication_asset/177/asset/a.pdf) · See §6.2 on queue occupancy and synchronization.
- [On Ray Reordering Techniques for Faster GPU Ray Tracing](https://arxiv.org/html/2506.11273v1) · Meister et al. · See §4.4 on the cost of sorting relative to traversal.
- [Understanding the Efficiency of Ray Traversal on GPUs](https://research.nvidia.com/sites/default/files/pubs/2009-08_Understanding-the-Efficiency/aila2009hpg_paper.pdf) · Aila and Laine. How work distribution affects traversal throughput.
- [Megakernel vs Wavefront GPU Path Tracing](https://arxiv.org/html/2605.27323) · A Vulkan comparison with inline hardware queries.

### Experiments and alternatives

These informed prototypes or comparisons. A link here does not mean the published algorithm shipped.

| Question | Reading |
| --- | --- |
| When does refilling inactive lanes pay off? | [Active Thread Compaction](https://www.sci.utah.edu/~wald/Publications/2011/PathCompaction/compact.pdf) · [Path Regeneration for Interactive Path Tracing](https://jannovak.info/publications/PathRegPT/PathRegPT.pdf) · [Control Flow Management in Modern GPUs](https://arxiv.org/html/2407.02944v1) |
| Should we group hits before shading? | [Sorted Deferred Shading](https://www.andyselle.com/papers/20/sorting-shading.pdf) · [Local Shading Coherence Extraction](https://www.embree.org/papers/2016-HPG-shading.pdf) |
| Can we skip more of the software tree? | [Ray Classification for Accelerated BVH Traversal](https://dcgi.fel.cvut.cz/wp-content/wpallimport-dist/publications/pdf/publications-2019-hendrich-cgf-rc-bvh-paper.pdf) · [Subtree Escape Angles](https://highperformancegraphics.org/2025/publications/posters/Subtree%20Escape%20Angles%20For%20Ray%20Tracing%20-%20HPG2025.pdf) |
| Can a different tree layout reduce memory traffic? | [Compressed wide BVHs](https://research.nvidia.com/sites/default/files/publications/ylitie2017hpg-paper.pdf) · [Merged nodes](https://graphics.cs.utah.edu/research/projects/bvh-merged-nodes/) · [Merged nodes PDF](https://graphics.cs.utah.edu/research/projects/bvh-merged-nodes/Memory_Efficient_Bounding_Volume_Hierarchies_with_Merged_Nodes-HPG_2026.pdf) |
| How do we measure the cost per ray? | [Vulkan Vision](https://webdocs.cs.ualberta.ca/~amaral/papers/PankratzCGO21.pdf) · [Render time and energy cost](https://users.cs.utah.edu/~elvasiou/papers/vasiou_CGI18_nrg.pdf) |
| Can edits produce useful previews sooner? | [HiPR](https://arxiv.org/html/2606.26612v1) · [Variable-rate ray tracing](https://advances.realtimerendering.com/s2026/index.html#vrrt) · [Speaker notes](https://advances.realtimerendering.com/s2026/content/SIGGRAPH2026%20-%20Micha%C5%82%20Olejnik%20-%20Variable%20Rate%20Ray%20Tracing%20in%20COD%20MW4.pdf) |

## Vulkan and GPU profiling

The hardware path uses [Vulkan ray queries](src/ray_query.wgsl). The software path uses [mesh traversal](src/mesh.wgsl). See the [stationary benchmark](README.md#stationary-project-benchmark) and [GPU timestamp collection](src/renderer/profile.rs) to compare them.

Hardware traversal covers figure meshes (including imported models). At 512 or more scene shapes, a second [ray query](src/shape_query.wgsl) culls groups of blocks, planes, spheres and cylinders, including room parts. [Non-opaque triangle candidates](https://docs.vulkan.org/spec/latest/chapters/raytraversal.html) mark conservative bounds. The shader still tests exact surfaces in scene order to preserve curved silhouettes, glass and alpha masks. Smaller sets use direct tests because the extra query slowed short loops on the RX 9070 XT. The floor, ceiling and backdrop keep their analytic tests on both backends.

- **Khronos** · [Hybrid rendering best practices](https://www.khronos.org/blog/vulkan-ray-tracing-best-practices-for-hybrid-rendering) · [Ray queries tutorial](https://docs.vulkan.org/tutorial/latest/courses/18_Ray_tracing/00_Overview.html).
- **AMD** · [RDNA performance guide](https://gpuopen.com/learn/rdna-performance-guide/) · [Radeon Raytracing Analyzer](https://gpuopen.com/learn/improving-rt-perf-with-rra/) · [Ray tracing with HIP](https://gpuopen.com/download/2025_RT_TechReport.pdf).
- **NVIDIA** · [RTX ray tracing best practices](https://developer.nvidia.com/blog/best-practices-for-using-nvidia-rtx-ray-tracing-updated/) · [Shader execution reordering white paper](https://d29g4g2dyqv443.cloudfront.net/sites/default/files/akamai/gameworks/ser-whitepaper.pdf).
- **Shader execution reordering** · [Khronos overview](https://www.khronos.org/blog/boosting-ray-tracing-performance-with-shader-execution-reordering-introducing-vk-ext-ray-tracing-invocation-reorder) · [Extension proposal](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_ray_tracing_invocation_reorder.html) · [Vulkan sample and live state](https://docs.vulkan.org/samples/latest/samples/extensions/ray_tracing_invocation_reorder/README.html) · [Werness slides](https://vulkan.org/user/pages/09.events/vulkanised-2025/T49-Eric-Werness-NVIDIA.pdf). Light Studio groups work in software.

## Light transport and materials

The shader comments identify the equations used in [surface transport](src/transport.wgsl), [camera paths](src/study.wgsl) and [path reuse](src/reuse.wgsl). The [transport checks](src/transport_check.rs) test these calculations.

| Topic | Source and implementation detail |
| --- | --- |
| Energy and transport direction | PBRT 4e · [Radiometry](https://www.pbr-book.org/4ed/Radiometry%2C_Spectra%2C_and_Color/Radiometry) and [Dielectric BSDF](https://pbr-book.org/4ed/Reflection_Models/Dielectric_BSDF). Distinguish photon power from camera radiance across glass. See the [independent Fresnel and rough-interface reference](src/transport_check/reference.rs). |
| Material controls | [OpenPBR specification](https://academysoftwarefoundation.github.io/OpenPBR/index.html) and [parameter table](https://github.com/AcademySoftwareFoundation/OpenPBR/blob/main/parametrization.md.html). References for [diffuse roughness, coat optics and emission](src/material.rs). The [presets](docs/material-presets.json) are artist starting values. |
| Sample sequences | [Z++](https://research.nvidia.com/labs/rtr/publication/ahmed2026zpp/) · Ahmed, Pharr and Huang, figure 15. See `primary_sample`. |
| Multiple importance sampling | [Veach and Guibas](https://www.cs.jhu.edu/~misha/ReadingSeminar/Papers/Veach95.pdf) · [Veach’s thesis](https://graphics.stanford.edu/papers/veach_thesis/), §5.3 for shading normals and adjoint transport. |
| Rough diffuse reflection | [EON](https://www.jcgt.org/published/0014/01/06/), §§3–4. Diffuse response and sampling. |
| GGX sampling | [Dupuy and Benyoub](https://arxiv.org/abs/2306.05044) on spherical caps · [Tokuyoshi and Eto](https://gpuopen.com/download/Bounded_VNDF_Sampling_for_the_Smith-GGX_BRDF.pdf), equation 6 on bounding the cap for reflection only. |
| Rough glass | [Walter et al.](https://www.cs.cornell.edu/~srm/publications/EGSR07-btdf.pdf), equations 16–17. Refraction and its change of variables. |
| Multiple scattering | [Turquin](https://blog.selfshadow.com/publications/turquin/ms_comp_final.pdf), §§3.1–3.2. Compare with the [GGX escape fractions](src/albedo.rs). |
| Clear coat | [OpenPBR course notes](https://blog.selfshadow.com/publications/s2025-shading-course/openpbr/s2025_pbs_openpbr_notes_v1.3.pdf), equation 86. Roughness under a coating. |
| Subsurface diffusion | [Jensen et al.](https://graphics.stanford.edu/papers/bssrdf/bssrdf.pdf), equation 4. See `dipole_sample` for the floor. |
| Caustics | [Progressive Photon Mapping](https://cs.uwaterloo.ca/~thachisu/ppm.pdf) · [Knaus and Zwicker](https://www.cs.jhu.edu/~misha/ReadingSeminar/Papers/Knaus11.pdf), equation 15 for `photon_area`. See [photon storage and gathering](src/photons.wgsl). |
| Enhanced diffuse reuse | [ReSTIR PT Enhanced](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/) §§3–6. [Our adaptation](src/enhanced.wgsl) pairs pixels with tile reflections, tests diffuse footprints and counts local duplicate seeds on demand. It samples one continuation before replay. It does not implement the paper’s full path tree, compacted queues or motion reprojection. |
| Experimental path reuse | [Generalized resampling and ReSTIR PT](https://research.nvidia.com/labs/rtr/publication/lin2022generalized/index.html) · [ReSTIR BDPT](https://research.nvidia.com/labs/rtr/publication/hedstrom2025restir/). Our [experimental variants](src/reuse.wgsl) reuse path samples. BDPT also connects and projects light paths. |

## Light sources and HDR environments

| Setting | Reference and use in Light Studio |
| --- | --- |
| Point and spot output | PBRT 4e · [Light interface](https://pbr-book.org/4ed/Light_Sources/Light_Interface) and [Point lights](https://www.pbr-book.org/4ed/Light_Sources/Point_Lights) · [Khronos punctual lights](https://github.com/KhronosGroup/glTF/blob/main/extensions/2.0/Khronos/KHR_lights_punctual/README.md). [Light conversion](src/lighting.rs) divides isotropic point lumens by 4π to obtain candela. Spots take candela directly. |
| Area and surface emission | PBRT 4e · [Area lights](https://pbr-book.org/4ed/Light_Sources/Area_Lights). Resizing an emitter at fixed total output changes its luminance. See [light conversion](src/lighting.rs) and [emissive geometry sampling](src/emitters.rs). |
| Sun diameter | [NASA Hubble glossary, angular size](https://science.nasa.gov/mission/hubble/multimedia/hubble-glossary/). The default 0.53° is the full apparent diameter. |
| HDR sky | [Debevec, Rendering Synthetic Objects into Real Scenes (1998)](https://www.pauldebevec.com/Research/IBL/debevec-siggraph98.pdf). Preserve relative incident lighting. Light Studio builds its own [sky sampling distribution](src/picture.rs) weighted by brightness and solid angle. |

## Further reading

These papers, talks and samples cover other workloads or alternatives that can change the sampled paths, scene representation or image. They are grouped separately from the implementation references.

<details>
<summary>Lighting, path guiding and reuse</summary>

- [Path guiding for wavefront path tracing](https://arxiv.org/html/2405.06997) · [Illumination-aware spatial subdivision](https://momentsingraphics.de/EGSR2026.html).
- HDR sampling alternatives considered in the lighting audit · [Efficient Environment Map Rendering Based on Decomposition](https://scholar.ntpu.edu.tw/en/publications/efficient-environment-map-rendering-based-on-decomposition/) (`10.1111/cgf.15264`) · [Neural Product Importance Sampling via Warp Composition](https://iliyan.com/publications/NeuralProductSampling/) (`10.1145/3680528.3687566`).
- [One-more-vertex next event estimation](https://graphics.unizar.es/projects/OneMoreVertex26/static/omv_nee_paper_26.pdf) · [Massively parallel path space filtering](https://arxiv.org/html/1902.05942v2) · [ORCA online radiance caching](https://advances.realtimerendering.com/s2026/index.html#orca_ea_seed).
- [Compatibility-guided neighbor selection for ReSTIR](https://research.nvidia.com/labs/rtr/publication/junkins2026compatibility/) · [Paper](https://research.nvidia.com/labs/rtr/publication/junkins2026compatibility/junkins2026compatibility.pdf) · [Supplement](https://research.nvidia.com/labs/rtr/publication/junkins2026compatibility/junkins2026compatibility_supplemental.pdf).
- [ReSTIR PT Enhanced](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/) · [§6.2.2 on selective replay](https://research.nvidia.com/labs/rtr/publication/lin2026restirptenhanced/lin2026restirptenhanced.pdf#page=10) · [Gradient-domain ReSTIR](https://research.nvidia.com/labs/rtr/publication/wang2026gradient/) · [Stochastic pairwise MIS](https://research.nvidia.com/labs/rtr/publication/hedstrom2026stochastic/).
- [NVIDIA real-time ray tracing research](https://research.nvidia.com/labs/rtr/tag/ray-tracing/).

</details>

<details>
<summary>Geometry, animation and opacity</summary>

- [Tetrahedral cages for animated geometry](https://gpuopen.com/learn/ray-tracing-massive-amounts-animated-geometry/) · [Author PDF](https://gpuopen.com/download/TetrahedralMeshes_AuthorsVersion.pdf) · [Clustered geometry and partitioned TLAS](https://github.com/NVIDIA-RTX/Whitepapers/blob/main/dx_clusters_and_ptlas/README.md).
- [Common Subtree Merging Compressed Opacity Micromaps](https://www.citedrive.com/en/discovery/common-subtree-merging-compressed-opacity-micromaps-50/) · Abstract only. Related foliage examples for [Vulkan](https://github.com/nvpro-samples/vk_forest_ray_tracing) and [DirectX 12](https://github.com/nvpro-samples/dx12_forest_ray_tracing).
- [Projective displacement mapping for editable surfaces](https://arxiv.org/html/2502.02011v1) · [GPU path tracing of massive scenes](https://dspace.vsb.cz/items/892b87b9-350c-404d-8e1b-d2376dbe955d).

</details>

<details>
<summary>Production rendering, scattering and other pipelines</summary>

- [Path Tracing in Production](https://jo.dreggn.org/path-tracing-in-production/2017/) · [Ray tracing on graphics hardware](https://cs.uwaterloo.ca/~thachisu/re.pdf) · [Programmable graphics hardware](https://graphics.stanford.edu/papers/rtongfx/rtongfx_submit.pdf).
- [Pixar’s path-traced subsurface scattering](https://research.pixar.com/docs/2017.TechnicalReport.WVH.pdf) · [Disney’s production subsurface model](https://media.disneyanimation.com/uploads/production/publication_asset/153/asset/siggraph2016SSS.pdf) · [Biophysical skin inversion](https://arxiv.org/html/2606.27604v1).
- [Hybrid neural and microfacet BRDFs](https://arxiv.org/html/2608.09604v1) · [Inverse rendering in 3D Gaussian fields](https://arxiv.org/html/2606.09606v4) · [HoloPathTracer](https://arxiv.org/html/2606.14173v2).
- [Vulkan dispatch scheduling for U-Net denoising](https://jo.dreggn.org/home/2026_schedule.pdf) · [denox compiler](https://github.com/kistenklaus/denox).

</details>
