# Porting the @opengrip “Gripped.exe Native PC Engineering Roadmap” to Larp

**What this is.** A port plan for every engineering item on the *Gripped.exe Native PC Engineering Roadmap* (rentry.co `opengrip-gtavi`, published 2026-11-27, last edited 2026-12-07), mapped onto **Larp**, our Rust host for the Xbox Series build of the title (`larp-core`, `larp-game`, `larp-gpu`, `larp-hle`, `larp-pipeline`, `larp-shader`, `larp-loader`, `larp-formats`, `larp-simd`, `apps/larp`).

Each item gets: what the roadmap claims, what **our tree actually has today** (with `file:line` evidence), a status badge, the concrete port, the risks, and how to verify it. Nothing here is a claim of parity — opengrip's numbers come from a *different engine* (CoreEngine, `Gripped.exe`) on different hardware; the concepts transfer, the code does not.

**Status key** — 🟢 done in our tree · 🟡 partial · ⚪ gap · 🔵 not applicable / handled differently · 🟣 optional experiment

---

## 0. TL;DR — the highest-value ports, in order

| # | Port | Why it is first | Est. size | Risk |
|---|------|-----------------|-----------|------|
| 1 | **`ID3D12ShaderCacheSession` PSO cache** (Agility SDK 1.600+) | We already cache per-pipeline blobs, but there is no driver-level session: a shader-cache session removes the first-use compile stall and cannot be corrupted by a mid-save crash the way the old library could. This is what the roadmap's 3,483-PSO / 314 MB library is doing. | 400–600 lines | Low |
| 2 | **AVX2 `vmovntdqa` non-temporal WC reads** for copies out of title write-combined memory | Our `shadow.rs`/`finals.rs` copy WC pages through ordinary loads every frame; the roadmap's biggest *CPU-side* win after buckets. | 200–300 lines | Low |
| 3 | **DirectStorage `DStorageGetFactory` → real `IDStorageQueue` + IoRing** | We emulate the console's `XCRDAPI` queue in user space; Windows' IoRing-backed queue is the modern path. | 800–1,200 lines | Medium |
| 4 | **BLAS/TLAS content dedup (BLAKE3 keying)** in `rt.rs` | We dedup by raw pointer only (`rt.rs:1151`); identical streamed geometry is built twice. Cheap VRAM win. | 250 lines | Low |
| 5 | **NVIDIA Reflex + PCL latency markers** | `reflex.rs` was deleted in this branch (-502 lines); only AMD Anti-Lag 2 remains. A minimal PCL+Reflex-nvapi path is small and touches none of the deleted surface. | 200–350 lines | Medium |
| 6 | **Enhanced Barriers for every host transition** (not just the obvious ones) | We already emit `D3D12_BARRIER_GROUP`s (`barriers.rs`), but any remaining `ResourceBarrier(Transition)` fallback is free time lost. Audit, then coalesce per pass. | 300 lines | Medium |
| 7 | **Card-memory eviction policy** driven by the title's own release calls | `mips.rs` drops kept textures at a limit; the roadmap reports -1.26 GB from hooking release. Ours needs a policy hook, not new plumbing. | 350 lines | Medium |

Everything below expands these and the other ~40 items.

---

## 1. How to read the roadmap against our tree

| Roadmap concept | Gripped.exe | Larp (ours) |
|---|---|---|
| Console runtime (`xmem.dll`, `d3d12_xs.dll`, `XCRDAPI.dll`, `AcpHal.dll`, `chad.dll`, `xapu.dll`) | replaced by native hooks | reimplemented as HLE modules in `larp-hle` (`xmem`, `dstorage`, `audio`, `dsp`, `placement`, `gameinput`, …) |
| `XboxBvhBuilder.dll` | deleted, pure-Rust prebuild + DXR | `larp-gpu/src/bvh.rs` hooks the DLL; `rt.rs` translates its calls to host DXR |
| Console command packets | direct D3D12 calls | `larp-gpu/src/list.rs` — our lists keep the packet limits at zero so every console command arrives as a host call (`lib.rs:1-8`) |
| “Layer 1/2/3” (descriptors / memory / submission) | 216→92 segments, ReBAR, parallel recording | `descriptor.rs` / `heapfeed.rs`, `hostmem.rs` / `cardmem.rs` / `pieces.rs`, `barriers.rs` / `subrender.rs` |

**The structural asymmetry that matters.** Gripped.exe deletes the console runtime and calls D3D12 directly from *their* code. We cannot: the title's code is what calls `d3d12_xs.dll` and `xmem.dll`, and our job is to answer those calls on host D3D12. So a roadmap item that says “delete `tiles.rs` (-1,983 L)” has **no exact analogue** for us — the analogue is “make the corresponding `larp-gpu` module cheaper”, never “delete a translation layer”, because deleting ours deletes the game. Where the roadmap's fix is *inside the engine* (BVH radii, settings fields, shader authoring), we can only reach it from outside: by hooking the title's functions (`larp-game/src/hooks.rs`, 2,087 lines of declarative detours) or by rewriting its data as it passes through.

**Where the roadmap's numbers came from** (so we do not chase them blindly):

- RTX 5080, Ryzen 7 9800X3D, 32 GB RAM, 1440p Ultra, 100 % HW RT, no frame gen.
- Best run RIP3B-RE: **40.1 FPS avg, 22.5 FPS 1 % low**, 9.9 GB VRAM, 98.6 % HQ textures, 0 crashes.
- Era 1 → Era 6: 3.9 FPS → 33.1 FPS avg (46.6 peak) / 17.3 FPS 1 % low.
- It is a CPU-bound port: “GPU RT cores are NOT the bottleneck … 56 % GPU busy”. Their frame was CPU prep (15–17 ms) plus copies.

Our tree publishes no such numbers, so this plan specifies **measurements to take** rather than targets to hit. §9 lists the counters we already have.

---

## 2. Section 1 — Graphics commands & descriptors

### 2.1 Native `ExecuteIndirect` (DRAW / INDEXED / DISPATCH) — 🟢 native, 🟡 hardening gap

**Roadmap:** “Direct native ExecuteIndirect (DRAW/INDEXED/DISPATCH) … lock-free `argument_copies`, skipped `draw::bind` QPC timers”; “clamped `InitGraphicsHeaps` 216 → 92 segs”.

**Ours.** `larp-gpu/src/draw.rs` and `list.rs` implement `ExecuteIndirect` (9 sites). Crucially we do **not** pass the title's argument buffer straight to the GPU: `indirect.rs` copies and **clamps** active records on the GPU with a compute shader of ours (HLSL, root signature inline) into device-local scratch — because a dropped or mistranslated pass leaves uninitialised counts, and a four-billion-vertex draw resets the driver (`indirect.rs:1-12`). That clamp is a superset of their “lock-free `argument_copies`”: theirs avoids a CPU copy, ours avoids a crash.

**Opportunities:**

1. The clamp dispatch runs **per recording**, one slot per list (`HostList::indirect_slot`). Merging all of a list's clamps into **one** dispatch at close removes one dispatch per indirect draw; `fillclose.rs` closes fills and is the natural place.
2. `OVER` (`indirect.rs:462-474`) lists 11 programs by hash that must have their dispatches split; `BOUNDED` (`indirect.rs:478` on) lists each program's bound kind. **A new title build changes these hashes.** Add a startup check that each listed hash was seen at least once in the run, warning otherwise, so a title update cannot silently lose the clamp.

**Verify.** Diagnostics: indirect executions/frame, clamps/frame, split dispatches/frame, and the clamp shader's GPU time (already a `cardzones.rs` zone).

### 2.2 Descriptor tables, `InitGraphicsHeaps` segmentation — 🟢 structurally equivalent

**Roadmap:** 216 → 92 segments, `View::Placed`, 0 flicker, “ListViews 32k”, “73,966 descriptor slots/frame at 0.1–0.2 ms”.

**Ours.** `descriptor.rs`, `heapfeed.rs`, `tablefill.rs`, `slotfree.rs` implement the title's descriptor model, including the hard part the roadmap never names: `slotfree.rs:1-12` — the title frees a view slot with a lock-free LIFO push, no frame count and no fence, so the host slot must keep what it showed while lists in flight can still name it. Our segmentation is not the same quantity as theirs (they count *their* segments), so the number is not comparable; the *instrumentation idea* is.

**Port (instrumentation only):** one F10 line — descriptors written per frame, list-of-tables length, slots held by in-flight lists. Diagnostics modules `shows.rs` and `tableslots.rs` already gather most of it.

### 2.3 Root SRV size dedup, O(1) list indexing, barrier coalescing — 🟡 partial

**Roadmap:** dedup host root SRVs; drop dead `SLOT_STRIDES` loads; O(1) list indexing; batched barriers via `Rec::raw()`; targeted texture/buffer barriers; 64 KiB placed UAV pool.

**Root SRV dedup — already solved, differently.** `rootsize.rs:1-10`: “The title binds a root view by address alone, so a view is taken as all that is left of its buffer … and all of that is brought up to date for every draw. The engine knows the size: its setters store it beside the address. The front end replaces those setters and passes on what each stores.” That *is* the roadmap's dedup, and it also shrinks every copy.

