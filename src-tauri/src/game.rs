//! Działająca gra. Pilnuje jej osobny, mały proces tego samego programu, bez okna i WebKita.
//! Dzięki temu launcher może na czas gry zniknąć w całości i oddać pamięć.

use std::ffi::OsStr;
use std::fs::{self, File, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::graphics;
use crate::launch::Launch;
use crate::logging;
use crate::paths::{Paths, write_atomic};
use crate::settings::AfterLaunch;

/// Program pilnujący gry, obok launchera.
const WATCHER: &str = if cfg!(windows) {
    "whispy-game.exe"
} else {
    "whispy-game"
};
/// Z tym argumentem gry pilnuje sam launcher. Tak działa `cargo tauri dev`, które buduje
/// tylko główny program.
const WATCH: &str = "--watch-game";
/// Tyle końcówki dziennika gry trafia do raportu.
const REPORT_TAIL: u64 = 2 * 1024 * 1024;
/// Nawet gdy gra nie da znaku, po tym czasie launcher uznaje, że wstała.
const READY_TIMEOUT: Duration = Duration::from_secs(180);

/// Awaria pokazywana w launcherze.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Crash {
    version: String,
    cause: Cause,
    /// Powód podany przez Fabric albo Minecrafta, po angielsku.
    details: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Cause {
    Memory,
    Mods,
    Graphics,
    /// Java odrzuciła własne argumenty użytkownika.
    Java,
    Unknown,
}

/// Trwa przez całą grę oraz przez instalację, naprawę i usuwanie wersji, więc nigdy nie dzieje
/// się to jednocześnie. Gry dzielą ją między sobą, a zmiany potrzebują jej na wyłączność.
/// System zwalnia ją sam, także po zabiciu procesu.
#[derive(Debug)]
pub struct GameLock(File);

impl Drop for GameLock {
    /// Samo zamknięcie pliku nie wystarczy, gdy ma go też program uruchomiony przez grę.
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!("nie zwolniono blokady: {error}");
        }
    }
}

impl GameLock {
    fn file(paths: &Paths) -> Result<File> {
        let path = paths.run().join("game.lock");
        let mut options = File::options();
        options.create(true).truncate(false).write(true).read(true);
        options
            .open(&path)
            .map_err(|error| AppError::file(&path, error))
    }

    /// Blokada gry. Uda się też wtedy, gdy działają już inne.
    pub fn share(paths: &Paths) -> Result<Self> {
        const ATTEMPTS: u32 = 20;
        let file = Self::file(paths)?;
        for _ in 0..ATTEMPTS {
            match file.try_lock_shared() {
                Ok(()) => return Ok(Self(file)),
                // Ktoś mógł właśnie sprawdzać, czy działa jakaś gra. Trwa to krótką chwilę.
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
                Err(TryLockError::Error(error)) => {
                    return Err(AppError::file(&paths.run(), error));
                }
            }
        }
        Err(AppError::Busy)
    }

    /// Blokada na czas zmian w plikach. Nie uda się, dopóki działa choć jedna gra.
    pub fn acquire(paths: &Paths) -> Result<Self> {
        let file = Self::file(paths)?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(TryLockError::WouldBlock) => Err(AppError::GameRunning),
            Err(TryLockError::Error(error)) => Err(AppError::file(&paths.run(), error)),
        }
    }

    /// To samo, ale kilka operacji tego launchera może trzymać blokadę wspólnie.
    pub fn hold(paths: &Paths) -> Result<Arc<Self>> {
        let mut held = paths.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(lock) = held.upgrade() {
            return Ok(lock);
        }
        let lock = Arc::new(Self::acquire(paths)?);
        *held = Arc::downgrade(&lock);
        Ok(lock)
    }
}

fn crash_path(paths: &Paths) -> PathBuf {
    paths.run().join("crash.json")
}

pub fn report_path(paths: &Paths) -> PathBuf {
    paths.logs().join("crash.log")
}

/// Awaria, której użytkownik jeszcze nie zamknął.
pub fn crash(paths: &Paths) -> Option<Crash> {
    serde_json::from_slice(&fs::read(crash_path(paths)).ok()?).ok()
}

