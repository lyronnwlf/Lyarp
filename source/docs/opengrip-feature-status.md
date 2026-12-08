# Roadmap feature status

This register compares the saved `@opengrip | Gripped.exe Native PC Engineering
Roadmap.mht` with `src-v121-amd-overlay-2-try`, the source used for the
2026-12-07 single-file builds. The roadmap describes a different build and its
performance numbers are not measurements of this one.

**Status meanings**

- **Added:** source changes made for this research are present.
- **Partial:** a narrower candidate or diagnostic exists, not the complete
  roadmap feature.
- **Existing:** similar functionality was already in this tree; it was not
  newly ported from the roadmap.
- **Not ported:** no equivalent implementation was established here.
- **Different architecture:** the roadmap's exact implementation does not
  directly apply; it is not evidence of feature parity.

Source presence and successful compilation do not establish gameplay
correctness or a speedup. Some later gameplay sessions occurred, but they were
not controlled comparisons of these changes. The final cross-feature review
and runtime validation are incomplete.

## Added and partial candidates

| Roadmap area | Status | What is present in this build | Controls and source |
|---|---|---|---|
| Frame and memory telemetry | Added | Optional present-rate, card-memory, texture-heap and pipeline activity reporting. Present rate is not necessarily the rendered frame rate when frame generation is enabled. | `LARP_FRAME_LINE=1`; `crates/larp-gpu/src/frameline.rs` |
| Pipeline prewarm | Partial | `used` selects recorded compute pipelines and previously drawn graphics pipelines, with an all-recipes fallback when the used list is empty. This is not the other build's pipeline library. | `LARP_PIPELINE_PREWARM=used`; `crates/larp-gpu/src/pipeline/make.rs`, `apps/larp/src/main.rs` |
| Write-combined copies | Partial | An opt-in AVX2 streaming-read candidate for sufficiently large, verified write-combined shadow snapshot copies. Ordinary copies remain the fallback. It is not applied to every copy site. | `LARP_WC_READ=1`; `crates/larp-gpu/src/wcread.rs`, `shadow.rs` |
| DirectStorage staging | Partial | Three opt-in worker-local buffer-reuse paths cover plain file reads, compressed file sources and zlib-to-BCPack intermediate data. Retained buffers are bounded; normal allocation remains the fallback. This is **not IoRing**. | `LARP_DSTORAGE_REUSE_PLAIN`, `LARP_DSTORAGE_REUSE_SOURCE`, `LARP_DSTORAGE_REUSE_INTERMEDIATE`; `crates/larp-hle/src/modules/dstorage.rs` |
| Convolution | Partial | An opt-in silence fast path for the supported mono, 1024-frame convolution shape after history drains. Other shapes retain their existing handling. | `LARP_DSP_SKIP_SILENCE=1`; `crates/larp-hle/src/modules/dsp.rs` |
| Enhanced barriers | Partial | Optional removal of adjacent identical global barriers in a narrow global-only call. It does not implement general per-pass barrier batching. | `LARP_BARRIER_DEDUP=1`; `crates/larp-gpu/src/barriers.rs` |
| ReBAR / GPU upload | Partial | Shadow-window allocation accounting was hardened; the first CPU-mapped allocation outcome per backend is logged. The cap covers shadow windows, not all GPU-upload allocations. Existing upload-memory fallbacks remain. | `crates/larp-gpu/src/rebar.rs`, `shadow.rs`, `host.rs`, `cardmem.rs` |
| Card-memory and sparse ranges | Added | Checked budget and range arithmetic, synchronized placement accounting and debug assertions for sparse tile lifetime assumptions. These are hardening changes, not proof of a performance gain. | `crates/larp-gpu/src/cardmem.rs`, `sparse.rs`, `shadow.rs` |
| RT research telemetry | Partial | Diagnostic counters describe RT jobs and CPU-side instance snapshots. They do not prove GPU-side contents, hash all geometry, skip builds or alias acceleration structures. | `crates/larp-gpu/src/rt.rs` |
| HDR startup | Added | The layer reads `hdr = off`, `auto` or `on` at startup. `auto` and `on` request the existing HDR path; unsupported or SDR output falls back to SDR. Environment variables take precedence. Output selection on multiple monitors still needs review. | `crates/larp-gpu/src/hdr.rs`, `apps/larp/src/run.rs` |
| Aspect presentation | Partial | Startup `aspect = stretch` or `letterbox` selects a presentation policy. Letterboxing does not widen the game's field of view; `extend` is not implemented. | `LARP_ASPECT`; `crates/larp-gpu/src/planes.rs`, `apps/larp/src/run.rs` |
| Latency path gating | Added | The existing Reflex loader rejects an active AMD adapter before invoking NVIDIA latency APIs. Reflex/PCL and AMD Anti-Lag were already present in this source. | `crates/larp-gpu/src/reflex.rs`, `antilag.rs` |

