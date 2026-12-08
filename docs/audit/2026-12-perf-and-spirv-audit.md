# larp-amd performance and SPIR-V/Vulkan audit (December 2026)

- **Audited tree:** branch `claude/perf-audit-899198` at `51f96c1` = release amd-4.6.1 (`6b5c936`) + `56937e6` (`LARP_DISPLAY_SIZE`) + `51f96c1` (local edits). This is the source of the installed build `amd-4.6.1-55-g51f96c1`.
- **Target machine:** Radeon RX 6800 (16 GB, RDNA 2), Adrenalin 26.11.2 (driver 32.0.21045.29003), Ryzen 9 7950X3D, 63.4 GB RAM, Windows build 26300, 2560x1440.
- **Date:** 2026-12-08. No source was changed, nothing was pushed, and the installed game was not touched or launched.
- **Evidence tags used throughout:** [measured] a number from the user's logs or trace; [earlier] a measurement from an earlier session on an older build, whose log is no longer on disk; [code] read in this tree; [published] a vendor or specification page; [guess] an estimate with no measurement behind it; **UNVERIFIED** could not be checked.
- **Paths** are relative to the repository root. `play.log:N` is line N of `%LOCALAPPDATA%\Larp-amd-4.6\logs\play.log` with ANSI colour codes stripped.

---

## Executive summary

**What limits the frame today**

- **Nothing in the layer caps the frame and no CPU thread is saturated** (the busiest uses 52% of a core). The title asks for 60 and gets about 31 real frames a second at FSR Balanced [measured].
- **At FSR Quality the card is the limit**: about 42 ms busy per frame [earlier]. At Balanced the bound is undetermined; card and recording both matter. The card's time is spread over many programs, none above 3 ms.
- **CPU fixes alone will not deliver FSR Quality.** Frame time rises only 0.55 ms per 1,000 draws [measured]. The layer is 32% of the process's CPU and AMD's driver 5%.

**Top 10 overhead wins** (ranked by expected win against risk and effort; S = a day, M = days; details in section 3)

| # | Kind | Win | Where | Expected | Risk, effort |
|---|---|---|---|---|---|
| 1 | GPU | Port the AMD register-pressure lowering (upstream `ca64b8f`): documented here, not implemented | `crates/larp-shader/src/emit/lower.rs:14988` | unknown; the commit reports 256 → 144 and 144 → 72 registers on single shaders (RX 7900 XT) | medium, M |
| 2 | GPU | Choose the FSR version by measurement; the runtime picks the 4.1.2 ML upscaler | `crates/larp-gpu/src/fsr.rs:236` | 1-3 ms [guess] | low, no code |
| 3 | GPU | Choose the frame generator by measurement | `crates/larp-gpu/src/dlssfg.rs:595` | 0-4 ms [earlier] | low, no code |
| 4 | GPU | Fewer stalls: full barriers, unmerged barriers, a submission per group | `crates/larp-gpu/src/barriers.rs:1139` | 1-4 ms [guess] | medium, M |
| 5 | GPU | Fewer dependent loads and non-uniform handles in emitted shaders | `crates/larp-shader/src/emit/lower.rs:10224` | unknown | medium, M |
| 6 | Lock | A lock per block in place of `GLOBAL_TABLE_LOCK` (1.08 s blocked per second in the trace of the previous executable) | `apps/larp/src/hooks.rs:1055` | shorter recording span | medium, S-M |
| 7 | Lock | Heap-feed copy outside its lock (0.67 s blocked per second, same trace) | `crates/larp-gpu/src/heapfeed.rs:501` | shorter recording span | medium, M |
| 8 | CPU | Per-draw path: narrower invalidation, cached root views, state dedupe | `crates/larp-gpu/src/draw.rs:3030` | at most 2-5 ms | low-medium, M |
| 9 | CPU | Descriptor writes: 6-8 global mutexes per placed view, needless retires | `crates/larp-gpu/src/descriptor.rs:1646` | shorter holds of lock 6 | low-medium, S-M |
| 10 | Load | Warm start does nearly all of a pipeline's work before skipping it, about 100,000 times | `crates/larp-gpu/src/pipeline/blobs.rs:670` | most of 17.5 s [guess] | low, M |

**SPIR-V and Vulkan verdict: do not port now.** Keep DXIL and the D3D12 host and spend the effort on items 1-9.

- **No incremental route exists.** D3D12 takes SPIR-V only from Shader Model 7; retail is at 6.10 [published; the conclusion is an inference].
- **The CPU case is weak.** The D3D12 runtime and driver are 7% of the process; the layer's own 32% would move to Vulkan unchanged [measured].
- **The GPU case is unproven.** On this driver Vulkan fixes the wave size for compute only, exactly as D3D12 does [`vulkaninfo`].
- **The losses are concrete:** XeSS frame generation and XeLL (D3D12-only), 14 AMD compiler workarounds to re-qualify, 86 replacement shaders, about 88,000 host lines. Roughly 9-17 engineer-months [guess].
- **Instead:** compare the console's own RDNA 2 code with what the driver compiles from the layer's DXIL (Radeon GPU Analyzer), and try the existing build through vkd3d-proton on Windows as a measurement (UNVERIFIED that it loads).

**FSR Quality plan** (1712x960 → 2560x1440; section 7 has the arithmetic)

| Tier | Target | Gap today [estimate] | Reachable? |
|---|---|---|---|
| A | Series S, 30 real fps (60 shown) | 3-4 ms | Likely, by configuration alone |
| B | Series S at 40 real fps, or Series X at 30 | about 12 ms | Plausible, not assured |
| C | 60 real fps | over 20 ms | Not by removing layer overhead |

0. **Measure** on the current build, same route: F9 "GPU %", card times at Quality, FSR 3.1 against 4.1.2, each frame generator, one Series X run, one Radeon GPU Profiler capture.
1. **Configure** from that: FSR version and generator (1-7 ms [guess]).
2. **Shaders:** items 1 and 5 (0-6 ms [guess]; Radeon GPU Analyzer decides before any code).
3. **Stalls:** item 4 (1-4 ms [guess]).
4. **Recording span:** items 6-9, which count once the card no longer limits (0-7 ms [guess]).
5. **Series X:** override the heaviest settings of its preset (about 8 ms more a frame than Series S [earlier]), then memory and the freezes over 300 ms.

---

## 1. Scope, evidence and limits

### 1.1 What was read

| Source | What it gave |
|---|---|
| The worktree (212,500 lines of Rust; `larp-gpu` 116,160, `larp-shader` 47,627, `larp-hle` 27,870) | Six read-only passes: draw and submit path, descriptors and memory, shaders and pipelines, present and HLE, upstream branches, public sources |
| `play.log` of 2026-12-08 21:14Z (413 lines, the installed build) | Configuration, 45 in-world five-second windows, pipeline counts, memory lines |
| `system.log`, `options.ini`, `bin\launch.ps1` | Hardware, driver, the switches the launcher sets |
| `cpu.etl` (1 GB, Windows Performance Recorder CPU profile, 2026-12-07 21:15 local) | CPU samples with stacks (50.7 s), context switches with stacks (30 s) |
| `profile-cpu.txt` | The recorder's own six-line log: start and stop times of that trace, nothing else |
| `git log` of `origin/main`, `upstream/main` and 42 upstream `perf/*`, `zeref/*`, `agent/*` branches | What exists upstream and is missing here |
| `vulkaninfo` run on the target machine | What the Adrenalin 26.11.2 Vulkan driver exposes on the RX 6800 |
| Vendor and specification pages (section 10) | D3D12 and SPIR-V status, FSR, XeSS, Anti-Lag 2, RDNA guidance |
| The graphify graph in `graphify-out` | Navigation only; it was built one commit behind |

### 1.2 Limits that apply to every number below

- **One log, one configuration.** The only log on disk is Series S mode, FSR Balanced (1488x832), XeSS frame generation 2x. Nothing on disk is at FSR Quality or in Series X mode.
- **The CPU trace is from a different executable and configuration.** It was recorded on 2026-12-07 with the build before `56937e6` (kept as `bin\larp.exe.before-display-size.bak`), in Series S mode, with `gpu_debug` on (per-draw DRED markers) and FSR frame generation instead of XeSS. Its binary carries the `LARP_TEXTURE_AT_CACHE` string and neither `LARP_PRESENT_SIZE` nor `LARP_DISPLAY_SIZE`, so it already held the hand-ported changes later committed in `51f96c1` except the present-size switch. The marker cost is called out wherever it matters.
- **Card-time figures are from earlier sessions.** Every number tagged [earlier] comes from the project's memory notes of runs with `LARP_CARD_TIMES=1` on older builds. Those logs are gone, the builds differ, and the switch itself costs frame rate (about 20 fps with it against 25 without, in one run). They are used for direction, not for arithmetic.
- **Trace units.** Trace figures are thread-CPU or thread-blocked milliseconds per second of wall time, summed over all threads (about eight record at once). They must not be added into frame milliseconds.
- **No Radeon GPU Profiler or Analyzer run was made.** Every GPU-side cause in section 3 is a hypothesis with a named measurement.
- **Wins are estimates.** Every "expected win" is tagged with where it comes from.

### 1.3 A correction received during the audit

One research pass relied on press coverage of Adrenalin 25.10.2 placing RX 5000/6000 cards in a "maintenance mode" driver branch. The user corrected this on 2026-12-08: AMD walked that back and has kept shipping new drivers for the card. The installed driver (26.11.2) and FSR 4.1.2 reaching RX 6000 in October 2026 are consistent with that. This audit treats the RX 6800 as a currently supported target and draws no conclusion from "maintenance mode". AMD's own statement was not fetched (amd.com timed out): UNVERIFIED as a primary source.

---

## 2. What sets the frame today

### 2.1 The layer in one paragraph

The title's D3D12.X calls are translated into host D3D12 calls as they are recorded, on the title's own recording threads (`apps/larp/src/subrender.rs:1` raises their number from five to eight). One title command list is one host list plus a mutex-guarded draw state (`crates/larp-gpu/src/list.rs:118`, `:119`). Title memory the card must see is kept in host copies ("shadows") that are refreshed at each submission; the title's graphics heap is fed to one card buffer through the copy queue. Submissions are serialized by one submission lock (`crates/larp-gpu/src/host.rs:9460`) and by default are sent ahead without waiting for the card (`crates/larp-gpu/src/host.rs:3961`). Console shaders (RDNA 2 machine code) are decoded and written out directly as DXIL for Shader Model 6.6 with direct heap indexing; no HLSL or DXC runs at play time.

### 2.2 The installed build's log

Configuration from `play.log`: Series S mode; FSR context `max_render=1488x832 max_upscale=2560x1440 headers="4.1.1" runs="4.1.2"` (`play.log:175`); XeSS frame generation 1.3.1 at 2x (`play.log:66`); swap chain 2560x1440, tearing, three buffers; planes `first=(2560, 1440) over=[(3840, 2160)]` (`play.log:64`); wave lanes 32-64 (`play.log:34`); 32 pipeline workers (`play.log:51`).

In the world (45 windows of five seconds) [measured]:

| Quantity | Value |
|---|---|
| Frame time | mean 32.15 ms, range 27.6-35.1 ms |
| Draws per frame | 3,884-10,923 |
| Frame time against draws | 28.29 ms + 0.547 ms per 1,000 draws (r = 0.56) |
| "ms preparing" | mean 2.06 ms; 0.96 + 0.156 per 1,000 draws (r = 0.88) |
| "ms on the GPU" | mean 5.77 ms; no relation to frame time (r = -0.06) |
| Presents and pictures | for example "34.5 presents a second, 69.1 pictures shown" (`play.log:354`) |
| Process memory | 9.7-9.9 GB; "host copies of title memory 6148 alive 809 MB" (`play.log:264`) |

