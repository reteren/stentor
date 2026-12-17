<p align="center">
  <img src="docs/media/icon.png" width="128" alt="">
</p>

<h1 align="center">Stentor</h1>

<p align="center">
  A volume mixer for Windows that lives in the tray and opens with Ctrl+J.<br>
  Every program gets its own fader, and it goes up to 200 %.
</p>

<p align="center">
  <img alt="version 1.0.1" src="https://img.shields.io/badge/version-1.0.1-ff3a2a?style=flat-square&labelColor=0d1117">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-ff3a2a?style=flat-square&labelColor=0d1117">
  <img alt="Rust GPUI" src="https://img.shields.io/badge/Rust-GPUI-ff3a2a?style=flat-square&labelColor=0d1117">
  <img alt="volume 0 to 200 %" src="https://img.shields.io/badge/volume-0%E2%80%93200%25-ff3a2a?style=flat-square&labelColor=0d1117">
  <img alt="tray about 10 MB" src="https://img.shields.io/badge/tray-~10%20MB-ff3a2a?style=flat-square&labelColor=0d1117">
  <img alt="no drivers" src="https://img.shields.io/badge/drivers-none-ff3a2a?style=flat-square&labelColor=0d1117">
</p>

<p align="center">
  <a href="#install">Install</a> · <a href="#how-200--works">How 200 % works</a> · <a href="#build">Build</a>
</p>

![Stentor](docs/media/demo.gif)

## What it does

- A fader for every program that makes sound, from 0 to 200 %. Past 100 % the fader stops once, so you don't get there by accident.
- The output device's own volume on the left, and a list to pick another device.
- Quieter while talking: mark Discord as the voice and the game as the one to duck, and the game drops while someone speaks.
- Per program: a 7-band equalizer, balance and pitch.
- Ctrl+Z and Ctrl+Shift+Z undo and redo whatever you changed in the window.
- One skin with one color you pick. The cables, panels, lights and blood follow it.

## How 200 % works

Windows won't let a program go louder than 100 %. Stentor turns the program down to almost nothing, takes its sound with the process loopback capture Windows already has, and plays a louder copy on the same device. No virtual device and no driver, and nothing gets injected into other programs, so games with anti-cheat don't mind.

Before it touches a program's volume, Stentor writes the old one to a file. If Stentor crashes or gets killed, a small guard process puts every program back where it was.

## Install

Grab `Stentor_x.y.z_x64-setup.exe` from [Releases](../../releases/latest). It installs for your user only, without admin rights, and starts with Windows. Settings stay when you uninstall.

Stentor checks GitHub Releases for a new version a minute after start and then twice a day, and installs it quietly while the window is closed. Those two requests are all the network it uses.

## Build

Rust 1.100 or newer with MSVC.

```
cargo run -p stentor-gpui
```

The installer needs NSIS 3 and Pillow:

```
cargo build --release -p stentor-gpui
python installer/build.py
```

Notes, decisions and measurements are in `docs/` and `ROADMAP.md`, in Russian.

## Credits

The installer plays "melodie" by dreamloader. The pixel font is [Silkscreen](https://fonts.google.com/specimen/Silkscreen) by Jason Kottke, under the SIL Open Font License.

No license has been picked yet.
