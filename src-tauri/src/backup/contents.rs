//! Co z folderu gry trafia do kopii.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::names::numbered;
use super::{DEEPEST, MOST_FILES};
use crate::accounts;
use crate::error::{AppError, Result};
use crate::paths::Paths;
use crate::profiles;

/// Zbędne albo zależne od komputera: dzienniki, pamięć podręczna i pliki, które powstaną same.
const REPLACEABLE: [&str; 7] = [
    "logs",
    "crash-reports",
    ".fabric",
    ".mixin.out",
    "downloads",
    "server-resource-packs",
    "debug",
];

/// Klucze i historia poleceń, w której bywa hasło wpisane na serwerze.
const PRIVATE: [&str; 4] = [
    "profilekeys",
    "command_history.txt",
    "usercache.json",
    // Pamięć przeglądarki oficjalnego launchera, na wypadek skopiowania całego `.minecraft`.
    "webcache2",
];
/// Konta i ustawienia oficjalnego launchera, na przykład `launcher_accounts.json`.
const OFFICIAL_LAUNCHER: &str = "launcher_";

/// Konta w ustawieniach innych modów, także starszego In-Game Account Switchera.
const PRIVATE_FILES: [[&str; 2]; 4] = [
    ["config", "ias.json"],
    ["config", "sodium-fingerprint.json"],
    ["essential", "microsoft_accounts.json"],
    ["meteor-client", "accounts.nbt"],
];

/// Tu mody nie trzymają ustawień, za to pliki bywają duże i liczne.
const WITHOUT_SETTINGS: [&str; 6] = [
    "mods",
    "saves",
    "backups",
    "resourcepacks",
    "shaderpacks",
    "screenshots",
];
const LARGEST_SETTINGS: u64 = 1 << 20;

pub struct Found {
    /// Względem folderu gry, zawsze z `/`.
    pub path: String,
    pub source: PathBuf,
    pub size: u64,
}

#[derive(Default)]
pub struct Contents {
    pub files: Vec<Found>,
    /// Pliki, których nie dało się dołączyć. Użytkownik musi o nich wiedzieć.
    pub skipped: Vec<String>,
}

/// Ile zajmie profil w kopii. Światy są liczone osobno.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSize {
    pub id: String,
    pub size: u64,
    pub worlds: usize,
    pub worlds_size: u64,
    /// Plik albo folder, którego nie da się odczytać. Takiego profilu nie można zapisać.
    pub unreadable: Option<String>,
}

/// Rozmiary profili, które mają cokolwiek na dysku.
pub fn sizes(paths: &Paths) -> Result<Vec<ProfileSize>> {
    let profiles = profiles::list(paths).into_iter();
    let saved = profiles.filter(|profile| paths.profiles().join(&profile.id).is_dir());
    saved
        .map(|profile| {
            // Pozostałe profile nadal można zapisać.
            let unreadable = |path: String| ProfileSize {
                id: profile.id.clone(),
                size: 0,
                worlds: 0,
                worlds_size: 0,
                unreadable: Some(path),
            };
            let files = match contents(paths, &profile.id, true) {
                Ok(found) => found.files,
                Err(AppError::File { path, source }) => {
                    tracing::warn!("{path}: {source}");
                    return Ok(unreadable(path));
                }
                Err(error @ AppError::TooManyFiles) => {
                    let folder = paths.game(&profile.id).display().to_string();
                    tracing::warn!("{folder}: {error}");
                    return Ok(unreadable(folder));
                }
                Err(error) => return Err(error),
            };
            let (worlds, rest): (Vec<_>, Vec<_>) =
                files.iter().partition(|file| is_world(&file.path));
            let sum = |files: &[&Found]| files.iter().map(|file| file.size).sum();
            Ok(ProfileSize {
                size: sum(&rest),
                worlds: worlds_in(files.iter().map(|file| file.path.as_str())),
                worlds_size: sum(&worlds),
                unreadable: None,
                id: profile.id,
            })
        })
        .collect()
}

/// Światy razem z ich kopiami, które robi gra.
fn is_world(path: &str) -> bool {
    let top = path.split('/').next().unwrap_or_default();
    ["saves", "backups"].contains(&top)
}

/// Reszta ścieżki w folderze `top`. Windows nie rozróżnia wielkości liter w nazwach folderów.
fn inside<'a>(path: &'a str, top: &str) -> Option<&'a str> {
    let (first, rest) = path.split_once('/')?;
    first.eq_ignore_ascii_case(top).then_some(rest)
}

pub fn worlds_in<'a>(paths: impl Iterator<Item = &'a str>) -> usize {
    let level = |path: &str| {
        let world = inside(path, "saves")?.strip_suffix("/level.dat")?;
        (!world.contains('/')).then_some(())
    };
    paths.filter_map(level).count()
}