pub fn forget_crash(paths: &Paths) -> Result<()> {
    remove(&crash_path(paths))
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(AppError::file(path, error))
        }
        _ => Ok(()),
    }
}

/// Co launcher wie o uruchomionych grach.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Games {
    /// Działa co najmniej jedna.
    running: bool,
    crash: Option<Crash>,
}

impl Games {
    pub fn now(paths: &Paths) -> Self {
        // Pilnujący zapisuje awarię, zanim zwolni blokadę, więc w tej kolejności nic nie umknie.
        let running = matches!(GameLock::hold(paths), Err(AppError::GameRunning));
        Self {
            running,
            crash: crash(paths),
        }
    }
}

/// Czeka, aż stan gier będzie inny niż `known`.
pub async fn changed(paths: &Paths, known: &Games) -> Games {
    loop {
        let games = Games::now(paths);
        if games != *known {
            return games;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Powstaje, gdy gra się wczyta. Każda uruchomiona gra ma własny plik.
pub fn ready_path(paths: &Paths, id: &str) -> PathBuf {
    paths.run().join(format!("{id}.ready"))
}

/// To, co gra i Java wypisują, zanim same otworzą swój dziennik.
fn output_path(paths: &Paths, id: &str) -> PathBuf {
    paths.logs().join(format!("game-{id}.log"))
}

/// Usuwa pliki gier, których pilnowanie przerwało wyłączenie komputera. Żadna nie może działać.
pub fn clean(paths: &Paths) {
    let is_left = |name: &str| {
        name.ends_with(".ready")
            || (name.starts_with("game-") && name.ends_with(".log"))
            // Tak nazywały się w wersji 0.1.0.
            || matches!(name, "ready" | "game.log" | "log4j2.xml")
    };
    for folder in [paths.run(), paths.logs()] {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_str().is_some_and(is_left)
                && let Err(error) = remove(&entry.path())
            {
                tracing::warn!("{error}");
            }
        }
    }
}

/// Uruchamia proces pilnujący, a on uruchamia grę.
pub fn start(paths: &Paths, launch: &Launch) -> Result<Child> {
    forget_crash(paths)?;
    let watcher = launch.launcher.with_file_name(WATCHER);
    let (program, argument) = if watcher.exists() {
        (&watcher, None)
    } else {
        (&launch.launcher, Some(WATCH))
    };
    let mut command = Command::new(program);
    command
        .args(argument)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut command);
    let mut run = || {
        let mut child = command.spawn()?;
        if let Some(mut input) = child.stdin.take() {
            input.write_all(&serde_json::to_vec(launch)?)?;
        }
        Ok(child)
    };
    run().map_err(|error| AppError::file(program, error))
}

/// Czeka, aż gra się wczyta. Zwraca `false`, gdy skończyła się wcześniej.
pub async fn until_ready(paths: &Paths, launch: &Launch, watcher: &mut Child) -> Result<bool> {
    let ready = ready_path(paths, &launch.id);
    let deadline = tokio::time::Instant::now() + READY_TIMEOUT;
    while tokio::time::Instant::now() < deadline {
        if ready.exists() {
            return Ok(true);
        }
        let ended = watcher.try_wait();
        match ended.map_err(|error| AppError::file(&ready, error))? {
            Some(status) if status.success() => return Ok(false),
            Some(status) => return Err(AppError::Watcher(status.to_string())),
            None => {}
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tracing::warn!("gra nie zgłosiła gotowości");
    Ok(true)
}

/// Czy program uruchomiono tylko po to, żeby pilnował gry.
pub fn is_watcher() -> bool {
    std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == WATCH)
}

/// System zamyka wszystkie programy, na przykład przy wylogowaniu.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Gdy grze zabraknie pamięci, systemd zamyka też programy uruchomione razem z nią. Pilnujący
/// musi wtedy zdążyć zapisać, co się stało. Gra dostaje ten sam sygnał i kończy się sama.
#[cfg(unix)]
fn finish_before_stopping() {
    extern "C" fn stopped(_signal: libc::c_int) {
        STOPPED.store(true, Ordering::Relaxed);
    }
    let handler: extern "C" fn(libc::c_int) = stopped;
    // SAFETY: funkcja tylko zapisuje zmienną atomową, a to wolno robić w obsłudze sygnału.
    unsafe { libc::signal(libc::SIGTERM, handler as libc::sighandler_t) };
}

/// Cały proces pilnujący: uruchamia grę, czeka na koniec i w razie potrzeby otwiera launcher.
pub fn watch() -> Result<()> {
    let paths = Paths::resolve()?;
    logging::init(&paths);
    #[cfg(unix)]
    finish_before_stopping();
    let launch: Launch = serde_json::from_reader(std::io::stdin().lock())?;
    let lock = GameLock::share(&paths)?;

    let crash = play(&paths, &launch, &lock);
    if let Some(crash) = &crash {
        let saved = serde_json::to_vec(crash)
            .map_err(AppError::from)
            .and_then(|json| write_atomic(&crash_path(&paths), &json));
        // Launcher i tak musi się otworzyć, na przykład gdy skończyło się miejsce na dysku.
        if let Err(error) = saved {
            tracing::error!("nie zapisano awarii: {error}");
        }
    }
    if let Err(error) = remove(&ready_path(&paths, &launch.id)) {
        tracing::warn!("{error}");
    }
    drop(lock);

    // Launcher nie wyskakuje w trakcie innej gry. Wróci po ostatniej.
    let last = GameLock::acquire(&paths).is_ok();
    let reopen = crash.is_some() || (last && launch.after == AfterLaunch::Hide);
    if reopen && !STOPPED.load(Ordering::Relaxed) {
        let mut command = Command::new(&launch.launcher);
        detach(&mut command);
        if let Err(error) = command.spawn() {
            tracing::error!("nie udało się otworzyć launchera po grze: {error}");
        }
    }
    Ok(())
}

fn play(paths: &Paths, launch: &Launch, lock: &GameLock) -> Option<Crash> {
    let output = output_path(paths, &launch.id);
    let kills = out_of_memory_kills();
    let run = || {
        let output = File::create(&output)?;
        // Czas z dysku, bo z nim porównywane są potem pliki, które zostawiła gra.
        let started = output.metadata()?.modified()?;
        let mut game = spawn(launch, output, lock)?;
        tracing::info!("gra {} działa, proces {}", launch.version, game.id());
        std::io::Result::Ok((game.id(), started, game.wait()?))
    };
    let (id, started, status) = match run() {
        Ok(ended) => ended,
        Err(error) => {
            let text = format!("Could not start {}: {error}", launch.program.display());
            tracing::error!("{text}");
            if let Err(error) = write_atomic(&report_path(paths), text.as_bytes()) {
                tracing::error!("nie zapisano raportu: {error}");
            }
            return Some(Crash {
                version: launch.version.clone(),
                cause: Cause::Unknown,
                details: vec![error.to_string()],
            });
        }
    };
    let seconds = started.elapsed().unwrap_or_default().as_secs();
    tracing::info!("gra {} zakończona po {seconds} s: {status}", launch.version);
    let said = tail(&output).unwrap_or_default();
    let evidence = Evidence::collect(&launch.folder, id, started, &said);
    // Argument w rodzaju `-version` kończy Javę bez błędu, zanim gra się włączy.
    let not_started = status.success() && evidence.is_empty() && evidence.log.is_none();
    let crash = !evidence.is_empty() || not_started || !(status.success() || was_stopped(status));
    let crash = crash.then(|| {
        let report = without_tokens(&report(launch, status, &evidence, &output));
        if let Err(error) = write_atomic(&report_path(paths), report.as_bytes()) {
            tracing::error!("nie zapisano raportu: {error}");
        }
        let out_of_memory = was_killed(status) && out_of_memory_kills() > kills;
        Crash {
            version: launch.version.clone(),
            cause: if not_started {
                Cause::Java
            } else {
                cause(&report, out_of_memory)
            },
            details: details(&report),
        }
    });
    // Zostaje tylko raport, z którego wycięto tokeny. Resztę gra ma we własnym dzienniku.
    if let Err(error) = remove(&output) {
        tracing::warn!("{error}");
    }
    crash
}

fn spawn(launch: &Launch, output: File, lock: &GameLock) -> std::io::Result<Child> {
    // Gra nic stąd nie czyta. Trzyma w ten sposób blokadę także po zabiciu pilnującego.
    let input = if cfg!(unix) {
        Stdio::from(lock.0.try_clone()?)
    } else {
        Stdio::null()
    };
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .current_dir(&launch.folder)
        .stdin(input)
        .stdout(output.try_clone()?)
        .stderr(output);
    graphics::for_game(&mut command);
    command.spawn()
}

/// Zamknięcie terminala albo launchera nie może zamknąć gry.
fn detach(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NEW_PROCESS_GROUP);
    }
}

