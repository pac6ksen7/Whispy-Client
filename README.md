<div align="center">

<img src="docs/logo.svg" alt="Whispy Client logo" width="160">

# Whispy Client

**A fast and lightweight Minecraft client**

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri_v2-1a1a1a?style=flat-square&logo=tauri&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-.deb_%7C_.rpm-333333?style=flat-square&logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-.exe-4d4d4d?style=flat-square)
![Minecraft](https://img.shields.io/badge/Minecraft-1.21.4_%7C_1.21.11_%7C_26.2-666666?style=flat-square)

[Download](../../releases/latest) · [Building](#building-from-source) · [Polski](README.pl.md)

</div>

> [!NOTE]
> This project is in early access. You may run into bugs.

<!--
Screenshot: add a file at docs/screenshot.png and remove the comment markers.
<div align="center">
  <img src="docs/screenshot.png" alt="Whispy Client home screen" width="800">
</div>
-->

## Features

- One **Play** button: downloads Minecraft, Java, Fabric and the base mods, then starts the game.
- Base mods: Sodium, Sodium Extra, Reese's Sodium Options and In-Game Account Switcher, downloaded from Modrinth.
- Separate profiles with their own mods, worlds and settings.
- Modrinth search that adds required libraries and warns about missing or conflicting mods.
- Backup of profiles, worlds and settings in a single `.whispy` file that works on Linux and Windows. It never contains accounts.
- Memory and Java settings matched to your computer. During the game only a tiny process stays open.

You sign in inside the game, once for all profiles. The launcher never stores your tokens.

## Installation

You can find the files on the [Releases](../../releases/latest) page.

### Linux Mint, Ubuntu, Debian

Download the `.deb` file and double-click it, or install it from the terminal:

```bash
sudo apt install ./file-name.deb
```

### Fedora

```bash
sudo dnf install ./file-name.rpm
```

### Windows

Download and run the `.exe` installer.

The installer is not digitally signed, so Windows may show a SmartScreen warning. Only run files downloaded from the Releases page of this repository.

## Requirements

You need a purchased copy of Minecraft: Java Edition and a 64-bit Intel or AMD processor (x86_64). You do not have to install Java. The table describes the launcher with its base mods, not vanilla Minecraft. Sodium needs OpenGL 4.5. Vulkan is optional and only available in 26.2.

<div align="center">

| | Minimum | Recommended |
|:--|:--|:--|
| **System** | Windows 10 (64-bit)<br>Linux Mint 21 / Ubuntu 22.04 / Debian 12 | Windows 11<br>Latest Linux Mint / Ubuntu / Fedora |
| **Processor** | 64-bit Intel or AMD, 4 threads | 6 cores |
| **Memory** | 4 GB RAM<br><sub>the game gets 2 GB</sub> | 8 GB RAM<br><sub>16 GB for more than 80 mods</sub> |
| **Graphics** | OpenGL 4.5 and current drivers<br><sub>most cards from the last 12 years</sub> | Dedicated graphics card<br><sub>for shaders and a high render distance</sub> |
| **Storage** | 1 GB free<br><sub>one version takes about 0.7 GB, all three 1 GB</sub> | 5 GB free on an SSD<br><sub>for worlds, mods and backups</sub> |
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

Build packages for your system:

```bash
cargo tauri build
```

The packages are saved in `src-tauri/target/release/bundle`.

## Legal

Whispy Client is an unofficial project and is not affiliated with Mojang or Microsoft. You need a purchased copy of Minecraft to play.

The Monocraft font is licensed under the SIL Open Font License 1.1, and the pixelarticons icons under the MIT license.
