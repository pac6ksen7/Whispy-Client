<div align="center">

# Whispy Client

**Lekki, niezależny launcher do Minecraft: Java Edition.**
Bez reklam, bez newsów, bez zbędnych funkcji.

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri_v2-1a1a1a?style=flat-square&logo=tauri&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-.deb_%7C_.rpm-333333?style=flat-square&logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-.exe-4d4d4d?style=flat-square)
![Minecraft](https://img.shields.io/badge/Minecraft-1.21.4_%7C_1.21.11_%7C_26.2-666666?style=flat-square)

[Pobierz](../../releases/latest) · [Zgłoś błąd](../../issues) · [Budowanie](#budowanie-ze-źródeł)

</div>

> [!NOTE]
> Projekt jest w trakcie tworzenia. Część opisanych funkcji może jeszcze nie działać.

<!--
Zrzut ekranu: wrzuć plik do docs/screenshot.png i usuń znaczniki komentarza.
<div align="center">
  <img src="docs/screenshot.png" alt="Ekran główny Whispy Client" width="800">
</div>
-->

## Funkcje

- **Wszystko w jednym miejscu.** Launcher sam pobiera grę, Javę, Fabric i mody. Nie potrzebuje żadnego innego launchera.
- **Mody z Modrinth.** Wyszukujesz, klikasz „Dodaj” i grasz. Wymagane zależności instalują się same.
- **Profile.** Każdy profil ma własne mody, configi, resource packi, shadery i listę serwerów.
- **Kopia zapasowa w jednym pliku.** Po resecie komputera wrzucasz plik `.whispy` i odzyskujesz mody oraz ustawienia.
- **Automatyczny dobór RAM-u.** Launcher dopasowuje pamięć i opcje Javy do komputera. Możesz to zmienić ręcznie.
- **Mało zajmuje podczas gry.** Po uruchomieniu Minecrafta launcher zwalnia swoje okno z pamięci.
- **Polski i angielski.** Język zmieniasz w ustawieniach bez restartu.

## Wersje gry i mody podstawowe

Obsługiwane wersje: **1.21.4**, **1.21.11** i **26.2**, wszystkie na Fabric.

Razem z każdą wersją launcher pobiera z Modrinth te mody:

| Mod | Do czego służy |
|---|---|
| [Sodium](https://modrinth.com/mod/sodium) | więcej FPS-ów i płynniejsza gra |
| [Sodium Extra](https://modrinth.com/mod/sodium-extra) | dodatkowe opcje grafiki |
| [Reese's Sodium Options](https://modrinth.com/mod/reeses-sodium-options) | wygodniejsze menu ustawień Sodium |
| [In-Game Account Switcher](https://modrinth.com/mod/in-game-account-switcher) | dodawanie i przełączanie kont w grze |

Potrzebne im biblioteki, na przykład Fabric API, instalują się automatycznie.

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

## Pierwsze uruchomienie

1. Otwórz Whispy Client, wybierz wersję gry i ją pobierz.
2. Kliknij **Graj**. Launcher nie wymaga logowania.
3. W menu gry kliknij **Zaloguj się** i dodaj konto Microsoft przez In-Game Account Switcher.

Do pierwszego logowania przyciski gry są zablokowane, bo Whispy Client sprawdza, czy konto ma kupionego Minecrafta. Potem są odblokowane na stałe, we wszystkich wersjach i profilach, także bez internetu.

Żeby wejść na serwer, który sprawdza konta, po uruchomieniu gry wybierz swoje konto w In-Game Account Switcherze.

## Kopia zapasowa

1. W ustawieniach wybierz **Eksportuj** i wskaż profile. Możesz dołączyć też światy.
2. Przenieś plik `.whispy` na pendrive albo do chmury.
3. Na nowym lub zresetowanym systemie zainstaluj Whispy Client i przeciągnij plik na okno.

Launcher przywróci profile, mody i ustawienia, a wersje gry i Javę pobierze sam. Ta sama kopia działa na Linuxie i Windowsie.

Kopia **nie zawiera danych kont**, więc po jej przywróceniu trzeba zalogować się w grze jeszcze raz.

## Ile RAM-u dostaje gra

| RAM komputera | Domyślnie | Przy ponad 80 modach |
|---|---|---|
| 4 GB | 2 GB | 2 GB |
| 8 GB | 3 GB | 4 GB |
| 16 GB | 4 GB | 6 GB |
| 32 GB i więcej | 6 GB | 8 GB |

Własną wartość ustawisz suwakiem w ustawieniach. Więcej RAM-u nie zawsze znaczy płynniejszą grę: zbyt duży przydział może ją spowolnić.

## Wygląd

Czerń, biel i szarości, ostre rogi i pikselowa czcionka w stylu Minecrafta. Do tego krótkie, płynne animacje, które można wyłączyć w ustawieniach.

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

## Technologia

- **Rust i Tauri v2**: pobieranie, pliki, profile i uruchamianie gry
- **Svelte 5 i TypeScript**: interfejs
- **Fabric**: loader modów
- **Modrinth API**: wyszukiwanie i pobieranie modów

## Najczęstsze pytania

**Czy mogę grać bez kupionego Minecrafta?**
Nie. Potrzebne jest konto Microsoft z Minecraft: Java Edition.

**Czy Whispy Client widzi moje hasło?**
Nie. Logujesz się w grze przez In-Game Account Switcher, a launcher nie zapisuje haseł ani tokenów.

**Czy zmieni coś w moim folderze `.minecraft`?**
Nie. Whispy Client trzyma wszystko we własnym folderze.

**Okno jest puste albo migocze na karcie NVIDIA. Co zrobić?**
Uruchom launcher z terminala tym poleceniem:

```bash
env WEBKIT_DISABLE_DMABUF_RENDERER=1 whispy-client
```

Jeśli to pomoże, [zgłoś błąd](../../issues) i podaj model karty oraz wersję sterownika.

## Informacja prawna

Whispy Client to nieoficjalny projekt, niepowiązany z Mojang ani Microsoft.

**NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.**

Minecraft jest znakiem towarowym Mojang Synergies AB. Mody należą do swoich autorów i są pobierane bezpośrednio z Modrinth.