/// Pliki, które gra i Java zostawiają po awarii.
struct Evidence {
    crash_report: Option<PathBuf>,
    java_error: Option<PathBuf>,
    /// Dziennik tej gry. Brak oznacza, że Java padła, zanim gra zaczęła go pisać.
    log: Option<PathBuf>,
}

impl Evidence {
    /// `said` to, co gra wypisała. Podaje tam nazwę swojego raportu, a w tym samym folderze
    /// mógł leżeć też raport drugiej gry.
    fn collect(folder: &Path, id: u32, started: SystemTime, said: &str) -> Self {
        let fresh = |path: &PathBuf| {
            let modified = fs::metadata(path).and_then(|metadata| metadata.modified());
            modified.is_ok_and(|modified| modified >= started)
        };
        let reports = fs::read_dir(folder.join("crash-reports"));
        let reports = reports.into_iter().flatten().flatten();
        let own = reports.filter(|entry| said.contains(&*entry.file_name().to_string_lossy()));
        Self {
            crash_report: own.map(|entry| entry.path()).filter(fresh).max(),
            java_error: Some(folder.join(format!("hs_err_pid{id}.log"))).filter(fresh),
            log: Some(folder.join("logs").join("latest.log")).filter(fresh),
        }
    }

    fn is_empty(&self) -> bool {
        self.crash_report.is_none() && self.java_error.is_none()
    }
}

