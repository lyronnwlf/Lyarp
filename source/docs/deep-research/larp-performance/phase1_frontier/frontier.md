# Larp performance research — Phase 1: Frontier

Target: Ryzen 5 5500, RX 7600, 16 GB system RAM, Windows D3D12. Separate CPU submission time, GPU execution, memory pressure, and native frame pacing. Compare against the current main source rather than a different fork's published FPS.

## Discovery

OpenAlex searches: `real time neural texture compression`, `GPU BVH construction ray tracing graphics`, `GPU memory management graphics rendering`, `real time rendering frame generation`, and `texture compression`, filtered to 2024 onward. The skill's configured `paper_finder` path is for a different machine; OpenAlex was used for initial discovery. The following are metadata-level leads, not full-text findings.

| Work | Why carry it into the survey |
|---|---|
| [Neural Texture Block Compression](https://doi.org/10.2312/mam.20241178) | Compare storage savings with decode cost and sampling compatibility. |
| [Real-Time Neural Materials using Block-Compressed Features](https://doi.org/10.1111/cgf.15013) | Compare use of hardware block compression with runtime decoder work. |
| [Hardware Accelerated Neural Block Texture Compression with Cooperative Vectors](https://doi.org/10.48550/arxiv.2506.06040) (preprint) | Check capabilities and throughput before considering adapter-specific experiments. |
| [QuickBC7: Fast BC7 texture compression heuristics](https://doi.org/10.1016/j.cag.2026.104631) | Candidate only for an offline recompression workflow; not evidence of faster BCPack decode. |
| [HIPRT: A Ray Tracing Framework in HIP](https://doi.org/10.1145/3675378) | Compare build-versus-trace tradeoffs; the runtime uses DXR, not HIPRT. |
| [Fused Collapsing for Wide BVH Construction](https://doi.org/10.1111/cgf.70213) | Research reference for BVH build cost; host DXR hides node layout. |
| [Ray Distribution Aware Heuristics For BVHs Construction In Ray Tracing](https://doi.org/10.7148/2025-0668) | Compare traversal quality metrics across different ray workloads. |
| [GPUVM: GPU-driven Unified Virtual Memory](https://doi.org/10.48550/arxiv.2411.05309) (preprint) | Reference for page fault and migration cost, not a directly usable D3D12 memory model. |
| [DREAM: Device-Driven Efficient Access to Virtual Memory](https://doi.org/10.1145/3721145.3725748) | Evaluate memory ownership and migration assumptions before broad zero-copy work. |
| [WaSP: Warp Scheduling to Mimic Prefetching in Graphics Workloads](https://doi.org/10.48550/arxiv.2404.06156) (preprint) | Distinguish hardware scheduling research from software changes the translator controls. |
| [Mob-FGSR: Frame Generation and Super Resolution for Mobile Real-Time Rendering](https://doi.org/10.1145/3641519.3657424) | Find measurement methods for generated vs. rendered frames and end-to-end cost. |

## Questions for Phase 2

- **RAM/VRAM:** Which work bounds peak residency or staging without trading it for upload churn, texture pop-in, or PCIe traffic? Include production studies of streaming and allocator reuse, not just asset compression.
- **CPU:** Which studies quantify submission batching, driver overhead, descriptor reuse, and first-use pipeline creation? Search these directly; the frontier sample favors GPU algorithms.
- **GPU:** Which experiments isolate upload overlap, barrier scope, RT build/trace balance, and shader occupancy on commodity GPUs?
- **FPS:** Prefer matched-content comparisons reporting native and generated frames separately, P95/P99 frame time, and latency. Keep production measurements separate from diagnostics-heavy runs.

Phase 2 should collect 35–80 screened records. Full-text reading, code survey, synthesis, and implementation selection are not yet complete.
