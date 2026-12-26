<div align="center">

<img src="docs/logo.svg" alt="Logo Whispy Client" width="160">

# Whispy Client

[English](README.md)

</div>

Lekki, nieoficjalny launcher do Minecraft: Java Edition.

> To nieoficjalny program, niepowiązany z Mojang ani Microsoft. Do gry potrzebny jest kupiony Minecraft: Java Edition.

## Co potrafi

- Pobiera Minecrafta 26.2, 1.21.11 i 1.21.4 razem z Javą, Fabric i modami podstawowymi, i uruchamia je jednym przyciskiem „Graj”.
- Loguje się w samej grze. Konta są wspólne dla wszystkich profili, można je przełączać bez restartu, a potem grać też bez internetu.
- Ma osobne profile oraz wyszukiwarkę modów z Modrinth, która sama dobiera wymagane biblioteki.
- Pakuje profile, światy i ustawienia do jednego pliku `.whispy`, który działa na Linuksie i Windowsie.
- Sam dobiera pamięć do komputera. Na czas gry zamyka się i zostawia tylko mały proces.

Nie ma reklam, newsów ani śledzenia. Łączy się tylko z serwerami Mojang, Fabric i Modrinth.

## Wymagania

| | Minimalne | Zalecane |
|---|---|---|
| System | Windows 10 (64-bit), Linux Mint 21, Ubuntu 22.04, Debian 12 | Windows 11, najnowszy Linux Mint, Ubuntu lub Fedora |
| Procesor | 64-bitowy Intel albo AMD, 4 wątki | 6 rdzeni |
| Pamięć | 4 GB (gra dostaje 2 GB) | 8 GB, a przy ponad 80 modach 16 GB |
| Karta graficzna | OpenGL 4.5 i aktualny sterownik (większość kart z ostatnich 12 lat) | osobna karta graficzna, jeśli mają działać shadery i duży zasięg widzenia |
| Dysk | 1 GB (jedna wersja gry to około 0,7 GB, a wszystkie trzy 1 GB) | 5 GB na SSD, bo dochodzą światy, mody i kopie |
| Internet | do pobierania i pierwszego logowania | |

Potrzebny jest też kupiony Minecraft: Java Edition i konto Microsoft.

Tabela dotyczy launchera z modami podstawowymi, a nie zwykłego Minecrafta. OpenGL 4.5 jest potrzebny przez Sodium. Vulkan jest opcjonalny i dostępny tylko w 26.2. Javy nie trzeba instalować. Launcher pobiera właściwą i trzyma ją u siebie.

## Instalacja

Pliki są w zakładce Releases.

- **Windows:** uruchom `Whispy-Client_…_x64-setup.exe`. Instalator nie jest podpisany płatnym certyfikatem, więc Windows może pokazać ostrzeżenie. Wtedy wybierz „Więcej informacji” i „Uruchom mimo to”. Nie potrzebuje praw administratora.
- **Linux Mint, Ubuntu, Debian:** kliknij dwa razy plik `.deb` albo zainstaluj go w terminalu: `sudo apt install ./nazwa-pliku.deb`.
- **Fedora:** `sudo dnf install ./nazwa-pliku.rpm`.

`SHA256SUMS.txt` pozwala sprawdzić, czy plik pobrał się bez zmian.

Dane launchera są w `~/.local/share/whispy-client`, a na Windowsie w `%APPDATA%\WhispyClient`. Odinstalowanie programu ich nie usuwa. Launcher nie zmienia `.minecraft` ani plików innych launcherów.

## Pobieranie wersji

„Pobierz” ściąga wszystko, czego gra potrzebuje. Każdy plik ma sprawdzaną sumę kontrolną. Przerwane pobieranie rusza od miejsca, w którym się skończyło, także po zamknięciu launchera.

W ustawieniach każdą wersję można naprawić albo usunąć. Naprawa sprawdza wszystkie pliki i przy okazji pobiera nowsze wydania Fabric, Javy i modów podstawowych. Usuwanie zostawia pliki, z których korzystają inne wersje.

