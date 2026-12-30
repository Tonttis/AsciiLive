# ascii live in Rust (preview)

The Windows app without a browser behind the wallpapers. Same wallpapers, same gallery, same settings file as the .NET app.

## How it works

| | |
|---|---|
| `src/engine/` | Runs a wallpaper: V8 for the scripts, OpenGL ES (ANGLE on Direct3D 11) for the picture, a small layer (`shim.js`) for the few browser functions the scenes use. One thread per monitor. |
| `src/engine/compositor.rs` | Puts scene, glow, weather, second scene and clock on top of each other. A scene that fills the screen draws straight into the window. Hidden layers are not drawn at all. |
| `src/win/` | Desktop, tray, gallery, settings, hotkeys, sound, weather, updates, screen saver, support. |
| `src/support.rs` | Debug log and support file. |

Built-in wallpapers and imported photos run in the engine. Everything else (your own wallpapers, community wallpapers, videos) runs in WebView2 as before, inside the browser's sandbox. The gallery uses WebView2 too, but only while its window is open.

While the desktop is covered, on battery or paused, the scenes sleep: no timer, no picture, no processor time.

## Build

Needs [Rust](https://rustup.rs) and the Visual C++ build tools.

```powershell
cd native
cargo test --release
cargo build --release
python tools/pack.py          # dist/AsciiLive-Rust and the ZIP
```

`AsciiLive.exe --data C:\temp\test` uses its own settings, so an installed ascii live is not touched. `--debug` turns the debug log on. `--render matrix --root ../wallpapers --png out.png` draws a wallpaper without a window; this also works on Linux with Mesa.

## Support

Settings → Help with problems: **Debug log** records in detail what the app does, **Create support file** puts a text file on the desktop with Windows version, graphics chip, monitors, settings and logs. It leaves out location, weather place, own texts and notes, the user name and the names of own wallpapers. Logs are in `%APPDATA%\AsciiLive\logs`.

## Not there yet

Video import, updating from inside the app, ARM.
