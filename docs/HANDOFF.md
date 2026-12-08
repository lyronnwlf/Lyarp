# Handoff: Larp native-Windows port (branch `integrate/v1.2.1-amd-overlay`)

Written 2026-12-07 for the next agent picking this up. Read this first, then
`docs/porting-opengrip-native-pc-roadmap.md` (the full agenda) and `AGENTS.md`.
Nothing in this work is committed yet: ~40 tracked files are modified and a dozen
modules are untracked. `git status` before touching anything.

## 1. What the project is

Larp is a Rust reimplementation of the Xbox Series host for a Rockstar title: it
maps the title's PE image, intercepts its imports and provides a native Windows
D3D12 layer in place of the console's. Crates: `larp-core`, `larp-game`,
`larp-hle` (the intercepted API surface), `larp-gpu` (the D3D12 layer),
`larp-pipeline`, `larp-shader`, `larp-loader`, `larp-formats`, `larp-simd`;
app `apps/larp`. The game itself lives at `E:\GTA6` (binary, saves, caches);
the package the user plays is a single self-contained exe in
`C:\Users\davie\Downloads\GTA6\larp-single\dist`.

Standing brief from the user:

- Target 30 rendered FPS **without** frame generation.
- Keep FSR, XeSS and DittoSR. **Exclude** DLSS, Ray Reconstruction, d4r, AMDNR.
- Preserve Xbox Guide, Series S/X selection, automatic GPU profiles, manual/Custom
  modes and the polished single-file launcher.
- The 8 GB VRAM / 16 GB RAM profile must use every available env var and setting.
- Per-card cherry-picked profiles for every gaming RDNA 2/3/4 GPU; the launcher
  detects the GPU at startup and applies its profile automatically.
- Preserve native Windows per-adapter, per-driver and per-PIX pipeline-blob cache
  identity. Keep AMD/Wine-specific work platform gated (`is_amd()`, `on_wine()`).
- **Never overwrite saves or keep installed settings unchanged** unless a candidate
  is validated.
- No gameplay/test runs without explicit permission; builds, `cargo check` and
  `cargo test` are allowed.

## 2. Build and validate

```
cargo check --locked --workspace --all-targets      # must be clean, zero warnings
cargo test --locked -p larp-gpu --lib -- <filter>    # ALWAYS filter
```

**Trap:** any test that needs a GPU device hangs for minutes here - everything
calling `shader_cache::translator()`, `host::meter_tests::*`, or
`pipeline::created::registration_tests::*`. Always pass a filter. Tests that touch
a window (`host::shown_client_size`) must not run at all: keep geometry pure.

Package a playable exe (must be invoked by absolute path; `OutputName` may not
contain `.exe`):

```
powershell -ExecutionPolicy Bypass -File C:\Users\davie\Downloads\GTA6\larp-single\build-single.ps1 \
  -Source C:\Users\davie\Downloads\GTA6\src-v121-amd-overlay -Station -OutputName <name>
```

Run the game: the exe is a launcher; it spawns `larp.exe`. `larp.exe` alone prints
its CLI (`run --execute` is the game). Capture its log with
`Start-Process -RedirectStandardError <file>` - the layer logs to **stderr only**
(`crates/larp-core/src/logging.rs:75`), there is no log file, and `larp.exe
zip-logs` bundles logs+settings for a bug report.

## 3. Done and verified

Roadmap sections with code merged in this branch:

- ReBAR integration, launcher profile selection fix, offline catalog precompile,
  8 GB/16 GB profiles, `Profiles.cs` (~50-card RDNA 2/3/4 table, startup auto-apply),
  shadow fix.
