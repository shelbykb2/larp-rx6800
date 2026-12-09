# larp-rx6800 launcher

A window for the larp package: pick the game's folder, set the graphics, controls and fixes, and start the game. It does what `launcher.cmd` does, with the same settings and the same files, in a darker red-and-black look.

![The Home tab](screenshot-home.png)

## Using it

Put `larp-launcher.exe` into the package's `bin\` folder (next to `larp.exe` and `launch.ps1`) and start it. It needs Microsoft's WebView2 runtime, which Windows 11 includes.

It reads and writes `options.ini`, `bindings.ini`, `launcher.ini`, `game-dir.txt` and `data\7952987A\settings.ini` in the package folder, and starts the game through `bin\launch.ps1`. Changes save as you make them. `launcher.cmd` keeps working beside it.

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