The experimental candidates are unvalidated. The launcher has individual
controls and an opt-in experimental preset; saved individual choices can
override the preset. No claim is made that enabling the preset improves
performance or resolves rendering problems.

## Functionality already present or handled differently

These are capabilities found in the tree, not new roadmap ports. Their
existence does not prove they behave exactly like the other build.

| Area | Status | Current approach and remaining question |
|---|---|---|
| Indirect commands | Existing | Host indirect commands use a GPU-side argument clamp; batching and diagnostics opportunities remain. `crates/larp-gpu/src/indirect.rs` |
| Descriptors and parallel recording | Different architecture | Descriptor management, slot lifetimes and parallel recording exist. The roadmap's segment counts and exact root-view mechanism are not directly comparable. `descriptor/`, `slotfree.rs`, `subrender.rs` |
| Write watching and final ranges | Existing | Write-watch, guarded pages and tracked final ranges already exist; their boundaries still require validation under real workloads. `watch.rs`, `finals.rs`, `wcheap.rs` |
| Texture heaps and eviction | Partial | Budget-aware heaps and kept-texture trimming exist. The roadmap's proposed urgent release-driven eviction and visible-resource pinning were not ported. `texheap.rs`, `mips.rs`, `cardmem.rs` |
| Native RT and BVH | Different architecture | The title's BVH interface is translated to host DXR rather than deleted. Update ordering, in-flight lifetimes and visual correctness still need validation. `bvh.rs`, `rt.rs` |
| Shader and pipeline caches | Existing | Translated shaders and per-pipeline blobs are cached. Native Windows blob identity must remain scoped to adapter, driver and PIX identity. `shader_cache.rs`, `pipeline/blobs.rs` |
| Root constants | Partial | Size is derived from recorded user-data indices. Post-dead-code-elimination minimality is not proven. `crates/larp-shader/src/emit/mod.rs`, `crates/larp-gpu/src/pipeline/host.rs` |
| Wave semantics | Partial | Translation contains wave-sensitive handling; no general forced-Wave32 change was made. Correctness across shader stages and GPU vendors still requires validation. `crates/larp-shader/src/emit/lower.rs` |
| Queueing, pacing and presentation | Existing | Fences, queue coordination, frame pacing and presentation paths exist. The roadmap's reported wait reductions have not been reproduced in this tree. `queue.rs`, `queues.rs`, `frame.rs` |
| CPU affinity and raw input | Existing | Thread placement and raw-mouse paths exist; exact equivalence with the other build was not established. `crates/larp-hle/src/modules/placement.rs`, `gameinput/` |
| Game settings | Partial | The settings manager exposes many fields, including untested graphics fields. The roadmap does not make those fields verified, and **no new rows have been added to the game's own Display menu**. `crates/larp-game/src/settings.rs`, `crates/larp-hle/src/settings.rs` |

## Not ported or not established

