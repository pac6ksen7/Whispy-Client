//! Wybór ustawień grafiki: pierwszy start zawsze bez obejść. Dopiero gdy okno okaże się puste
//! albo dwa starty z rzędu nie dojdą do gotowego interfejsu, launcher sięga po kolejne obejście.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::paths::{Paths, write_atomic};

const MAX_FAILED_STARTS: u8 = 2;

/// Obejścia problemów z grafiką WebKitGTK. Używane tylko na Linuxie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GraphicsMode {
    #[default]
    Auto,
    NoDmabuf,
    NoCompositing,
}

#[cfg(target_os = "linux")]
mod env {
    use super::GraphicsMode;

    const DMABUF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    const COMPOSITING: &str = "WEBKIT_DISABLE_COMPOSITING_MODE";
    /// Ustawienia, dzięki którym okno zajmuje dużo mniej pamięci.
    const SAVINGS: [(&str, &str); 6] = [
        // Malowanie strony na procesorze, w dwóch wątkach. Każdy wątek malujący na karcie trzyma
        // własną pamięć, łącznie ponad 50 MB. Animacje dalej składa karta.
        ("WEBKIT_SKIA_ENABLE_CPU_RENDERING", "1"),
        ("WEBKIT_SKIA_CPU_PAINTING_THREADS", "2"),
        // Interfejs prawie nic nie liczy, więc kompilowanie JavaScriptu tylko zajmuje pamięć.
        ("JSC_useJIT", "0"),
        // Duże bufory wracają do systemu od razu po zwolnieniu, a nie zostają w procesie.
        ("MALLOC_ARENA_MAX", "2"),
        ("MALLOC_MMAP_THRESHOLD_", "65536"),
        ("MALLOC_TRIM_THRESHOLD_", "65536"),
    ];
    /// Lista zmiennych, które ustawił launcher, a nie użytkownik. Po restarcie aplikacja
    /// dziedziczy środowisko, więc bez tego znacznika obejście zostałoby na zawsze.
    pub const MARKER: &str = "WHISPY_WEBKIT_ENV";

    pub fn apply(mode: GraphicsMode) {
        // SAFETY: wywoływane na samym początku programu, gdy działa tylko jeden wątek.
        unsafe {
            if let Ok(ours) = std::env::var(MARKER) {
                for name in ours.split(',').filter(|name| !name.is_empty()) {
                    std::env::remove_var(name);
                }
                std::env::remove_var(MARKER);
            }
            let workarounds: &[&str] = match mode {
                GraphicsMode::Auto => &[],
                GraphicsMode::NoDmabuf => &[DMABUF],
                GraphicsMode::NoCompositing => &[DMABUF, COMPOSITING],
            };
            let mut ours = Vec::new();
            for (name, value) in workarounds.iter().map(|name| (*name, "1")).chain(SAVINGS) {
                if std::env::var_os(name).is_none() {
                    std::env::set_var(name, value);
                    ours.push(name);
                }
            }
            std::env::set_var(MARKER, ours.join(","));
        }
    }
}