**Barriers — the real remaining item.** `barriers.rs` records `D3D12_BARRIER_GROUP`s (`:1134` `fn record`, `:426` `record_textures`), and `list.rs` exposes `barrier_groups`. Two questions to answer before writing code:

- Are *all* host transitions going through `ID3D12GraphicsCommandList7::Barrier`, or do some paths still build `D3D12_RESOURCE_BARRIER` with `D3D12_RESOURCE_BARRIER_TYPE_TRANSITION`? Every such site is a candidate for conversion.
- Are barrier groups emitted per *draw* or per *pass*? `passes.rs` (diagnostics) already knows where our passes end — reuse that detection to flush once per pass instead of once per resource.

**Port sketch.** In `barriers.rs`, accumulate `Texture`/`Global` barriers per list and emit one `Barrier(groups)` at the next draw, dispatch, copy or pass end. `record` already does part of this; the change is the **flush policy**, behind `LARP_BARRIER_COALESCE` (default on) so it can be A/B'd on a frame capture.

**Risk.** A wrong coalesce is a wrong image or a GPU fault, not a clean crash. Run with `LARP_D3D12_DEBUG` (debug layer) for a short session and diff captures.

**Done.** `crates/larp-gpu/src/barrier_coalesce.rs`: each host list keeps the barrier calls it records (`HostList::kept_barriers`) and joins those that follow one another into one call of at most 32 barriers, flushed by `HostList::close` before the query work. `barriers.rs`'s `record`, `record_textures`, `wait`, `sync_wait`, `title_groups` and `sync_on` all go through it, so the layer's own copies (`capture.rs`, `hudless.rs`, the read-backs) share the title's buffer and cannot reorder past the title's calls. A title list is told from one of the layer's by its object address. Still wants the frame diff and a debug-layer session before it is trusted.

### 2.4 Direct parallel recording from the title's render threads — 🟢 done

**Roadmap:** `GRIPPED_THIN=0`, direct `ID3D12CommandList` recording from `SubRenderThread`, cached `ID3D12GraphicsCommandList7` per resource, `VICTORY_EXACT_ROOT_VIEW=1` to kill black flickers.

**Ours.** `larp-game/src/subrender.rs` and `subrender_table.rs` model the title's five recording threads with TLS flag/index bytes (16 sites). The black-flicker class is handled by design: `slotfree.rs` (a slot is held while lists in flight can name it) and `tablefill.rs`. This is a place where we are *ahead*: they needed a flag because they had a race; we built the lifetime rule in.

**Port:** none. **But take their verification:** the flicker only appeared with parallel recording, so any change to `subrender.rs`/`slotfree.rs` must be A/B'd on a scene with heavy material churn (they used car windows). That scene is in §12.

---

## 3. Section 2 — Memory, buffers & texture streaming

### 3.1 Zero-copy ReBAR via `D3D12_HEAP_TYPE_GPU_UPLOAD` — 🟢 done, 🟡 under-used

**Roadmap:** `DIRECT_BAR` (512 MB cap), `DIRECT_SLABS` (4 MiB pools), `Slice34`, `STREAMED_CHUNKS`, “2.2 GB WC arena mapped directly into VRAM”, “CBV scratch in GDDR7 ReBAR (-76.8 % worst spike)”.

**Ours.** `host.rs:15726` `card_mapped_buffer_as` queries `D3D12_FEATURE_D3D12_OPTIONS16` → `GPUUploadHeapSupported` and creates the buffer in `D3D12_HEAP_TYPE_GPU_UPLOAD` when advertised (`host.rs:15747`, `:15764`). Two call sites:

- `host.rs:3127` `scratch_buffer` — the lists' scratch (constant fills, replay tables) goes **on the card** when possible, counted in `SCRATCH_ON_CARD` (`host.rs:3120`). That is the roadmap's “CBV scratch in ReBAR”, already shipped.
- `host.rs:404` — a copy buffer with `uav = true` (`card_mapped_buffer_as(Pool::Copies, size, true)`): CPU-written, GPU-readable and GPU-writable.

*Read the source comment* (`host.rs:3107-3117`): the choice mirrors vkd3d-proton — once any buffer is made in a `GPU_UPLOAD` heap, Windows stops placing ordinary `UPLOAD` heaps in ReBAR (“*UPLOAD_HEAP memory will not use ReBar memory because the game has allocated memory from the GPU_UPLOAD_HEAP in the past*”). **That is the single most important constraint on extending this**, and it is documented in our tree.

**Port.** The roadmap's larger win is streaming arenas written by the CPU and read by the GPU with no copy. Three candidate sites:

1. **`pieces.rs` arena.** `pieces.rs:1-21`: the arena holds the system copy of every streamed buffer and the piece is what the GPU reads. Where a piece is write-once-then-GPU-read — which `finals.rs` already identifies as `Class::Streamed` — the piece could live in a `GPU_UPLOAD` buffer instead of `DEFAULT` + copy.
2. **`mips.rs` upload memory.** Levels are detiled on the CPU “into upload memory and copied into a host texture” (`mips.rs:38-44`). With ReBAR the detile could write straight into a linear `GPU_UPLOAD` buffer the texture copies from, or the texture itself could be placed in a `GPU_UPLOAD` heap. `mips.rs:56-57` says detiling on the card “would save the CPU's second pass over them, not the buffer” — that holds **only without ReBAR**, where both the second pass and the copy disappear. Worth re-evaluating.
3. **Budget it the way they learned to.** Put the new arena under `cardmem::may_grow` exactly as `texheap.rs:18-23` does, and count it per pool so growth is visible.

**Risks.** (a) The vkd3d note: using `GPU_UPLOAD` at all changes later `UPLOAD` placement, so every other upload path must be re-checked for spills through the bus. (b) On discrete cards, data read out of ReBAR crosses PCIe — use it only for write-once-then-read data. (c) A card that advertises `GPU_UPLOAD` with a small BAR is worse than no ReBAR; `amd_rebar.rs` logs the advertisement, so extend it to log the first allocation's outcome.

**Verify.** Extend `SCRATCH_ON_CARD`'s (count, bytes) pair to the new arena; watch `hostmem`'s per-pool `Place` split.

### 3.2 AVX2 non-temporal WC loads (`vmovntdqa`) — ⚪ gap (real, cheap, measurable)

**Roadmap:** “crash-proof AVX2 `vmovntdqa` (+mfence) streaming loads for ≥256 KiB linear WC textures and ≥2 MiB pause-menu maps”.

**Ours.** No `target_feature`, no `_mm256_stream_load_si256` anywhere in `crates/`. `larp-simd` is *math* only (`larp-simd/src/lib.rs:1-15`: complex float kernels, written as plain loops the compiler vectorises). The copies out of title write-combined memory live in `shadow.rs` (`:1-28`) and `finals.rs` (`:11-13`), driven by `watch.rs` (`:1261` `kernel_write_begins`, `:1267` `kernel_wrote`).

**Why it matters.** A WC read is served a cache line at a time *and allocates in the CPU cache*, evicting the data the next copy needs. `vmovntdqa` bypasses that fill. The constraint that makes their version “crash-proof” is real: the address must be WC memory and 16-byte aligned, or the result is undefined.

**Port.**

1. New `crates/larp-gpu/src/wcread.rs` with `unsafe fn copy_wc(dst: *mut u8, src: *const u8, len: usize)`.
2. Fast path: `#[target_feature(enable = "avx2")]` inner fn selected by `is_x86_feature_detected!("avx2")`; 32-byte `_mm256_stream_load_si256` loads (that is `vmovntdqa`) into ordinary stores.
3. Alignment: WC titles are page-aligned (`xmem_alloc_wc_256_or_break` names its 256-byte alignment) and shadow copies are page-granular, so the head/tail is the only unaligned case; anything not known to be WC falls back to `ptr::copy_nonoverlapping`.
4. `_mm_sfence()` after the loop (their `+mfence`) so stores retire before the GPU is told the bytes are ready.
5. Wire into `finals.rs`'s bulk copy of a final range and `shadow.rs`'s per-submission refresh for ranges ≥ 256 KiB (their threshold; below it the setup cost dominates), and into the map/pause copy at ≥ 2 MiB.

**Risk.** Undefined behaviour if the source is not WC. Mitigate with a **witness type** (`Wc`), never a bool: `wcheap.rs:1-10` and `larp-hle`'s `xmem` already know which heaps are write-combined.

**Verify.** An `#[ignore]`d micro-benchmark copying 64 MiB from a `PAGE_WRITECOMBINE` allocation: wall time and ETW/perf cache misses. In game, the copy times the diagnostics build already reports (`copystat.rs`, `copyback.rs`).

### 3.3 Final ranges / frozen blocks (write-watch elimination) — 🟢 done, and more clearly specified

**Roadmap:** “froze 2,655 static RAM blocks (-42.6 % write-watch overhead)”, “4 KiB shadow diff”, “zero-lock `watch.rs` guards”, “native 4 KiB `MEM_WRITE_WATCH` to eliminate g64k VEH faults”, “texture-only Final Ranges via `tex_lock`/`tex_unlock`”.

**Ours — this is one of our strongest areas, and it is already the two-class design they arrived at late:**

