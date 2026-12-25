<div align="center">

# Whispy Client

**Szybki i lekki client do minecrafta**

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri_v2-1a1a1a?style=flat-square&logo=tauri&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-.deb_%7C_.rpm-333333?style=flat-square&logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-.exe-4d4d4d?style=flat-square)
![Minecraft](https://img.shields.io/badge/Minecraft-1.21.4_%7C_1.21.11_%7C_26.2-666666?style=flat-square)

[Pobierz](../../releases/latest) · [Budowanie](#budowanie-ze-źródeł)

</div>

> [!NOTE]
> Projekt jest w fazie wczesnego dostępu, mogą występować błędy

<!--
Zrzut ekranu: wrzuć plik do docs/screenshot.png i usuń znaczniki komentarza.
<div align="center">
  <img src="docs/screenshot.png" alt="Ekran główny Whispy Client" width="800">
</div>
-->

## Wersje gry

Obsługiwane wersje: **1.21.4**, **1.21.11** i **26.2**, wszystkie na Fabric.

## Instalacja

**Wymagania:** 64-bitowy Linux albo Windows 10/11, kilka GB wolnego miejsca i konto z kupionym Minecraft: Java Edition.

Pliki znajdziesz w zakładce [Releases](../../releases/latest).

### Linux Mint, Ubuntu, Debian

Pobierz plik `.deb` i otwórz go dwuklikiem albo zainstaluj w terminalu:

```bash
sudo apt install ./nazwa-pliku.deb
```

### Fedora

```bash
sudo dnf install ./nazwa-pliku.rpm
```

### Windows

Pobierz i uruchom instalator `.exe`.

Instalator nie jest podpisany cyfrowo, dlatego Windows może pokazać ostrzeżenie SmartScreen. Uruchamiaj tylko pliki pobrane z zakładki Releases w tym repozytorium.

## Kopia zapasowa

1. W ustawieniach wybierz **Eksportuj** i wskaż profile. Możesz dołączyć też światy.
2. Przenieś plik `.whispy` na pendrive albo do chmury.
3. Na nowym lub zresetowanym systemie zainstaluj Whispy Client i przeciągnij plik na okno.

Launcher przywróci profile, mody i ustawienia, a wersje gry i Javę pobierze sam. Ta sama kopia działa na Linuxie i Windowsie.

Kopia **nie zawiera danych kont**, więc po jej przywróceniu trzeba zalogować się w grze jeszcze raz.

## Budowanie ze źródeł

Potrzebujesz [Rusta](https://rustup.rs), [Node.js](https://nodejs.org) oraz JDK 21 i 25. JDK służy do zbudowania moda `whispy-start`, który obsługuje pierwsze logowanie w grze.

Pakiety na Linux Mint, Ubuntu i Debianie:

```bash
sudo apt install build-essential curl wget file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Uruchomienie wersji deweloperskiej:

```bash
git clone https://github.com/TWOJ-NICK/whispy-client.git
cd whispy-client
npm install
cargo install tauri-cli --version "^2" --locked
cargo tauri dev
```

Zbudowanie paczek dla Twojego systemu:

```bash
cargo tauri build
```

## Informacja prawna

Whispy Client to nieoficjalny projekt, niepowiązany z Mojang ani Microsoft.

**NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**

Minecraft jest znakiem towarowym Mojang Synergies AB. Mody należą do swoich autorów i są pobierane bezpośrednio z Modrinth.
