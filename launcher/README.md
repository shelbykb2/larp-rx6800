# larp-rx6800 launcher

A window for the larp package: pick the game's folder, set the graphics, controls and fixes, and start the game. It does what `launcher.cmd` does, with the same settings and the same files, in a darker red-and-black look.

![The Home tab](screenshot-home.png)

## Using it

Put `larp-launcher.exe` into the package's `bin\` folder (next to `larp.exe` and `launch.ps1`) and start it. It needs Microsoft's WebView2 runtime, which Windows 11 includes.

It reads and writes `options.ini`, `bindings.ini`, `launcher.ini`, `game-dir.txt` and `data\7952987A\settings.ini` in the package folder, and starts the game through `bin\launch.ps1`. In a larp-rx6800 folder it also sets the one `$env:LARP_PRESENT_SIZE` line in `bin\launch.ps1` (Graphics, Window picture size); it adds that line after the one that clears the `LARP_*` variables, and leaves a script that sets it some other way alone. Changes save as you make them. `launcher.cmd` keeps working beside it. In a LarpCity folder it writes only `frame_rate` and `stream_budget` to `options.ini`, plus `launcher.ini` and `game-dir.txt` (see Builds).

## Builds

The launcher knows three builds of larp. They are **three separate projects by different people**; this launcher belongs to larp-rx6800 and is not affiliated with or endorsed by larp-amd or LarpCity. Their builds are downloaded unmodified from their own GitHub release pages.

