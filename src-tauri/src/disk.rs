//! Drobne operacje na plikach, wspólne dla kilku modułów.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use crate::error::{AppError, Result};

pub fn remove_folder(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(AppError::file(path, error)),
        _ => Ok(()),
    }
}

/// Zmienia nazwę pliku albo folderu. Na Windowsie program antywirusowy potrafi przez chwilę
/// trzymać świeżo zapisane pliki, więc tam odmowa nie jest ostateczna.
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    const ATTEMPTS: u32 = 20;
    const PAUSE: Duration = Duration::from_millis(250);
    /// Odmowa dostępu, plik otwarty przez inny program i zablokowany fragment pliku.
    const TEMPORARY: [i32; 3] = [5, 32, 33];
    let is_final = |error: &std::io::Error| {
        let code = error.raw_os_error();
        !code.is_some_and(|code| TEMPORARY.contains(&code))
    };
    for _ in 1..ATTEMPTS {
        match fs::rename(from, to) {
            Err(error) if cfg!(windows) && !is_final(&error) => std::thread::sleep(PAUSE),
            result => return result,
        }
    }
    fs::rename(from, to)
}

pub fn folder_size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => folder_size(&entry.path()),
            Ok(metadata) if metadata.is_file() => metadata.len(),
            _ => 0,
        })
        .sum()
}

/// Brak pliku to `None`. Uszkodzony też, bo ponowna instalacja go odtworzy.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes)
        .inspect_err(|error| tracing::warn!("{}: {error}", path.display()))
        .ok()
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Unexpected(e.to_string()))?
}
