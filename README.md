# Stentor

Per-app volume mixer for Windows: 0–200 % for every program, opened with a hotkey, living in the tray.

Status: the mixer, boost, automatic ducking, equalizer, balance, pitch and settings work. See [ROADMAP.md](ROADMAP.md).

## Develop

Needs Rust 1.100 or newer (MSVC). The window is drawn with GPUI.

```
cargo run -p stentor-gpui
```

Installer: `cargo build --release -p stentor-gpui`, then `python installer/build.py` (NSIS 3 and Pillow). The installer music is "melodie" by dreamloader.

Documentation in `docs/` and `ROADMAP.md` is in Russian.