**Two frame-line fields are easy to misread** [code]:

- "ms preparing" is the time inside `Host::submit` under the submission lock (`crates/larp-gpu/src/host.rs:9901`). It does not include recording.
- "ms on the GPU" is the submitting thread's wait for earlier submissions to land (`crates/larp-gpu/src/host.rs:5868`). It is not the card's frame time.

The card's real load is computed every second (`crates/larp-gpu/src/host.rs:1625`) and shown in the F9 overlay (`crates/larp-gpu/src/host.rs:13232`), but its log line is debug level (`crates/larp-gpu/src/host.rs:1627`) and release builds log INFO at most (`crates/larp-core/src/logging.rs:52`). The log of a normal run therefore cannot say how busy the card was.

### 2.3 Nothing in the layer caps the frame

| Candidate | Finding | Evidence |
|---|---|---|
| The frame-interval clock | The title asks for 16.667 ms. A wait whose tick has already passed returns at once, so a frame longer than one interval never sleeps | `crates/larp-gpu/src/frame.rs:173`, `:184` [code] |
| `Present` | Interval 0, tearing allowed, flip-discard, no waitable object | `crates/larp-gpu/src/host.rs:13717` [code] |
| XeLL | Minimum interval 0; "XeLL waited 0.0 ms a present" in every world window | `crates/larp-gpu/src/xefg.rs:357` [code], `play.log:251` [measured] |
| Anti-Lag 2 | Never switched on while XeSS FG presents | `crates/larp-gpu/src/antilag.rs:165`, `:182` [code] |
| A 30 fps quantiser | Ruled out: present-to-present medians range from 28.3 to 35.0 ms, and more than 60 pictures a second are shown | `play.log:354` [measured] |
| Intel's proxy `Present` blocking | UNVERIFIED (closed code). `LARP_CARD_TIMES=1` reports the time inside "the present" | `crates/larp-gpu/src/cardzones.rs:109` |

### 2.4 The CPU trace

**Method.** `xperf -a profile -detail` for per-thread and per-module totals; `xperf -a cswitch -thread` for switch counts; `xperf -symbols -a dumper` over a 12 s window, piped into a script that joins each sample or context switch to its stack by (timestamp, thread id), then attributes each sample to the first layer function entered from title code, and each wait to the first non-system frame. Symbols came from the matching `.pdb` kept beside the old executable.

**Totals** [measured]:

- The process keeps 5.2-5.5 cores busy. The busiest thread is the title's audio thread at 52% of a core; every other thread is at 28% or less.
- By module over 50.7 s: title image 43.0%, `larp.exe` 31.7%, `ntoskrnl` 8.8%, `ntdll` 5.8%, `amdxc64` (AMD's D3D12 driver) 4.9%, `vcruntime140` 2.2%, `D3D12Core` + `D3D12` 1.9%.

**CPU by entry from the title** (12 s window, milliseconds of thread-CPU per second of wall time; total 5,167) [measured]:

| Entry | ms/s | Notes |
|---|---|---|
| Title code only | 2,260 | 43.7% |
| `list::execute_indirect` | 682 | `State::bind` 416, per-draw debug markers 132 (gone with `gpu_debug=off`), the rest the host call and driver |
| The layer's own threads | 476 | storage workers, audio pump, relay, pipeline workers |
| No user frames (kernel) | 439 | |
| `XApuEnqueueCommand` | 205 | Opus decode on the title's audio thread |
| `state::dispatch` | 191 | compute dispatches |
| `dispatch_mesh` | 108 | |
| `queue::execute` | 108 | `Host::submit` 100, `release_held` 47 |
| `heap_events::written_back` | 105 | `heapfeed::written` 101, of which lock contention 19 and the copy 18 |
| `create_placed_srv` | 90 | |
| `state::draw` | 49 | |
| `barrier_groups` | 40 | |

- **The draw path** (indirect, dispatch, mesh dispatch, draw) is about 1,043 ms/s, a fifth of the process. About 179 ms/s of it is the per-draw DRED marker (`note_program`, `format!`, a UTF-16 vector and the heap growth behind them), which the user's current configuration (`gpu_debug=off`) does not pay. That leaves roughly 865 ms/s [estimate].
- **`State::bind`** is 682 ms/s inclusive across all entries: 195 self, `list_entry` 176, the owed-entry walk (`stand::closure$7`) 56, `Memo::find` 22, driver calls about 20.
- **AMD's driver** is 240 ms/s in all: 64 under indirect execution, 31 under `bind`, 24 opening allocators, 21 under barriers.
- **Storage:** zlib inflate is 196 ms/s, all of it under the DirectStorage emulation's workers. None of it is shader unpacking.
- **Audio:** Opus decode is 187 ms/s on the title's own audio thread; the XMA pump thread is about 78 ms/s.

**Where threads wait** (30 s of context-switch data) [measured]:

| Wait site | Waits per second | Blocked time |
|---|---|---|
| The title's own job-thread wait | 13,056 | idle workers, not a cost |
| `Mutex::lock_contended` ← `heapfeed::written` | 2,109 | 672 ms/s, 0.32 ms each |
| `Mutex::lock_contended` ← `hooks::global_table_bound_gfx` | 251 | 1,080 ms/s, 4.30 ms each |
| `dstorage::work` wake-ups | 2,554 | 32 workers woken for each job |
| `dstorage::read_into` synchronous reads | 695 | 1.34 ms each |
| `gameinput::sdl::run` sleeps | 650 | a polling thread |
| The title's `Sleep` through `waits::sleep_from` | 315 and 187 | 1.52 and 2.59 ms each |
| `RwLock::read_contended` ← `shadow::found` | 30 | 1.8 ms each |

About 33,800 switches a second land on the process's threads in all.

### 2.5 Earlier card-time measurements

From the project's memory notes, older builds, `LARP_CARD_TIMES=1` [earlier]:

| Run | Result |
|---|---|
| Series S, FSR Quality (1712x960), XeSS FG 2x | graphics queue about 42 ms a frame, idle between lists about 6.7 ms, 7,621 draws a frame, 20.7 fps with timing on |
| Same run, by what ran | ray tracing about 2.5 ms (structure builds 1.62, tracing 0.85); heaviest programs: compute `6697dff15287e544` 3.0 ms, draw `e732a8b4bea4c0dd`+`456f02b52910aabc` 1.9 ms, compute `39f0e9aeb156a61c` 1.9 ms; "the present's copy" gap 4.9 ms |
| Series S, FSR Balanced, frame generation | card works 28-31 ms a frame, then idle "between lists: a submission not yet sent" 17-24 ms; draws recorded across about 45 ms after each present |
| Without timing, same era | Balanced + XeSS FG 25.1 fps; Quality + XeSS FG 22.2 fps; Balanced + FSR FG 28.2 fps |
| FSR 4 Quality by console mode | Series S 25.0 fps; Series X 20.9 fps with three freezes over 300 ms |
| `LARP_PRESENT_SIZE=game` | 25.1 → 27.2 fps |
| `gpu_debug` off against on | 27.8 against 27.2 fps (within noise) |

### 2.6 Reading

- **Quality: card-bound.** 42 ms busy with 6.7 ms idle leaves little doubt, even allowing for the timing overhead.
- **Balanced: undetermined, probably co-limited.** The card was busy about 60% of the frame and idle the rest, waiting for a submission that the recording threads had not yet handed over. The current build is faster (31 fps against 25) and has not been measured with card timing. The F9 overlay's "GPU %" decides it at no cost.
- **Resolution-dependent work.** Going from Balanced to Quality adds 33% more pixels and cost 5.2 ms (39.8 → 45.0 ms) [earlier]. By that measure about 16 ms of the Balanced frame scales with render pixels and about 24 ms does not.
- **GPU efficiency against the console.** A Series S has 20 compute units (a widely reported figure; no primary page was fetched) and an RX 6800 has 60, at a higher clock (section 10). The title's own Series S settings are a 1920x1080 output at 30 frames a second (`play.log:23`), and a code comment gives its own upscaler's render scale as 0.6667 on both consoles (`apps/larp/src/hooks.rs:1635`): about 1280x720, 0.92 million pixels, in 33 ms on the console [code comment; UNVERIFIED on a console]. Under the layer the card was busy about 42 ms for 1712x960, 1.64 million pixels [earlier]. That is about 1.4 times the console's pixel rate from three times the compute units at a higher clock. The comparison is crude: 33 ms is the console's frame interval, so an upper bound on its busy time; about 24 ms of the frame here did not scale with pixels; and the console's settings in that mode are not known to match this run. The card-bound reading rests on the 42 ms measurement, not on this comparison. But it says the translated workload gets well under half of what the hardware ratio suggests. Part of the cost is added work (the FSR 4.1.2 ML pass, frame generation, a 4K interface plane), but no single program dominates, so the remainder is systemic: how shaders are compiled, how often the pipeline is stalled, or both. That is where section 3 starts.

---
## 3. Overhead in the layer, ranked

Each finding gives where it is, the evidence, how to measure it, the fix, and the expected win against risk and effort. Sections 3.1-3.4 are GPU-side (they decide FSR Quality). Sections 3.5-3.9 are CPU and lock work (they shorten the recording span, which matters at Balanced and below, and reduce hitches). Sections 3.10-3.13 are start-up, memory, HLE and the present.

### 3.1 Register pressure in translated shaders (top-10 item 1)

- **Where.** The translator gives every loop that is not counted an iteration limit (128 iterations for a pixel shader, 256 for vertex and mesh, 4,096 for compute: `crates/larp-shader/src/emit/lower.rs:14962`). A lane that reaches the limit leaves through an "abort" block that returns from inside the loop (`crates/larp-shader/src/emit/lower.rs:14988`).
- **Evidence.**
  - `docs/environment-variables.md:125` and `:126` document `LARP_LOOP_EXIT` and `LARP_JOIN_EDGES` as on by default under Windows. No code in this tree reads either name.
  - The implementation is upstream commit `ca64b8f` (2026-12-05). Its message says the return inside each loop made AMD's compiler keep the whole program's values live through its loops, and reports one compute shader going from 256 registers per lane with spills to 144, then 144 to 72 for another, 96 to 45 for a third. Those were measured on an RX 7900 XT under Windows.
  - The commit is not an ancestor of `HEAD` or of `upstream/main`. It is on `upstream/release/amd-v1.2.4`, which is 729 commits ahead of `HEAD`.
  - Whether the same pressure occurs on RDNA 2 with driver 26.11.2 is UNVERIFIED.
- **Why it matters on RDNA.** A wave that needs more vector registers lets fewer waves run at once on a compute unit, which hides less memory latency; spills add loads and stores. Unlike one slow program, this affects every shader with a loop, which fits a GPU cost spread over many programs (section 2.6).
- **Measure.** With `LARP_CARD_TIMES=1`, take the 30 heaviest pixel programs and 40 heaviest kinds from the report (`crates/larp-gpu/src/cardzones.rs:912`). Compile their DXIL from the shader cache with Radeon GPU Analyzer in DX12 mode for an RDNA 2 target and read the register count and live-register report. Disassemble the console's original code for the same program with the tree's own decoder and compare. Repeat after the port.
- **Fix.** Port `ca64b8f` (316 added lines in `bitcode.rs`, `lower.rs`, `mod.rs`, `shader.rs`, `lib.rs`, `shader_cache.rs`). The upstream AMD line has related shader changes worth taking in the same pass: wave32 pixel-program fixes, and guarding a wave-base zero store and atomic to one lane (`zeref/perf-shader-wave-base-scalar-lds-atomic`, described from its subject only).
- **Expected win.** Unknown until measured. If register counts on the heavy programs fall as the commit reports, 2-6 ms at Quality is plausible [guess]. If RGA shows low counts already, nothing.
- **Risk.** Medium. Every translated shader changes, so the cache is rebuilt and the 14 AMD workarounds (section 5.6) have to be re-checked against new code. The commit also changes behaviour: a lane stopped by the limit goes on after the loop instead of being discarded.
- **Effort.** M.

### 3.2 Upscaler, frame generator and the 4K interface plane (top-10 items 2 and 3)

**FSR version.**
- **Where.** The title's FidelityFX calls are forwarded to AMD's PC runtime in both console modes (`apps/larp/src/hooks.rs:1541`). The runtime reports which provider it runs (`crates/larp-gpu/src/ffx.rs:325`); the log says 4.1.2 (`play.log:175`). `LARP_FSR_VERSION` overrides it (`crates/larp-gpu/src/fsr.rs:236`).
- **Evidence.** AMD's FSR SDK 2.4 extends the 4.1.2 ML upscaler to RX 6000 with an INT8 model, and publishes its cost in Performance mode: about 2.5 ms on an RX 6700 XT at 1440p, about 3.2 ms on an RX 6900 XT at 4K [published]. No RX 6800 figure and no Quality-mode figure is published; Quality feeds the network more pixels than Performance does.
- **Measure.** Same route, `LARP_FSR_VERSION=3.1` against unset, with card times. The launcher wipes every `LARP_*` variable before it sets its own, so the line has to go into `bin\launch.ps1` next to the ones it already sets.
- **Fix.** If 4.1.2 costs more than its image is worth to the user at 30 fps, default to 3.1 on RDNA 2 and leave 4.1.2 as an option.
- **Win.** 1-3 ms GPU [guess from the published figures]. **Risk:** low; image quality is the trade. **Effort:** S, no code to measure.

**Frame generator.**
- **Where.** With XeSS on, depth and motion vectors are copied every frame for the generator (`crates/larp-gpu/src/dlssfg.rs:595`). Intel's interpolation and its swap chain's present are closed code outside the layer's card clock. On a non-Intel card XeSS FG gives at most one generated frame [published].
- **Evidence.** Balanced + FSR FG ran at 28.2 fps against 25.1 with XeSS FG [earlier, different runs]. Without the proxy, FSR FG uses the layer's own pacer, which holds the title's picture one smoothed interval (`crates/larp-gpu/src/dlssfg.rs:1960`); with `LARP_FSR_FG_PROXY=1` AMD's swap chain paces. The installed runtime offers FSR frame generation 3.1.6 on this card (`play.log:19`).
- **Measure.** Same route: `xess_fg=off` with no generation, FSR FG with the proxy, XeSS FG. Read real frames, the "the present" time in the frame-waits report (`crates/larp-gpu/src/framewaits.rs:358`), and latency by feel.
- **Win.** 0-4 ms [earlier]. **Risk:** low. **Effort:** S, no code.

**The interface plane is still 3840x2160.**
- **Where.** For any 16:9 output below 4K the layer switches on the title's 4K interface layout (`crates/larp-hle/src/settings.rs:711`, `:712`, `:713`). The title then draws its whole interface into a 3840x2160 plane each frame and the layer blends it down with one full-screen triangle (`crates/larp-gpu/src/host.rs:13662`, `crates/larp-gpu/src/planes.rs:415`) after copying the scene (`crates/larp-gpu/src/host.rs:13650`).
- **Evidence.** `play.log:64` shows `first=(2560, 1440) over=[(3840, 2160)]` with `LARP_DISPLAY_SIZE=2560x1440` set. The commit message of `56937e6` says that setting "avoids composing at 4K"; that holds for the scene plane and the swap chain, not for the interface plane, which this code path forces to 4K regardless of the reported display size.
- **Measure.** Card times: the interface pass and the present's copy. The earlier 4.9 ms "present's copy" gap predates `LARP_PRESENT_SIZE=game`, which was worth 25.1 → 27.2 fps [earlier].
- **Fix.** An option that keeps the title's single-plane layout at 2560x1440, as the code already does for ultrawide outputs.
- **Win.** Under 1 ms GPU and about 33 MB of card memory [guess]. **Risk:** medium: the interface memory-pool patch and HUD scaling were built around the 4K flag (`apps/larp/src/hooks.rs:141`). **Effort:** M.

### 3.3 Pipeline stalls: barriers, submissions and waits between queues (top-10 item 4)

- **Where.**
  - Each title barrier call becomes one host `Barrier` call (`crates/larp-gpu/src/barriers.rs:1054`). The layer tracks no layouts of its own, so redundant title transitions pass through; buffer entries become one global barrier each, never merged (`crates/larp-gpu/src/barriers.rs:849`).
  - A legacy transition becomes its own one-entry call (`crates/larp-gpu/src/list.rs:967`).
  - The title's pipeline sync becomes a full ALL → ALL global barrier (`crates/larp-gpu/src/barriers.rs:1139`), which drains the pipeline.
  - Each group of each title submission is its own `ExecuteCommandLists` followed by a `Signal` (`crates/larp-gpu/src/host.rs:9009`), with extra groups at lists that another queue may wait for, and copy-queue submissions ahead of them for the refreshed memory.
- **Evidence.** At Quality the card was idle about 6.7 ms a frame between lists while otherwise saturated [earlier]. AMD's RDNA guidance says to minimise barriers per frame, batch them into one call, avoid read-to-read barriers and minimise command-buffer submissions [published]. Barrier calls cost 40 ms/s of CPU and 21 ms/s inside the driver [measured]; the cost that matters here is on the card.
- **Measure.** A Radeon GPU Profiler capture shows barrier and sync time per pass directly. In the layer, count per frame: host `Barrier` calls, full barriers, `ExecuteCommandLists` calls and cross-queue waits. Those counters exist only in diagnostics builds today (`crates/larp-gpu/src/queues.rs:222`); print them at INFO under `LARP_CARD_TIMES`.
- **Fix.** In order of safety: merge identical global barriers within a call; batch a legacy barrier array into one call; skip submitting lists that recorded nothing (upstream `d964563`); take upstream's `zeref/gpu-barriers-dedup-kept` and the queue-coalescing half of `zeref/perf-gpu-queues-barriers-card-mvfg` (both described from commit subjects only). Only then ask whether each pipeline sync needs a full barrier.
- **Win.** 1-4 ms at Quality [guess, bounded by the 6.7 ms]. **Risk:** medium: barrier semantics for acceleration structures and cross-queue order. **Effort:** M.

### 3.4 Extra loads and non-uniform handles in emitted shaders (top-10 item 5)

- **Where.** The binding scheme adds dependent loads before the real access [code]:

  | Access | Added work | Site |
  |---|---|---|
  | Any descriptor reached through a table | one load from the table buffer, then a heap handle | `crates/larp-shader/src/emit/lower.rs:10224` |
  | Any view index | an unsigned minimum against the null slot | `crates/larp-shader/src/emit/shader.rs:729` |
  | A buffer through a table or the heap | one more load from the shifts buffer, then add, compare and select on every offset | `crates/larp-shader/src/emit/lower.rs:10034` |
  | A buffer picked from the heap | one more load from the strides buffer | `crates/larp-shader/src/emit/lower.rs:9964` |
  | Title memory by address | a page-directory load, a guarded store, a non-uniform heap handle | `crates/larp-shader/src/emit/lower.rs:4527`, `:4590` |
  | A buffer size query | its own non-uniform handle, on every vendor | `crates/larp-shader/src/emit/lower.rs:9367` |
  | A pixel-shader heap index on AMD | a first-lane read (the `heap_first_lane` workaround) | `crates/larp-shader/src/emit/shader.rs:719` |
  | A joined descriptor on AMD | no widening, so a non-uniform handle | `crates/larp-shader/src/emit/lower.rs:9508` |

- **Evidence.** None measured. The module's passes are exact and do no register-pressure work (`crates/larp-shader/src/emit/bitcode/opt.rs:70`). One pass hoists table reads to a dominating block; whether the driver then turns them into scalar loads is UNVERIFIED without disassembly. Non-uniform handles make the driver emit a loop over distinct indices.
- **Measure.** Radeon GPU Profiler instruction timing on the heaviest compute pass; RGA disassembly for the count of loops over distinct indices.
- **Fix.** Fold the shift into the table entry so one 8-byte load gives slot and shift; skip the shift where the host guarantees alignment; revisit the AMD-only non-widening on RDNA 2 specifically, since the crash it avoids was reported on an RX 9070 XT.
- **Win.** Unknown. **Risk:** medium (cache rebuild, AMD compiler crashes). **Effort:** M.

### 3.5 `GLOBAL_TABLE_LOCK` (top-10 item 6)

- **Where.** `apps/larp/src/hooks.rs:1055` declares one mutex for all of the title's global blocks. The replacement for the title's two bind functions takes it (`apps/larp/src/hooks.rs:1090`, falling back to a blocking lock at `:1102`) and holds it while the title's original function rewrites the block's shared table.
- **Why it exists.** The title takes no lock there; on the console the card reads the entries after every rewrite. The layer reads them as each draw is recorded, so a draw on one thread could meet another thread's rewrite and read a null entry for a frame. The lock is a correctness fix and must stay in some form.
- **Evidence.** 251 blocked acquisitions a second, 4.30 ms each on average: 1,080 ms of recording-thread time blocked per second [measured, previous executable]. A 4 ms wait means the holder spends milliseconds inside the title's rewrite, which itself runs the layer's view-creation path (section 3.8), so every lock taken there is held under this one.
- **Not explained by seqlock sleeps.** The same trace shows about 10 sleeps a second in the record seqlock (3.8, R7), about 3 ms each: 30 ms a second in all. Even if every one happened in a lock holder with seven threads queued behind it, that is under a fifth of the blocked time.
- **Measure.** The code already counts first binds and collisions (`GLOBAL_TABLE_COUNTS`), but logs them at debug. Print both with the frame line. In a trace: wait analysis on `global_table_bound_gfx`.
- **Fix.** One lock per block, indexed by the block number the function already computes, in place of one for all blocks. Two threads rewriting different blocks then no longer wait for each other; two threads at the same block still do, which is the case the lock is for. Shortening section 3.8 shortens every hold as well.
- **Win.** Up to the blocked time, as a shorter recording span. The wall effect is unmeasured, and the trace is from the older executable.
- **Risk.** Medium. A block's setter may bind another block (the code has a thread-local flag for it); with per-block locks two threads nesting in opposite orders could deadlock. A nested bind needs a rule that cannot wait in a cycle.
- **Effort.** S-M.

### 3.6 The heap feed's lock (top-10 item 7)

- **Where.** `heapfeed::written` (`crates/larp-gpu/src/heapfeed.rs:484`) runs on whichever title thread announces a write to the graphics heap. It takes the global feed lock (`crates/larp-gpu/src/heapfeed.rs:501`) and, holding it, copies the bytes into write-combined upload memory (`crates/larp-gpu/src/heapfeed.rs:309`) and queues the copy. It reads the clock twice per call (`crates/larp-gpu/src/heapfeed.rs:502`, `:545`).
- **Evidence.** 2,109 contended waits a second, 672 ms blocked per second [measured]. Under the announcing entry point: 101 ms/s in `written`, of which 19 is contention spinning, 18 the copy and 15 `Instant::now` [measured].
- **Measure.** `HELD_US` is counted in every build (`crates/larp-gpu/src/heapfeed.rs:286`).
- **Fix.** Cut the piece and reserve the queue position under the lock; copy outside it; mark the entry ready; make the send wait for entries not yet ready. The documented rule that a later copy of the same bytes holds later bytes has to be kept, for example with sequence numbers. Upstream `73c684b` (#1602) reworks the same function (coalesced regions, lock-free metadata); read it before writing a local version.
- **Win.** Less waiting, not fewer bytes. **Risk:** medium (ordering). **Effort:** M.

### 3.7 The per-draw recording path (top-10 item 8)

`State::bind` (`crates/larp-gpu/src/draw.rs:3030`) is the hottest function in the layer: 682 ms/s inclusive [measured]. Heaps, root signature and pipeline are already dirty-tracked (`crates/larp-gpu/src/draw.rs:3048`, `:3068`, `:3082`). The cost is in what is not, and in three keys that invalidate far more than they need to.

| # | What | Where | Fix | Win [guess] | Risk | Effort |
|---|---|---|---|---|---|---|
| A1 | Every title buffer copy in a list clears the list's whole "refreshed" set and bumps its epoch. Every later bind then re-walks every buffer view, queues new refresh steps and re-sends vertex and index buffers | `crates/larp-gpu/src/host.rs:11066`, `:11067` → `crates/larp-gpu/src/draw.rs:1329`, `:5488`, `:5521`, `:2888` | Make the epoch range-aware: keep read bits and refreshed keys whose range does not meet a copied range | part of `list_entry` (176 ms/s) and the owed walk (56 ms/s) | Medium | M |
| A2 | The 64-slot memo of each list is wiped whenever any thread changes any host copy; a miss takes the process-wide `BUFFERS` read lock | `crates/larp-gpu/src/draw.rs:570`, `:634`; `crates/larp-gpu/src/descriptor/stage.rs:596`; `crates/larp-gpu/src/shadow.rs:3367` | Drop only the slots that meet a changed range (`stage::changes_in` already exists) | `Memo::find` (22 ms/s) and part of `bind` | Low-medium | M |
| A3 | Root constant-buffer and buffer views are looked up, refreshed and asked for their GPU address through COM on every draw, with no "unchanged" key | `crates/larp-gpu/src/draw.rs:3466`, `:3473`, `:1869` | Cache per root parameter as the vertex and index path does (`crates/larp-gpu/src/draw.rs:2888`); cache the buffer's GPU address, which never changes | a slice of `bind`'s 195 ms/s self time | Low | S-M |
| A4 | Every use of a writable view declares its writes again; the submission then searches linearly per step under the submission lock | `crates/larp-gpu/src/draw.rs:7062`; `crates/larp-gpu/src/host.rs:11272`, `:6285`, `:12013` | A set of (copy, address, length) like the one refreshes already have (`crates/larp-gpu/src/host.rs:11238`) | part of the "preparing" slope | Low | S |
| A5 | The fast path that remembers held copies has eight places | `crates/larp-gpu/src/host.rs:2199` | Raise to 64-128 | most of `hold_copy` | Very low | S |
| A6 | Viewports, scissors, blend factor, stencil reference and topology go to the driver with no "same as last" check; render-target and depth views are created anew on every target change | `crates/larp-gpu/src/draw.rs:7283`, `:2284`; `crates/larp-gpu/src/host.rs:10333`, `:10350` | Port upstream `54bf91a` (#1557); cache target views per (resource, description) | unknown share of the driver's 240 ms/s | Low | S-M |
| A7 | A stage's table words are rewritten into scratch memory on every bind, under the list's scratch mutex, even when unchanged | `crates/larp-gpu/src/draw.rs:5212`, `:5207`; `crates/larp-gpu/src/host.rs:11420` | Reuse (chunk, offset) while nothing moved | small | Low | S |
| A8 | Counters shared by all recording threads are written on every draw; a global mutex is taken for some draws when frame generation is on | `crates/larp-gpu/src/draw.rs:1596`, `:6413`; `crates/larp-gpu/src/hudless.rs:128` | Per-thread counters summed at the frame line | small | None | S |
| A9 | Single view slots are handed out under one mutex per heap, with a linear scan | `crates/larp-gpu/src/descriptor/host.rs:1029`, `:1039`; `crates/larp-gpu/src/draw.rs:1410` | Larger per-thread batches, or a bitmap | part of the unattributed lock contention | Medium | M |
| A10 | Per-draw DRED markers: a `format!`, a UTF-16 vector, `SetMarker` and a string pushed per draw | `crates/larp-gpu/src/host.rs:10970`, `:10979`, `:2853` | Keep `gpu_debug=off` for play (already so). If kept on: encode once per pipeline | 179 ms/s in the trace; fps effect within noise [earlier] | None | S |

- **Measure.** The slope of frame time against draws is the bound: 0.55 ms per 1,000 draws from every cause together. To split `bind`, use a Tracy build with `LARP_TRACY_FINE=1`; zones exist at `crates/larp-gpu/src/draw.rs:3031` and `crates/larp-gpu/src/shadow.rs:1830`, and one is missing around the table lists. With `LARP_CARD_TIMES=1` a release build prints the table-fill counters (`crates/larp-gpu/src/tablefill.rs:484`).
- **Upstream.** `zeref/perf-cpu-recording-and-shadow-hotpaths` (a larger per-thread shadow cache, batched barrier tracking) and the lock-free lookups #1526, #1537, #1566 and #1576 work on the same paths (described from commit subjects only).

### 3.8 The descriptor write path (top-10 item 9)

| # | What | Where | Fix | Risk | Effort |
|---|---|---|---|---|---|
| R1 | Creating one placed texture view takes 6-8 global mutexes: the object lookup runs about three times (two locks each), then the placed-texture table, then the texture registry | `crates/larp-gpu/src/descriptor.rs:1646`, `:1665`, `:1672`; `crates/larp-gpu/src/resource.rs:2885`, `:3233`; `crates/larp-gpu/src/descriptor/host.rs:1877`, `:1908` | Look the object up once and pass it down; give `not_shown` the atomic early-out its sibling has (`crates/larp-gpu/src/texevents.rs:1669`); turn `LARP_TEXTURE_AT_CACHE` on by default after an A/B | Low-medium | S-M |
| R2 | Re-making a slot retires the old resource even when it is the same one: a reference, a boxed allocation and the global retire lock each time | `crates/larp-gpu/src/descriptor/host.rs:1525`; `crates/larp-gpu/src/host.rs:1071` | The same-pointer check `keep_shown` already has (`crates/larp-gpu/src/descriptor/host.rs:1551`) | Low | S |
| R3 | Every placed view is fully re-made after creation, buffers included; the workaround it serves is about textures | `crates/larp-gpu/src/descriptor.rs:1772` | Re-make only texture views | Low-medium | S |
| R4 | Each staged buffer view finds its host copy twice | `crates/larp-gpu/src/descriptor/host.rs:2682`, `:2356` | Return what the first lookup found | Low | S-M |
| R5 | The per-thread cache of lookup answers covers only the fed heap; every other lookup takes the shared read lock and a 64-step range scan | `crates/larp-gpu/src/shadow.rs:4445`, `:4139`, `:3445` | Cache every non-object answer | Medium | S |
| R6 | Looking up a table-entry view takes the global views mutex; sampler tables still do this per entry per draw | `crates/larp-gpu/src/descriptor.rs:1523`; `crates/larp-gpu/src/draw.rs:4950` | Make the views table readable without the lock; stage samplers like views | Medium | M |
| R7 | The record seqlock sleeps 1 ms after 2,048 spins, in one caller with a slot-stripe mutex held, and nothing counts the sleeps in release. The trace shows 8.4 such sleeps a second under `staged_record` and 1.2 under `make_from`, lasting about 3 ms each [measured, previous executable, which very likely already had the 2,048-spin budget: UNVERIFIED] | `crates/larp-gpu/src/descriptor.rs:1339`, `:1378`; `crates/larp-gpu/src/descriptor/host.rs:1740`, `:1757` | Add a release counter to confirm it on the installed build; then widen the 64 stripes (`crates/larp-gpu/src/descriptor.rs:1298`). Ten 3 ms stalls a second on recording threads are a frame-time and hitch cost | Low | S |

- **Evidence.** `create_placed_srv` is 90 ms/s as an entry point; `shadow::found` waits on the read lock 30 times a second for 1.8 ms each [measured]. The retire counters are always on (`crates/larp-gpu/src/host.rs:1063`) and the log shows 1,448-2,054 "objects waiting for a submission" [measured].
- **Win.** R1-R5 together: 0.5-1 s of thread-CPU per 50 s and shorter holds of the lock in 3.5 [guess]. All of this section was read, not measured.
- **A full 1:1 host heap is not the answer.** Title slots already map 1:1 up to slot 606,782; past it they read a null slot (`crates/larp-gpu/src/descriptor/host.rs:366`, `play.log:72`), and the replacement shaders hard-code the portable slot numbers. The title fills its transient tables by copying records in its own code with no device call (`crates/larp-gpu/src/tablefill.rs:93`), so there is no moment at which to mirror them.

### 3.9 Submission: the lock, the settles and what cannot be seen

- **The submission lock.** `Host::submit` holds one lock (`crates/larp-gpu/src/host.rs:9460`) from planning through `ExecuteCommandLists`. Under it run the write-watch query, every list's deferred steps, the refresh copy of title memory (`crates/larp-gpu/src/host.rs:9729`), the snapshots of ranges shaders may write (`crates/larp-gpu/src/host.rs:9742`) and the sends. Mean 2.06 ms a frame [measured]. Moving per-list work ahead of the lock is possible but high risk: the lock's own comment ties snapshots and write ranges to it. Take upstream `e33e369` (#3986), which moves a table sweep out from under it, first.
- **Settles.** A submission waits for everything in flight when a list holds a step that runs title code, when preparing reads memory a flight may write, at 256 host lists in the air (`crates/larp-gpu/src/host.rs:4114`), and at title fence waits. Every `CopyMemoryToMemoryX` with title addresses makes such a step (`crates/larp-gpu/src/list.rs:1813`, `crates/larp-gpu/src/host.rs:5583`). Each settle is a drain of the card.
- **The measurement gap.** The counts of each settle reason are computed in release and logged at debug (`crates/larp-gpu/src/host.rs:6011`). How often the card is drained per frame is therefore UNVERIFIED. Promoting that line and the card-clock line (`crates/larp-gpu/src/host.rs:1627`) to INFO is a few lines and answers the first question of any future log.
- **Fix for the copy step.** Express it as a copy with explicit ranges, as `defer_copy` does, so the range check replaces a full settle. **Risk:** medium. **Effort:** M.

### 3.10 Pipelines and start-up (top-10 item 10)

- **Warm start.** The log shows `made=107593 held_ms=17519` (`play.log:221`): 93,827 listed pipelines plus 13,766 quad-mask variants. A graphics pipeline nobody has drawn yet is passed over only after both stages are translated, the root signature is serialised and created (`crates/larp-gpu/src/pipeline/host.rs:751`, `:1293`), each stage's DXIL is copied for hashing (`crates/larp-gpu/src/pipeline/host.rs:1247`) and the blob's file is checked; then `crates/larp-gpu/src/pipeline/blobs.rs:670` returns early. Roughly 100,000 root signatures are created to compute a file name.
  - **Fix.** Persist a "title key → blob name" index keyed by the shader-cache build key and skip the work for pass-overs; or memoise root signatures by blob hash (upstream `ecbd66e`, #2007, does this in a much larger change).
  - **Measure.** The "host pipelines: all made" statement carries the translation seconds and made/loaded counts (`crates/larp-gpu/src/pipeline/make.rs:1779`), but that line is not in this `play.log`, so how the 17.5 s splits is UNVERIFIED. A Tracy build has zones for the pipeline and the blob read.
  - **Win.** Most of the 17.5 s [guess]. **Risk:** low. **Effort:** M.
- **Variants queued by guess.** The 13,766 variants come from a target-set heuristic (`crates/larp-gpu/src/pipeline/make.rs:1191`, `:1196`); a comment in the same file records 451 pipelines with a drawn variant in one run. Queue the recorded ones first and the heuristic ones in the background. **Effort:** S.
- **Repeated unpacking.** Each shader's code blob is inflated at least twice even on a cache hit (`crates/larp-gpu/src/pipeline.rs:407`, `crates/larp-shader/src/emit/by_hash.rs:465`), and again for each compute pipeline the title creates (`crates/larp-gpu/src/pipeline.rs:457`). This is start-up CPU only; the trace shows no shader inflate during play. Decode once per shader. **Effort:** S.
- **Blobs, not a pipeline library.** Compiled pipelines go back to the driver as cached blobs (`crates/larp-gpu/src/pipeline/host.rs:1036`). AMD's guidance prefers pipeline libraries for the driver's fast path [published]. The module's header says the library was replaced because it is rewritten whole at every save (`crates/larp-gpu/src/pipeline/blobs.rs:10`). Blobs re-made at first draw took 0.3-30 ms each [earlier]. Worth one experiment with a library per bucket; not a known win.
- **Builds on the title's thread.** With `pipeline_wait=8`, a pipeline that is not ready when drawn waits within the shared per-frame budget (`crates/larp-gpu/src/pipeline/make.rs:589`) unless it is "lasting": a compute pipeline or one of the bake shaders (`crates/larp-gpu/src/pipeline/make.rs:250`). Lasting pipelines take the unbudgeted waits, which can build the pipeline on the calling thread with no time limit. This is by design for correctness and is a hitch source only when the list is incomplete.
- **Workers.** The default is capped at eight on AMD because the driver's compiler crashed under parallel load (`crates/larp-gpu/src/pipeline/make.rs:1665`). The user runs 32 (`compile_threads=max`, `play.log:51`). That is the user's choice and the log shows no failure; note it if compiler crashes appear.

### 3.11 Memory and residency

- **Thousands of committed resources.** Host copies of title memory stay committed resources (`crates/larp-gpu/src/heaps.rs:22`); the log shows 6,148 alive in 809 MB. Upstream `45ea36c` (#1717) places small copies in shared heaps and reports each committed copy costing "about 1-3 ms" on the render thread of an RTX 5060 [commit message]. **Win:** fewer hitches at streaming bursts; UNVERIFIED here. **Risk:** medium. **Effort:** M.
- **No residency calls at all.** Nothing in the Rust code calls `MakeResident`, `Evict` or `SetResidencyPriority`. On a 16 GB card at 1440p this is unlikely to bind in Series S mode. Upstream `6308c71` (#1450) adds tiered priorities; consider it for Series X mode.
- **Sharing is decided by the host's budget, not the console.** The alias pool is shared only under a 10 GiB budget (`crates/larp-gpu/src/cardmem.rs:279`), so on this card it never is, and the larger Series X pool costs a host copy per resource. The module's own notes give 1,072-1,645 MiB unshared against 387 MiB shared.
- **CPU reads of write-combined memory.** For windows mapped in GPU-upload memory the snapshot, compare and merge read card memory with the CPU (`crates/larp-gpu/src/shadow.rs:2344`, `:1100`, `:2485`). AMD's guidance is never to read such memory [published], and the layer's own debug line says each megabyte costs tens of milliseconds (`crates/larp-gpu/src/host.rs:13185`). The volume per frame is logged at debug only: UNVERIFIED. A plausible hitch source. **Fix:** keep a CPU twin or compare on the card. **Risk:** medium. **Effort:** M.
- **Kernel calls under locks.** A write-watch miss calls `GetWriteWatch` while holding the journal's write lock (`crates/larp-gpu/src/watch.rs:361`, `:386`); guarded pages are re-protected under one global mutex (`crates/larp-gpu/src/watch.rs:765`). The kernel is 8.8% of samples; its split is UNVERIFIED.
- **`LARP_RT_WHOLE=1` in the user's launcher.** With it the ray-tracing structure memory and position pool are whole buffers instead of reserved ones mapped tile by tile (`crates/larp-gpu/src/sparse.rs:216`, confirmed at `play.log:193`). The code comment describes the switch as a frame-capture aid. It also happens to follow AMD's rule "Never place high traffic resources in Tiled/Sparse" [published] and removes tile mapping at submission for those buffers. Whether it is faster or slower on this card has not been measured; it costs memory. Worth one A/B.

### 3.12 HLE: storage, audio and small waits

- **DirectStorage emulation.** There is no Windows DirectStorage runtime and no GPU decompression: `crates/larp-hle/src/modules/dstorage.rs` decompresses on the CPU.
  - Inflate is 196 ms/s on background workers [measured]. Results that are zlib-only are never kept in the store (`crates/larp-hle/src/modules/dstorage/store.rs:548`).
  - One worker per logical CPU, 32 here, at normal priority (`crates/larp-hle/src/modules/dstorage.rs:449`); 2,554 worker wake-ups a second suggest every worker is woken for each job [measured].
  - 695 synchronous reads a second at 1.34 ms each [measured].
  - **Upstream fixes missing here:** `447b9cb` (#3951, a file handle per worker; "read time per request 0.54 -> 0.12 ms, Submit-to-completion p99 329 -> 89 ms"), `a9a94f5` (#1549, head-of-line blocking and a worker cap), and the read merging on `perf/dstorage-merge-amd` ("145,611 / 174,473 disk reads with it off, 79,458 with it on ... same fps").
  - **Win.** Streaming latency and pop-in, and less competition for the recording threads; not steady frame rate. **Risk:** low. **Effort:** M to port in order.
- **Audio.** Opus is decoded with a pure-Rust decoder on the title's own audio thread (187 ms/s), with a fresh zeroed 46 KB buffer per packet (`crates/larp-hle/src/modules/apu.rs:613`). The XMA output loop pops one sample at a time (`crates/larp-hle/src/modules/audio.rs:972`). With five of 32 logical CPUs busy this does not starve rendering. **Win:** CPU only. **Effort:** S.
- **A thread per delayed callback.** Each delayed task-queue submit spawns an operating-system thread that sleeps (`crates/larp-hle/src/modules/xasync.rs:247`). Frequency UNVERIFIED. One timer thread would do. **Effort:** S.
- **Input polling.** `gameinput::sdl::run` wakes 650 times a second [measured]. Harmless, but it is a 1.5 ms polling loop on a machine whose timer is already at 1 ms (`crates/larp-hle/src/runtime.rs:210`).

### 3.13 The present path

One copy of the 2560x1440 scene and one triangle sampling the interface plane (section 3.2). The present lock is held across the whole present but there is one presenting thread. Since `51f96c1` the plane-size log path takes a static mutex and builds a vector on every present; small, but it is per frame and exists only to notice a change. Nothing else here is worth ranking.

---

## 4. Code cleanup

### 4.1 Safe to remove now

| What | Where | Why it is safe |
|---|---|---|
| Documentation rows for switches no code reads: `LARP_LOOP_EXIT`, `LARP_JOIN_EDGES`, `LARP_PIPELINE_BLOBS`, `LARP_KEEP_DRAWN_PIPELINES`, `LARP_KEEP_GRAPHICS_PIPELINES`, `LARP_PIPELINE_HOLD_PRIORITY`, `LARP_WORKER_STACK_MB`, `LARP_PRELOAD` | `docs/environment-variables.md:111`-`:126` | They arrived with a documentation merge from the upstream AMD line. Setting them does nothing here, which misleads anyone tuning. Either port the features (3.1) or delete the rows |
| `LARP_HOST_WAVE` in the cache-key list | `crates/larp-shader/src/lib.rs:62` | Nothing reads it; the real switch is `LARP_HOST_MAX_WAVE` (`crates/larp-gpu/src/host.rs:1953`). Removing it changes the cache key once |
| Stale comment: the sweep settles "once every second and a half" | `crates/larp-gpu/src/host.rs:3951` | The constant is 5,000 ms (`crates/larp-gpu/src/host.rs:4814`) and the sweep no longer drains behind flights |
| Stale comment: `RELEASING` "is held for the whole pass" | `crates/larp-gpu/src/queue.rs:72` | Speculative passes now `try_lock` (`crates/larp-gpu/src/queue.rs:482`) |
| `DARNER_DSTORAGE_*` aliases beside `LARP_*` | `crates/larp-hle/src/modules/dstorage.rs:451` | A leftover name from another project; keep one spelling |
| Double normalisation of a placed view's description | `crates/larp-gpu/src/descriptor.rs:1655`, `:821` | The second repeats the first on the same value |

### 4.2 Safe to remove after one A/B each

The five default-on switches in `crates/larp-gpu/src/perf_flags.rs:20`-`:46` each keep an old path beside the new one. Run once with each set to `0`; if nothing regresses to justify keeping it, delete the old branch.

| Switch | Old path kept at |
|---|---|
| `LARP_OPT_COPY_BATCH` | `crates/larp-gpu/src/host.rs:9758`, `:7020`; `crates/larp-gpu/src/heapfeed.rs:1631` |
| `LARP_OPT_LIST_REUSE` | `crates/larp-gpu/src/host.rs:10480`, `:10753`; `crates/larp-gpu/src/list.rs:329` |
| `LARP_OPT_RELEASE_HELD` | `crates/larp-gpu/src/queue.rs:471`-`:508`; `crates/larp-gpu/src/host.rs:1162`, `:1188` |
| `LARP_OPT_VIEW_MIRROR` | `crates/larp-gpu/src/descriptor/host.rs:560`, `:1379`, `:2000` |
| `LARP_FAST_HEAP_TABLES` | `crates/larp-gpu/src/draw.rs:3492` |

`LARP_TEXTURE_AT_CACHE` (from `51f96c1`) is the opposite case: default off but safe by construction, because the table it fronts is append-only. Turn it on by default after an A/B.

### 4.3 Workarounds that may no longer be needed

| What | Where | Status |
|---|---|---|
| `LARP_BVH_FENCES` | `crates/larp-shader/src/emit/lower.rs:2131` | With host ray tracing the builder pipelines it guards are never made (`crates/larp-gpu/src/pipeline.rs:458`), yet it is still part of the cache key. Dead in practice |
| A separate non-uniform handle for every size query, on every vendor | `crates/larp-shader/src/emit/lower.rs:9367` | An AMD compiler crash fix applied to NVIDIA and Intel too. Gate it on AMD |
| The eight-worker cap on AMD | `crates/larp-gpu/src/pipeline/make.rs:1665` | The user runs 32 workers. Re-test on driver 26.11.2 and lift or keep with evidence |
| The glass prepass left out on AMD | `crates/larp-gpu/src/pipeline/make.rs:1790` | Costs a visible effect (`play.log:52`). Re-test the compile on 26.11.2 |
| `heap_first_lane`, non-widening, `no_live_quads` | section 5.6 | Each was found on a specific card and driver. None has a recorded re-test on RDNA 2 with 26.11.2. Do not remove without one |

### 4.4 Duplicated paths

- Three zlib inflate loops: `crates/larp-hle/src/modules/dstorage.rs:1056`, `crates/larp-shader/src/native.rs:462`, `crates/larp-game/src/sgd5.rs:32`.
- Two frame-generation pacing routes for FSR (the layer's pacer and AMD's swap chain) plus Intel's for XeSS. Three presenters are a maintenance cost; choose after the measurement in 3.2.
- Two implementations of "keep drawn pipelines": this fork's `LARP_KEEP_DRAWN` and upstream's `LARP_KEEP_DRAWN_PIPELINES`. The documentation describes upstream's.

### 4.5 Over-wide locks

| Lock | Where | Verdict |
|---|---|---|
| `GLOBAL_TABLE_LOCK` | `apps/larp/src/hooks.rs:1055` | One for all blocks; narrow per block (3.5) |
| The feed lock | `crates/larp-gpu/src/heapfeed.rs:501` | Held across a copy (3.6) |
| The submission lock | `crates/larp-gpu/src/host.rs:9460` | Held across copies, snapshots and kernel queries (3.9) |
| The views mutex | `crates/larp-gpu/src/descriptor.rs:1523` | Taken for every table-entry read (3.8) |
| The write-watch journal | `crates/larp-gpu/src/watch.rs:361` | A kernel call under a write lock (3.11) |
| The frame-generation "seen" mutex | `crates/larp-gpu/src/hudless.rs:128` | Global, taken on a draw path (3.7) |
| The single-slot allocator | `crates/larp-gpu/src/descriptor/host.rs:1029` | One per heap with a linear scan (3.7) |
| The list's deferred mutex during the step loop | `crates/larp-gpu/src/host.rs:11831` | Harmless: the list is not recording then |

### 4.6 Documentation and logging drift

- The code contains 190 distinct `LARP_*` names; `docs/environment-variables.md` documents 112.
- `CHANGELOG.md` stops at amd-4.3; the build is amd-4.6.1.
- With `xess_fg=2`, the `frame_generator=fsr`, `frame_generation=2x` and `antilag2` settings do nothing (`crates/larp-gpu/src/dlssfg.rs:1627`, `crates/larp-gpu/src/antilag.rs:182`), but the log still announces "frame generation by FSR at the start" (`play.log:22`). Say in the log which generator won.
- Counters on hot paths in release that only feed diagnostics: per-slot write counters (`crates/larp-gpu/src/descriptor/host.rs:1372`), the feed's per-event counters and clock reads (3.6). Gate them the way `tablefill` already is (`crates/larp-gpu/src/tablefill.rs:383`).

### 4.7 Checked and not dead

`passes.rs` and `passrec.rs` compile only with the diagnostics feature (`crates/larp-gpu/src/lib.rs:37`). Release builds have neither diagnostics (`apps/larp/Cargo.toml:29`) nor Tracy (`crates/larp-tracy/src/lib.rs:33`), so everything under those features is free in the shipped build. The per-list pipeline-name set (`crates/larp-gpu/src/host.rs:2270`) is used for device-removal reports.

---
## 5. SPIR-V and Vulkan instead of DXIL and D3D12

### 5.1 What exists today

- **The translator.** Console shaders are RDNA 2 (GFX10) machine code. The translator decodes them, builds an SSA form, and writes a DXIL module as LLVM 3.7 bitcode itself (`crates/larp-shader/src/emit/bitcode.rs:1`), with its own container hash (`crates/larp-shader/src/emit/container.rs:337`). About 12,000 lines are target-independent (decode, SSA, structurisation, resource tracking, wave analyses). About 17,500 are shaped by DXIL: the lowering (`crates/larp-shader/src/emit/lower.rs`, 12,765 code lines, about 138 `dx.op` call sites), the shader shell, the bitcode writer and the container.
- **Runtime compilers.** None for translation. 86 hand-written replacement HLSL shaders are compiled by dxc at build time (`apps/larp/build.rs:13`); the host's helper shaders use `D3DCompile` (`crates/larp-gpu/src/host.rs:2493`).
- **The host.** `larp-gpu` is about 116,000 lines; about 88,000 of them, in 54 files, import D3D12 directly: descriptor heaps, root signatures, enhanced barriers, DXR structures, pipeline streams, the upscaler and frame-generation integrations.
- **Linux.** The Windows executable runs under Proton, where vkd3d-proton turns D3D12 into Vulkan and its dxil-spirv turns the layer's DXIL into SPIR-V. The tree carries Wine-only adjustments for that path (for example `crates/larp-gpu/src/host.rs:1999`). No ref in the repository depends on a Vulkan crate, and no branch attempts a native Vulkan or SPIR-V backend.

### 5.2 Is there an incremental route through D3D12?

**No.**

- Microsoft's announcement makes SPIR-V input conditional on Shader Model 7: "Once Shader Model 7 is released, DirectX 12 will accept shaders compiled to SPIR-V", and says the transition "will take several years" [published, September 2024].
- The newest retail shader model is 6.10, shipped with Agility SDK 1.621 on 2 December 2026; that post and the 1.620/1.722 preview post do not mention SPIR-V or Shader Model 7 [published].
- So no shipping runtime, SDK or driver takes SPIR-V in `CreateGraphicsPipelineState`. This is an inference from the gate and the release history; no Microsoft page states it in one sentence.
- Mesa's `spirv_to_dxil` library can turn SPIR-V into DXIL (secondary sources only: UNVERIFIED). Emitting SPIR-V and converting it back would add a translation step and still end in the same DXIL front end of the same driver. It gains nothing.

### 5.3 What Vulkan offers on this card

From `vulkaninfo` on the target machine (Adrenalin 26.11.2, Vulkan 1.4.315, conformance 1.4.0.0, "AMD proprietary shader compiler") [measured], set against D3D12 and against what the layer needs.

| Feature | This driver | Against D3D12 | What it would buy the layer |
|---|---|---|---|
| Subgroup (wave) operations, including rotate and uniform control flow | Exposed for graphics and compute stages | Roughly equal to Shader Model 6 wave operations | Nothing new |
| Wave size control | Lanes 32-64, default 64; a required size can be set for **compute only** | The same: `[WaveSize]` is compute-only in the specification | Nothing. The translator already declares the console's lane count on compute (`crates/larp-shader/src/emit/lower.rs:2816`). The pixel and mesh programs it refuses for cross-lane operations (`crates/larp-shader/src/emit/lower.rs:6297`, `:6300`) would stay refused |
| Maximal reconvergence | Yes | D3D12 gives no formal guarantee | A guarantee for code that relies on the console's execution mask. Whether any current translation relies on unspecified behaviour is UNVERIFIED |
| Quad control, demote to helper | Yes | Close: Shader Model 6.7 has the quad tests, and `discard` already demotes | An explicit terminate. Small |
| `VK_EXT_descriptor_buffer` | Yes | No equivalent | Descriptors as bytes in GPU memory, the closest thing to the console's record tables. It would replace the host heap and its slot bookkeeping, but each console record still has to be turned into a host descriptor and each buffer view still needs its host copy refreshed |
| `VK_EXT_descriptor_heap` | Not exposed | Would mirror the D3D12 heap model | Nothing today |
| `VK_EXT_mutable_descriptor_type` | Yes | Equal to a CBV/SRV/UAV heap | Nothing new |
| Buffer device address | Yes | No equivalent: DXIL cannot dereference a GPU address | The main shader-side gain in principle: a 64-bit pointer load in place of a directory load and a non-uniform handle (`crates/larp-shader/src/emit/lower.rs:4527`). It only applies if title memory is laid out 1:1 in one host range, which is a new memory model for the host, not a backend switch |
| Sparse binding and residency | Yes | Equal to reserved resources | Nothing new; AMD's warning about sparse for busy resources applies to both |
| Timeline semaphores | Yes | Equal to fences | Nothing new |
| Graphics pipeline library, shader objects, pipeline binaries | All yes | D3D12 has blobs and libraries, and since Agility 1.620 "Partial Graphics Programs" | Compiling each stage once and linking would suit 107,593 pipelines built from far fewer shaders. The D3D12 feature should be tried first |
| Device-generated commands | Yes | `ExecuteIndirect` is close | Nothing the layer needs |
| `VK_AMD_shader_ballot`, `gcn_shader`, `trinary_minmax`, `explicit_vertex_parameter` | Yes | Reachable in D3D12 only through AMD's AGS extensions (UNVERIFIED) | A closer 1:1 mapping of some console instructions (three-way min/max, bit count under mask, swizzles). Saves a few emulation instructions |
| `VK_AMD_shader_info` | Yes | No in-API equivalent | Possibly disassembly from the running driver. The specification makes it optional; untested on 26.11.2 |
| `VK_AMD_anti_lag` | Yes | Anti-Lag 2 SDK | Equal |
| Ray query, acceleration structures | Yes, with indirect builds | Equal to DXR 1.1 inline; indirect builds are preview-only in D3D12 | Parity |
| Mesh shaders, variable-rate shading | Yes | Equal | Parity |
| Present timing: `present_wait`, `present_id`, swap-chain maintenance | Not exposed | DXGI has a waitable swap chain | A loss for pacing |
| GPU decompression extensions | Not exposed | DirectStorage GPU path | Irrelevant: the layer decompresses on the CPU |

### 5.4 What would be lost or rebuilt

| Area | On a Vulkan host |
|---|---|
| XeSS frame generation and XeLL | **Lost.** Both developer guides list DirectX 12 only [published]. This is the generator the user runs today. XeSS upscaling supports Vulkan |
| FSR upscaling and frame generation | Kept as of FSR SDK 2.4 (October 2026), which brings Vulkan to parity, including 4.1.2 on RX 6000 [published]. The integration would be rewritten; the generator replaces the application's swap chain |
| Anti-Lag 2 | Kept through `VK_AMD_anti_lag` |
| DLSS, DLSS frame generation, Reflex | Per-feature Vulkan support was not confirmed: UNVERIFIED. Matters for the fork's NVIDIA users, not for this card |
| DirectStorage | Nothing lost. The layer's implementation is a CPU emulation (3.12) |
| The swap-chain proxy and the layer's pacer | Rebuilt on Vulkan's window-system layer, with no waitable object on this driver |
| Crash diagnosis | PIX and DRED are D3D12-only. The layer's "learn from a device removal" mechanism would move to `VK_EXT_device_fault` (no vendor binary here) and buffer markers |
| The AMD compiler workarounds | Re-qualified one by one against another compiler front end (5.6) |
| 86 replacement shaders and the host's helper shaders | Recompiled with dxc to SPIR-V with binding annotations, or rewritten |
| The host | About 88,000 lines in 54 files |
| Windows driver quality for this workload | UNVERIFIED either way. No public data compares D3D12 and Vulkan draw overhead on current AMD Windows drivers. vkd3d-proton's own documentation treats native Windows as a developer-testing case and recommends RADV for AMD |

### 5.5 The CPU and GPU arguments, with the evidence

- **CPU.** AMD's D3D12 driver is 4.9% of the process's CPU and the D3D12 runtime 1.9%; the layer's own code is 31.7% [measured]. The layer's work is resolving console descriptor tables, keeping host copies of title memory current, and feeding the graphics heap. None of it is D3D12's doing and all of it would be needed under Vulkan. The ceiling of a host switch on the CPU side is under 7% of the process, and the realistic gain is near zero.
- **GPU.** The hoped-for lever was wave-size control; this driver gives Vulkan no more of it than D3D12 has. The remaining levers are a different compiler front end (possibly better or worse code from the same shaders; unknown), pointer loads (a memory-model project), and a formal reconvergence guarantee (correctness, not speed). Nothing measured says DXIL is what makes the card slow. The first candidate (3.1) is in the translator's own lowering and is fixed there.
- **Shared compiler.** Whether AMD's D3D12 driver and its Windows Vulkan driver share a compiler back end is UNVERIFIED. This audit does not rely on it in either direction.

### 5.6 The AMD workaround inventory

| # | Workaround | Where | Cost | On another front end |
|---|---|---|---|---|
| 1 | `heap_first_lane`: pixel heap indices read from the first lane | `crates/larp-shader/src/emit/shader.rs:719` | one cheap read per handle | Re-test |
| 2 | `heap_nonuniform` for listed programs (RDNA 2 default: one program) | `crates/larp-shader/src/emit/lower.rs:2203` | loops over distinct indices in those programs | Carries over: the cause is the layer's own lowering |
| 3 | No widening of joined descriptors on AMD | `crates/larp-shader/src/emit/lower.rs:9508` | non-uniform handles | Re-test |
| 4 | Separate handle for size queries | `crates/larp-shader/src/emit/lower.rs:9367` | one extra handle per query, on every vendor | Re-test; gate on AMD meanwhile |
| 5 | `no_live_quads` for five programs plus a learned list | `crates/larp-shader/src/emit/mod.rs:468` | derivative differences at alpha-test edges | Already off under Proton, where it shows artifacts (`crates/larp-gpu/src/host.rs:1999`). UNVERIFIED on AMD's Windows Vulkan driver |
| 6 | Deferred discards (off) | `crates/larp-shader/src/emit/lower.rs:2180` | hours of compile on AMD per the docs | As 5 |
| 7 | BVH fences | `crates/larp-shader/src/emit/lower.rs:2131` | none with host ray tracing | Dead |
| 8 | Structured-exception guard around pipeline creation | `crates/larp-gpu/src/pipeline/blobs.rs:258` | negligible | Carries over |
| 9 | Eight-worker compile cap | `crates/larp-gpu/src/pipeline/make.rs:1665` | slower cold compile | Re-test |
| 10 | Glass prepass left out | `crates/larp-gpu/src/pipeline/make.rs:1790` | a missing visual | Re-test: a different front end may compile it |
| 11 | A mesh pipeline left out on RX 9000 | `crates/larp-gpu/src/pipeline/make.rs:1821` | missing geometry there | Re-test |
| 12 | Explicit interpolation mode for front-face | `crates/larp-shader/src/emit/mod.rs:1154` | none | Not applicable |
| 13 | Programs learned at a device removal | `crates/larp-gpu/src/shader_cache.rs` | a retranslate per program | The mechanism carries over |
| 14 | RDNA 2 detection by device id | `crates/larp-gpu/src/amdgen.rs` | none | Carries over |

A port does not retire this list; it trades a known list for an unknown one. The Linux line shows what the other list looks like: a structuriser fix so that vkd3d-proton's dxil-spirv finds a merge point (upstream `49e92e1`), a larger worker stack for its recursion, and a guard for a RADV crash.

### 5.7 Rework and routes

| Route | What it takes | Verdict |
|---|---|---|
| A. Convert the finished module to SPIR-V (as dxil-spirv does), keep the lowering | A SPIR-V writer (1,000-1,500 lines), a mapping of about 55 `dx.op` names and the LLVM instructions (2,500-3,500), and a structuriser that emits selection and loop merges (2,000-4,000). The last is the hard part: today's structuriser guarantees only reducibility (`crates/larp-shader/src/structure.rs:14`). 8,000-12,000 lines, 3-5 months [guess] | The cheaper shader route. Useless without a Vulkan host |
| B. Retarget the lowering behind a backend trait | About 138 `dx.op` sites and 1,200 builder sites abstracted | More invasive for the same result |
| C. A Vulkan host | The 88,000 D3D12-bound lines, the replacement shaders, the vendor integrations. 6-12 months [guess] | Required by A or B |
| D. Hybrid: Vulkan for rendering, D3D12 kept for presentation and XeSS FG | Two devices, shared textures across APIs, two sets of synchronisation | Complexity of both, benefits of neither. Not recommended |
| E. Measure Vulkan without writing it: the existing executable through vkd3d-proton on Windows | No code. Whether it loads for this application on Windows is UNVERIFIED, and frame generation would have to be off | Recommended as an experiment |

### 5.8 Recommendation

1. **Do not start a SPIR-V or Vulkan port.** No measurement points at D3D12 or DXIL as the limit; the incremental route does not exist; the generator in use would be lost; the cost is most of a year.
2. **Find out what the driver's compiler makes of the layer's DXIL.** The project has an unusual asset: the console's own RDNA 2 code for every shader. Compile the layer's DXIL for the 30 heaviest programs with Radeon GPU Analyzer (DX12 mode, RDNA 2 target), and compare instruction count, register count and loops over distinct indices with the console original. That measures the translation's overhead directly and ranks 3.1 and 3.4.
3. **Try route E once**, with frame generation off, as a GPU-time comparison on the same scene.
4. **Evaluate D3D12's Partial Graphics Programs** (Agility 1.620) for the pipeline count before considering Vulkan's pipeline libraries.
5. **Keep the door open cheaply.** Keep the 12,000 target-independent lines free of DXIL assumptions when touching them.
6. **Revisit when** D3D12 ships SPIR-V input; or step 2 shows the DXIL front end producing clearly worse code than the SPIR-V one for the same program; or XeSS frame generation stops mattering to the fork's users.

---

## 6. Upstream work this tree does not have

`upstream/main` (`4cca837`, 2026-12-08) is 732 commits ahead of `origin/main`; the merge base with `HEAD` is `f209756` (2026-12-06). None of the 42 upstream performance branches is an ancestor of `upstream/main`; one landed in another form. Descriptions below come from commit subjects and diff statistics unless a number is quoted, in which case it is from the commit message. Several depend on upstream code this tree lacks, so "port" often means taking prerequisites too.

**Already here.** `51f96c1` hand-ports `a9d77b8` (the 2,048-spin read budget, `crates/larp-gpu/src/descriptor.rs:1339`), `1b3a83d` (`LARP_TEXTURE_AT_CACHE`), `8a84753`, `de3ab30`, `dd93db6`, `56af558` and `7e0a7f0`.

| Priority | Commit or branch | What | Serves |
|---|---|---|---|
| 1 | `ca64b8f` on `upstream/release/amd-v1.2.4` | Loop exit and join edges (register pressure) | 3.1 |
| 2 | `54bf91a` (#1557) | Dedupe of fixed-function state calls | 3.7 A6 |
| 3 | `d964563` (#1230) | Skip submitting untouched lists | 3.3 |
| 4 | `e33e369` (#3986) | Descriptor stage sweep outside the submission lock | 3.9 |
| 5 | `zeref/gpu-barriers-dedup-kept` | Dedupe kept global barriers, collapse repeated full barriers | 3.3 |
| 6 | `73c684b` (#1602) | Heap feed: coalesced regions, lock-free metadata | 3.6 |
| 7 | `9a11900`, `e81f3a0`, `0db921c`, `419f724` (#1526, #1537, #1566, #1576) | Lock-free lookups on per-draw paths | 3.7 |
| 8 | `45ea36c` (#1717) | Small host copies in shared heaps ("about 1-3 ms each on an RTX 5060") | 3.11 |
| 9 | `447b9cb` (#3951), `a9a94f5` (#1549), then `perf/dstorage-merge-amd` | Storage: a file handle per worker, head-of-line fix, merged reads | 3.12 |
| 10 | `ed3d31d` (#1434) | Cap the snapshot pool, drop outside the lock (59 lines) | 3.11 |
| 11 | `6308c71` (#1450) | Tiered residency priorities | 3.11, Series X |
| 12 | `zeref/perf-cpu-recording-and-shadow-hotpaths` | Larger per-thread shadow cache, batched barrier tracking | 3.7, 3.8 |
| 13 | `zeref/descriptor-host-sparse-kept-store`, `perf/view-index-hash-20261206` | Stripe-locked kept store; hashed view index | 3.8 |
| 14 | `ecbd66e` (#2007) or its root-signature part | Cached root signatures, warm manifest (2,779 lines) | 3.10 |
| 15 | `dc8fb7b` (#2233) | Translation time ("wall 201.8 -> 122.9 s") | cold start |

**Handle with care.** `perf/shader-rcp-vecload-and-opt` (fast-math flags change results), `zeref/perf-gpu-fed-heap-scatter` (experimental, aimed at Wine), `zeref/perf-pipeline-packfile-mmap-blobs` (a new on-disk format), `zeref/hle-xmem-and-host-locking` (its lock change was reverted on the branch), and `feb3edc` (mimalloc: "median paired speedup of 1.25x" on a translation workload, "646 MB more" memory).

---

## 7. A path to FSR Quality in Series S and Series X mode

### 7.1 The target in numbers

- **Render size.** The layer snaps sizes to multiples of 16 (`crates/larp-gpu/src/dlss.rs:98`): Quality at 2560x1440 renders 1712x960, Balanced 1488x832, Performance 1280x720. Quality has 33% more pixels than Balanced.
- **Where the frame is now.** Balanced, Series S, XeSS FG: 32.15 ms [measured]. Quality has not been run on this build. Scaling by the earlier Balanced-to-Quality ratio (39.8 → 45.0 ms) gives 36-37 ms, about 27 fps [estimate].
- **Series X mode.** At FSR 4 Quality it ran at 20.9 fps against 25.0 in Series S mode on an older build, about 8 ms more a frame, with three freezes over 300 ms [earlier]. On this build that suggests about 45 ms [estimate].

| Tier | Target | Budget | Needed |
|---|---|---|---|
| A | Series S, Quality, 30 real fps (60 shown) | 33.3 ms | 3-4 ms |
| B | Series S, Quality, 40 real fps; or Series X, Quality, 30 real fps | 25 ms; 33.3 ms | about 12 ms |
| C | 60 real fps | 16.7 ms | more than 20 ms |

Tier C is out of reach by removing layer overhead alone: about 24 ms of the Balanced frame did not scale with resolution [earlier], and 43% of the CPU is the title's own code [measured].

### 7.2 Current bottlenecks, in the order they bind at Quality

1. **Card time in title passes**, spread over many programs: register pressure and extra loads are the candidates (3.1, 3.4). Not yet attributed.
2. **Added passes:** the FSR 4.1.2 ML upscale, frame generation, the 4K interface plane (3.2).
3. **Stalls between lists and at full barriers** (3.3).
4. **The recording span**, once the card is no longer the limit: the two locks (3.5, 3.6) and the per-draw path (3.7, 3.8).
5. **For Series X:** the title's heavier preset, unshared memory, and long freezes (3.10, 3.11, 3.12).

### 7.3 Steps

GPU-side savings count in full while the card is the limit. CPU-side savings count only once recording limits, so the ranges below do not simply add.

| Step | What | Saves at Quality | Basis | Needs |
|---|---|---|---|---|
| 0 | Measure (7.4) | 0 | - | an evening, no code |
| 1a | FSR 3.1 instead of 4.1.2, if the image is acceptable | 1-3 ms | [guess from published 2.5 ms, Performance mode, RX 6700 XT] | step 0 |
| 1b | The cheapest frame generator that feels right | 0-4 ms | [earlier] | step 0 |
| 2 | Register pressure (3.1), then loads (3.4) | 0-6 ms | [guess]; RGA decides before any code | RGA run |
| 3 | Barriers and submissions (3.3) | 1-4 ms | [guess, bounded by 6.7 ms idle] | a GPU profile |
| 4a | Per-block table lock, feed copy outside its lock (3.5, 3.6) | 0-4 ms | [guess]; counts once recording limits | step 0's GPU % |
| 4b | Per-draw and descriptor paths (3.7, 3.8) | 0-3 ms | [guess, bounded by the draw slope] | - |
| 5 | Series X specifics (7.5) | up to the 8 ms gap | [earlier] | one Series X run |

- **Tier A (Series S, 30 real fps at Quality)** needs 3-4 ms. Steps 1a and 1b offer 1-7 ms with no code. Likely.
- **Tier B** needs about 12 ms. Steps 1-4 offer 2-24 ms, and the top of that range assumes every guess lands. It is reachable only if steps 2 and 3 deliver real GPU time, which is exactly what step 0 and the RGA run will show. Do not promise it before then.

### 7.4 Step 0 in detail

All on the installed build, same route, same time of day in the game, three minutes each. The launcher removes every `LARP_*` variable before setting its own, so a variable has to be added in `bin\launch.ps1` beside the three it already sets (`LARP_RT_WHOLE`, `LARP_DISPLAY_SIZE`, `LARP_PRESENT_SIZE`). That is the user's edit to make; this audit did not touch the install.

1. **F9 overlay "GPU %"** at Balanced and at Quality. Near 100% means card-bound. Well under 100% at 32 ms means the recording span or a blocking present.
2. **`LARP_CARD_TIMES=1` at Quality.** Gives the card's time by what ran, the 30 heaviest pixel programs, the time inside each of the title's calls including the present, and the title's own `Sleep` sites. It costs frame rate itself; compare shapes, not totals.
3. **`LARP_FSR_VERSION=3.1`** against unset.
4. **`xess_fg=off`**, then FSR frame generation with the proxy, then XeSS FG.
5. **One Series X run** with the same settings. The log's "title's own untested values" line will show the Series X preset, which is not on disk anywhere today.
6. **One Radeon GPU Profiler capture** of a typical frame at Quality: barrier and sync time, pass times, and instruction timing for the heaviest pass.
7. **`LARP_RT_WHOLE` unset** against set, since the launcher sets it and its effect on speed has not been measured.

Set the upscaler mode in the options before starting. An F10 upscaler change in the middle of a run preceded a device removal on an earlier build [earlier].

### 7.5 Series X mode

- **What the mode changes in the layer** [code]: the memory the title is told it has (10 GiB plus 3.5 GiB against 7,776 MiB: `crates/larp-gpu/src/console.rs:24`, `:25`), the device type the title reads, and an interface-pool patch. Everything else comes from the title's own Series X behaviour: its preset, its stream budgets, its pool sizes. The mode is chosen with `--console` (`apps/larp/src/main.rs:117`).
- **The preset is the first lever.** The layer can override 103 of the title's settings (`crates/larp-game/src/settings.rs`), among them ray-traced shadow quality, BVH quality, texture streaming quality and level-of-detail scales. "Series X mode with the two or three heaviest settings at their Series S values" is a legitimate target, and probably the practical one. Which settings carry the 8 ms is unknown until the Series X preset line and a card-time run exist.
- **Memory.** Process memory is already 9.7-9.9 GB in Series S mode. In Series X mode the alias pool is not shared on this card (3.11), the stream budget is the title's larger one (the layer lowers it only on cards under 10 GiB: `crates/larp-gpu/src/pager.rs:218`), and nothing sets residency priorities. AMD's guidance is to use about 80% of card memory [published]. Watch the F9 memory rows; if the card is over budget, the residency port (`6308c71`) and a lower stream budget come before any shader work.
- **The freezes.** Candidates, in the order to check: pipeline builds on the title's thread (3.10), bursts of committed-resource creation while streaming (3.11), storage head-of-line blocking (3.12), CPU reads of write-combined memory (3.11). The frame-generation log line already prints the longest present gap per window; correlate it with the pipeline and streaming lines.

---

## 8. Measurement recipes

| Question | Tool | How |
|---|---|---|
| Is the card the limit? | F9 overlay | "GPU %" row. No cost |
| Where does card time go? | `LARP_CARD_TIMES=1` | Report at `crates/larp-gpu/src/cardzones.rs:912`; frame waits at `crates/larp-gpu/src/framewaits.rs:358` |
| What does the driver compile? | Radeon GPU Analyzer 2.15 | DX12 mode, RDNA 2 target, on DXIL from the shader cache: disassembly, register count, live registers |
| Where does a frame stall? | Radeon GPU Profiler 2.7.1 | Works with D3D12 on RX 6000: barriers, sync, pass and instruction timing |
| Where does CPU go, and who waits on whom? | Windows Performance Recorder CPU profile, then `xperf` | `xperf -i cpu.etl -symbols -a dumper -range <start µs> <end µs>` piped into a script that joins `SampledProfile` and `CSwitch` events to their `Stack` lines by (timestamp, thread id). Keep the `.pdb` of the exact build |
| What is inside `bind`? | A Tracy build with `LARP_TRACY_FINE=1` | Zones at `crates/larp-gpu/src/draw.rs:3031` |
| Do the lock fixes work? | The same trace, wait analysis | Blocked time at `global_table_bound_gfx` and `heapfeed::written` |

**Log lines worth promoting to INFO** so that an ordinary user log answers these next time: the card clock (`crates/larp-gpu/src/host.rs:1627`), the settle reasons (`crates/larp-gpu/src/host.rs:6011`), the global-table collision count (`apps/larp/src/hooks.rs:1055`), and a count of seqlock sleeps (`crates/larp-gpu/src/descriptor.rs:1378`).

---

## 9. What could not be verified

- What bounds the Balanced frame on the current build (card or recording span).
- Every GPU-side cause in 3.1, 3.3 and 3.4: no GPU profile and no disassembly was taken.
- Whether the register-pressure numbers of `ca64b8f` (RX 7900 XT) hold on RDNA 2.
- The cost of FSR 4.1.2 at Quality on an RX 6800, and of XeSS frame generation on this card.
- Whether Intel's proxy `Present` blocks.
- Per-frame counts of host submissions, barriers and settles (diagnostics-only counters, or debug-level lines).
- Whether the traced executable had the 2,048-spin read budget, and how often the seqlock sleeps on the installed build.
- How the 17.5 s start-up hold splits between translation, root signatures and file checks.
- The Series X preset, and which of its settings cost the 8 ms.
- How much CPU-read write-combined memory there is per frame, and the split of kernel time.
- That the closure the profile calls `stand::closure$7` is the owed-entry walk (compiler numbering).
- How many title programs are refused for cross-lane operations outside compute.
- Whether AMD's D3D12 and Vulkan drivers share a compiler back end; whether vkd3d-proton loads this application on Windows.
- AMD's own statement on RX 6000 driver support (3rd-party coverage and the user's correction only; amd.com timed out).
- Series S hardware figures and the memory each console gives a title (no primary page fetched).
- Upstream branch descriptions beyond their commit subjects.
- Every number tagged [earlier]: the logs are not on disk.

---

## 10. Sources

**Local**
- The worktree at `51f96c1`; `docs/environment-variables.md`; `CHANGELOG.md`; `shaders/replace/README.md`.
- `%LOCALAPPDATA%\Larp-amd-4.6\logs\play.log`, `system.log`, `cpu.etl`, `profile-cpu.txt`; `%LOCALAPPDATA%\Larp-amd-4.6\options.ini`; `%LOCALAPPDATA%\Larp-amd-4.6\bin\launch.ps1`.
- `git log` of `origin/main` (`6b5c936`), `upstream/main` (`4cca837`), `upstream/release/amd-v1.2.4` (`1c9c236`) and the upstream performance branches, as fetched 2026-12-08.
- `vulkaninfo` on the target machine (Adrenalin 26.11.2, Vulkan 1.4.315).
- The project's memory notes for the [earlier] measurements.

**Microsoft**
- DirectX adopting SPIR-V: https://devblogs.microsoft.com/directx/directx-adopting-spir-v/
- Agility SDK 1.621 and Shader Model 6.10: https://devblogs.microsoft.com/directx/agility-sdk-1-621-retail-and-shader-model-6-10/
- Agility SDK 1.620 retail and 1.722 preview: https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/
- Shader Model 6.6 `WaveSize`: https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_WaveSize.html
- Wave size range proposal: https://microsoft.github.io/hlsl-specs/proposals/0013-wave-size-range/
- DirectStorage developer guidance: https://github.com/microsoft/DirectStorage/blob/main/Docs/DeveloperGuidance.md
- Xbox Series X specifications (52 compute units): https://news.xbox.com/en-us/2020/03/16/xbox-series-x-tech/

**AMD and GPUOpen**
- RDNA Performance Guide: https://gpuopen.com/learn/rdna-performance-guide/
- FSR SDK 2.4 (Vulkan parity, 4.1.2 on RX 6000): https://gpuopen.com/learn/amd-fsr-sdk-2-4-rx-6000-ryzen-apus/
- FSR upscaling 4.1.2 (scale factors, published costs): https://gpuopen.com/fidelityfx-superresolution-4/
- Anti-Lag 2: https://gpuopen.com/anti-lag-2/
- Radeon GPU Analyzer: https://gpuopen.com/rga/
- Radeon GPU Profiler: https://gpuopen.com/rgp/
- RDNA 2 instruction set: https://gpuopen.com/amd-gpu-architecture-programming-documentation/ and https://gpuopen.com/machine-readable-isa/
- AMDVLK README and discontinuation notice: https://github.com/GPUOpen-Drivers/AMDVLK and https://github.com/GPUOpen-Drivers/AMDVLK/discussions/416

**Khronos**
- `VK_EXT_subgroup_size_control`: https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_subgroup_size_control.html
- `VK_EXT_descriptor_heap`: https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_descriptor_heap.html
- `VK_AMD_anti_lag`: https://docs.vulkan.org/refpages/latest/refpages/source/VK_AMD_anti_lag.html
- `VK_AMD_shader_info`: https://docs.vulkan.org/refpages/latest/refpages/source/VK_AMD_shader_info.html
- FSR SDK 2.4 on Vulkan: https://www.khronos.org/news/permalink/amd-fsr-sdk-2.4-brings-fsr-4-upscaling-and-frame-generation-to-vulkan

**Intel and others**
- XeSS frame generation guide: https://raw.githubusercontent.com/intel/xess/main/doc/xess_fg_developer_guide_english.md
- XeLL guide: https://raw.githubusercontent.com/intel/xess/main/doc/xell_developer_guide_english.md
- XeSS super resolution guide: https://raw.githubusercontent.com/intel/xess/main/doc/xess_sr_developer_guide_english.md
- vkd3d-proton: https://github.com/HansKristian-Work/vkd3d-proton
- NVIDIA Streamline: https://github.com/NVIDIA-RTX/Streamline

**Secondary, not confirmed from a primary page**
- Series S: 20 compute units (xbox.com product pages, not fetched).
- Mesa `spirv_to_dxil`: https://gitlab.freedesktop.org/mesa/mesa/-/merge_requests/8043
- RX 5000/6000 driver-branch coverage: https://www.tomshardware.com/pc-components/gpu-drivers/amd-clarifies-that-rdna-1-and-2-will-still-get-day-zero-game-support-and-driver-updates-discrete-gpus-and-handhelds-will-still-work-with-future-games