- `watch.rs:1-14` — write watching via `GetWriteWatch` (kernel dirty bits, 4 KiB) with a **journal of each page's last write**, so overlapping host copies share one answer. That is their “4 KiB shadow diff” and “zero-lock guards”.
- Physical-page views cannot be write-watched, so `watch.rs` uses **read-only guards and a vectored handler** that notes the block and gives write access back. Their “g64k VEH faults” is them *suffering* from that; we already have the two-tier fallback.
- `finals.rs:43-51` — exactly two classes: `Class::Streamed` (a streamed resource's physical chunks, placement → release) and `Class::WcHeap` (a write-combined buffer, from a lock's end to the next lock, its release, or re-allocation). Each final range has a **unique generation**; a host copy takes it once and then neither asks the write watch nor copies it again (`finals.rs:11-13`).
- `wcheap.rs:1-10` and `streamed.rs:1-27` name the title functions these events come from (`tex_unlock` 0x144E8ABE0, `gbuf_ring_lock_write` 0x145121550, `xmem_stream_free_single_chunk_q` 0x144F8EB60, `xmem_resource_map_release_q` 0x144F8EA40), detoured through `larp-game/src/hooks.rs`.

**Their third class — `TexLock`/`TexUnlock` — is already inside our `WcHeap`:** `wcheap.rs` says every CPU write it found is inside a `tex_unlock` or `gbuf_ring_lock_write` window. Their split fixed a bug (textures frozen too long); ours is not split, which is simpler and safe. **No port.** If `watch_ask` spikes appear, that split is the first experiment, and `finals.rs:46`'s `Class` enum with `CLASSES: usize = 2` (`:54`) is where it goes.

### 3.4 Texture eviction and the card budget — 🟡 partial

**Roadmap:** “Native Texture Eviction (-1.26 GB), `evict_slots` preserving car trim”, “card_copies VRAM -196 MB”, “`BURY_LAG=36` VRAM cliff kill”, “WDDM budget thrash & free-RAM hard-paging catches”, “pool.rs heap thrash”.

**Ours.** `cardmem.rs:1-15` documents the failure mode precisely: Windows accounts a budget and **does not refuse** what exceeds it — the excess goes to system RAM, frames take seconds, then device removal (two runs on a 7.1 GB card: 11.8 and 13.6 GB in use at removal). The bound is ours to keep. `texheap.rs:18-23` asks `cardmem::may_grow` before making a heap; `mips.rs:168-174` drops kept textures when the kept set passes its limit **once a frame**, “nothing a user holds is dropped”; `residency.rs` favours near textures when `LARP_TEXTURE_RESIDENCY` is set.

**What is missing, relative to the roadmap:**

1. **The title's release as an *urgent* trigger.** We already free on release eventually (linger ends with the lists), but when `cardmem` is over target the sweep should run **immediately** on the release path, not at the next frame's sweep. That is a policy call in `texevents.rs`'s release, consulting `cardmem`.
2. **A pin set for what is on screen** — their “preserving car trim”. Linger already protects what in-flight lists name; the additional class is what this frame *shows*. `slotfree.rs` knows the in-flight slot set; passing it to the sweep as a pin list is small.
3. **Their Batch 01 bug classes are a free test list:** use-after-free / leaks, ABA slot races, `peek_all_overlapping` gaps, WC TOCTOU. Our equivalents: `sparse.rs` (tile mappings), `slotfree.rs` (slot ABA), `watch.rs` (guard-release vs. write). Add one test per class; this is exactly what only bites under load.

**Verify.** One line per minute: budget, usage, target, per-pool bytes, kept-texture bytes, evictions. `cardmem::figures` and `hostmem::second` already produce every component.

### 3.5 Onion / Garlic / UMA class mapping — 🔵 handled differently

**Roadmap:** console memory classes — Garlic (WC, non-coherent), Onion (cached, coherent), the 32-bit low heap, the 6.2 GB non-coherent streaming arena, Onion #1 at 1,735 MB; wants `OpenExistingHeapFromFileMapping` so a Windows file mapping becomes a D3D12 heap (zero-copy shared memory), and warns: *never call `UpdateTileMappings` on an `OpenExistingHeap*` heap (device removed)*.

**Ours.** Grep: **zero** `OpenExistingHeap` in the tree. That is the road not taken, not a gap — our architecture never lets the *title* own a D3D12 heap. The console's protection bits arrive as `xmem` allocation flags in the title's own calls, and `larp-hle`'s `xmem` plus `cardmem`/`hostmem`/`watch` turn them into host choices; `titleviews.rs` and `vmcalls.rs` handle the mapping side (mapping calls are timed).

**Do take the warning:** we *do* call `UpdateTileMappings` (`sparse.rs`, 4 sites). Add a debug assertion there that the heap was not opened from a file mapping. Cheap insurance if anyone ever adds that path.

### 3.6 Heap classes / D3D12MA — 🟢 done

**Ours.** `texheap.rs:1-23` cuts textures from heaps that stay, using **D3D12 Memory Allocator** (`d3d12ma/`, built by `build.rs`), with two pools of our own and one-size blocks. The motive is worth keeping: a capture had **171,774 placed textures in 150 s at 0.31 ms each on the render thread — 72 % of long-frame time**. The roadmap's “native heap classes” and “pool.rs heap thrash” fixes are the same insight reached independently. Nothing to port; the guardrail they add (budget the heaps) is `texheap.rs:18-23`.

### 3.7 GPU compute detiling on the compute queue — 🟣 optional experiment

**Roadmap:** “async `CS_Detile` to the COMPUTE queue”, “dual-queue GPU compute detiler (`sr_tex` max 111.7 → 18.2 ms)”, “2 MB parallel texture detile”.

**Ours.** `mips.rs:56-57` decides **not** to detile on the card: “The bytes are detiled on the CPU: detiling on the card would save the CPU's second pass over them, not the buffer.” That was reasoned without ReBAR and without a compute-queue path. Their 6× cut in worst-case `sr_tex` is real for *their* 4 MiB+ tiled layouts.

**Decision:** keep CPU detile as default; build the experiment only if §9's measurement shows detile is a top-3 render-thread cost. If so: add a tile-copy compute shader to `shaders/`, run it on a compute queue from `queues.rs`, fence it against the upload list, keep the CPU path as fallback, and measure end to end (the bus traffic does not change; only the CPU's time does).

---

## 4. Section 3 — Hardware ray tracing & BVH

### 4.1 `XboxBvhBuilder.dll` answered with native DXR — 🟢 done, differently

