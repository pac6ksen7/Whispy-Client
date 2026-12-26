//! Sprawdzanie kopii, zanim cokolwiek z niej trafi na dysk.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use zip::{CompressionMethod, ZipArchive};

use super::contents::{is_excluded, mods_in, worlds_in};
use super::names::allowed;
use super::{
    DEEPEST, FORMAT, Item, LARGEST_DATA, LARGEST_LIST, MANIFEST, MOST_FILES, MOST_PROFILES,
    Manifest,
};
use crate::error::{AppError, Result};
use crate::profiles::Data;
use crate::settings::Settings;
use crate::versions;

/// Sprawdzone archiwum. Lista plików i zawartość zipa zgadzają się co do jednego wpisu.
#[derive(Debug)]
pub struct Opened {
    pub zip: ZipArchive<BufReader<File>>,
    pub manifest: Manifest,
    /// Dla każdego pliku z listy numer wpisu w zipie i numer profilu.
    pub places: Vec<(usize, usize)>,
}

/// To, co widać przed przywróceniem.
#[derive(Debug, Serialize)]
pub struct Preview {
    path: PathBuf,
    created: u64,
    pub profiles: Vec<PreviewProfile>,
    /// Czy w kopii są ustawienia launchera.
    pub settings: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct PreviewProfile {
    pub index: usize,
    pub name: String,
    pub version: String,
    /// Czy launcher zna tę wersję gry.
    pub supported: bool,
    pub mods: usize,
    pub worlds: usize,
    pub size: u64,
}

pub fn inspect(path: &Path) -> Result<Preview> {
    let opened = open(path)?;
    let manifest = &opened.manifest;
    let mut files: Vec<Vec<&Item>> = manifest.profiles.iter().map(|_| Vec::new()).collect();
    for (item, (_, owner)) in manifest.files.iter().zip(&opened.places) {
        files[*owner].push(item);
    }
    let profiles = manifest.profiles.iter().zip(files).enumerate();
    let profiles = profiles.map(|(index, (saved, files))| {
        let data = profile_data(&saved.data)?;
        let inner = || files.iter().filter_map(|item| inner_path(&item.path));
        Ok(PreviewProfile {
            index,
            supported: versions::is_supported(&data.version),
            name: data.name,
            version: data.version,
            mods: mods_in(inner()),
            worlds: worlds_in(inner()),
            size: files.iter().map(|item| item.size).sum(),
        })
    });
    Ok(Preview {
        path: path.to_owned(),
        created: manifest.created,
        profiles: profiles.collect::<Result<_>>()?,
        settings: settings(manifest).is_some(),
    })
}

/// Ustawienia z innej wersji launchera mogą być nieczytelne. To nie powód, żeby odrzucić światy.
pub fn settings(manifest: &Manifest) -> Option<Settings> {
    let settings = manifest.settings.as_deref()?.get();
    if settings.len() > LARGEST_DATA {
        return None;
    }
    serde_json::from_str(settings)
        .inspect_err(|error| tracing::warn!("ustawienia z kopii: {error}"))
        .ok()
}

pub fn profile_data(saved: &RawValue) -> Result<Data> {
    let saved = Some(saved.get()).filter(|saved| saved.len() <= LARGEST_DATA);
    let data = saved.and_then(Data::from_backup);
    data.ok_or_else(|| broken("opis profilu"))
}

fn broken(reason: impl std::fmt::Display) -> AppError {
    AppError::BrokenBackup(reason.to_string())
}

pub fn open(path: &Path) -> Result<Opened> {
    let mut file = File::open(path).map_err(|error| AppError::file(path, error))?;
    let mut start = [0; 4];
    let is_zip = file.read_exact(&mut start).is_ok() && start == *b"PK\x03\x04";
    if !is_zip {
        return Err(AppError::NotABackup(path.display().to_string()));
    }
    check_end(&mut file)?;

    // Większy bufor spowalnia, bo każdy skok po archiwum i tak go opróżnia.
    let mut zip = ZipArchive::new(BufReader::with_capacity(64 << 10, file)).map_err(broken)?;
    if zip.has_duplicate_names() {
        return Err(broken("powtórzone nazwy w archiwum"));
    }
    let manifest = manifest(&mut zip, path)?;
    if zip.len() != manifest.files.len() + 1 {
        return Err(broken("inna liczba plików niż na liście"));
    }
    if manifest.profiles.len() > MOST_PROFILES {
        return Err(broken("za dużo profili"));
    }
    let mut seen = HashSet::with_capacity(manifest.files.len());
    let mut places = Vec::with_capacity(manifest.files.len());
    let mut total = 0_u64;
    for item in &manifest.files {
        let wrong = || broken(format!("niedozwolony wpis {:?}", item.path));
        if !seen.insert(item.path.as_str()) {
            return Err(wrong());
        }
        let index = zip.index_for_name(&item.path).ok_or_else(wrong)?;
        let entry = zip.by_index_data(index).map_err(broken)?;
        let plain = entry.is_file()
            && !entry.is_symlink()
            && !entry.encrypted()
            && matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            );
        if !plain || entry.size() != item.size {
            return Err(wrong());
        }
        let profile = owner(&item.path).ok_or_else(wrong)?;
        if profile >= manifest.profiles.len() {
            return Err(wrong());
        }
        total = total.checked_add(item.size).ok_or_else(wrong)?;
        places.push((index, profile));
    }
    drop(seen);
    Ok(Opened {
        zip,
        manifest,
        places,
    })
}