| Build | For | Project | Release it installs |
|---|---|---|---|
| larp-rx6800 | A personal fork tuned and tested on one Radeon RX 6800 at 1440p | [shelbykb2/larp-rx6800](https://github.com/shelbykb2/larp-rx6800) | The newest stable `rx6800-*` release, laid over the larp-amd release it names (`rx6800-4.6.1-r2` over `amd-4.6.1`) |
| larp-amd | The AMD Radeon fork it is based on, for Radeon cards in general | [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd) | The newest stable `amd-*` release, `larp-amd-<version>.zip` |
| LarpCity | The upstream project's stable Windows build, for NVIDIA cards | [larpcity/larp](https://github.com/larpcity/larp) | The release GitHub marks latest, if it is a stable `v<x>.<y>.<z>` tag with `larp-v<version>-windows-FULL.zip` |

**Which build a folder holds.** When the launcher installs or updates a build it writes `bin\launcher-build.txt` (`id=` and `tag=` lines). Without that file it guesses: `bin\rx6800-release.txt` means larp-rx6800; a `BUILD.txt` whose first line starts with `LarpCity` means LarpCity; `bin\launcher.ps1`, or `larp-amd` in `BUILD.txt`, means larp-amd. A folder that matches none is treated like larp-amd and gets no build update.

**What changes per build.** larp-amd and larp-rx6800 share one `options.ini`, which the Graphics, Controls and Problems tabs set. LarpCity's `launch.ps1` reads only `frame_rate` (30, 40 or 60; anything else, `default` too, stops the start) and `stream_budget` from `options.ini`; its upscaler, frame generation, keys (F10, or `controls.ini`) and the rest are set in the game and kept in `data\`. In a LarpCity folder the Home tab offers the console, the intro, the frame rate and the stream budget; Graphics and Controls say to use F10; the Problems tab keeps only the shader cache; the launcher never writes `bindings.ini` or `data\7952987A\settings.ini` there, and settings export and import use `options.ini`, `controls.ini` and `launcher.ini` (an import whose `options.ini` LarpCity would refuse is not taken). Build shaders works only with larp-rx6800's larp.exe.

**The Builds tab** lists the three builds with the latest release of each, whether and where it is installed, and a suggestion for this PC's graphics card (NVIDIA: LarpCity; AMD: larp-amd, or larp-rx6800 for an RX 6800; anything else: none). It reads the other projects' releases only when the tab is opened.

**Install** (never automatic) asks first, showing the download size and the new folder. Each build gets a folder of its own (they have different shader caches and start scripts) next to the current package folder: `larp-rx6800`, `larp-amd` or `LarpCity-NVIDIA`, or with `-2`, `-3` ... when that name is taken by something else. The zip is downloaded like an update (below), at most 400 MB and 2 GB unpacked, unpacked into `<folder>.partial` and renamed when complete, so a failed install leaves no folder. larp-rx6800 is the larp-amd package of the same version with larp-rx6800's `larp.exe`, `larp.pdb` and replacement shaders laid over it. The new folder gets the current `game-dir.txt`, a `launcher.ini` with the current console, this launcher as `bin\larp-launcher.exe` with `launcher-rx6800.cmd`, and the marker. The shader cache is not copied. "Copy my saves and in-game settings (data folder)" (off unless ticked) copies `data\`; it is a copy, so saves made later in one build do not appear in the other.

A full package necessarily holds scripts and DLLs, so its zip is trusted by the fixed repository and GitHub's SHA-256 rather than by a list of names. Every entry must still be a plain relative path (no `..`, drive letter, leading slash, control character, link or encryption), at most four folders deep, and either a `.txt`, `.ini`, `.cmd`, `.bat` or `.md` file at the top or something under `bin/`; LarpCity's `Larp/` prefix is taken off first (and its update zip's `INSTALL-UPDATE.txt` skipped). `bin/larp.exe` (a Windows program) and `bin/launch.ps1` must be there. Anything else stops the install before the folder exists.

**Switch** starts `bin\larp-launcher.exe` in the other build's folder (copying this launcher there first if it has none or an older one, read from the exe's version resource) and closes this one. Install and Switch never run while the game, a shader build, a cache clear or an update does.

## Build shaders and Clear shader cache

**Build shaders** (Home tab, under Start) does the long first-start work ahead of time: it saves the settings, then runs `bin\launch.ps1` as Start does with `RX6800_PRELOAD=1` set, so `larp.exe` builds every shader and pipeline that earlier runs listed in `cache\pipelines\` and exits without starting the game. It uses the graphics card fully for several minutes; it is worth doing after updating the build or the graphics driver. The launcher follows larp.exe's `preload:` lines in `logs\play.log` for the progress bar. The build's log ends up in `logs\shader-build.log` and the last game's `play.log` is put back, so "Zip logs for a report" still has it (and the build log). Stop ends the build; what is built by then is kept. The button needs a `larp.exe` whose `run --help` names `--preload`; with an older one it stays off.

**Clear shader cache** (Problems tab) shows the size of `cache\shaders` and of every folder in `cache\pipelines` whose name starts with `blobs` (larp-amd's `blobs`, LarpCity's `blobs-windows-v1-<adapter>-<driver>-plain`) and, after a confirmation, deletes what is in them. Translations from earlier builds pile up there and nothing else removes them. It never touches the lists in `cache\pipelines\` (what a build works from) or any other folder under `cache\`, and it refuses while the game or a build runs. Clearing is safe: the next start or shader build makes the translations again.

## Updates

**The hosts the launcher contacts.** It asks `api.github.com` about the releases of three repositories only: [shelbykb2/larp-rx6800](https://github.com/shelbykb2/larp-rx6800/releases) (the launcher's own releases, and larp-rx6800's), [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd/releases) and [larpcity/larp](https://github.com/larpcity/larp/releases). Downloads go over HTTPS to `github.com` and GitHub's download hosts under `*.githubusercontent.com`, nowhere else. Every request sends nothing but a generic user agent (`larp-rx6800-launcher`): no token, no user name, nothing about the PC.

When it starts, it makes one request for the fork's releases (the launcher's updates, and larp-rx6800's), plus one for the folder's own build in a larp-amd or LarpCity folder. The Builds tab asks about the other repositories when it is opened (and again on "Look again"); a run asks each address once otherwise. GitHub allows 60 requests an hour from one address without a token; when they are used up the launcher says so. Offline the start-up check says nothing. To turn it off, untick "Look for a new release when the launcher starts" on the About tab (it writes `update_check = off` to `launcher.ini`); "Check for updates" on the About tab still asks when pressed.

Nothing is installed until you press **Update**. An update never runs while the game, a shader build, a cache clear or a build install does, and none of those can start during one. Downloads go into `updates\` in the package folder, at most 300 MB for an rx6800 or launcher zip and 400 MB for a full package; the zip must have the size and the SHA-256 that GitHub's release page gives for it, or nothing is changed (a release without a SHA-256 is not installed from the launcher at all).

**The runtime** (`rx6800-*` releases, zip `larp-rx6800-<version>.zip`). Home shows "Update available: <tag>" (or "Latest release: <tag>" while the installed version is unknown) with a "What's new" link to the release page. Only `bin/larp.exe`, `bin/larp.pdb` and `bin/shader-replace/<16 hex>.<stage>.dxil` may be in the zip; any other entry stops the update before anything changes. The current `bin\larp.exe` (and `larp.pdb`) is kept as `bin\larp.exe.before-<tag>.bak`, the current `bin\shader-replace` as `bin\shader-replace.before-<tag>`, then the new files go in, `bin\rx6800-release.txt` gets the tag and `BUILD.txt` a line saying so. If a step fails, the earlier files are put back. The first start after an update rebuilds shaders; Build shaders does that ahead of time. **Roll back** on the About tab puts the backup back. The launcher keeps the backups of the last two updates and deletes older ones it made; backups with other names (made by hand) are never touched.

**larp-amd and LarpCity folders.** A newer stable release than the marker's tag is offered as "Update available" (with no marker, as "Latest release"). larp-amd's update is its full zip; LarpCity's is its `-windows-UPDATE.zip`. The zip is checked as for an install and put over the folder: `bin\shader-replace` is swapped whole (a package carries its complete set), every other file is replaced, but `options.ini`, `bindings.ini`, `controls.ini` (LarpCity), `game-dir.txt`, `launcher.ini`, `launcher-rx6800.cmd` and `bin\larp-launcher.exe` are only written when missing, and `cache\`, `data\`, `logs\` and `mods\` are never touched. `larp.exe`, `larp.pdb`, `launch.ps1` and `shader-replace` are kept as `before-<tag>` backups for Roll back, which puts those back (the update's other files stay). If a step fails, everything is put back.

**The launcher** (`launcher-<version>` releases, zip `larp-rx6800-launcher-<version>.zip`) is offered when its version is newer than the running one, before a runtime update. Only `bin/larp-launcher.exe` is taken from the zip; `launcher-rx6800.cmd` is written (two fixed lines) only if the package folder has none. The running exe is renamed to `bin\larp-launcher.exe.old` and the new one put in its place; "Restart now" starts it, and it deletes the `.old` file. This works only when the running exe is the package's own `bin\larp-launcher.exe`; a development run or a `LARP_LAUNCHER_ROOT` elsewhere says so and updates by hand from the releases page.

## Building

Needs Node.js and Rust.

```
npm ci
npm run release
```

The exe is `src-tauri\target\release\larp-launcher.exe`.

To try it against a copy of a package folder without installing it, set `LARP_LAUNCHER_ROOT` to that folder before starting the exe. `cargo test` in `src-tauri` runs the backend's tests.

## Credits

The window is based on the [Leila](https://github.com/tshadofr/Leila) launcher by tshado, GPLv3. The backend and screens were rewritten for larp's files. GPL-3.0-or-later.

larp is by the [LarpCity](https://github.com/larpcity/larp) project, larp-amd by [iceboerg00](https://github.com/iceboerg00/larp-amd); both are GPL-3.0.

Not affiliated with or endorsed by AMD. Not affiliated with or endorsed by NVIDIA, LarpCity or larp-amd.
