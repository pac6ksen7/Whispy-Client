<div align="center">

<img src="docs/logo.svg" alt="Whispy Client logo" width="160">

# Whispy Client

**A fast and lightweight Minecraft client**

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri_v2-1a1a1a?style=flat-square&logo=tauri&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-.flatpak-333333?style=flat-square&logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-.exe-4d4d4d?style=flat-square)
![Minecraft](https://img.shields.io/badge/Minecraft-1.21.4_%7C_1.21.11_%7C_26.2-666666?style=flat-square)

[Download](../../releases/latest) · [Building](#building-from-source)

</div>

> [!NOTE]
> This project is in early access. You may run into bugs.

<!--
Screenshot: add a file at docs/screenshot.png and remove the comment markers.
<div align="center">
  <img src="docs/screenshot.png" alt="Whispy Client home screen" width="800">
</div>
-->

## Installation

You can find the files on the [Releases](../../releases/latest) page.

### Linux

The `.flatpak` file works on any distribution with [Flatpak](https://flatpak.org/setup/). Linux Mint and Fedora already have it. On Ubuntu and Debian, install it first, then log out and back in:

```bash
sudo apt install flatpak
```

Download the `.flatpak` file and install it from the terminal:

```bash
flatpak install --user ./file-name.flatpak
```

The first installation also downloads the GNOME runtime from Flathub, about 600 MB, or 1 GB with an NVIDIA card. If you have the older `.deb` or `.rpm` version, uninstall it first. Your profiles and worlds will stay.

### Windows

Download and run the `.exe` installer.

The installer is not digitally signed, so Windows may show a SmartScreen warning. Only run files downloaded from the Releases page of this repository.

## Requirements

You need a purchased copy of Minecraft: Java Edition and a 64-bit Intel or AMD processor (x86_64). You do not have to install Java. The table describes the launcher with its base mods, not vanilla Minecraft. Sodium needs OpenGL 4.5. Vulkan is optional and only available in 26.2.

<div align="center">

| | Minimum | Recommended |
|:--|:--|:--|
| **System** | Windows 10 (64-bit)<br>Linux with Flatpak | Windows 11<br>Latest Linux Mint / Ubuntu / Fedora |
| **Processor** | 64-bit Intel or AMD, 4 threads | 6 cores |
| **Memory** | 4 GB RAM<br><sub>the game gets 2 GB</sub> | 8 GB RAM<br><sub>16 GB for more than 80 mods</sub> |
| **Graphics** | OpenGL 4.5 and current drivers<br><sub>most cards from the last 12 years</sub> | Dedicated graphics card<br><sub>for shaders and a high render distance</sub> |
| **Storage** | 1 GB free, 4 GB on Linux<br><sub>one version takes about 0.7 GB, all three 1 GB,<br>the GNOME runtime on Linux 2 to 3 GB</sub> | 5 GB free on an SSD<br><sub>for worlds, mods and backups</sub> |
| **Internet** | For downloads and the first sign-in | |

</div>

## Building from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) and JDK 25. The JDK is only used to build the `whispy-start` mod, which handles the first in-game sign-in.

Packages for Linux Mint 27 and Ubuntu 26.04:

```bash
sudo apt install --no-install-recommends build-essential file git libwebkit2gtk-4.1-dev librsvg2-dev nodejs npm rustup openjdk-25-jdk-headless
rustup default stable
```

Run the development version:

```bash
git clone https://github.com/pac6ksen7/Whispy-Client.git
cd Whispy-Client
npm install
npm run mod
cargo install tauri-cli --version "^2.13" --locked
cargo tauri dev
```

Build the Windows installer or, on Linux, the program itself:

```bash
cargo tauri build
```

On Linux, pack it into a `.flatpak` file. You need `flatpak` and `flatpak-builder`:

```bash
npm run flatpak
```

The files are saved in `src-tauri/target/release/bundle`.

## Legal

Whispy Client is an unofficial project and is not affiliated with Mojang or Microsoft.

The Monocraft font is licensed under the SIL Open Font License 1.1, and the pixelarticons icons under the MIT license.
