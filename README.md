# NVIDIA build

A copy of the main Larp source with NVIDIA-facing defaults. The AMD tree at
`..\src-v121-amd-overlay-2-try` is untouched.

## Build

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-single.ps1 -Station
```

Output: `dist\Larp-NVIDIA.exe`. The packager includes the NVIDIA-signed
`nvngx_dlss.dll` from the package when it is present and refuses an unsigned
copy.

## Profiles

`launcher\Profiles.cs` adds authored rows for RTX 30, 40 and 50 desktop and
laptop cards. Values are conservative starting points, not measured frame
rates; the smaller shipping memory variant is used where a name is ambiguous.
Before this, only Radeon models were in the table, so an NVIDIA card fell
through to the generic tier ladder.

NVIDIA rows write DLSS as the upscaler and frame generator, Reflex on, and AMD
Anti-Lag 2 off. The runtime still falls back when the model folder or the card
cannot take DLSS.

Each NVIDIA row also carries the shader heap its driver profile asks for
(`ShaderHeapMb`: 1024 MiB on an 8 GB card, 2048 MiB above that). NVIDIA's
default is 512 MiB, which the boat scene's pipelines fill before the driver
removes the device (`0x887A0005`).

At Play the launcher asks the runtime what the driver actually has, with
`larp.exe nv-profile` (read-only, no Administrator). Only when that is under
the row's size does it run `larp.exe nv-profile --mb <size>` from an
administrator prompt, which writes the `"Larp (shader heap)"` driver profile
for `larp.exe`; the game then starts with the larger heap. Reading it every
time rather than remembering a stored value means a driver profile removed
outside the launcher is set again at the next Play. The check and the prompt
run on a background thread, so the window stays responsive; a runtime that
answers slowly is given four seconds for the report and the prompt twenty,
then the game starts anyway. If the prompt is refused the game still starts,
and the session log's `[advisor]` line keeps warning about the 512 MiB heap.

## NVIDIA settings page

`launcher\Station.cs` adds an **NVIDIA** tab. Every choice sets a real
environment variable read by the runtime:

| Row | Variable | Accepted |
|---|---|---|
| Upscaler | `LARP_UPSCALER` | `dlss`, `dittosr` (default `dlss` on NVIDIA) |
| Render scale while upscaling | `LARP_UPSCALER_SCALE` | `native`, `ultra quality`, `quality`, `balanced`, `performance`, `ultra performance` |
| Frame generator | `LARP_FRAME_GENERATOR` | `dlss` |
| Frame generation | `LARP_FRAME_GENERATION` | `off`, `2x`..`6x` |
| DLSS preset | `LARP_DLSS_PRESET` | `A`..`M` |
| DLSS jitter sign | `LARP_DLSS_JITTER` | `negate` |
| NGX library log lines | `LARP_DLSS_LOG` | `1`, `0` |
| DLSS frame generation backend | `LARP_FG_BACKEND` | `ngx`, `streamline` |
| NVIDIA Reflex | `LARP_REFLEX` | `on`, `boost`, `off` |
| Reflex pre-tick CPU sleep | `LARP_REFLEX_SLEEP` | `1`, `0` |
| NVAPI CPU-visible VRAM | `LARP_CVV` | `off`, `on` |
| Shader wave-path audit log | `LARP_SHADER_WAVE_AUDIT` | `1`, `0` |

Reflex, CVV, DLSS preset/jitter/log, the frame generation backend and the
wave audit are only set when the detected adapter is NVIDIA. The upscaler and
frame generation rows apply to any adapter.

Notes:

- `LARP_CVV` needs Resizable BAR / expanded BAR1 and helps where D3D12
  `GPU_UPLOAD` is unavailable (Turing, or Windows 10 and pre-24H2 on 30/40/50).
- Streamline needs `sl.interposer.dll` and its plugins beside `larp.exe`;
  without them the run warns and keeps the plain present.
- `LARP_REFLEX_SLEEP=0` only skips the pre-tick CPU sleep. It trades latency
  for a queued frame and is not a free throughput switch.
- The wave audit logs up to 256 translation lookups, cached ones included. It
  does not count PSO creation or live hardware ray-tracing dispatches.
- The 30 FPS mode still forces frame generation off regardless of this page.

## Verified

The launcher compiles with the Windows Framework `csc` in the same shape the
packager uses. No NVIDIA GPU is present on this machine, so the vendor gating
and every DLSS path remain untested here.