| Item | Status | Why it remains open |
|---|---|---|
| DirectStorage IoRing | Partial (opt-in, unvalidated) | `LARP_DSTORAGE_IORING=1` dynamically loads the Windows API, opens files overlapped, uses one worker-local ring and one in-flight read at a time, and drains its completion before the source buffer can be reused or released. Short completions continue at a checked offset. Missing APIs, unsupported completion-event/read features, ring-creation failures and read errors fall back to positioned reads. This is not a native DirectStorage queue or a performance claim; virtual-drive handle, older-Windows, error-path and gameplay behavior still need runtime validation. | `crates/larp-hle/src/modules/dstorage/ioring.rs`, `dstorage.rs`, `docs/environment-variables.md` |
| Content-based BLAS/TLAS deduplication | Not ported | A safe key needs complete immutable geometry inputs and correct update, alias and in-flight lifetime handling. Another tree's key omitted relevant geometry contents. |
| 512-frame and stereo convolution | Not ported | The impulse-response layouts are not established. Existing unsupported-shape behavior remains; silence skipping does not implement these formats. |
| GPU compute detiling | Not ported | Requires a verified tiled-layout implementation, cross-queue synchronization and measurement against the CPU fallback. |
| GDeflate transcoding | Not ported | No validated source-format conversion or end-to-end benefit established. |
| General barrier batching and coalescing | Not ported | The narrow identical-global-barrier candidate is not the roadmap's broad per-pass batching. Flush ordering and resource lifetimes need proof. |
| Aggressive or urgent texture eviction | Not ported | Release ordering and protection of resources still visible or in flight need proof. Existing budget and trimming policies remain. |
| Broad zero-copy streaming arenas | Not ported | Existing GPU-upload paths do not establish the roadmap's full streamed-arena design. Budget, lifetime, readback and cross-adapter behavior need work. |
| Global Wave32 forcing | Not ported | A generic lane-intrinsic scan cannot prove a shader requires a particular wave size; indiscriminate forcing could change semantics. |
| Wholesale FP16 conversion | Not ported | Precision and visual changes require per-shader evidence and vendor validation. |
| Post-DCE root-signature compaction | Not ported | Recorded-metadata sizing exists, but emitted DXIL reads have not been audited to establish removable bindings. |
| Universal PCL implementation and measured latency | Not established | Existing NVIDIA Reflex/Streamline markers are not evidence of vendor-independent PCL coverage or measured latency. |
| Extended ultrawide field of view | Not ported | Letterboxing is presentation only; no wider game camera or field of view is implemented by `aspect`. |
| Per-category BVH radii and roadmap-specific RT shader rewrites | Different architecture / not ported | The title supplies geometry through a different interface; those engine-specific controls cannot be assumed equivalent. |
| Shader-cache-session attachment proposed by the older port plan | Not ported | The proposed raw-vtable `SetShaderCacheSession` hook is not documented by the cited Microsoft API. Do not replace or weaken the current scoped pipeline-blob cache. |
| Roadmap-wide batch hardening and performance targets | Not established | Individual hardening changes and diagnostics are not proof that all other-build fixes, frame-rate targets or stability results were reproduced. |

## Verification and open issues

- `cargo check --locked -p larp` and `git diff --check` passed after the
  targeted release ports. `cargo test --locked -p larp-hle --lib` passed
  (216 passed, 5 ignored) after adding the missing default-file entries for
  `hdr` and `aspect`. The focused GFX, XMA, kept-mip, and I/O Ring configuration
  tests also passed. The I/O Ring has not been run against the Windows API or
  a live title.
- Single-file Station packages were built from the release source. A successful
  package build is not a gameplay test.
- Later sessions reported shadow flickering and a Series X black screen.
  Their causes are not established, and neither is claimed fixed by the
  features in this register.
- A final review across the features and controlled runtime, image, audio and
  performance checks remain outstanding.

For the detailed source audits, assumptions and reference links, see
[`performance-research-20261207.md`](performance-research-20261207.md) and
[`environment-variables.md`](environment-variables.md). This working tree was
also compared with LarpCity `v1.2.4-amd` (`15c6efc`); focused ports from that
release include truncated-GFX bounds checks, XMA carry validation before state
reset, honoring `LARP_KEPT_MIPS_MB` without a reported GPU budget, and the
effective vendor-dependent coherent-views value in the shader cache key. The
upstream release's broader shader, pipeline, task-queue, file, and input
changes were not transplanted wholesale; they need separate subsystem review
and runtime validation. The Gimzzy Larp V4.0.4 source ZIP was compared with this tree. Its AMD
breakable-glass prepass workaround (`LARP_AMD_GLASS_PREPASS`) and the opt-in
BC7 dictionary-index correction are already present here; the environment
variable is documented in `environment-variables.md`. The ZIP's dynamic
weather/season repair was not ported: it adds 11 title-build-specific hooks
and directly walks title-owned pointers/calls fixed-address functions. Although
it prechecks all sites, installation is not transactional; a later detour
failure can leave earlier hooks installed. The code has no unit tests or live
behavior validation establishing pointer/layout/ABI correctness, so opting it
in would risk partial patching or invalid title-memory access. No new
environment variable was introduced by this comparison. The earlier translated
plan in the other source tree contains stale status claims, including the
proposed shader-cache-session hook and RT deduplication; use the active-tree
audit and this register for current status.