/// Grę zamknięto z zewnątrz, na przykład przy wylogowaniu. To nie jest awaria.
#[cfg(unix)]
fn was_stopped(status: ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    let signals = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];
    // Java łapie te sygnały, sprząta po sobie i kończy się kodem 128 + numer.
    signals
        .iter()
        .any(|&signal| status.signal() == Some(signal) || status.code() == Some(128 + signal))
}

#[cfg(not(unix))]
fn was_stopped(_status: ExitStatus) -> bool {
    false
}

/// Tak system zabija programy, gdy kończy się pamięć, ale tak samo działa „Zakończ proces”.
#[cfg(unix)]
fn was_killed(status: ExitStatus) -> bool {
    std::os::unix::process::ExitStatusExt::signal(&status) == Some(libc::SIGKILL)
}

#[cfg(not(unix))]
fn was_killed(_status: ExitStatus) -> bool {
    false
}

/// Ile programów system zabił już z braku pamięci.
fn out_of_memory_kills() -> u64 {
    let counters = fs::read_to_string("/proc/vmstat").unwrap_or_default();
    let count = counters
        .lines()
        .find_map(|line| line.strip_prefix("oom_kill "));
    count.and_then(|count| count.parse().ok()).unwrap_or(0)
}

/// Napisy pochodzą z Javy, Minecrafta i Fabric Loadera.
fn cause(report: &str, out_of_memory: bool) -> Cause {
    const MEMORY: [&str; 5] = [
        "java.lang.OutOfMemoryError",
        "GpuOutOfMemoryException",
        "insufficient memory for the Java Runtime Environment",
        "Could not reserve enough space",
        "Failed to allocate initial Java heap",
    ];
    const MODS: [&str; 4] = [
        "Some of your mods are incompatible",
        "Could not execute entrypoint stage",
        "MixinApplyError",
        "MixinTransformerError",
    ];
    const GRAPHICS: [&str; 3] = [
        "Failed to create window",
        "Failed to initialize GLFW",
        "No supported graphics backend was found",
    ];
    const JAVA: [&str; 2] = [
        "Could not create the Java Virtual Machine",
        "Error occurred during initialization of VM",
    ];
    let has = |words: &[&str]| words.iter().any(|word| report.contains(word));
    if out_of_memory || has(&MEMORY) {
        Cause::Memory
    } else if has(&MODS) {
        Cause::Mods
    } else if has(&GRAPHICS) {
        Cause::Graphics
    } else if has(&JAVA) {
        Cause::Java
    } else {
        Cause::Unknown
    }
}