pub fn mods_in<'a>(paths: impl Iterator<Item = &'a str>) -> usize {
    let jar = |path: &str| {
        let name = inside(path, "mods")?;
        let name = name.strip_suffix(".disabled").unwrap_or(name);
        (!name.contains('/') && name.ends_with(".jar")).then_some(())
    };
    paths.filter_map(jar).count()
}

/// Czego nie ma w żadnej kopii i czego nie wolno z niej przywrócić.
pub fn is_excluded(path: &str) -> bool {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let parts: Vec<&str> = path.split('/').collect();
    let (Some(top), Some(last)) = (parts.first(), parts.last()) else {
        return true;
    };
    let is_top = |names: &[&str]| names.iter().any(|name| same(top, name));
    let ends = |name: &str, end: &str| name.to_ascii_lowercase().ends_with(end);
    let dump = |name: &str| {
        name.starts_with("hs_err_pid") || name.starts_with("replay_pid") || ends(name, ".hprof")
    };
    parts.iter().any(|part| same(part, accounts::FOLDER))
        || last.to_ascii_lowercase().contains(".do_not_send_to_anyone")
        || top.to_ascii_lowercase().starts_with(OFFICIAL_LAUNCHER)
        || is_top(&REPLACEABLE)
        || is_top(&PRIVATE)
        || (parts.len() == 1 && dump(top))
        || PRIVATE_FILES
            .iter()
            .any(|[folder, file]| parts.len() == 2 && same(top, folder) && same(last, file))
}

/// Czy plik może być ustawieniami moda, a więc zawierać token logowania.
pub fn may_hold_token(path: &str, size: u64) -> bool {
    let top = path.split('/').next().unwrap_or_default();
    let large = size > LARGEST_SETTINGS;
    !large && !WITHOUT_SETTINGS.contains(&top)
}

/// Szuka trzech jednoznacznych kształtów tokenów logowania.
pub fn has_token(bytes: &[u8]) -> bool {
    is_jwt_inside(bytes) || is_microsoft_inside(bytes) || is_token_field_inside(bytes)
}

fn positions<'a>(bytes: &'a [u8], what: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let windows = bytes.windows(what.len()).enumerate();
    windows.filter_map(move |(at, window)| (window == what).then_some(at))
}

/// Długość ciągu znaków, z których składają się części tokenów.
fn word(bytes: &[u8]) -> usize {
    let is_word = |byte: &&u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    bytes.iter().take_while(is_word).count()
}

/// `nagłówek.treść.podpis`, gdzie nagłówek to zakodowane `{"`.
fn is_jwt_inside(bytes: &[u8]) -> bool {
    positions(bytes, b"eyJ").any(|at| {
        let head = word(&bytes[at..]);
        let Some((b'.', rest)) = bytes[at + head..].split_first() else {
            return false;
        };
        let body = word(rest);
        head >= 16 && body >= 16 && rest.get(body) == Some(&b'.')
    })
}

/// Token odświeżający Microsoftu zaczyna się jak `M.C507_BAY.`.
fn is_microsoft_inside(bytes: &[u8]) -> bool {
    positions(bytes, b"M.").any(|at| {
        let rest = &bytes[at + 2..];
        let part = word(rest);
        (5..=14).contains(&part)
            && matches!(rest[0], b'C' | b'R')
            && rest[1].is_ascii_digit()
            && rest[..part].contains(&b'_')
            && rest.get(part) == Some(&b'.')
    })
}

/// `accessToken`, `refresh-token` albo `XBL_TOKEN` z długą wartością.
fn is_token_field_inside(bytes: &[u8]) -> bool {
    const FIELDS: [&[u8]; 3] = [b"accesstoken", b"refreshtoken", b"xbltoken"];
    let letters = bytes.iter().filter(|byte| !matches!(byte, b'-' | b'_'));
    let plain: Vec<u8> = letters.map(u8::to_ascii_lowercase).collect();
    // Między nazwą a wartością bywa cudzysłów, dwukropek, znacznik XML albo nowy wiersz.
    let is_gap = |byte: &&u8| !byte.is_ascii_alphanumeric();
    let is_value = |byte: &&u8| {
        byte.is_ascii_alphanumeric()
            || matches!(byte, b'.' | b'+' | b'/' | b'=' | b'!' | b'*' | b'$')
    };
    FIELDS.iter().any(|field| {
        positions(&plain, field).any(|at| {
            let rest = &plain[at + field.len()..];
            let gap = rest.iter().take(16).take_while(is_gap).count();
            gap > 0 && rest[gap..].iter().take_while(is_value).count() >= 20
        })
    })
}

