# larp-rx6800

larp is a compatibility layer that runs Xbox Series titles natively on Windows, from files you supply. **larp-rx6800** is a personal fork of **[larp-amd](https://github.com/iceboerg00/larp-amd)** (release `amd-4.6.1`), tuned for one PC: a **Radeon RX 6800 16 GB** at **2560x1440**, with a Ryzen 9 7950X3D and 64 GB of RAM.

It is built and tested on that PC only. For any other card, use larp-amd itself.

**This repository contains no game files, code or assets.** You supply your own. larp-amd is not affiliated with or endorsed by any game developer or publisher.

**[⬇ Download the latest release](https://github.com/shelbykb2/larp-rx6800/releases/latest)**: `larp.exe` and 20 replacement shaders to unpack over a **[larp-amd 4.6.1 package](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6.1)**. It is not a full package on its own.

---

## What this fork does differently

Everything below is on top of larp-amd `amd-4.6.1`. Each switch is described in [docs/environment-variables.md](docs/environment-variables.md).

**Picture size at 1440p**

- `LARP_DISPLAY_SIZE=2560x1440` reports a 1440p display to the title, so its interface plane is no longer made at 3840x2160 and scaled down.
- `LARP_PRESENT_SIZE=game` makes the swap chain and frame generation run at the title's own picture size instead of the largest plane the title presents.

**Fewer calls and locks per frame**

These come from a performance audit of the 4.6.1 build, kept in [docs/audit](docs/audit/2026-12-perf-and-spirv-audit.md).

- Barriers: a legacy barrier array and the upscaler's moves are each recorded in one `Barrier` call, and identical global barriers within a title call are merged.
- Draws: fixed-function state is sent only when it changes, a stage's table lists are reused where they already lie in scratch memory, and several per-draw lookups are answered once instead of every draw.
- Locks: one lock per global block replaces the single global table lock, and announced heap bytes are copied outside the feed's lock.
- Pipelines: a warm pipeline is passed over before its root signature is created, and the log says where the start-up hold's time went.
- `LARP_JOIN_WRITE_GROUPS` (off by default, experimental) sends a submission without cutting it at value writes.

**Shaders on AMD**

- `LARP_LOOP_EXIT` and `LARP_JOIN_EDGES` are ported from upstream larp (`ca64b8f`): fewer registers in the AMD compiler for looped shaders. Both are part of the shader cache key, so the first start after switching builds the shaders again.

**Ray tracing and card memory**

- Ray-tracing guards from larp-amd pull request 873: each ray loop in 20 replacement shaders stops after 4,095 candidates, and indirect dispatches of the ray-traced lighting are clamped, so one bad record cannot hang the card.
- `LARP_RESIDENCY_PRIORITY` (on by default) is upstream larp's tiered WDDM residency priorities (`6308c71`).
- From upstream larp pull request 4684, still open there: card heaps are made resident again once memory use falls back under the system's budget. Untested here, since the RX 6800 has not gone over budget in a logged run.

**Measuring**

- `LARP_CARD_TIMES=1` also counts barriers, submissions, cross-queue waits and the record seqlock's sleeps.

**State of testing**

The picture-size, per-frame and shader changes have been played for hours on the RX 6800. The ray-tracing guards and residency changes have had about 80 minutes; that run measured about 1.5 ms a frame slower than the build before them, and whether they are the cause is not settled.

---

## Quick start

1. **Unpack** the zip into a new, empty folder. Updating? Use a new folder too and copy your old `data\` folder into it (your saves and settings).
2. **Open `launcher.cmd`.**
3. On the **Start** tab: **Browse...** to the folder with your files, then press **"Use the recommended settings for this PC"**.
4. Press **Start game**.

The first start builds the shaders for your card once. That takes 10–30 minutes, and the panel at the top counts it; nothing is frozen. Later starts take seconds.

While running: **F10** opens the graphics settings (the same as the launcher's Graphics tab), **F9** shows the frame rate and memory use.

| Your card | Console the launcher picks |
|---|---|
| 12 GB or more | Xbox Series X: the full picture |
| 8–10 GB | Xbox Series S: lower detail, textures one level down |

Laptops and PCs with a CPU's built-in graphics: in **Windows Settings → System → Display → Graphics**, set `bin\larp.exe` to **High performance**.

---

## The launcher

This fork also has a newer launcher window with the same settings in a darker look: see [launcher/](launcher/README.md). The table below describes `launcher.cmd`; the new one has the same tabs, with Start called Home.

| Tab | What is there |
|---|---|
| **Start** | Folder with your files, recommended settings for your PC, console, language |
| **Graphics** | Resolution (ultrawide included), display, frame-rate cap, upscaler, frame generation, low latency, detail |
| **Controls** | Mouse and keyboard, button prompts (key caps, PlayStation, Xbox), your keys |
| **Problems** | One fix per symptom, expert settings apart, one button back to the defaults |

Every setting says what it does under it. Options that do nothing on your card are hidden.

**Frame generation:** Intel XeSS 2x by default, on every card. FSR 2x is one pick away and is then paced by AMD's own swap chain.

---

## Something goes wrong?

| Symptom | What to do |
|---|---|
| Crash while the shaders are built (RX 9000, `amdxc64.dll`) | Fixed in 4.6. Using an older build? Set **Problems → Shader wave width → 32**. |
| Crash right after the shaders, or later: `exit -2005270523` (the graphics card lost) | Keep **Problems → GPU crash data** on: larp learns from the crash and the next start avoids it. Still happening? Send the logs. |
| Short stutters while driving | **Problems → Pipeline wait → 8 ms** |
| Map or pause menu stays blue (8 GB cards) | Fixed in 4.6; else set `stream_budget = default` in `options.ini` |
| FSR frame generation stutters, flickers or shows black frames | **Problems → Frame generation pacing → larp**, and turn off AMD Adrenalin's global Anti-Lag for larp |
| "memory allocation of ... bytes failed" | Set Windows' page file to "System managed" (larp needs about 11 GB) |
| RX 5000, Vega or GTX 10 cards | Not supported: mesh shaders are needed (RX 6000 / RTX 2000 or newer) |

**Reporting a bug:** in the launcher press **"Zip logs for a report"** (your Windows user name is taken out) and attach the zip to an [issue](https://github.com/iceboerg00/larp-amd/issues) if it also happens on larp-amd itself, with your card, driver version, CPU, RAM and the console you play as.

> ⚠️ **Never run commands or scripts posted in issue comments**, especially lines with `iex`, `irm` or `powershell`. Bot accounts post malware here disguised as fixes. Real fixes come in a release.

---

## Building from source

Windows 10/11 x64, Rust (`rust-toolchain.toml` picks the version), Visual Studio 2022 C++ build tools and the Windows SDK (`dxc.exe`).

```powershell
cargo build --release -p larp
```

Copy `target\release\larp.exe` into the `bin\` folder of a release package. Every `LARP_*` switch is listed in [docs/environment-variables.md](docs/environment-variables.md).

---

## Credits and license

- **[larp](https://github.com/larpcity/larp)** and the **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)** fork this one builds on, with their contributors.
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors, the base of larp.
- **[Darner](https://github.com/tyr0nsur/Darner)** (DualSense, button prompts, mouse camera) and **MrEikka/jaxe** (RX 6000 fixes).
- **[larp-amd](https://github.com/iceboerg00/larp-amd)** by iceboerg00, which this fork is built on.
- Everyone whose pull requests are in larp-amd: see the [contributors](https://github.com/iceboerg00/larp-amd/graphs/contributors) and each release's notes.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