/// Fabric wymienia pod nagłówkiem, który mod czego potrzebuje. Raport Minecrafta ma opis miejsca
/// awarii i pod nim nazwę błędu.
fn details(report: &str) -> Vec<String> {
    const MOST: usize = 3;
    const LONGEST: usize = 200;
    let short = |line: &str| line.trim().chars().take(LONGEST).collect::<String>();
    if let Some((_, mods)) = report.split_once("\nMore details:\n") {
        let reasons = mods.lines().map_while(|line| line.strip_prefix("\t - "));
        return reasons.take(MOST).map(short).collect();
    }
    let Some((_, crash)) = report.split_once("\nDescription: ") else {
        return Vec::new();
    };
    let lines = crash.lines().filter(|line| !line.trim().is_empty());
    lines.take(2).map(short).collect()
}

/// Jeden plik ze wszystkim, co pomaga znaleźć przyczynę.
fn report(launch: &Launch, status: ExitStatus, evidence: &Evidence, output: &Path) -> String {
    let mut report = format!(
        "Whispy Client {}\nMinecraft {}\n{status}\n\nMods:\n",
        env!("CARGO_PKG_VERSION"),
        launch.version
    );
    for name in &launch.mods {
        report.push_str(&format!("  {name}\n"));
    }
    // W dzienniku gry nie ma tego, co wypisały sama Java i sterownik karty graficznej.
    let files = [&evidence.crash_report, &evidence.java_error, &evidence.log];
    for path in files
        .into_iter()
        .flatten()
        .map(PathBuf::as_path)
        .chain([output])
    {
        report.push_str(&format!("\n===== {} =====\n", path.display()));
        match tail(path) {
            Ok(text) => report.push_str(&text),
            Err(error) => report.push_str(&error.to_string()),
        }
    }
    report
}