Mody podstawowe (Sodium, Sodium Extra, Reese's Sodium Options, In-Game Account Switcher i wymagane przez nie Fabric API) pochodzą z Modrinth. Launcher czyta z nich, z czym działają, i wybiera najnowsze wydania, które do siebie pasują.

## Uruchamianie gry

„Graj” od razu włącza grę, a brakujące pliki dociąga po drodze. Na czas gry launcher zamyka się w całości i zostaje tylko mały `whispy-game`, który po jej końcu otwiera go z powrotem. W ustawieniach można wybrać, że launcher ma zostać otwarty albo się nie otwierać.

W launcherze nie ma logowania. Konta dodaje się w grze, w In-Game Account Switcher, i są wspólne dla wszystkich profili. Do pierwszego zalogowania kontem z kupionym Minecraftem mod `whispy-start` blokuje „Tryb jednoosobowy”, „Tryb wieloosobowy” i Minecraft Realms. Potem gra działa także bez internetu. Launcher nie czyta plików z kontami i nigdy nie zapisuje tokenów.

Gdy gra się wyłączy przez błąd, launcher pokazuje prawdopodobną przyczynę i otwiera `logs/crash.log`. Dane logowania są z tego pliku wycinane, ale przed wysłaniem go komuś i tak warto go przejrzeć.

## Profile i mody

Profil to osobny folder gry: mody, ustawienia, światy, serwery, paczki zasobów i shadery. Biblioteki i pliki gry są wspólne, więc kolejny profil prawie nie zajmuje miejsca. Każdy nowy profil ma od razu mody podstawowe.

W zakładce „Mody” są wyszukiwarka Modrinth i lista modów profilu. Launcher sam dodaje wymagane biblioteki, wybiera wydania, które do siebie pasują, i ostrzega, gdy czegoś brakuje albo mody się wykluczają. Własny plik `.jar` wystarczy przeciągnąć na okno.

## Kopia zapasowa

„Zapisz kopię” w ustawieniach pakuje wybrane profile i ustawienia launchera do jednego pliku `.whispy`. Światy można pominąć, a ich rozmiar widać przed zapisem. Kopię najlepiej trzymać na pendrivie albo w chmurze, bo awaria dysku zabrałaby też plik, który na nim leży.

Kopię przywraca się w ustawieniach, na ekranie pierwszego uruchomienia albo przez przeciągnięcie pliku na okno. Najpierw widać, co jest w środku. Potem profile dochodzą obok obecnych, a launcher sam pobiera brakujące wersje gry, Javę i Fabric. Kopia z Linuksa działa na Windowsie i odwrotnie. Przydział pamięci dobiera się od nowa.

W kopii nie ma kont, więc po przywróceniu trzeba zalogować się w grze ponownie. Launcher pomija też pliki innych modów, które wyglądają na dane logowania, i pokazuje ich listę. Nie kopiuje dzienników ani historii poleceń z czatu.

Plik to zwykły zip z listą `whispy.json`, w której każdy plik ma sumę SHA-256. Uszkodzona kopia niczego nie zmienia, bo profile pojawiają się dopiero po sprawdzeniu wszystkich plików. Mody są programami, więc przywracaj tylko kopie od osób, którym ufasz.

## Pamięć i Java

Launcher sam dobiera pamięć do komputera i liczby modów. Suwak w ustawieniach pozwala wybrać inną wartość, a przy uruchamianiu launcher ostrzega, gdy wolnej pamięci jest za mało.

Do czyszczenia pamięci w Javie launcher używa ZGC, bo prawie nie zatrzymuje gry. W pomiarach na i5-11400F, w locie przez nowo tworzone tereny, najdłuższe zatrzymanie trwało 6 ms, a z G1GC 37 ms. ZGC zajmuje za to dwa razy więcej pamięci (około 5,3 GB zamiast 2,5 GB przy przydziale 4 GB), więc gdy wolnej pamięci jest mało albo procesor ma najwyżej 4 wątki, launcher wybiera G1GC. W „Zaawansowanych” można to zmienić i dopisać własne argumenty. Argumentów z cudzej kopii, które mogłyby uruchomić inny program, launcher sam nie włącza.

Na słabszym komputerze efekty i animacje upraszczają się same. Można je też wyłączyć, a w tle i po zminimalizowaniu okna zawsze się zatrzymują.

## Uruchomienie z kodu (Linux Mint 27)

Pakiety systemowe. JDK 25 jest potrzebne tylko do zbudowania moda `whispy-start`:

```bash
sudo apt install --no-install-recommends build-essential file git libwebkit2gtk-4.1-dev librsvg2-dev nodejs npm rustup openjdk-25-jdk-headless
```

Rust, kod i narzędzie Tauri:

```bash
rustup default stable
```

```bash
git clone https://github.com/pac6ksen7/Whispy-Client.git && cd Whispy-Client
```

```bash
cargo install tauri-cli --version "^2.13" --locked
```

Zależności interfejsu i mod, który launcher ma w sobie. Mod trzeba zbudować od nowa tylko po zmianach w folderze `mod`:

```bash
npm install
```

```bash
npm run mod
```

Start:

```bash
cargo tauri dev
```

W tym trybie launcher nie zamyka się na czas gry, bo razem z nim skończyłby się serwer interfejsu.

## Budowanie i testy

```bash
cargo tauri build
```

Na Linuksie powstają pakiety `.deb` i `.rpm`, a na Windowsie instalator `.exe`. Trafiają do `src-tauri/target/release/bundle`.

```bash
npm run check && npm test && cargo test --manifest-path src-tauri/Cargo.toml
```

Dwa testy na prawdziwych plikach z Modrinth są osobno, bo potrzebują internetu i trzech wersji gry pobranych wcześniej przez launcher. Tworzą na chwilę profil „Próba z Modrinth” i go usuwają:

```bash
WHISPY_DATA=$HOME/.local/share/whispy-client cargo test --manifest-path src-tauri/Cargo.toml -- --ignored real_mods
```

Osobno jest też test kopii z plikami ponad 4 GB. Potrzebuje 15 GB wolnego miejsca na dysku:

```bash
TMPDIR=/var/tmp cargo test --manifest-path src-tauri/Cargo.toml -- --ignored files_over_4_gb
```

## Dane i logi

Wszystko leży w `~/.local/share/whispy-client`, a na Windowsie w `%APPDATA%\WhispyClient`. Logi są w podfolderze `logs`.

## Gdy okno jest puste albo migocze

Launcher startuje bez obejść. Jeśli wykryje puste okno albo dwa nieudane starty z rzędu, sam włączy `WEBKIT_DISABLE_DMABUF_RENDERER=1`, a dopiero potem `WEBKIT_DISABLE_COMPOSITING_MODE=1`. Migotania nie da się wykryć automatycznie. Wtedy uruchom launcher z obejściem ręcznie:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 whispy-client
```

## Narzędzia deweloperskie

- `npm run dev` i strona `/dev/browser.html`: podgląd interfejsu w przeglądarce. `?lang=pl` przełącza na polski.
- `python3 dev/ikona.py`: rysuje wszystkie ikony programu z `docs/logo.svg` (potrzebny pakiet `python3-pil`).
- `cargo tauri dev --config '{"build":{"devUrl":"http://127.0.0.1:1420/dev/fps.html"}}'`: pomiar płynności w prawdziwym oknie.
- `python3 dev/pomiar-ram.py $(pgrep -x whispy-client)`: pamięć (PSS) i procesor launchera razem z procesami WebKit.
- `python3 dev/pomiar-klatki.py <id okna> 3`: ile razy na sekundę zmienia się obraz okna. Id podaje `wmctrl -l`.

## Licencje

Czcionka Monocraft: SIL Open Font License 1.1 (`src/assets/fonts/Monocraft-LICENSE.txt`). Ikony pixelarticons: licencja MIT.
