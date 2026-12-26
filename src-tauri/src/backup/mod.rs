//! Kopia zapasowa `.whispy`: zip z profilami, światami, modami i ustawieniami launchera.
//!
//! Danych logowania nie ma w niej nigdy. Te same wykluczenia działają przy przywracaniu, bo
//! plik mógł przygotować ktoś inny.

mod contents;
pub mod names;
mod open;
mod restore;
mod save;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, Result};

pub use contents::{ProfileSize, sizes};
pub use open::{Preview, inspect};
pub use restore::{Restored, Selection, clean, restore};
pub use save::{Choice, Saved, save};

/// Rośnie, gdy starszy launcher nie poradziłby sobie z nową kopią.
const FORMAT: u32 = 1;
const MANIFEST: &str = "whispy.json";
pub const EXTENSION: &str = "whispy";
const BUFFER: usize = 256 << 10;

/// Granice, których pilnuje i zapis, i odczyt. Chronią pamięć przed spreparowaną kopią.
const MOST_FILES: u64 = 500_000;
const MOST_PROFILES: usize = 1000;
const LARGEST_LIST: u64 = 128 << 20;
const LARGEST_DATA: usize = 1 << 20;
const DEEPEST: usize = 64;

/// Zawartość `whispy.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    app: String,
    /// Milisekundy od 1970 roku.
    created: u64,
    /// Cały `settings.json` bez przydziału pamięci, bo ten zależy od komputera.
    settings: Option<Box<RawValue>>,
    profiles: Vec<SavedProfile>,
    /// Wszystkie pliki archiwum oprócz tego.
    files: Vec<Item>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedProfile {
    /// Służy tylko do odtworzenia ustawień, nigdy jako ścieżka.
    id: String,
    /// `profile.json` bez zmian. Czytany dopiero po sprawdzeniu długości.
    data: Box<RawValue>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Item {
    /// `profiles/<numer>/game/…`, zawsze z `/`.
    path: String,
    size: u64,
    sha256: String,
    /// Sekundy od 1970 roku.
    modified: Option<u64>,
}

/// Trwające zapisywanie albo przywracanie.
#[derive(Default)]
pub struct Backups(Mutex<Option<CancellationToken>>);

/// Dopóki istnieje, operację można przerwać.
pub struct Running<'a> {
    backups: &'a Backups,
    pub cancel: CancellationToken,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.backups.current() = None;
    }
}

impl Backups {
    fn current(&self) -> MutexGuard<'_, Option<CancellationToken>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin(&self) -> Running<'_> {
        let cancel = self.current().insert(CancellationToken::new()).clone();
        Running {
            backups: self,
            cancel,
        }
    }

    /// Zwraca `true`, gdy było co przerwać.
    pub fn cancel(&self) -> bool {
        let current = self.current();
        current.as_ref().inspect(|cancel| cancel.cancel()).is_some()
    }
}

/// Postęp jednej operacji w procentach.
pub struct Progress {
    cancel: CancellationToken,
    send: Box<dyn Fn(u32) + Send>,
    total: u64,
    done: u64,
    percent: u32,
}

impl Progress {
    pub fn new(cancel: CancellationToken, send: impl Fn(u32) + Send + 'static) -> Self {
        Self {
            cancel,
            send: Box::new(send),
            total: 0,
            done: 0,
            percent: 0,
        }
    }

    fn check(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        Ok(())
    }

    /// 100% oznaczałoby koniec, a zostaje jeszcze sprawdzenie i zapis na dysk.
    fn advance(&mut self, bytes: u64) -> Result<()> {
        self.check()?;
        self.done += bytes;
        let percent = (self.done as f64 / self.total.max(1) as f64 * 100.0) as u32;
        let percent = percent.min(99);
        if percent != self.percent {
            self.percent = percent;
            (self.send)(percent);
        }
        Ok(())
    }
}

/// Plik wybrany w systemowym oknie. Okno GTK nie dopisuje rozszerzenia, więc nie zapytało też
/// o zastąpienie pliku, który już je ma.
pub fn with_extension(chosen: &Path) -> PathBuf {
    if is_portal(chosen) {
        return chosen.to_owned();
    }
    let has = |extension: &std::ffi::OsStr| extension.eq_ignore_ascii_case(EXTENSION);
    if chosen.extension().is_some_and(has) {
        return chosen.to_owned();
    }
    let name = chosen.file_name().unwrap_or_default().to_string_lossy();
    let name = format!("{name}.{EXTENSION}");
    let mut path = chosen.with_file_name(&name);
    let mut number = 1;
    while path.exists() {
        number += 1;
        path = chosen.with_file_name(names::numbered(&name, number));
    }
    path
}

/// Plik, który system udostępnił piaskownicy Flatpaka. Zapis pod inną nazwą nie trafiłby na dysk.
fn is_portal(path: &Path) -> bool {
    let mut parts = path.iter().skip(1);
    let mut next = || parts.next().and_then(|part| part.to_str());
    match (next(), next()) {
        (Some("run"), Some("flatpak")) => next() == Some("doc"),
        (Some("run"), Some("user")) => next().is_some() && next() == Some("doc"),
        _ => false,
    }
}