fn tail(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(REPORT_TAIL)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Mody potrafią wypisać do dziennika całą odpowiedź serwera logowania. Raport bywa wysyłany
/// innym, więc tokeny są z niego wycinane: po nazwie pola i po wyglądzie.
fn without_tokens(text: &str) -> String {
    const HIDDEN: &str = "[hidden]";
    /// Dłuższe ciągi jednego rodzaju to tokeny. Nazwy klas i ścieżki są krótsze.
    const LONGEST: usize = 160;
    let in_url_token = |letter: char| letter.is_ascii_alphanumeric() || "-_.*!$".contains(letter);
    let in_base64 = |letter: char| letter.is_ascii_alphanumeric() || "+/=".contains(letter);
    let in_word = |letter: char| in_url_token(letter) || in_base64(letter);
    let is_token = |word: &str| {
        word.split(|letter| !in_url_token(letter))
            .chain(word.split(|letter| !in_base64(letter)))
            .any(|part| part.len() > LONGEST)
    };

    let text = without_secret_fields(text, HIDDEN);
    let mut result = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let end = rest.find(|letter| !in_word(letter)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        result.push_str(if is_token(word) { HIDDEN } else { word });
        let end = after.find(in_word).unwrap_or(after.len());
        result.push_str(&after[..end]);
        rest = &after[end..];
    }
    result
}

/// Zasłania wartości pól JSON, w których serwery logowania podają dane konta.
fn without_secret_fields(text: &str, hidden: &str) -> String {
    const SECRET: [&str; 8] = [
        "access_token",
        "refresh_token",
        "id_token",
        "identityToken",
        "Token",
        "device_code",
        "user_code",
        "uhs",
    ];
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(quote) = rest.find('"') {
        let (before, after) = rest.split_at(quote + 1);
        result.push_str(before);
        rest = after;
        let value = SECRET.iter().find_map(|name| {
            // Cudzysłowy mogą być poprzedzone ukośnikiem, gdy JSON jest zapisany w tekście.
            let after = rest.strip_prefix(name)?.trim_start_matches('\\');
            let after = after.strip_prefix('"')?.trim_start();
            let after = after.strip_prefix(':')?.trim_start();
            after.trim_start_matches('\\').strip_prefix('"')
        });
        if let Some(value) = value {
            result.push_str(&rest[..rest.len() - value.len()]);
            result.push_str(hidden);
            rest = &value[value.find('"').unwrap_or(value.len())..];
        }
    }
    result.push_str(rest);
    result
}

/// Otwiera plik w domyślnym programie systemu.
pub fn open_file(path: &Path) -> Result<()> {
    let opener = OsStr::new(if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    });
    let mut command = Command::new(opener);
    command.stdin(Stdio::null());
    // Eksplorator dzieli argument na przecinkach, a cudzysłów Rust dodaje tylko przy spacji.
    #[cfg(windows)]
    if path.to_string_lossy().contains(',') {
        use std::os::windows::process::CommandExt;
        let mut quoted = std::ffi::OsString::from("\"");
        quoted.push(path);
        quoted.push("\"");
        command.raw_arg(quoted);
    } else {
        command.arg(path);
    }
    #[cfg(not(windows))]
    command.arg(path);
    command.stdout(Stdio::null()).stderr(Stdio::null());
    graphics::without_workarounds(&mut command);
    detach(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| AppError::file(Path::new(opener), error))?;
    // Ktoś musi odebrać wynik, inaczej po programie zostałby wpis w systemie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    struct Setup {
        _dir: tempfile::TempDir,
        paths: Paths,
        folder: PathBuf,
    }

    impl Setup {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::at(dir.path().join("dane")).unwrap();
            let folder = dir.path().join("gra");
            fs::create_dir_all(folder.join("logs")).unwrap();
            fs::create_dir_all(folder.join("crash-reports")).unwrap();
            Self {
                _dir: dir,
                paths,
                folder,
            }
        }

        /// Zamiast gry działa skrypt powłoki.
        fn launch(&self, script: &str) -> Launch {
            Launch {
                id: "1".into(),
                launcher: PathBuf::new(),
                version: "26.2".into(),
                program: "/bin/sh".into(),
                args: vec!["-c".into(), script.into()],
                folder: self.folder.clone(),
                mods: vec!["sodium.jar".into()],
                after: AfterLaunch::Hide,
            }
        }

        fn play(&self, script: &str) -> Option<Cause> {
            let launch = self.launch(script);
            let lock = GameLock::share(&self.paths).unwrap();
            play(&self.paths, &launch, &lock).map(|crash| crash.cause)
        }

        fn report(&self) -> String {
            fs::read_to_string(report_path(&self.paths)).unwrap()
        }
    }

    #[test]
    fn normal_end_is_not_a_crash() {
        let setup = Setup::new();
        assert_eq!(setup.play("echo ok > logs/latest.log"), None);
        assert_eq!(setup.play("kill -TERM $$"), None);
        assert_eq!(setup.play("exit 143"), None);
        assert!(!output_path(&setup.paths, "1").exists());
        assert!(!report_path(&setup.paths).exists());
    }

    #[test]
    fn crash_explains_the_cause_and_saves_a_report() {
        let setup = Setup::new();
        let mods = "echo 'Some of your mods are incompatible with the game' > logs/latest.log";
        assert_eq!(setup.play(&format!("{mods}; exit 1")), Some(Cause::Mods));
        assert!(setup.report().contains("sodium.jar"));
        assert!(setup.report().contains("Some of your mods"));
        assert!(!output_path(&setup.paths, "1").exists());

        // Java padła przed otwarciem dziennika, więc zostaje to, co wypisała.
        fs::remove_file(setup.folder.join("logs/latest.log")).unwrap();
        let memory = "echo 'Could not reserve enough space for object heap' >&2; exit 1";
        assert_eq!(setup.play(memory), Some(Cause::Memory));
        assert!(setup.report().contains("object heap"));

        let option = "echo 'Error: Could not create the Java Virtual Machine.' >&2; exit 1";
        assert_eq!(setup.play(option), Some(Cause::Java));

        // Zabita ręcznie, a nie przez system z braku pamięci.
        assert_eq!(setup.play("kill -KILL $$"), Some(Cause::Unknown));
        assert_eq!(setup.play("exit 1"), Some(Cause::Unknown));
        // Kończy się tak dzięki modowi whispy-start.
        let window = "echo 'Failed to create window: ' > logs/latest.log; exit 1";
        assert_eq!(setup.play(window), Some(Cause::Graphics));
    }

    #[test]
    fn crash_report_counts_even_with_exit_code_zero() {
        let setup = Setup::new();
        let report = "echo 'Failed to initialize GLFW' > crash-reports/crash-1-client.txt";
        let said = "echo \"#@!@# Game crashed! Crash report saved to: #@!@# $PWD/crash-reports/crash-1-client.txt\"";
        let script = format!("{report}; {said}");
        assert_eq!(setup.play(&script), Some(Cause::Graphics));
        // Stary raport nie robi awarii z następnej, udanej gry.
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(setup.play("echo x > logs/latest.log"), None);
    }

    /// Dwie gry z jednego profilu mają wspólny folder raportów.
    #[test]
    fn crash_of_another_game_is_not_ours() {
        let setup = Setup::new();
        let script = "echo x > crash-reports/crash-2-client.txt; echo x > logs/latest.log";
        assert_eq!(setup.play(script), None);
    }

    #[test]
    fn java_that_ends_before_the_game_is_reported() {
        assert_eq!(Setup::new().play("exit 0"), Some(Cause::Java));
    }

    #[test]
    fn missing_java_is_reported() {
        let setup = Setup::new();
        let launch = Launch {
            id: "1".into(),
            launcher: PathBuf::new(),
            version: "26.2".into(),
            program: setup.folder.join("brak"),
            args: Vec::new(),
            folder: setup.folder.clone(),
            mods: Vec::new(),
            after: AfterLaunch::Keep,
        };
        let lock = GameLock::share(&setup.paths).unwrap();
        assert!(play(&setup.paths, &launch, &lock).is_some());
        assert!(setup.report().contains("brak"));
    }

    #[test]
    fn details_name_the_guilty_mod() {
        let fabric =
            "x\nMore details:\n\t - Mod 'A' (a) 1.0 requires b, which is missing!\n\tat net.X\n";
        assert_eq!(
            details(fabric),
            ["Mod 'A' (a) 1.0 requires b, which is missing!"]
        );
        let crash =
            "a\nDescription: Rendering screen\n\njava.lang.NullPointerException: x\n\tat y\n";
        assert_eq!(
            details(crash),
            ["Rendering screen", "java.lang.NullPointerException: x"]
        );
        assert!(details("nic").is_empty());
    }

    #[test]
    fn reports_never_contain_tokens() {
        let jwt = format!("eyJ{}.{}-_x", "aB3".repeat(60), "Zz9".repeat(20));
        let refresh = format!("M.C5_BAY.0.U.-{}*!$$", "Qw1".repeat(50));
        let base64 = "EwB4+aQ/9".repeat(60) + "==";
        for token in [&jwt, &refresh, &base64] {
            let text = format!("ą nagłówek: {token} net.fabricmc.X\n");
            let clean = "ą nagłówek: [hidden] net.fabricmc.X\n";
            assert_eq!(without_tokens(&text), clean);
        }
        // Krótkie wartości rozpoznaje tylko nazwa pola, także w JSON zapisanym w tekście.
        assert_eq!(
            without_tokens(r#"{"access_token": "a\/b", "uhs":"12","name":"Steve"}"#),
            r#"{"access_token": "[hidden]", "uhs":"[hidden]","name":"Steve"}"#
        );
        let nested = without_tokens(r#""{\"Token\":\"abc\",\"x\":1}" i dalej"#);
        assert!(!nested.contains("abc") && nested.ends_with("i dalej"));
        let path = format!("/home/x/{}/a.b.C$D.jar", "folder/".repeat(20));
        assert_eq!(without_tokens(&path), path);
    }

    #[test]
    fn many_games_run_at_once_but_never_during_changes() {
        let setup = Setup::new();
        let is_running = || Games::now(&setup.paths).running;
        let first = GameLock::share(&setup.paths).unwrap();
        let second = GameLock::share(&setup.paths).unwrap();
        drop(first);
        assert!(is_running());
        assert!(matches!(
            GameLock::acquire(&setup.paths),
            Err(AppError::GameRunning)
        ));
        drop(second);
        assert!(!is_running());

        let changes = GameLock::acquire(&setup.paths).unwrap();
        assert!(matches!(GameLock::share(&setup.paths), Err(AppError::Busy)));
        // Samo sprawdzenie stanu trwa chwilę i nie może przeszkodzić w starcie.
        let waiting = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            drop(changes);
        });
        assert!(GameLock::share(&setup.paths).is_ok());
        waiting.join().unwrap();
    }

    #[tokio::test]
    async fn crash_is_seen_while_another_game_runs() {
        let setup = Setup::new();
        let _other = GameLock::share(&setup.paths).unwrap();
        let known = Games::now(&setup.paths);
        assert!(known.running && known.crash.is_none());
        let crash = Crash {
            version: "26.2".into(),
            cause: Cause::Mods,
            details: Vec::new(),
        };
        let saved = serde_json::to_vec(&crash).unwrap();
        write_atomic(&crash_path(&setup.paths), &saved).unwrap();
        let games = changed(&setup.paths, &known).await;
        assert!(games.running);
        assert_eq!(games.crash, Some(crash));
    }

    #[test]
    fn leftovers_of_games_are_removed() {
        let setup = Setup::new();
        let left = [
            ready_path(&setup.paths, "1"),
            output_path(&setup.paths, "1"),
            setup.paths.run().join("ready"),
        ];
        let kept = [
            report_path(&setup.paths),
            setup.paths.logs().join("launcher.2026-12-26.log"),
            setup.paths.run().join("whispy-start-26.2.jar"),
        ];
        for path in left.iter().chain(&kept) {
            fs::write(path, "x").unwrap();
        }
        clean(&setup.paths);
        assert!(left.iter().all(|path| !path.exists()));
        assert!(kept.iter().all(|path| path.exists()));
    }

    #[cfg(unix)]
    #[test]
    fn game_keeps_the_lock_without_its_watcher() {
        use std::os::fd::AsRawFd;
        let setup = Setup::new();
        let lock = GameLock::share(&setup.paths).unwrap();
        let launch = setup.launch("exec sleep 30");
        let output = File::create(setup.folder.join("game.log")).unwrap();
        let mut game = spawn(&launch, output, &lock).unwrap();
        // Po zabitym pilnującym system zamyka plik, ale nikt nie zdejmuje blokady.
        let lock = std::mem::ManuallyDrop::new(lock);
        // SAFETY: nikt więcej nie używa tego pliku.
        assert_eq!(unsafe { libc::close(lock.0.as_raw_fd()) }, 0);
        assert!(matches!(
            GameLock::acquire(&setup.paths),
            Err(AppError::GameRunning)
        ));
        game.kill().unwrap();
        game.wait().unwrap();
        // Test obok mógł właśnie uruchamiać program, który przez chwilę ma kopię tego pliku.
        GameLock::file(&setup.paths).unwrap().lock().unwrap();
    }
}