- §3.2 `wcread` (wait-free read of a written buffer's host copy), §9 `frameline`,
  §5.5 shader-cache session (`pso_session.rs`), §6.3 PCL/Reflex,
  §2.3 barrier coalescing (`barrier_coalesce.rs`), §4.3 BLAS dedup (`rt.rs`, aliases
  keyed on content; counters `C_ALIASED`..`C_ALIASED_TOPS`; `mod alias_tests`).
- §6.5 HDR: `hdr = off|auto|on` setting routed into the same path as `LARP_HDR`
  (`hdr::ask`, `hdr::status`, test `the_hdr_setting_takes_its_three_words_and_nothing_else`).
- §6.4 `aspect = stretch|letterbox|extend` (`planes.rs`: `enum Aspect`, `ask`,
  `aspect_viewport` now returns `None` for every mode but letterbox).

Two sections are **implemented but unproven on a frame**, and the roadmap says so
honestly: §2.3 (`🟡`) and §4.3 (`🟡`), plus §5.5 (`🟡`). They need a debug-layer
session (`LARP_D3D12_DEBUG`) and a frame diff before being called done.

## 4. UNFINISHED - pick up here

The very last edit added an `aspect` **settings row** to
`crates/larp-game/src/settings.rs` (target `Aspect`, `layer_default`,
`in_block`, and a `Setting { key: "aspect", ... }`) but the matching
`crates/larp-hle/src/settings.rs` arms were **never written**, so the workspace
does **not** compile right now. It needs, in `larp-hle/src/settings.rs`,
mirroring exactly how `Target::Hdr` is done (that one is complete and is the
template to copy):

1. the `by_text`-style early path in `fn parse` (the value is the choice's text,
   handed to `larp_gpu::planes::ask`),
2. a `Target::Aspect => None` arm in the same `match s.target`,
3. a `Target::Aspect => {}` arm in `fn ours`,
4. `Target::Aspect` in the two `| Target::FirstPerson | Target::Language => None/`
   arms (`read` and `put`),
5. `Target::Aspect => larp_gpu::planes::status()` in `ours_status` (that function
   does not exist yet on `planes`; write it, `hdr::status` is the model).

Then `cargo check --locked --workspace --all-targets` must be clean again.

## 5. THE ACTIVE BUG: a hang that has not been explained

Two builds in a row have stalled. This is not solved, and the user said to set it
aside for now - but do not ship performance work without it.

### What was observed

| Signal | Reading |
|---|---|
| CPU | **+1.3 to +1.9 s per 2 s window**, sustained (about 65-95 % of one core) |
| RAM | **flat to 0.1 MB** across six seconds (`1,856.5 -> 1,856.6 MB`) |
| GPU | **idle**, all engines summed under 1 % |
| Threads | 9 to 19, main thread in `Wait`/`UserRequest`; window still answers `SendMessageTimeout` |
| Driver | RX 7600 healthy, **no TDR, no Display events** |

Last thing logged before the stall: **19 `shader-replace/*.compute.dxil`** files
applied in about one second (`INFO larp_gpu::shader_replace: shader replaced
hash=... stage="compute" ...`), all compute stage.

### Interpretation

A hot CPU with **flat RAM** is a spin-wait, not progress: a compile loop or an
allocation loop always grows memory. A spin on a condition whose writers never
ran, from code that was just handed in-flight pipeline work. It is **not** a GPU
hang, not a compiler stall and not a device removal - the earlier claim that this
was "parked on a GPU wait" was wrong, the process was simply sampled after it
had died.

### Suspects, in order

1. **§2.3 barrier coalescing** - new code that waits for a list to close before
   flushing merged dispatches. If a close path is not covered, it waits on itself
   forever while touching no memory. Newest, least proven, and mine.
2. A descriptor-table fill wait (`descriptor/tablefill.rs`) - fills merge on
   writers, one missed writer spins with no allocation.
3. §5.6 pipeline-wait budgets / the smooth-compile path in `pso_session.rs`.

### First experiments (do these before anything else)

Because the layer logs to stderr, relaunch with output captured:

```powershell
$log='<dir>\run.log';
$p = Start-Process -FilePath 'E:\GTA6\<build>.exe' -WorkingDirectory 'E:\GTA6' \
  -RedirectStandardError $log -RedirectStandardOutput "$log.out" -PassThru;
```

then bisect with environment variables, one run each:

1. `LARP_BARRIER_COALESCE=0` - if it survives, the bug is §2.3 and nothing else
   matters until it is fixed.
2. `LARP_PSO_SESSION=0`.
3. `LARP_D3D12_DRED=1` - the layer has DRED plumbing (§4.4) that reports
   pipelines in flight at a stall.

A live run to watch: `Get-Process -Id <pid>` and read `.CPU` in a loop; a stuck
run shows a steady climb with flat `.WorkingSet64`.

## 6. Two mistakes to not repeat

1. **The `vkd3d_hash=` log field does not mean vkd3d.** It is FNV-1 over the
   shader bytes, a dump-name convenience (`shader_replace.rs:806-810`). This
   build runs on **native Windows D3D12**: the process loads `dxgi.dll`,
   `d3d12.dll`, `D3D12Core.dll` and no `vkd3d`/`wine` (verify with
   `(Get-Process -Id <pid>).Modules`). Do not infer the API path from that field.
2. **Do not conclude "it is waiting, not spinning" from one sample.** A process
   can be sampled after it died. Take three or more samples over six seconds,
   always with `.Refresh()` between reads, before drawing a conclusion.

## 7. Remaining roadmap work (open)

- §4.1 `inst_match_pct` telemetry (instances matched/total, BLAS built vs refused
  by `Refusal::name()`, TLAS mask-0 count).
- §2.1 merge a list's clamp dispatches into one at close (`fillclose.rs`) and a
  startup assertion that every `OVER`/`BOUNDED` program hash was seen.
- §2.2 F10 instrumentation (descriptors written per frame, list-of-tables length,
  slots held by in-flight lists) via `shows.rs` / `tableslots.rs`.
- §5.1 diagnostics check flagging lane-index intrinsics in shaders that declare no
  `WaveSize`; §5.2 root-signature leak audit after translation.
- §4.4/§4.6 ordering asserts; §4.7 `R16_UINT` widening check; §3.5
  `UpdateTileMappings` assert; §6.1 cross-queue wait counter.
- §7.4 audio DSP: stereo and 512-sample blocks in `crates/larp-hle/src/modules/dsp.rs`
  (block partition, 1024-point FFT for 512, two-channel convolution, stereo IR
  matrix, silence fallback logged once per kind), with unit tests.
- §7.3 DirectStorage `IDStorageQueue`/IoRing behind a flag, worker-pool fallback,
  `watch::kernel_wrote`; §3.1 ReBAR arenas for `pieces.rs`/`mips.rs` under
  `cardmem::may_grow`.
- §7.5 promote `Page::Untested` setting rows once validated.
- §10 sequencing: instrumentation -> WC copy -> shader-cache session -> BLAS dedup
  -> barrier audit -> audio DSP -> ultrawide -> IoRing -> PCL -> RT/ReBAR arenas.

Deliberately **not** ported (do not resurrect): delete-the-runtime, forced Wave32,
aggressive eviction, blind full field exposure, PSO library, wholesale FP16,
confirm-ray radii, GDeflate transcoding, GPU detile.

## 8. Known-unproven issues on hardware

- Random shadow popping/flicker (`LARP_RT_SHADOW_IN_PLACE`, #432 tiled cascade).
- Filled-mip rendering and the adaptive VRAM guard: design audits only, no code
  proven on a frame.
- Purple floor, blob shadows, dropped indirect executions, zero-length
  buffer-view warnings: all unproven.
- Live settings to respect: `options.ini` `stream_budget = 3000`,
  `card_budget = 6656`. Launcher profiles only rewrite when `ProfileMark`
  (Revision|choice|tier|gpu|root) changes.

## 9. Roadmap line numbers lie

`docs/porting-opengrip-native-pc-roadmap.md` cites lines from the `src` tree at
`a18386e`, not from this branch at `716de68`. Re-locate every line reference
before citing it.