**Roadmap:** “100 % Deleted `XboxBvhBuilder.dll` (pure-Rust prebuild + native HLSL)”, `REHYDRATE_LEAVES_HLSL`, “94–99 % `inst_match_pct`, `blas_bad=0`, `tlas_bad=0”.

**Ours.** We keep the DLL *interface* and answer it with host DXR (`rt.rs:1-40`): `prebuild` returns the **host's** sizes for the same inputs, so the title's arena, budget and caps count host bytes; `build` translates each call into a host bottom level (vertex and index buffers through their host copies, formats 53 and 16 decoded) or top level (every prebuilt BLAS title address replaced by its host structure's); `rehydrate` is a full build; `copy` is a clone or a compaction. **The title's structure memory is the layer's buffers** — every block it asks for (`xmem_alloc_wc_256_or_break`) is a host buffer whose card address the title is given, so a build's destination is used in place and an update is in place.

That design is *why* the DLL cannot be deleted: the title's allocator hands out ranges of our block, so the address it computes is the address we must fill. The roadmap deletes the DLL because their engine calls it from their code; we answer it.

**Port — one item:** make their `inst_match_pct` a first-class telemetry line. `Refusal` (`rt.rs:808-824`) already enumerates *why* a structure gets no host structure (`VertexFormat`, `IndexFormat`, `Alignment`, `NoCopy`, `Procedural`, `Layout`, `Unreadable`, `Header`) with a fixed index each (`Refusal::ALL`, `:827`). Print: instances matched / total, BLAS built / refused by reason, TLAS mask-0 count. That is their headline metric for free.

**`REHYDRATE_LEAVES_HLSL`** exists because their console builder emitted *dehydrated* leaves DXR cannot consume. Our build reads the geometry descriptions, so there are no dehydrated bytes to leave-hydrate: ⚪ not applicable.

### 4.2 Bindless VB/IB triangle fetch in ray tracing — 🔵 not applicable

**Roadmap:** `GRIPPED_DXR_BINDLESS_VB_IB=1`, “direct bindless VB/IB triangle fetch”, “99.9 % RT binds”, “0 skips”.

**Ours.** That flag exists because *their* shaders fetch vertices through descriptors they had to make bindless. Our RT path is DXR built structures plus the title's `RayQuery`-style traversal; vertex data reaches the structure at **build** time from the shadow copies (`rt.rs:2355`, `:2691`, `:3128` all go through `shadow::find`). The equivalent surface is `emit/mod.rs:48-57`: the title's mesh and vertex programs fetch vertices themselves with `tbuffer_load_format_*`, translated into reads of a root SRV the host binds at the title's address.

**Check anyway:** any translated shader doing procedural primitive intersection must read through `pieces.rs` addresses (a piece of our buffer), not stale arena memory. Grep `larp-shader` for procedural intersection emission and confirm the address comes from the piece path.

### 4.3 BLAS/TLAS dedup by content (BLAKE3) — 🟡 implemented, unproven on a frame

**Roadmap:** “`blake3` BLAS/TLAS dedup, safe AS ping-pong retention”.

**Ours.** `rt.rs:1094` — `buffers.dedup_by_key(|r| r.as_raw() as usize)`: pointer identity only. Two BLAS built from different address ranges holding identical geometry — which a streamed world produces constantly — are built twice and take twice the memory.

**Port.**

1. Key a BLAS by: geometry descriptions (vertex format, stride, offsets, counts), the **content hash** of the vertex and index ranges, and the build flags. Reuse the content-addressed machinery we already have (`shader_cache.rs:9-10` goes through `larp-pipeline`'s content-addressed cache and already has BLAKE3 in the dependency graph — no new crate).
2. On a hit, **alias** the existing host structure: the new title address maps to the same `Arc`'d structure. TLAS translation already replaces title addresses with host structures, so instances naming that address work unchanged.
3. On a miss, build and register. Count (hits, misses, bytes saved) — the third number decides whether it was worth it.

**Risks.** (a) Refcounting: a structure reachable from two BLAS must be released only when both ends (`xmem_free_bvh`, `freed`) have let go — `rt.rs`'s block/arena ownership already tracks this, verify it covers aliases. (b) Hashing megabytes per build costs CPU; better than hashing at build time is hashing **incrementally at placement**, where `finals.rs` already sees the loader's write window. Below a threshold (say 4 MiB) hashing at build is fine.

**Verify.** Extend `rt.rs`'s build counters with hits/misses, and compare structure bytes via `hostmem`'s RT pool.

**Done.** `crates/larp-gpu/src/rtkey.rs` keys a build by its flags, the host's geometry descriptions, the structure's size, and every range the job placed (hashed once each, at most 8 MiB a structure). `rt.rs` `alias`/`find_alias`/`alias_held`/`held_released`: a hit makes the title's address name the live structure and records no build; a miss registers the key. Two narrowings keep what is read identical: a structure built **in place** is never keyed (its input includes the bytes there, which the key would read half old), and a top level's buffers are kept for as long as a list stands over it (`keep_holder`, `HostList::rt_tops`). The report line carries hits, the top-level share, the MB a frame that would otherwise have been built twice, and the MB read into keys.

### 4.4 `ALLOW_UPDATE` / `PERFORM_UPDATE` / `ALLOW_COMPACTION` — 🟢 done, 🟡 one safety check

**Roadmap:** “~250k TLAS instances (98–99 % match, `ALLOW_UPDATE` + `PERFORM_UPDATE` + `ALLOW_COMPACTION`)”, “safe AS ping-pong retention”.

**Ours.** `rt.rs:886` “Built with `ALLOW_UPDATE`”; `:895` “`ALLOW_COMPACTION`. A clone keeps the flag; a compacted structure is not …”; `:2521` “an update's output needs its input's…”; `:2992-2994` the flag constants. Updates are in place because the title's structure memory is our buffer.

**Check:** an in-place update while a list in flight still traverses the old structure is a *torn* acceleration structure — the symptom is visual garbage on fast camera turns, never a crash. `rt.rs:38-40` says a freed block's buffer is released “once the submissions in flight have run”; make the same explicit for **update**, and add a test that updates a TLAS while a list is in flight.

### 4.5 Per-category BVH radii and RT quality presets — ⚪ gap, and mostly **not for us**

**Roadmap:** “per-category BVH radii (Static, Dynamic, Vehicle, HDVehicle, Tree, TreeAnim, Grass, GrassDensity) + `RTGIQuality`, `RTAOQuality`, `RTX_RTReflection_Quality`, `ComputeRaytracedLocalShadows`”, plus “BVH radii presets”.

**Ours.** We do not own a builder with radii: the title hands geometry descriptions to `XboxBvhBuilder`, and a “radius” would be an inflation we apply to vertex data before building — which changes what rays hit and is a visual-authoring decision, not a port. **Do not port the radii.**

The lever we *do* have is the settings block, and the RT fields are already exposed: `rt_directional_shadows` (0x588), `rt_local_shadows` (0x58c), `rt_lod_light_shadows` (0x590), `rt_dynamic_shadows` (0x591), `bvh_quality` (0x4f8) — `larp-game/src/settings.rs`, `Page::Untested`.

**Port:** promote them one at a time. Set the field through the settings layer, capture, diff the RT draws and the structure sizes; when a field's effect is understood, move it from `Page::Untested` to `Page::Picture` (`settings.rs:192-200` defines the two pages). That is the roadmap's “label the offsets” task, done for the RT subset first.

### 4.6 Skinned BLAS, ghosting, temporal reprojection — 🟡 watch-list

**Roadmap:** “skinned BLAS → TLAS → trace barrier & pose parity checks”, “DXR ghosting root cause in `rt_lift.rs`/`lower.rs`”.

**Ours.** `shadow.rs` carries the BVH skinning notes and `skinstat.rs` (diagnostics) counts skinning. The “pose parity” failure is possible for us: a vertex buffer that shaders write goes back to title memory **after** the submission (`shadow.rs:8-11`, `Shadow::gpu_writes`), and a BLAS built from that buffer reads the *copy*. Check the ordering — the build must read the copy **after** the write-back relay has run for the skinning dispatch. Locate the skinning dispatch's submission and the build that follows it, and assert in a diagnostics build that the write-back completed between them.

### 4.7 RT pool, UAV barriers, `R16_UINT`/NaN — 🟢 mostly

**Roadmap:** “Batch 02/03 UAV barrier + `R16_UINT`/NaN + RT pool fixes”, “batched concurrent TLAS building”, “~186 MB RT pool”.

**Ours.** Structure memory is in our buffers, with `sparse.rs` giving buffers “whose card memory follows their use” — exactly RT structure memory and the positions pool; UAV barriers are in `barriers.rs`. **Check `R16_UINT`:** `emit/mod.rs:63-67` says typed-format loads from heap descriptors are read through *raw* views; a 16-bit integer typed view must not be widened silently. Grep `larp-shader` for 16-bit integer view emission and confirm.

---

## 5. Section 4 — Shader & pipeline compiler

### 5.1 Wave32 / Wave64 translation — 🟢 done

**Roadmap:** “Full Wave32 folding”, “Wave64 `waveGetLaneIndex` flicker fix”, “Wave64 executes as two Wave32 halves with half-skip when a 32-lane exec mask is zero”.

**Ours.** `larp-shader/src/emit/mod.rs:3-5`: “Compute shaders keep the console's thread-group size; one that depends on the lane layout (cross-lane operations) declares the console's wave size (`WaveSize`), so the host device must support it.” That is the right rule: declare `WaveSize` only where semantics depend on it. 179 wave-size sites across 24 files (`emit/lower.rs` 38, `emit/sites.rs` 32, `ir.rs` 21, `emit/mod.rs` 19).

Their flicker was `waveGetLaneIndex` under Wave64. For us the analogue is a lane-index intrinsic emitted into a shader that does **not** declare `WaveSize` (`emit/lower.rs:6236` notes the mesh-shader case: “no wave size for mesh shaders in SM 6.6”). **Action:** a diagnostics check that flags exactly that combination.

### 5.2 Root-signature leaks after DCE — 🟡 audit

**Roadmap:** “post-DCE root/user_data compaction”, “eliminated the last 3 root-sig leaks”, “removed the bindless RT sentinel root constant”, “dropped dead `SLOT_STRIDES` loads”.

**Ours.** `emit/mod.rs:7-47` defines what is bound: user data at `b0, space 0`; view tables through `t<SLOT_TABLES>` in `ROOT_CBV_SPACE`; immediate samplers as static samplers; root CBV/SRV as root descriptors. `HostShader` carries `root_cbvs`, `root_srvs`, `samplers`, `static_samplers`, `user_data_dwords`.

**Port (diagnostics only).** After translation, compute the root parameters the emitted code actually reads; any declared-but-unread parameter is a warning with the program hash. And check `user_data_dwords` is the minimum covering size — a program that declares more than it reads makes every draw copy more constants. `rootsize.rs` already tracks sizes for root *views*; extend the same bookkeeping to root constants.

### 5.3 Offline DXIL translation cache — 🟢 done, and stronger

**Roadmap:** “compact 296 MB disk pipeline library”, “3,483 precompiled host PSOs loaded immediately across 8 background workers; typically <20 new PSOs compile on a warm boot”.

**Ours.** `shader_cache.rs:1-10`: translated shaders kept on disk, **keyed by the container's content, by the translator that translated it (BLAKE3 of its sources and settings), and by the rules by hash** that apply — so a changed translator never serves an old translation, an unchanged one keeps its translations through a rebuild, and an edited rule retranslates only the programs it applies to. Entries go through `larp-pipeline`'s content-addressed cache, written atomically; an unreadable entry is retranslated.

Content addressing means no compaction and no corruption window. **Nothing to port.**

### 5.4 16-bit half (FP16) math — ⚪ gap, and deliberately not closed

**Roadmap:** “enable native 16-bit half”, “native 16-bit half FMA”, “FP16 auto-vectorization”.

**Ours.** Halfs exist only where the console format requires them (`larp-shader/src/native.rs`, `emit/lower.rs`, `io.rs`). Enabling FP16 arithmetic the console did **not** use changes results: a 10-bit mantissa and a narrow exponent range drift on large coordinates and can produce NaN/Inf where the console had none.

**Recommendation: do not port wholesale.** If it is ever wanted, it must be per-program, opt-in through a rule table (like `shader_replace.rs`), chosen only for verified low-dynamic-range programs, each justified by a frame diff. High effort, and the payoff is on hardware we cannot test here.

### 5.5 PSO cache: `ID3D12ShaderCacheSession` — 🟡 implemented, unproven on a frame

**Roadmap:** “3,483 PSOs from a 314–318 MB library; restore `.d3d12WarmupCacheWindows` + `.d3d12PipelineCacheWindows`”.

**Ours.** `pipeline/blobs.rs:1-14` replaced a whole-library save with **per-pipeline** `GetCachedBlob` entries: named by a hash of the whole host description (kind, root signature, translated shader code, graphics state), written once when made, handed back as `D3D12_CACHED_PIPELINE_STATE` (`pipeline/host.rs:1120-1131`). The comment records why the library was abandoned: **5.35 GB per save, 79 s under Proton, and a run that ended before a save finished lost everything** — two runs compiled the same 2,500 pipelines back to back. **Do not go back to a library.**

**The port is a session, not a library.** `ID3D12ShaderCacheSession` (Agility SDK 1.600+) is driver-level cache storage in front of PSO creation, keyed by the driver, with a `D3D12_SHADER_CACHE_SESSION_DESC` (`Mode = D3D12_SHADER_CACHE_MODE_DISK`, a `Version` we bump, a GUID identifying us, and in-memory/file sizes whose defaults are 128 MB / 128 KB / 128 MB). Entries are stored and found individually, so the “run ended mid-save” failure cannot happen.

**Sketch.** After the device exists and before the first PSO: create the session and `SetShaderCacheSession` on the device; version the session GUID with the translator's BLAKE3 (the same input `shader_cache.rs` uses) so a translator change starts a fresh session; keep `blobs.rs` unchanged (it stays the exact, fast first-choice hit and the session catches what blobs do not store). Behind `LARP_PSO_SESSION` (default on).

**Done.** `crates/larp-gpu/src/pso_session.rs`, as sketched: the session is set through the raw vtable (slot 133; the `windows` bindings do not expose it), and its identifier carries the translator key's first eight bytes.

**Verify.** Cold-boot → first gameplay frame time, and a count of `CreateGraphicsPipelineState` calls that took more than 1 ms. Their “<20 new PSOs on a warm boot” is the metric.

### 5.6 Pipeline wait budgets (“smooth” compile) — 🟢 done

**Ours.** `pipeline/make.rs:361-403`: `WAIT_BUDGET` 500 ms per title frame over all threads; three modes — default, complete, **smooth** (`SMOOTH_WAIT_BUDGET` 15 ms, overridable by `LARP_PIPELINE_WAIT_MS`), where a draw whose pipeline is not ready is **dropped for that frame**; `budgeted_in_play` limits that to draws that are not holding, not lasting, not cull. `prewarm` at `make.rs:1149`; `created.rs:212 note_quad` and `:225 note_used` record what was used.

Their contributor's “PSO prewarm” and our “degrade gracefully” solve the same hitch differently; ours is safer. **One thing to confirm:** whether `note_used`/`note_quad` feed a saved warm-up list a later boot compiles eagerly. If they do, that is their prewarm. If not, it is a small first-boot-only win. 🟡

---

## 6. Section 5 — GPU queues, sync & presentation

### 6.1 Native `ID3D12Fence`, cross-queue waits — 🟢 done

**Roadmap:** “eliminated 26–67 cross-queue GPU fence waits/frame”, “0.0 ms stall”.

**Ours.** `fence.rs`, `queue.rs`, `queues.rs`; pacing in `frame.rs` and `framewaits.rs`; waiting for a frame slot via `GetFrameLatencyWaitableObject` (`host.rs:15257-15269`, `LARP_WAITABLE`). Their number is *how many waits disappear when there is no parallel queue*. We have real queues and a copies queue (`Pool::Copies`), so the actionable item is to **count cross-queue waits per frame** in a diagnostics build: anything above a handful is a scheduling bug, not a cost.

### 6.2 Frame pacing and `Present` — 🟢 done

**Ours.** `SetMaximumFrameLatency(1)` by default (`host.rs:15235-15256`) — “the lowest latency the flip model gives on any card, without a driver feature”; `DXGI_PRESENT_ALLOW_TEARING` when the factory reports tearing support (`host.rs:14225-14288`); a waitable object so the *tick* waits for a frame slot; `LARP_DISPLAY_MODE` applied by `PostMessageW` to the window thread so the Win32 message loop is never deadlocked (`host.rs:15286-15289`).

**Take from the roadmap:** their “offloaded `card_before` (send 1.4 → 0.2 ms)” is a per-frame CPU cost. Measure the time from the title's last `Close` to `ExecuteCommandLists`/`Present`; `submitzones.rs` and `cardzones.rs` likely already zone it.

### 6.3 NVIDIA Reflex / PCL latency markers — ⚪ gap (we deleted it)

**Roadmap:** “wire engine-aligned simulation (`0x22264d0`), input (`0x2211b40`) and render (`0x28ef700`) PCL markers”, `sl.pcl`, `sl.reflex`.

**Ours.** Grep: **0** matches for `Reflex` in `crates/`. The branch's diff against the base **deletes** `crates/larp-gpu/src/reflex.rs` (-502 lines), plus `apps/larp/src/nvprofile.rs` (-253), `slfg.rs` (-854), `slfg/abi.rs` (-803) and `nvapi.rs` (-253). What remains is AMD Anti-Lag 2 (`antilag.rs`, 565 lines), whose header is honest about what it is: “once a title frame, before the title reads the frame's input, the driver inserts its delay. Latency only: no frame is made faster.”

**Why a small re-add is worth it:**

- Reflex's **low-latency mode** is NVIDIA-only (`nvapi64.dll`, `NvAPI_D3D_SetSleepMode`, `NvAPI_D3D_SetLatencyMarker`, `NvAPI_D3D_Sleep`).
- **PC Latency Stats (PCL)** works on **every** vendor: the app posts markers to an event that NVIDIA's latency tools read. On AMD it is the only way to get a *measured* end-to-end latency number.
- Marker order: `PC_LATENCY_PING` → `SIMULATION_START` → `RENDERSUBMIT_START` → `RENDERSUBMIT_END` → `PRESENT_START` → `PRESENT_END`, plus `INPUT_SAMPLE`, `TRIGGER_FLASH`, `LATE_WARP_SUBMIT_END`. Their three engine addresses are exactly `SIMULATION_START`, `INPUT_SAMPLE` and the render markers.

**Port.**

1. `crates/larp-gpu/src/pcl.rs` (~200 lines): `GetModuleHandleW("NvApi64.dll")` plus `nvapi_QueryInterface` by signature id. No new shipped dependency — the driver provides the DLL when an NVIDIA card is present. Off unless enabled by a setting or `LARP_PCL=1`.
2. **Where our marks go** (this is the real work, and it uses hooks we already have):
   - `INPUT_SAMPLE` — the title's input poll, owned by `larp-hle`'s `gameinput` modules; a hook site in `larp-game/src/hooks.rs`.
   - `SIMULATION_START` — `antilag.rs:333` `before_tick()` already stands exactly there (“before the title reads the frame's input”), so one call site fires the PCL mark and the one-frame delay.
   - `RENDERSUBMIT_START`/`_END` — around `ExecuteCommandLists` and `Present` (`host.rs:15162` `presented(…)`).
   - `PRESENT_START`/`PRESENT_END` — inside the present; `queue.rs:1156` `after_present()` is the end.
3. **Low-latency mode (NVIDIA only):** `NvAPI_D3D_SetSleepMode` with `LowLatencyMode = ON`, `MinimumIntervalUs = 0`, and `NvAPI_D3D_Sleep` right before submit — the same place Anti-Lag runs. Reflex and Anti-Lag both limit CPU lead-ahead, so run one by vendor, in one function that is easy to audit.
4. **PCL ping:** post `PC_LATENCY_PING` at random 100–300 ms intervals; without it the tools cannot compute latency.

**Risks.** (a) A misplaced marker makes the *reported* latency wrong, not the game — verify against NVIDIA's overlay on a capped-framerate scene and check that latency falls when the cap falls. (b) `nvapi64.dll` may be absent: load lazily, fail silent. (c) Never call markers from more than one thread per frame.

**Before writing code:** confirm *why* `reflex.rs`, `slfg.rs`, `nvapi.rs` and `nvprofile.rs` were removed (the commit message is the authority). If they went with Streamline/frame-gen, then re-adding **only** `pcl.rs` — no Streamline, no DLSS-G hooks — is clean: it touches none of the deleted surface.

### 6.4 VRR, 120 Hz+, ultrawide 21:9 / 32:9 — 🟡 partial (the ultrawide half is the gap)

**Roadmap:** “DXGI VRR, 120 Hz+, ultrawide (21:9/32:9), HDR10, optional DLSS FG / AMD FSR3-4”.

**Ours.**

- **VRR:** `DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING` (`host.rs:14235`) and `DXGI_PRESENT_ALLOW_TEARING` (`:14288`) — the prerequisite. `sync_interval` is a setting (`settings.rs:646-655`, `When::Reset`). Confirm `SyncInterval = 0` is reachable from the settings path.
- **Arbitrary output size:** `output_mode.rs` — “The output mode and the sizes of the display planes composited into it are independent. In particular a 1080p scene can carry a 4K UI plane.” `set_present_size` at launch; `for_planes` resolves scene vs overlay sizes; `LARP_DISPLAY_MODE` / `LARP_DISPLAY_REFRESH` exist.
- **Ultrawide — the actual gap.** `planes.rs:1-15`: each plane covers the whole screen and is “drawn over all of it, stretched if it is of another size”. On a 21:9 or 32:9 output the title's 16:9 planes are **stretched**, which is faithful to the console layout but not what PC users expect.

**Port.** One layer setting, `aspect`: `stretch` (today), `letterbox` (scene drawn into a centred rect, back buffer cleared) or `extend` (the scene plane takes the window size, which `output_mode::for_planes` already allows per-size). Applied in `planes.rs`'s draw of each plane into the back buffer; ~150 lines including tests. `output_mode.rs`'s existing tests assert that menus, gameplay and HUD toggles never resize an explicit output — keep them, extend them.

**120 Hz+:** nothing caps the refresh; with tearing on the frame rate is uncapped, with interval 1 it follows the display. The title's own frame-rate fields (`desired_fps` 0x49c, the cap field) are already exposed, on `Page::Untested`.

### 6.5 HDR10 — 🟢 opt-in, 🟡 not reachable from settings

**Roadmap:** `HDR_PROVIDER @ 0x05f41020`, “currently stubbed OFF (2)”, wants `try_enable_hdr → 2`.

**Ours — further along than the roadmap.** `hdr.rs:1-6`: HDR10 presentation (`LARP_HDR=1`) queries the display's HDR luminance through `IDXGIOutput6::GetDesc1` and configures the swap chain colour space `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020` with `DXGI_FORMAT_R10G10B10A2_UNORM`. `larp-hle/src/modules/display.rs:60-74` answers the title's `try_enable_hdr` from `hdr::display_info()`, logging HDR10 or SDR.

**Gap:** it is env-only, and the settings file deliberately leaves HDR fields out (`settings.rs:266-270`: “the HDR fields (the layer's swap chain is not an HDR one)”) — a comment that is now **stale**, since it is one. **Port:** an `hdr` setting (`off | auto | on`) routed into the same path `LARP_HDR` uses, with `LARP_HDR_MAX_NITS` and `LARP_HDR_PAPER_WHITE` already present; update that comment. ~80 lines.

---

## 7. Section 6 — OS, storage, audio, input & loader

### 7.1 Thread affinity / SMT unlock — 🟢 done, and more general

**Roadmap:** “unlocked Xbox 7-core affinity masks for full 16T 9800X3D SMT scheduling (`UNLOCK_AFFINITY=2`, `WIDE=8`, `LAND=4`)”, “intercept `SetThreadGroupAffinity` in `kernel.rs` for hybrid Intel P+E / dual-CCD AMD CPUs”.

**Ours.** `larp-hle/src/modules/placement.rs:1-52` is a complete treatment:

- The console is “eight cores of one kind with two hardware threads each, seven of them the title's, which are the fourteen processors its masks count”; the title places threads by those numbers with `SetThreadGroupAffinity`, which is “its only placement call (the five recording threads share 8 to 12)”.
- `LARP_CORES` modes: `fast` (default, binds the title's threads to the host's **better cores**), `title` (each console processor becomes a host core), `free` (bind nothing).
- `better()` (`:175-198`) takes the fastest core class, then the cores under the **largest L3** — which handles both Alder-Lake-style P+E and **3D V-Cache** (the roadmap's 9800X3D) without special-casing either.
- Threads are created suspended and bound (the title's `CreateThread` is replaced), and a `SetThreadAffinityMask` from a title image is **not** passed on (`:34-38`) — the roadmap's `UNLOCK_AFFINITY=2`, here as the default.

**Port:** nothing for affinity. On priorities we are also covered: audio runs `THREAD_PRIORITY_TIME_CRITICAL` with a settable mixer priority (`audio.rs:495-503`, `:1048-1050`) and pipeline workers have an env-tunable priority (`make.rs:1994-2033`). One candidate: `dstorage.rs`'s BCPack workers run at default; bumping them while a decompression is outstanding might shave a streaming hitch. **Measure first** (§9).

### 7.2 Raw mouse (`WM_INPUT`) — 🟢 done

**Roadmap:** “add `WM_INPUT` raw mouse capture + 1:1 camera yaw/pitch hook in `gameinput.rs`”.

**Ours.** `larp-hle/src/modules/gameinput/mouse.rs` and `gameinput/mnk.rs` implement raw `WM_INPUT` mouse look mapped to the right analog stick, with `LARP_MOUSE_CAMERA`, `LARP_MOUSE_SENS`, `LARP_MOUSE_CAMERA_SENS`, `LARP_MOUSE_INVERT_Y`, `LARP_MAP_MOUSE`, `LARP_WHEEL_SCROLL_INVERT` (`docs/environment-variables.md`).

**Their “accumulator hook”** goes one step further: it bypasses the stick's dead zone and response curve entirely. Ours maps to the stick, so a game-side curve can survive into the camera. If a test shows non-linear feel, the fix is a hook where the title reads the right-stick value, replaced by an accumulated raw delta (`hooks.rs` entry plus a field in `mnk.rs`). **Measure before building** — it is a feel change, and some users prefer the curve.

### 7.3 DirectStorage / IoRing — ⚪ gap (the biggest storage item)

**Roadmap:** “hardened DirectStorage IoRing safety”, “split-lane Win11 IoRing v3 **QD=72**”, “16-worker DirectStorage”, “immediate `poke_texture_thread` wake-on-remap”, “DirectStorage write wake”.

**Ours.** `larp-hle/src/modules/dstorage.rs` (1,289 lines) reimplements the console's `XCRDAPI.dll` factory: “Submitted requests of every queue run on one pool of workers, as the console's hardware runs them: in parallel, started in queue order, queues served by weighted round robin over their priorities (about 10× per level, counted in bytes), with at most the staging buffer's worth of compressed source in flight.” Requests inflate zlib and/or unpack BCPack (`larp_formats::bcpack`); completion stays **in order** — a status entry is written once every earlier request on its queue has finished, with the first failure since the previous entry. A decoded-result store (`store.rs`: `data.bin`/`index.bin`, CRC-32, 256 MiB queue) serves repeated BCPack requests. Knobs: `LARP_DSTORAGE_WORKERS` (1–64, `:451-453`), `LARP_DSTORAGE_STAGING_MB`; diagnostics in `stats.rs`.

**Grep confirms: no `DStorageGetFactory`, no `IoRing`, no `GDeflate` anywhere in the tree.** Genuine gap, and the largest storage opportunity.

Two independent wins are on offer:

1. **Submission.** Today every request is a synchronous read on a worker thread. A real `IDStorageQueue` uses Windows 11's `IoRing` — a shared-memory submission/completion queue pair (`CreateIoRing`, `SubmitIoRing`, `PopIoRingCompletion`) — so a read is a ring entry plus a doorbell: no syscall per request, no thread wake. Their queue depth of 72 is the shape of the win; we cap in-flight *bytes*, not depth.
2. **GPU decompression.** DirectStorage 1.1+ decompresses **GDeflate** on the GPU with vendor metacommands, landing bytes in VRAM with no CPU pass. GDeflate is a bit-swizzled DEFLATE exposing 32-way parallelism (open spec: IETF `draft-uralsky-gdeflate-00`).

**But our data is BCPack + zlib, not GDeflate.** So:

| Sub-item | Applies | Plan |
|---|---|---|
| IoRing-backed queue | **Yes** | New `dstorage/queue.rs`: `DStorageGetFactory` from `dstorage.dll`, one `CreateQueue` per title queue with 64–72 entries, `EnqueueRequest` for uncompressed reads into plain buffer ranges, then `Submit`. Requests needing BCPack/zlib decode still go to the worker pool for *decode*; the **read** comes from the queue. |
| GDeflate GPU decompression | No | ⚪ The title's data is not GDeflate. **Do not** transcode assets: that changes bytes the title reads, with no proven gain. |
| Split lanes | Yes | One ring per priority lane; the existing weighted round robin decides which lane a request joins. |
| Wake-on-remap | Yes | `mips.rs:59-68` explains the ordering rule a storage layer must not break (a change is complete and its copies queued **before** the title's poll can see its read done). If a straggered poll costs a frame, wake the texture thread explicitly at the remap sites `pager.rs`/`mips.rs` own. |

**Non-negotiable invariant** (their “Batch 03 IoRing safety”): a status entry must never be written before the bytes are in memory **and** the CPU-write bookkeeping has run — `watch::kernel_write_begins` / `watch::kernel_wrote` (`watch.rs:1261-1269`). With IoRing the completion arrives on a different thread, so the handler must call `kernel_wrote` *before* it writes the status entry. Miss that and the copy is silently stale: a texture that never sharpens, or a shadow one frame behind.

**Risk.** `dstorage.dll`/`dstoragecore.dll` ship with the app or from the OS and are absent on older Windows. `LoadLibrary("dstorage.dll")`; if absent, fall back to today's worker reads with **no behavioural change**. Keep the existing path intact so an env flag can bisect any regression.

**Verify.** `stats.rs` already counts requests and times; add per-phase times (submit, wait, decode) and in-flight depth. The metric that matters is **p99**, not mean: hitches come from the tail.

### 7.4 Audio: XMA, Opus, convolution DSP — 🟡 partial, and the biggest *fidelity* gap

**Roadmap:** “finish stereo & 512-sample convolution in `dsp.rs`”, “XMA audio thread priority”, “`AcpHal.dll` 350 XMA contexts, `chad.dll` convolution, `xapu.dll` Opus”.

**Ours.** `larp-hle/src/modules/dsp.rs` (624 lines) reimplements `chad.dll`. Read its constants: `BLOCK_SIZE = 1024`, `FFT_SIZE = 2048`, `HALF_BINS = 1024`, `FFT_LOG2 = 11`, `IFFT_SCALE = 2.0 / 2048`, and the doc line: “**Mono** 1024-sample convolution streams are computed on the CPU using partitioned frequency-domain convolution with a 2048-point radix-2 FFT. **Unsupported stream kinds, channel counts, or block sizes output silence.**”

The missing piece is exactly what the roadmap names — **stereo** and **512-sample** blocks — and Microsoft's own XDSP documentation confirms both are core console capabilities: “For convolution, the supported block sizes are 512 and 1024 frames. Performance will be better with a block size of 1024 frames” and “Convolution is supported in mono, stereo, and stereo de-interleaved modes, with mono and stereo impulse responses.” A title submitting a 512-sample or stereo stream gets **silence** from us today.

**Port.**

1. **512-sample blocks.** A partition size of 512 with a 1024-point FFT (`FFT_LOG2 = 10`, `HALF_BINS = 512`). Make the constants a `Partition` selected by the stream's block size (already validated at activation); same overlap-save structure, half the latency.
2. **Stereo.** Two channels: two independent mono convolutions (simple, 2× cost), or — better — one complex FFT carrying two real signals, separated by Hermitian symmetry (about 1.5× for 2× the channels). Correctness first: their stereo reverb was *silent*, so this is a bug fix before it is an optimisation.
3. **Stereo impulse responses.** A stereo IR makes the convolution a 2×2 matrix (L = IR_LL \* in_L + IR_RL \* in_R, …). Detect it from the activation's IR descriptor; `IR_SENTINEL = 0xFFFF_ACE1` already distinguishes IR layouts — extend it.
4. **Keep the silence fallback** for genuinely unsupported kinds (enveloping, above stereo, block sizes outside {512, 1024}) and **log it once per kind**, so a silent reverb is never a mystery again.

**Cross-check `larp-simd`.** The butterflies live in `larp-simd/src/float.rs` (`butterflies`, `complex_mac`, `complex_mac_fma`, `scale`), each tested bit-for-bit against a scalar reference. Doubling the channels doubles FFT work — that is `larp-simd`'s reason to exist. If profiling justifies it, add an AVX2 path chosen by `is_x86_feature_detected!`, keeping the scalar version and its test as the oracle.

**Risk.** Wrong IR packing produces *loud* wrong audio, not silence. Test with impulses: feed a delta, capture the output, compare against the IR. The module is pure CPU maths, so all of this is unit-testable without the title running.

### 7.5 Settings: “82-field PC settings” — 🟢 done, and larger

**Roadmap:** “expose all 82 Settings fields + arbitrary PC/ultrawide res + HDR10 via config”, “only 8 are currently touched”; their next step is “human names for all 70+ untapped offsets … reading the 15 setter functions or dumping the live Settings struct while toggling Console Quality/Performance mode”.

**Ours.** `larp-game/src/settings.rs` holds **110** rows: **29** on `Page::Picture` (fields whose effect was read in the title's code, e.g. `language`, `resolution`, `sync_interval`) and **81** on `Page::Untested` (fields the title reads whose effect on this host is not known).

The difference from the roadmap is **honesty**: theirs are “exposed”, ours are split by whether we know what they do. That matters — a quality field on `Untested` gets `UNTESTED_QUALITY_DEFAULT = 2.0` (high) instead of the title's preset value, which was leaving “faces, hair and clothing at low detail” (`settings.rs:228-231`).

**Port:** their labelling research, done the same way we can do it — for each `Untested` key, find its reader (we have the front end, `larp_game::hooks`, and a diagnostics build that logs field reads), then move it to `Page::Picture` under the name of what it actually does. Prioritise by user-visible effect:

| Field | Offset | Why first |
|---|---|---|
| `bvh_quality` | 0x4f8 | The RT structure-size lever (§4.5). |
| `rt_directional_shadows`, `rt_local_shadows`, `rt_lod_light_shadows`, `rt_dynamic_shadows` | 0x588, 0x58c, 0x590, 0x591 | The four RT shadow switches: biggest visual/cost knobs. |
| `texture_streaming_quality`, `max_tex_upgrades_per_frame` | 0x564, 0x560 | The streaming budget, which §3.4's eviction policy interacts with. |
| `lod_scale`, `grass_lod`, `vehicle_lod_bias` | 0x524, 0x518, 0x5d4 | CPU-heavy LOD work: a 1 %-low lever. |
| `volumetrics_quality`, `volumetrics_lighting_quality` | 0x4d8, 0x5e8 | Classic biggest-cost preset item. |
| `transfer_queues_enabled`, `async_compute_enabled` | 0x5c4, 0x4e0 | Queue usage; interacts with §6.1 and §7.3. |

Note that `desired_fps` (0x49c) and `graphics_quality_preset` (0x4a4) are described in-tree as having **no reader found** — do not present them as working.

### 7.6 Loader / PE / lifecycle — 🟢 done

**Ours.** `larp-loader/src/detour.rs` (368 lines): a jump to a relay inside 32-bit reach, an inline `jmp [rip+0]` to the hook, and the displaced instructions copied into a trampoline so the original stays callable. The caller names the displaced bytes, and they are **compared with the image before anything is written** — another build is refused rather than broken (`detour.rs:19-26`). That is their “release LTO + read-only trampolines”, with a stronger safety property: we verify before we patch. Alongside it: `callhook.rs` (IAT hooks with `VirtualProtect` + `FlushInstructionCache`), `console_insn.rs` (kernel instruction traps), `tls.rs`, `windows.rs`.

**Port:** any new hook from this plan (PCL marks, eviction trigger, input accumulator) goes into `larp-game/src/hooks.rs`'s declarative table (`Function { rva, entry, rip_relative }`, 2,087 lines) with its `entry` bytes from the exact build. A hook for a different build is refused — which is why the roadmap needs a whole live step to “verify 0 D3D12 errors” and we mostly do not.

---

## 8. Cross-cutting items from the roadmap's appendix

| Roadmap item | Ours | Action |
|---|---|---|
| `0x887A0006` GPU MMU / page-fault fix, `bury_lag=64` | `sparse.rs` (reserved buffers + tile mappings) under the `cardmem` budget; `tdr.rs` | Their fault was sparse tiles evicted under a live draw. Assert that a tile named by a list in flight is never reclaimed. |
| AB-BA deadlock `texback`/`xmem` | Lock order documented per module (`mips.rs:81-84`: handles lock before the registry's and the upload queue's, never under either) | Audit: every module taking two locks should state its order as `mips.rs` does. A docs pass, not code. |
| `REPLACED` refcount guard, `WRITE_GATE` | `LARP_GUARD_HOT` exists (env list) | Confirm it still means what it did; delete the flag if the gate was replaced. |
| `LATE_WAIT` values, 34–40 ms blocking GPU settles | `LATE_WAIT` in `host.rs` | Measure the time our submit path blocks. Their default says the win is in *not* waiting for value writes — check what we wait for. |
| 256 MB upload pool, `send.rs` caps | `Spare` pools (`host.rs:3137`) and the scratch comment (`host.rs:3095-3100`: “57 upload buffers of 4 MiB made, zeroed and freed per frame” before that fix) | Log the current numbers; confirm the fix still holds. |
| Skip redundant once-texture digests | `mips.rs:340-345` keeps a plain image plus “a hash of the detiled bytes of each (level, slice)” | Confirm the hash is computed once per level, not per use. |
| Whitelisted `texback` readbacks (38,016 live 32 KiB/256 KiB ocean readbacks) | `copyback.rs` readback ring; the title's `BatchReadback`, `DeepOcean`, `OceanWaveSim` | If the title reads back ocean heights per frame, count it and batch it. |
| `DispatchMesh` bridging | `list.rs`, `draw.rs` (8 sites) | Done; mind the wave-size note for mesh shaders (`emit/lower.rs:6236`). |
| `R16_UINT` / NaN RT fixes | typed-format loads (`emit/mod.rs:63-67`) | Verify 16-bit integer typed views are not silently widened. |
| In-game PC settings menu without touching Scaleform | our overlay plus the settings file | Done, and we write the file the title reads. |

---

## 9. Instrumentation: the numbers to take before and after

The roadmap's power is that every claim is a number. **These counters already exist** — the work is printing them in one place:

| Question | Counter | Where |
|---|---|---|
| Card memory: budget, use, target | `QueryVideoMemoryInfo`, `cardmem::figures` | `host.rs:15577`, `cardmem.rs` |
| Memory by pool and place | `hostmem::second` | `hostmem.rs:1-10` |
| Scratch on the card (ReBAR) | `SCRATCH_ON_CARD` | `host.rs:3120` |
| Copy bytes and times | `copystat`, `copyback` | diagnostics builds |
| Texture placements / heap asks | `texheap`, `mips` | `texheap.rs:18-23` |
| Structures built / refused by reason | `Refusal::ALL` | `rt.rs:808-852` |
| Pipelines made / waited / smooth-dropped | `WAITING`, `COMPILE_MODE` | `make.rs:361-403` |
| GPU time by zone | `cardzones` (`LARP_CARD_TIMES`, Tracy) | `cardzones.rs` |
| Thread placement | log lines | `placement.rs` |
| Storage requests, time, depth | `stats::depth`, `Phase` | `dstorage.rs`, `stats.rs` |

**Proposal:** one `LARP_FRAME_LINE=1` that prints a single machine-parsable line per second, so runs are comparable. It is the prerequisite for every “did the port help?” question, and it is cheap — roughly 150 lines — because every number is already counted.

---

## 10. Sequencing

Ordered by value ÷ risk, assuming one engineer:

1. **Instrumentation line** (§9) — without it nothing is provable. ~1 day.
2. **AVX2 WC copy** (§3.2) — self-contained, testable, no visual risk. 2–3 days.
3. **Shader-cache session** (§5.5) — no visual risk, measurable in cold-boot time. 2–3 days.
4. **BLAS content dedup** (§4.3) — memory win, invisible if right; prove with a frame diff. 4–5 days.
5. **Barrier/descriptor audit** (§2.3) — read-only audit first, code second. 2 days + 3 days.
6. **Audio DSP stereo + 512** (§7.4) — pure CPU, unit-testable, fixes a *silence* bug. 4–6 days.
7. **Ultrawide aspect policy** (§6.4) — user-visible, `planes.rs` is small. ~2 days.
8. **DirectStorage IoRing reads** (§7.3) — largest and riskiest; behind a flag, fallback intact. 2–3 weeks.
9. **Reflex/PCL markers** (§6.3) — after confirming why `reflex.rs` went. 3–5 days.
10. **RT/ReBAR arenas** (§3.1) — only once 1–5 have moved the needle and the numbers say memory is the constraint. 1–2 weeks.

**Do not start:** FP16 maths (§5.4), confirm-ray radii (§4.5), GDeflate transcoding (§7.3), GPU detile (§3.7). High risk, unproven payoff, or wrong for our data.

---

## 11. What not to copy — the traps

Each of these is a place where their architecture makes something correct that is a bug in ours.

1. **“Delete the translation layer.”** For them the console runtime is dead code once the game runs natively. For us the console runtime *is* the game's API surface: removing any of `larp-hle` or `larp-gpu` means the title cannot boot. Read their line counts as motivation, never as a plan.
2. **“Direct draw calls from the engine's render threads.”** They replaced the console command stream with direct D3D12 calls. The title writes console packets and our lists keep the packet limits at zero so every command arrives as a host call (`lib.rs:1-8`). `GRIPPED_THIN=0` has no analogue.
3. **“Zero-copy ReBAR everywhere.”** Per vkd3d (recorded at `host.rs:3107-3117`), the *first* `GPU_UPLOAD` allocation changes how Windows places every later `UPLOAD` heap. Flipping everything is a global allocator change, not a local optimisation — we already trip that switch with scratch buffers; extending it must be measured.
4. **“Evict aggressively”** (`BURY_LAG`, `cold_freeze`, the `WS_READBACK` skipper). Their eviction works because they own the allocator. Ours must never reclaim memory a list in flight can name — that is the `0x887A0006` fault class — and `cardmem.rs:1-15` documents that being over budget is *worse* (frames of seconds, then device removal) than being under it. Evict early and gently.
5. **“Expose all 82 fields” vs. “know what the fields do”.** We have 110 rows split by knowledge, and an `Untested` quality field deliberately defaults to high (`settings.rs:228-231`). Exposing everything blindly would regress us. Their own next step — labelling the offsets — is the right one, and it is research, not wiring.
6. **Their PSO numbers are a warning.** A single 296–318 MB library written whole is exactly what `blobs.rs:10-14` documents as broken: 5.35 GB per save, 79 s, and a crash mid-save loses everything. Do not go back to a library; use a shader-cache session (§5.5).
7. **“Wave32 fixes.”** Their fixes address *their* compiler emitting the wrong wave size. Our translator declares `WaveSize` only where semantics need it (`emit/mod.rs:3-5`); forcing Wave32 would change shaders we got right.
8. **Reflex and Anti-Lag together.** Both limit CPU lead-ahead. On a one-vendor machine, run one — chosen by vendor, in one auditable function.

---

## 12. Verification recipe (reusable)

For every port in this document:

1. **Cold boot twice** — feature off, then on — same session layout, same card; print §9's line both times.
2. **Warm boot** once — that is the shader/pipeline path (§5.5).
3. **Four scenes:** heavy streaming (fast drive along a road), heavy RT (city, night, wet), menu/pause, and material churn (car windows — the scene they used for the flicker class).
4. **Frame-time capture:** mean, p1, p0.1. Diagnostics builds already zone the card (`cardzones.rs`); attach Tracy.
5. **Image diff** against the feature-off capture for anything that can change pixels (barriers, dedup, eviction, FP16). Every diff must be explained *before* it is accepted.
6. **`LARP_D3D12_DEBUG` run:** the debug layer must report zero errors. Their whole “drive D3D12 severity-1 errors and dropped pipelines to zero” log entry is the cheapest regression net we have.
7. **Long run:** 30+ minutes, `cardmem` line each minute, watching for the slow climb that precedes a device removal (`cardmem.rs:1-15`).

---

## 13. References

- D3D12 GPU Upload Heaps (spec): https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html
- Agility SDK 1.710-preview / GPU upload heaps: https://devblogs.microsoft.com/directx/preview-agility-sdk-1-710-0/
- NVIDIA, optimizing DX12 uploads with GPU upload heaps: https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-gpu-upload-heaps/
- Enhanced Barriers (spec): https://microsoft.github.io/DirectX-Specs/d3d/D3D12EnhancedBarriers.html
- `D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS`: https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ne-d3d12-d3d12_raytracing_acceleration_structure_build_flags
- `D3D12_RAYTRACING_INSTANCE_FLAGS`: https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ne-d3d12-d3d12_raytracing_instance_flags
- `ID3D12ShaderCacheSession`: https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nn-d3d12-id3d12shadercachesession
- D3D12 Shader Cache APIs (spec): https://microsoft.github.io/DirectX-Specs/d3d/ShaderCache.html
- Variable refresh rate displays: https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/variable-refresh-rate-displays
- `CreateIoRing`: https://learn.microsoft.com/en-us/windows/win32/api/ioringapi/nf-ioringapi-createioring
- DirectStorage `IDStorageQueue`: https://learn.microsoft.com/en-us/windows/win32/dstorage/dstorage/nn-dstorage-idstoragequeue
- DirectStorage 1.1 (GPU decompression / GDeflate): https://devblogs.microsoft.com/directx/directstorage-1-1-now-available/
- GDeflate stream format (nvCOMP): https://docs.nvidia.com/cuda/nvcomp/gdeflate.html
- GDeflate IETF draft: https://datatracker.ietf.org/doc/html/draft-uralsky-gdeflate-00
- AMD Anti-Lag 2 SDK: https://github.com/GPUOpen-LibrariesAndSDKs/AntiLag2-SDK
- NVIDIA Reflex / PCL markers: https://github.com/NVIDIA-RTX/REFLEX
- Understanding and measuring PC latency: https://developer.nvidia.com/blog/understanding-and-measuring-pc-latency/
- Nsight Aftermath SDK guide: https://docs.nvidia.com/nsight-aftermath/SDK/index.html
- Xbox XDSP overview (convolution reverb, 512/1024 blocks, mono/stereo): https://docs.xbox.com/build/console-features/audio/overviews/xdsp-overview
- `D3D12_HEAP_FLAGS` (`CREATE_NOT_RESIDENT`, `DENY_BUFFERS`): https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ne-d3d12-d3d12_heap_flags

Source roadmap: https://rentry.co/opengrip-gtavi (snapshot saved 2026-12-07).

---

## 14. Bottom line

Of the roadmap's ~45 engineering items, roughly a quarter are **already solved in our tree, several of them better**: final ranges with generations (`finals.rs`), the two-tier write watch (`watch.rs`), thread placement that understands 3D V-Cache and P/E cores (`placement.rs`), content-addressed shader translation and per-pipeline PSO blobs (`shader_cache.rs`, `blobs.rs`), Enhanced Barriers on `ID3D12GraphicsCommandList7` (`barriers.rs`), zero-copy ReBAR for scratch (`host.rs:3126`), native DXR translation over the title's own structure memory (`rt.rs`), and 110 settings rows split by whether we know what they do.

Another quarter **does not apply**, because it repairs problems their architecture creates: deleting the runtime, forcing Wave32, evicting aggressively, exposing fields blindly.

The rest is real work, and almost all of it is small and measurable: non-temporal WC copies, a shader-cache session, BLAS content dedup, barrier coalescing, stereo and 512-sample audio convolution, an ultrawide aspect policy, and — the one genuinely large piece — a real DirectStorage queue on Windows' IoRing, so the storage path stops being a thread pool.