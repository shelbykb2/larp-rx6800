# larp-rx6800 launcher

A window for the larp package: pick the game's folder, set the graphics, controls and fixes, and start the game. It does what `launcher.cmd` does, with the same settings and the same files, in a darker red-and-black look.

![The Home tab](screenshot-home.png)

## Using it

Put `larp-launcher.exe` into the package's `bin\` folder (next to `larp.exe` and `launch.ps1`) and start it. It needs Microsoft's WebView2 runtime, which Windows 11 includes.

It reads and writes `options.ini`, `bindings.ini`, `launcher.ini`, `game-dir.txt` and `data\7952987A\settings.ini` in the package folder, and starts the game through `bin\launch.ps1`. Changes save as you make them. `launcher.cmd` keeps working beside it.

## Build shaders and Clear shader cache

**Build shaders** (Home tab, under Start) does the long first-start work ahead of time: it saves the settings, then runs `bin\launch.ps1` as Start does with `RX6800_PRELOAD=1` set, so `larp.exe` builds every shader and pipeline that earlier runs listed in `cache\pipelines\` and exits without starting the game. It uses the graphics card fully for several minutes; it is worth doing after updating the build or the graphics driver. The launcher follows larp.exe's `preload:` lines in `logs\play.log` for the progress bar. The build's log ends up in `logs\shader-build.log` and the last game's `play.log` is put back, so "Zip logs for a report" still has it (and the build log). Stop ends the build; what is built by then is kept. The button needs a `larp.exe` whose `run --help` names `--preload`; with an older one it stays off.

**Clear shader cache** (Problems tab) shows the size of `cache\shaders` and `cache\pipelines\blobs` and, after a confirmation, deletes what is in those two folders. Translations from earlier builds pile up there and nothing else removes them. It never touches the lists in `cache\pipelines\` (what a build works from) or any other folder under `cache\`, and it refuses while the game or a build runs. Clearing is safe: the next start or shader build makes the translations again.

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