/// Przechodzi folder gry. Za dowiązaniami idzie i bierze ich treść, bo użytkownik mógł trzymać
/// na przykład paczki zasobów na innym dysku.
pub fn contents(paths: &Paths, profile: &str, worlds: bool) -> Result<Contents> {
    let game = paths.game(profile);
    let mut walk = Walk {
        accounts: fs::canonicalize(paths.accounts()).ok(),
        worlds,
        open: Vec::new(),
        found: Contents::default(),
    };
    match fs::canonicalize(&game) {
        Ok(real) => walk.folder(&real, "")?,
        // Folderu jeszcze nie ma. Dowiązanie na odłączony dysk to co innego: tam są dane.
        Err(error)
            if error.kind() == ErrorKind::NotFound && fs::symlink_metadata(&game).is_err() => {}
        Err(error) => return Err(AppError::file(&game, error)),
    }
    let mut found = walk.found;
    found.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

struct Walk {
    accounts: Option<PathBuf>,
    worlds: bool,
    /// Prawdziwe ścieżki folderów, w których teraz jesteśmy. Powrót do jednego z nich to pętla.
    open: Vec<PathBuf>,
    found: Contents,
}

impl Walk {
    fn skip(&mut self, path: &str, reason: &str) {
        tracing::warn!("kopia pomija {path:?}: {reason}");
        self.found.skipped.push(path.to_owned());
    }

    /// Dowiązanie mogłoby prowadzić do kont pod inną nazwą albo do folderu nad nimi.
    fn leads_to_accounts(&self, real: &Path) -> bool {
        let accounts = self.accounts.as_deref();
        accounts.is_some_and(|accounts| real.starts_with(accounts) || accounts.starts_with(real))
    }

    fn folder(&mut self, real: &Path, path: &str) -> Result<()> {
        if self.open.iter().any(|open| open == real) {
            self.skip(path, "dowiązanie do folderu, w którym leży");
            return Ok(());
        }
        if self.leads_to_accounts(real) {
            self.skip(path, "prowadzi do kont");
            return Ok(());
        }
        self.open.push(real.to_owned());
        let mut replaced = HashSet::new();
        for entry in fs::read_dir(real).map_err(|error| AppError::file(real, error))? {
            let entry = entry.map_err(|error| AppError::file(real, error))?;
            let name = entry.file_name().into_string().unwrap_or_else(|raw| {
                let name = readable(&raw.to_string_lossy(), real, &mut replaced);
                tracing::warn!("nazwa {raw:?} w kopii to {name:?}");
                name
            });
            let path = if path.is_empty() {
                name
            } else {
                format!("{path}/{name}")
            };
            if is_excluded(&path) || !self.worlds && is_world(&path) {
                continue;
            }
            // Biblioteka zip uznaje nazwę z takim końcem za folder.
            if path.ends_with('\\') || path.split('/').count() > DEEPEST {
                self.skip(&path, "tej nazwy nie da się zapisać w kopii");
                continue;
            }
            self.entry(&entry, path)?;
        }
        self.open.pop();
        Ok(())
    }

    fn entry(&mut self, entry: &fs::DirEntry, path: String) -> Result<()> {
        let source = entry.path();
        let failed = |error| AppError::file(&source, error);
        let is_link = entry.file_type().map_err(failed)?.is_symlink();
        // `metadata` opisuje już to, na co wskazuje dowiązanie.
        let metadata = if is_link {
            fs::metadata(&source)
        } else {
            // Na Windowsie jest już znane. Przy tysiącach plików to duża różnica.
            entry.metadata()
        };
        let metadata = match metadata {
            Ok(metadata) => metadata,
            Err(error) if is_link && is_broken(&error) => {
                self.skip(&path, "urwane dowiązanie");
                return Ok(());
            }
            // Użytkownik może potem usunąć oryginał, więc niepełna kopia byłaby pułapką.
            Err(error) => return Err(failed(error)),
        };
        let real = if is_link {
            fs::canonicalize(&source).map_err(failed)?
        } else {
            source.clone()
        };
        if metadata.is_dir() {
            return self.folder(&real, &path);
        }
        if !metadata.is_file() {
            // Otwarcie kolejki albo gniazda czekałoby bez końca.
            self.skip(&path, "plik specjalny");
        } else if is_link && self.leads_to_accounts(&real) {
            self.skip(&path, "prowadzi do kont");
        } else {
            let size = metadata.len();
            self.found.files.push(Found { path, source, size });
            if self.found.files.len() as u64 > MOST_FILES {
                return Err(AppError::TooManyFiles);
            }
        }
        Ok(())
    }
}

fn is_broken(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    let looped = error.raw_os_error() == Some(libc::ELOOP);
    #[cfg(windows)]
    let looped = false;
    looped || error.kind() == ErrorKind::NotFound
}

/// Zip przyjmuje tylko nazwy w UTF-8. Zamiana nie może trafić na nazwę innego pliku.
fn readable(name: &str, folder: &Path, taken: &mut HashSet<String>) -> String {
    let mut chosen = name.to_owned();
    let mut number = 1;
    while folder.join(&chosen).exists() || !taken.insert(chosen.clone()) {
        number += 1;
        chosen = numbered(name, number);
    }
    chosen
}
