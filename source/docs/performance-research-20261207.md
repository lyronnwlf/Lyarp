# Performance research: native Windows candidate

This is a source audit and research record, not a benchmark. The active tree
is `src-v121-amd-overlay-2-try`; earlier reports concern other revisions and
their timings cannot establish a gain here. No game or benchmark was run.

## Pipeline caching: correct the roadmap before porting

The roadmap's §5.5 proposes `SetShaderCacheSession` and says a raw vtable call
attaches an application session to PSO creation. Microsoft's
[D3D12 Shader Cache APIs specification](https://microsoft.github.io/DirectX-Specs/d3d/ShaderCache.html)
instead documents `ID3D12Device9::CreateShaderCacheSession`, and the session's
explicit `FindValue` and `StoreValue` operations. It does not document a
`SetShaderCacheSession` method or automatic attachment to PSO creation.
An arbitrary vtable call is not an implementation of this API.

The same specification distinguishes application-managed sessions from
implicit D3D and driver caches. A session would need explicit integration into
the existing cache path and measurement against that path; its creation alone
does not establish a speedup. Do not replace or weaken `pipeline/blobs.rs`:
native Windows entries remain scoped by adapter, driver and PIX identity.

[DXVK's graphics pipeline library notes](https://github.com/doitsujin/dxvk/blob/master/README.md#graphics-pipeline-library)
describe moving Vulkan shader compilation to shader-load time, potentially
increasing load-time CPU use. This is a scheduling lead, not a native D3D12
pipeline-cache implementation. [vkd3d-proton's cache](https://github.com/HansKristian-Work/vkd3d-proton#shader-cache)
stores DXBC/DXIL-to-SPIR-V conversion results and is not interchangeable with
native D3D12 driver blobs.

## Memory and streaming

[Microsoft's GPU upload heap specification](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
requires checking `GPUUploadHeapSupported`; it also warns that exceeding the
local memory budget can cause fallback and regress performance. On discrete
GPUs, CPU reads of write-combined GPU-upload memory are inefficient.
Consequently, expanding ReBAR allocations or using them for readback is not
automatically a performance improvement. Keep existing budget and lifetime
rules; measure before expanding arenas.

The prior `candidate-performance-20261207.md` identified a single slow
window over the DXGI budget and a large number of pager refusal events, but
did not measure their CPU cost or prove causality. In the active tree,
`pager.rs` already includes the default-off `LARP_PAGER_SAMPLE` and
`LARP_PAGER_EARLY_ESTIMATE` candidates, and `dstorage/store.rs` already
checks the store cap before computing the decoded payload CRC. Do not port
these a second time. Duplicate-read merging remains outside this audit and
must not be enabled without proving destination lifetime and ordering.

The ReBAR cap in this tree bounds shadow windows, not all GPU-upload
allocations combined. `shadow::window_mapped_for` now reserves that cap
before asking `cardmem::may_place`, avoiding a placement charge for a window
that is already over the cap. Failure still falls back to the caller's
existing path. The placement allowance may still conservatively count an
allocation attempt that the driver subsequently refuses.
Placement reservations and the budget refresh now share the `LOOK` lock:
an allowance update cannot be interleaved with the refresh that resets it.
Unknown budget figures still leave placement unbounded, as before.
The first allocation and map attempt for each CPU-visible card-memory backend
is logged with its byte size, UAV flag and outcome; a failed attempt retains
the existing fallback. This does not prove BAR capacity or measure speed.

## Measurement plan when gameplay testing is permitted

Use `LARP_FRAME_LINE=1` for successful presents and the local-budget,
allocation, scratch and kept-texture figures. It is not a substitute for
rendered-frame timing when frame generation is active. Compare the same scene
and settings with frame generation disabled, keeping the installed settings
and saves untouched. Measure baseline and candidate separately, including
frame-time tails, per-pool usage, pipeline activity and pager sampling.
GPU synchronization and image correctness require debug-layer and capture
verification before barrier, lifetime, or RT dedup changes can be promoted.

## HDR startup setting

The layer accepts `hdr = off`, `hdr = auto`, or `hdr = on` in the title's
`settings.ini`. The default remains off. Both `auto` and `on` request the
existing HDR10 path, which falls back to SDR if the queried Windows output is
not in HDR mode; `on` does not force HDR on an SDR output. `LARP_HDR` or
`DARNER_HDR`, when present, takes precedence using the existing `1` syntax.
This is a startup setting, not a live toggle. The existing output query uses
the first adapter and first output, so multi-monitor selection remains to be
audited. The file is read but never rewritten by this feature.

The startup `aspect` file key accepts `stretch` and `letterbox`, with
`LARP_ASPECT` taking precedence. `stretch` selects the existing compositor
behavior, including its independent `LARP_STRETCH` window-aspect handling.
`letterbox` fits the primary plane and overlays into a centered rectangle.
`extend` is not implemented: stretching a plane or changing the output size
alone does not establish a wider rendered field of view. The layer reads but
does not rewrite this setting.

## DSP convolution layout audit

The local `gimzzy-larp-src/.../dsp/convolve.rs` describes an observed mono
1024-frame format: 2048 floats per partition, 1024 interleaved complex bins,
and a possible final `0xFFFFACE1` schedule block. Its activator only enables
that exact frame/channel shape. `_dropit/.../dsp.rs` likewise says 512-frame
and stereo layouts were not computed and reports only 1024-frame mono streams
for the observed title. Neither establishes a 512-frame IR layout. The
[Microsoft XDSP page](https://learn.microsoft.com/en-us/gaming/gdk/docs/features/console/audio/overviews/xdsp-overview)
requires authorized developer access and did not provide layout details.

No 512-frame decoder is enabled on this evidence. The fallback warning now
records the declared IR length and whether its pointer is non-null, without
reading or dumping its contents. These are descriptor metadata, not proof of
format; the 128-descriptor reporting cap remains in place. An independently
verified format and impulse-response comparison are needed before enabling
512-frame processing.

## RT deduplication audit

The existing tree maps a title address to a `Structure` with resource, GPU
address, reserved span or slab lease, update state, and optional compaction
results. Top-level structures retain bottom-level resources and spans. A
content alias must also remain valid across rebuilds, updates, frees, in-flight
lists, title-visible destination addresses and post-build size requests.

The other overlay's `rtkey.rs` is not a verified source for aliasing: its
`key_of` hashes geometry descriptions and top-level copied ranges but does not
hash the bottom-level vertex and index contents; its byte cap can also stop
before a complete input range is hashed. It includes range addresses in the
key, limiting cross-address hits. A collision of *omitted inputs*, rather than
a BLAKE3 collision, can therefore select different geometry. Do not transplant
that implementation.

Diagnostics builds now count broad RT job shapes, including a conservative
non-updatable bottom-level subset with no GPU decoding or post-build request.
This only measures possible workload: it does not establish byte equality,
hash the geometry, alias structures, skip builds, or claim savings. A safe
implementation still needs complete immutable input snapshots and ordering,
copy-on-write or equivalent update handling, and lifetime validation.

## IoRing read-path audit

`dstorage.rs` opens each title file through the virtual-drive-aware
`files::CreateFileW` without an overlapped flag. The existing worker uses
offset-based `seek_read`, staging file data before the guarded title-memory
write. `into_destination` announces the write before publishing completion;
on partial failure it also reports the attempted destination range.

Microsoft documents that [`BuildIoRingReadFile`](https://learn.microsoft.com/en-us/windows/win32/api/ioringapi/nf-ioringapi-buildioringreadfile)
requires supported read operations and that [`SubmitIoRing`](https://learn.microsoft.com/en-us/windows/win32/api/ioringapi/nf-ioringapi-submitioring)
has distinct submission-failure and wait-timeout outcomes.
[`CloseIoRing`](https://learn.microsoft.com/en-us/windows/win32/api/ioringapi/nf-ioringapi-closeioring)
explicitly does not cancel in-flight operations: buffers may be written after
close. A fallback is safe only before submission, or after every submitted
operation has a completion and its buffer can be released. Windows 11 API
availability must be checked dynamically to retain older-Windows startup.

No IoRing path is enabled by this audit. The existing read loop now rejects
file-offset overflow rather than wrapping or panicking. The opt-in
`LARP_DSTORAGE_REUSE_PLAIN` candidate remains a worker staging optimization,
not an IoRing implementation. The existing scheduler and status publication
are unchanged. A ring implementation still needs verified handle compatibility,
bounded in-flight owned buffers, completion draining on shutdown and errors,
partial-read handling, and the existing guest-write ordering.

The WC-copy audit found no bulk data copy in `finals.rs`: it classifies final
ranges and tracks their generations. The shadow merge path reads title memory
through `host::read_into` before comparing bytes; replacing that guarded read
with a raw streaming load would change fault handling. The opt-in WC candidate
therefore remains limited to the snapshot-copy job. Separately, the shadow
refresh's requested range end now uses saturating addition before clipping.

The supplied saved page `@opengrip _ Gripped.exe Native PC Engineering
Roadmap.mht` identifies its snapshot as updated 2026-12-07 12:40 UTC. It
lists zero-copy GPU upload, IoRing, RT deduplication, and stereo/512-frame
audio as features of that separate build; it does not provide the audio
response layout or an implementation that resolves the safety gaps above.
Its reported results are not measurements of this tree.

## Cross-project submission and state review

[Xenia's D3D12 command processor](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/d3d12/d3d12_command_processor.cc)
collects legacy barriers with `PushTransitionBarrier` / `PushUAVBarrier` and
emits them through an explicit `SubmitBarriers` boundary. It caches viewport,
scissor and other state in the command processor. Those caches cannot simply
be copied to this tree: internal operations can change host-list state, and
the exact invalidation and flush points must be traced first.
[shadPS4's Vulkan scheduler](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/renderer_vulkan/vk_scheduler.cpp)
invalidates dynamic state when beginning a command-buffer session and defers
callbacks until the timeline semaphore reports completion. This is a useful
lifetime pattern, not a D3D12 patch.

The opt-in `LARP_PIPELINE_PREWARM=used` selection now checks a recorded
recipe's key before resolving shader containers or retaining its `Pending`.
Its key uses the same `Listed::key` construction as the normal pipeline key;
compute recipes and the empty-list fallback are unchanged. This is a source
candidate, not a measured startup improvement.
The offline precompile `used_only` path applies the same selection before
resolving shader containers. Missing shaders for omitted recipes are no
longer counted as failures of the selected offline workload; missing shaders
for selected recipes still are.

## Wave-size audit

`larp-shader/src/emit/lower.rs` emits `waveGetLaneIndex` for several different
purposes, including lane remapping and wave-base calculation; mesh shaders
also have different wave-size declaration constraints. A text-level count of
that intrinsic paired with a missing `WaveSize` would therefore be a
candidate detector, not proof of incorrect translation. No forced wave size
or shader-cache change was made. A useful diagnostic must track the semantic
use and stage through lowering, including cache-hit behavior.

## Root-constant audit

`HostShader::user_data_dwords` takes the highest recorded user-data index,
adds one and rounds to four dwords. `pipeline/host.rs` declares exactly that
many root constants when nonzero. This establishes sizing relative to the
metadata, not that the metadata is minimal after dead-code elimination.
Proving the latter requires comparing actual emitted DXIL reads with declared
root descriptors; no descriptor was removed on this audit.

## Latency-marker audit

Unlike the revision described in the roadmap, this copied tree already has
`reflex.rs` with NVIDIA latency markers and a pre-tick sleep, alongside
`antilag.rs`. The existing code was not replaced or duplicated. The Reflex
loader now explicitly refuses an active AMD adapter before trying NVIDIA
APIs, including on systems where an NVIDIA DLL happens to be installed.
This is adapter gating, not a vendor-independent PCL implementation or a
latency measurement; the latter remains unverified.

## Sparse tile lifetime audit

`sparse::Span` holds an `Arc<Sparse>` and increments the users of its chunks.
The idle sweep selects only mapped chunks with no users, while the dead-buffer
path runs after the owner and all spans are gone. Unmapped tile pieces are
retired after their queue operations before the allocator receives them back.
Debug assertions now check these user-count and mapping assumptions at the
release points; they do not replace GPU validation.

The tile pieces are constructed by the private `heaps::Tiles` allocator,
and the tree has no `OpenExistingHeap` call. A runtime assertion that a
file-mapped heap was not used would merely restate that current construction
path; it would not independently prove the heap's origin.
The span end calculation uses saturating addition before clipping to buffer
width, avoiding a wrapped end for an oversized requested range.