/// Zmienne ustawione dla okna launchera nie mogą trafić do gry ani innych programów.
#[cfg(target_os = "linux")]
pub fn without_workarounds(command: &mut std::process::Command) {
    if let Ok(ours) = std::env::var(env::MARKER) {
        for name in ours.split(',').filter(|name| !name.is_empty()) {
            command.env_remove(name);
        }
        command.env_remove(env::MARKER);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn without_workarounds(_command: &mut std::process::Command) {}

/// Gra nie dostaje żadnych ustawień WebKita, także tych, które użytkownik wpisał dla launchera.
/// Zmienne Javy innych programów zmieniałyby pamięć i sposób jej czyszczenia wybrane w launcherze.
pub fn for_game(command: &mut std::process::Command) {
    without_workarounds(command);
    for name in ["_JAVA_OPTIONS", "JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS"] {
        command.env_remove(name);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("WEBKIT_") {
            command.env_remove(name);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    /// Wersja WebView i sterownika. Po ich aktualizacji sprawdzamy wszystko od nowa.
    engine: String,
    mode: GraphicsMode,
    failed_starts: u8,
    confirmed: bool,
}

impl Saved {
    fn next_start(mut self, engine: &str) -> Self {
        if self.engine != engine {
            self = Self {
                engine: engine.to_owned(),
                ..Self::default()
            };
        }
        if !self.confirmed && cfg!(target_os = "linux") {
            if self.failed_starts >= MAX_FAILED_STARTS {
                self.escalate();
            }
            self.failed_starts += 1;
        }
        self
    }

    /// Zwraca `false`, gdy nie ma już mocniejszego obejścia.
    fn escalate(&mut self) -> bool {
        self.failed_starts = 0;
        match self.mode {
            GraphicsMode::Auto => self.mode = GraphicsMode::NoDmabuf,
            GraphicsMode::NoDmabuf => self.mode = GraphicsMode::NoCompositing,
            GraphicsMode::NoCompositing => return false,
        }
        true
    }
}

pub struct Graphics {
    path: PathBuf,
    /// Tryb, z którym faktycznie działa ten proces.
    pub active: GraphicsMode,
    saved: Mutex<Saved>,
}

impl Graphics {
    /// Musi zostać wywołane przed uruchomieniem GTK i jakichkolwiek wątków.
    pub fn prepare(paths: &Paths) -> (Self, Option<String>) {
        let path = paths.graphics();
        let before: Saved = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let saved = before.clone().next_start(&engine_version());
        let active = saved.mode;

        #[cfg(target_os = "linux")]
        env::apply(active);

        let graphics = Self {
            path,
            active,
            saved: Mutex::new(saved.clone()),
        };
        let problem = (saved != before)
            .then(|| graphics.save(&saved).err())
            .flatten()
            .map(|error| error.to_string());
        (graphics, problem)
    }

    pub fn engine(&self) -> String {
        self.lock().engine.clone()
    }

    /// Czy interfejs ma narysować wzór, żeby sprawdzić, że okno nie jest puste.
    /// Problem dotyczy tylko WebKitGTK, więc na Windowsie próby nie ma.
    pub fn needs_probe(&self) -> bool {
        cfg!(target_os = "linux") && !self.lock().confirmed
    }

    pub fn confirm(&self) -> Result<()> {
        let mut saved = self.lock();
        saved.confirmed = true;
        saved.failed_starts = 0;
        self.save(&saved)
    }

    /// Okno jest puste. Zwraca `true`, jeśli warto uruchomić launcher ponownie z obejściem.
    pub fn report_blank(&self) -> Result<bool> {
        let mut saved = self.lock();
        let retry = saved.escalate();
        self.save(&saved)?;
        Ok(retry)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Saved> {
        self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, saved: &Saved) -> Result<()> {
        write_atomic(&self.path, &serde_json::to_vec_pretty(saved)?)
    }
}

fn engine_version() -> String {
    let webview = tauri::webview_version().unwrap_or_else(|_| "?".to_owned());
    // Flatpak zasłania pierwszy z tych plików. W drugim wersja jest w środku pierwszego wiersza.
    let driver = fs::read_to_string("/sys/module/nvidia/version")
        .or_else(|_| fs::read_to_string("/proc/driver/nvidia/version"));
    let is_version = |word: &&str| word.starts_with(|letter: char| letter.is_ascii_digit());
    match driver
        .unwrap_or_default()
        .split_whitespace()
        .find(is_version)
    {
        Some(driver) => format!("webview {webview}, nvidia {driver}"),
        None => format!("webview {webview}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Obejścia są tylko na Linuksie, więc gdzie indziej nieudanych startów nikt nie liczy.
    #[test]
    #[cfg(target_os = "linux")]
    fn first_start_has_no_workaround() {
        let saved = Saved::default().next_start("a");
        assert_eq!(saved.mode, GraphicsMode::Auto);
        assert_eq!(saved.failed_starts, 1);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn two_failed_starts_enable_next_workaround() {
        let saved = Saved::default().next_start("a").next_start("a");
        assert_eq!(saved.mode, GraphicsMode::Auto);
        let saved = saved.next_start("a");
        assert_eq!(saved.mode, GraphicsMode::NoDmabuf);
        let saved = saved.next_start("a").next_start("a");
        assert_eq!(saved.mode, GraphicsMode::NoCompositing);
    }

    #[test]
    fn confirmed_start_is_stable_until_engine_changes() {
        let confirmed = Saved {
            engine: "a".into(),
            mode: GraphicsMode::NoDmabuf,
            confirmed: true,
            failed_starts: 0,
        };
        assert_eq!(confirmed.clone().next_start("a"), confirmed);
        let after_update = confirmed.next_start("b");
        assert_eq!(after_update.mode, GraphicsMode::Auto);
        assert!(!after_update.confirmed);
    }
}
