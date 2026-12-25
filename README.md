<div align="center">

# Whispy Client

**A fast and lightweight Minecraft client**

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri_v2-1a1a1a?style=flat-square&logo=tauri&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-.deb_%7C_.rpm-333333?style=flat-square&logo=linux&logoColor=white)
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

**Requirements:** 64-bit Linux or Windows 10/11, a few GB of free disk space, and an account that owns Minecraft: Java Edition.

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

## Backup

1. In the settings, choose **Export** and select your profiles. You can include your worlds too.
2. Move the `.whispy` file to a USB drive or the cloud.
3. On a new or freshly reset system, install Whispy Client and drag the file onto the window.

The launcher restores your profiles, mods and settings, and downloads the game versions and Java on its own. The same backup works on both Linux and Windows.

Backups **do not contain account data**, so you need to sign in again in the game after restoring one.

## Building from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org), and JDK 21 and 25. The JDKs are used to build the `whispy-start` mod, which handles the first in-game sign-in.

Packages for Linux Mint, Ubuntu and Debian:

```bash
sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Run the development version:

```bash
git clone https://github.com/pac6ksen7/whispy-client.git
cd whispy-client
npm install
cargo install tauri-cli --version "^2" --locked
cargo tauri dev
```

Build packages for your system:

```bash
cargo tauri build
```

## Legal

Whispy Client is an unofficial project and is not affiliated with Mojang or Microsoft.F