fn manifest(zip: &mut ZipArchive<BufReader<File>>, path: &Path) -> Result<Manifest> {
    #[derive(Deserialize)]
    struct Head {
        format: u32,
    }

    let Some(index) = zip.index_for_name(MANIFEST) else {
        return Err(AppError::NotABackup(path.display().to_string()));
    };
    let mut json = Vec::new();
    let entry = zip.by_index(index).map_err(broken)?;
    let read = entry.take(LARGEST_LIST + 1).read_to_end(&mut json);
    if read.map_err(broken)? as u64 > LARGEST_LIST {
        return Err(broken("za długa lista plików"));
    }
    // Numer formatu czytamy osobno, bo reszty nowszej listy możemy nie rozumieć.
    let head: Head = serde_json::from_slice(&json).map_err(broken)?;
    if head.format > FORMAT {
        return Err(AppError::BackupTooNew);
    }
    serde_json::from_slice(&json).map_err(broken)
}

/// Kopia kończy się spisem zipa bez komentarza. Sprawdzamy to sami, bo biblioteka wybacza
/// doklejone dane i nie ogranicza liczby wpisów, które wczyta do pamięci.
fn check_end(file: &mut File) -> Result<()> {
    /// Sam rekord końcowy oraz razem z rekordami ZIP64.
    const END: usize = 22;
    const END_64: usize = 98;

    let length = file.seek(SeekFrom::End(0)).map_err(broken)?;
    let size = length.min(END_64 as u64) as usize;
    let mut tail = vec![0; size];
    file.seek(SeekFrom::Start(length - size as u64))
        .and_then(|_| file.read_exact(&mut tail))
        .and_then(|()| file.rewind())
        .map_err(broken)?;

    let number = |bytes: &[u8]| {
        let bytes = bytes.iter().rev();
        bytes.fold(0, |number, byte| number << 8 | u64::from(*byte))
    };
    let end = size.checked_sub(END).map(|at| &tail[at..]);
    let end = end.filter(|end| end.starts_with(b"PK\x05\x06") && end.ends_with(&[0, 0]));
    let end = end.ok_or_else(|| broken("ucięty plik"))?;
    let is_64 = size == END_64
        && tail.starts_with(b"PK\x06\x06")
        && tail[56..].starts_with(b"PK\x06\x07")
        && number(&tail[64..72]) == length - END_64 as u64;
    // Biblioteka czyta ZIP64, gdy tylko jest wskaźnik, a po wadliwym rekordzie szuka wcześniejszego.
    let locator = size.checked_sub(END + 20).map(|at| &tail[at..]);
    let has_locator = locator.is_some_and(|locator| locator.starts_with(b"PK\x06\x07"));
    if has_locator != is_64 || end[4..8] != [0; 4] || end[8..10] != end[10..12] {
        return Err(broken("nietypowy koniec archiwum"));
    }
    let (count, list, start, at) = if is_64 {
        (&tail[32..40], &tail[40..48], &tail[48..56], END_64)
    } else {
        (&end[10..12], &end[12..16], &end[16..20], END)
    };
    let (count, list, start) = (number(count), number(list), number(start));
    if count > MOST_FILES || list > LARGEST_LIST {
        return Err(broken(format!("za długi spis: {count} wpisów, {list} B")));
    }
    if start.checked_add(list) != Some(length - at as u64) {
        return Err(broken("dane spoza archiwum"));
    }
    let mut first = [0; 4];
    file.seek(SeekFrom::Start(start))
        .and_then(|_| file.read_exact(&mut first))
        .and_then(|()| file.rewind())
        .map_err(broken)?;
    if first != *b"PK\x01\x02" {
        return Err(broken("brak spisu"));
    }
    Ok(())
}

/// Ścieżka względem folderu gry.
pub fn inner_path(path: &str) -> Option<&str> {
    path.splitn(4, '/').nth(3)
}

/// Numer profilu z `profiles/<numer>/game/…`. Odrzuca wszystko, co mogłoby wyjść poza folder.
fn owner(path: &str) -> Option<usize> {
    let mut parts = path.split('/');
    let number = parts.next().filter(|part| *part == "profiles");
    let number = number.and(parts.next())?;
    let index: usize = number.parse().ok()?;
    let is_game = parts.next() == Some("game");
    let inner: Vec<&str> = parts.collect();
    let clean = |part: &&str| !matches!(*part, "" | "." | "..") && !part.contains('\0');
    let is_good = is_game
        && index.to_string() == number
        && (1..=DEEPEST).contains(&inner.len())
        && inner.iter().all(clean);
    is_good.then_some(index)
}

/// Czy pliku nie wolno przywrócić. Liczy się też nazwa, którą dostałby na tym systemie, bo
/// zamiana niedozwolonych znaków mogłaby dać nazwę pliku z kontami.
pub fn is_forbidden(path: &str, windows: bool) -> bool {
    let Some(inner) = inner_path(path) else {
        return true;
    };
    let made: Vec<String> = inner
        .split('/')
        .map(|name| allowed(name, windows))
        .collect();
    is_excluded(inner) || is_excluded(&made.join("/"))
}
