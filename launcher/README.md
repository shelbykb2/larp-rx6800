# larp-rx6800 launcher

A window for the larp package: pick the game's folder, set the graphics, controls and fixes, and start the game. It does what `launcher.cmd` does, with the same settings and the same files, in a darker red-and-black look.

![The Home tab](screenshot-home.png)

## Using it

Put `larp-launcher.exe` into the package's `bin\` folder (next to `larp.exe` and `launch.ps1`) and start it. It needs Microsoft's WebView2 runtime, which Windows 11 includes.

It reads and writes `options.ini`, `bindings.ini`, `launcher.ini`, `game-dir.txt` and `data\7952987A\settings.ini` in the package folder, and starts the game through `bin\launch.ps1`. Changes save as you make them. `launcher.cmd` keeps working beside it.

## Build shaders and Clear shader cache

**Build shaders** (Home tab, under Start) does the long first-start work ahead of time: it saves the settings, then runs `bin\launch.ps1` as Start does with `RX6800_PRELOAD=1` set, so `larp.exe` builds every shader and pipeline that earlier runs listed in `cache\pipelines\` and exits without starting the game. It uses the graphics card fully for several minutes; it is worth doing after updating the build or the graphics driver. The launcher follows larp.exe's `preload:` lines in `logs\play.log` for the progress bar. The build's log ends up in `logs\shader-build.log` and the last game's `play.log` is put back, so "Zip logs for a report" still has it (and the build log). Stop ends the build; what is built by then is kept. The button needs a `larp.exe` whose `run --help` names `--preload`; with an older one it stays off.

**Clear shader cache** (Problems tab) shows the size of `cache\shaders` and `cache\pipelines\blobs` and, after a confirmation, deletes what is in those two folders. Translations from earlier builds pile up there and nothing else removes them. It never touches the lists in `cache\pipelines\` (what a build works from) or any other folder under `cache\`, and it refuses while the game or a build runs. Clearing is safe: the next start or shader build makes the translations again.

## Updates

**The launcher contacts api.github.com when it starts, to look for a new release.** It makes one request for the release list of [shelbykb2/larp-rx6800](https://github.com/shelbykb2/larp-rx6800/releases) and sends nothing but a generic user agent (`larp-rx6800-launcher`): no token, no user name, nothing about the PC. Offline or when GitHub's rate limit is used up it says nothing. To turn the start-up check off, untick "Look for a new release when the launcher starts" on the About tab (it writes `update_check = off` to `launcher.ini`); "Check for updates" on the About tab still asks when pressed.

Nothing is installed until you press **Update**. An update never runs while the game, a shader build or a cache clear does, and none of those can start during one. Downloads go over HTTPS to github.com and `*.githubusercontent.com` only, at most 300 MB, into `updates\` in the package folder; the zip must have the size and the SHA-256 that GitHub's release page gives for it, or nothing is changed (a release without a SHA-256 is not installed from the launcher at all).

**The runtime** (`rx6800-*` releases, zip `larp-rx6800-<version>.zip`). Home shows "Update available: <tag>" (or "Latest release: <tag>" while the installed version is unknown) with a "What's new" link to the release page. Only `bin/larp.exe`, `bin/larp.pdb` and `bin/shader-replace/<16 hex>.<stage>.dxil` may be in the zip; any other entry stops the update before anything changes. The current `bin\larp.exe` (and `larp.pdb`) is kept as `bin\larp.exe.before-<tag>.bak`, the current `bin\shader-replace` as `bin\shader-replace.before-<tag>`, then the new files go in, `bin\rx6800-release.txt` gets the tag and `BUILD.txt` a line saying so. If a step fails, the earlier files are put back. The first start after an update rebuilds shaders; Build shaders does that ahead of time. **Roll back** on the About tab puts the backup back. The launcher keeps the backups of the last two updates and deletes older ones it made; backups with other names (made by hand) are never touched.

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

Not affiliated with or endorsed by AMD.
