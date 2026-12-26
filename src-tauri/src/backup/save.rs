//! Zapisywanie kopii.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::contents::{Contents, Found, contents, has_token, may_hold_token};
use super::{
    BUFFER, FORMAT, Item, LARGEST_LIST, MANIFEST, MOST_FILES, Manifest, Progress, SavedProfile,
    open,
};
use crate::disk::rename;
use crate::error::{AppError, Result};
use crate::net::hex;
use crate::paths::Paths;
use crate::profiles::Data;
use crate::settings::Settings;

/// Te pliki są już skompresowane.
const PACKED: [&str; 10] = [
    "jar", "disabled", "zip", "png", "jpg", "jpeg", "ogg", "gz", "mp4", "webm",
];

/// Co użytkownik chce mieć w kopii.
#[derive(Debug, Deserialize)]
pub struct Choice {
    pub profiles: Vec<String>,
    pub worlds: bool,
}

#[derive(Debug, Serialize)]
pub struct Saved {
    size: u64,
    /// Pliki, których nie ma w kopii, bo mogły zawierać dane logowania albo nie dało się ich
    /// odczytać.
    pub skipped: Vec<String>,
}

/// Zapisuje wybrane profile. Gotowy plik pojawia się pod swoją nazwą dopiero po sprawdzeniu.
pub fn save(
    paths: &Paths,
    settings: &Settings,
    target: &Path,
    choice: &Choice,
    progress: Progress,
) -> Result<Saved> {
    // Kopia w folderze profilu zniknęłaby razem z nim, a następna zawierałaby poprzednie.
    let folder = target
        .parent()
        .and_then(|folder| folder.canonicalize().ok());
    let own = paths.root().canonicalize().ok();
    if folder
        .zip(own)
        .is_some_and(|(folder, own)| folder.starts_with(own))
    {
        return Err(AppError::BadTarget(target.display().to_string()));
    }
    let mut part = target.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let saved = write(paths, settings, target, &part, choice, progress).and_then(|saved| {
        rename(&part, target).map_err(|error| AppError::file(target, error))?;
        sync_folder(target);
        Ok(saved)
    });
    // Dysk FAT32 na Windowsie zgłasza za duży plik jako brak miejsca.
    let limit = (4 << 30) - (1 << 20)..=4 << 30;
    let saved = saved.map_err(|error| match error {
        AppError::DiskFull(path)
            if fs::metadata(&part).is_ok_and(|part| limit.contains(&part.len())) =>
        {
            AppError::TooLarge(path)
        }
        error => error,
    });
    if saved.is_err()
        && let Err(error) = fs::remove_file(&part)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("został plik {}: {error}", part.display());
    }
    saved
}

fn write(
    paths: &Paths,
    settings: &Settings,
    target: &Path,
    part: &Path,
    choice: &Choice,
    mut progress: Progress,
) -> Result<Saved> {
    let mut chosen = Vec::new();
    let mut saved_profiles = Vec::new();
    let mut count = 0;
    for id in &choice.profiles {
        let data = to_raw_value(&Data::load(paths, id)?)?;
        saved_profiles.push(SavedProfile {
            id: id.clone(),
            data,
        });
        let found = contents(paths, id, choice.worlds)?;
        progress.total += found.files.iter().map(|file| file.size).sum::<u64>();
        count += found.files.len() as u64;
        if count > MOST_FILES {
            return Err(AppError::TooManyFiles);
        }
        chosen.push(found);
    }

    let cancel = progress.cancel.clone();
    let failed = |error| AppError::file(target, error);
    let file = File::create(part).map_err(failed)?;
    let file = BufWriter::with_capacity(BUFFER, Steady::new(file));
    let mut archive = Archive {
        zip: ZipWriter::new(file),
        target,
        buffer: vec![0; BUFFER],
        progress,
    };
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for (index, found) in chosen.into_iter().enumerate() {
        let Contents {
            files: found,
            skipped: broken,
        } = found;
        let id = &choice.profiles[index];
        skipped.extend(broken.iter().map(|path| format!("{id}/{path}")));
        for file in found {
            match archive.add(index, &file)? {
                Some(item) => files.push(item),
                None => skipped.push(format!("{id}/{}", file.path)),
            }
        }
    }
    let manifest = Manifest {
        format: FORMAT,
        app: env!("CARGO_PKG_VERSION").to_owned(),
        created: now(),
        settings: Some(portable(settings)?),
        profiles: saved_profiles,
        files,
    };
    let size = archive.finish(&manifest)?;
    // Kopia, której nie da się przywrócić, ma wyjść na jaw teraz, a nie w dniu awarii dysku.
    open::inspect(part)?;
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    Ok(Saved { size, skipped })
}

/// Ustawienia bez tego, co zależy od komputera.
fn portable(settings: &Settings) -> Result<Box<RawValue>> {
    let mut settings = serde_json::to_value(settings)?;
    if let Some(fields) = settings.as_object_mut() {
        fields.remove("memoryGb");
    }
    Ok(to_raw_value(&settings)?)
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_millis() as u64)
}

struct Archive<'a> {
    zip: ZipWriter<BufWriter<Steady>>,
    /// Do komunikatów o błędach zapisu.
    target: &'a Path,
    buffer: Vec<u8>,
    progress: Progress,
}

impl Archive<'_> {
    fn start(&mut self, name: &str, size: u64) -> Result<()> {
        let extension = name.rsplit('.').next().unwrap_or_default();
        let packed = PACKED
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known));
        let (method, level) = if packed {
            (CompressionMethod::Stored, None)
        } else {
            // Wyższe poziomy są dwa razy wolniejsze, a pliki świata maleją przez nie o kilka procent.
            (CompressionMethod::Deflated, Some(1))
        };
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .compression_level(level)
            .large_file(size >= 4_000_000_000);
        self.zip
            .start_file(name, options)
            .map_err(|error| AppError::file(self.target, error.into()))
    }

    /// `None`, gdy w pliku jest token logowania.
    fn add(&mut self, profile: usize, file: &Found) -> Result<Option<Item>> {
        self.progress.check()?;
        let unreadable = |error| AppError::file(&file.source, error);
        let source = File::open(&file.source).map_err(unreadable)?;
        let metadata = source.metadata().map_err(unreadable)?;
        // Windows bywa spóźniony z rozmiarem w spisie folderu, więc liczy się otwarty plik.
        let length = metadata.len();
        let modified = metadata.modified().ok().and_then(|time| {
            let since = time.duration_since(UNIX_EPOCH).ok()?;
            Some(since.as_secs())
        });
        let mut source = source.take(length);

        let path = format!("profiles/{profile}/game/{}", file.path);
        let mut hash = Sha256::new();
        let mut size = 0;
        let small = may_hold_token(&file.path, length);
        if small {
            let mut bytes = Vec::with_capacity(length as usize);
            source.read_to_end(&mut bytes).map_err(unreadable)?;
            if has_token(&bytes) {
                tracing::warn!("kopia pomija {:?}: wygląda na dane logowania", file.path);
                self.progress.advance(length)?;
                return Ok(None);
            }
            self.start(&path, length)?;
            self.put(&bytes)?;
            hash.update(&bytes);
            size = bytes.len() as u64;
        } else {
            self.start(&path, length)?;
            let mut buffer = std::mem::take(&mut self.buffer);
            loop {
                let count = source.read(&mut buffer).map_err(unreadable)?;
                if count == 0 {
                    break;
                }
                self.put(&buffer[..count])?;
                hash.update(&buffer[..count]);
                size += count as u64;
            }
            self.buffer = buffer;
        }
        Ok(Some(Item {
            path,
            size,
            sha256: hex(&hash.finalize()),
            modified,
        }))
    }

    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        self.zip
            .write_all(bytes)
            .map_err(|error| AppError::file(self.target, error))?;
        self.progress.advance(bytes.len() as u64)
    }

    fn finish(mut self, manifest: &Manifest) -> Result<u64> {
        let failed = |error: io::Error| AppError::file(self.target, error);
        self.start(MANIFEST, 0)?;
        let json = serde_json::to_vec(manifest)?;
        if json.len() as u64 > LARGEST_LIST {
            return Err(AppError::TooManyFiles);
        }
        self.zip.write_all(&json).map_err(failed)?;
        let file = self.zip.finish().map_err(|error| failed(error.into()))?;
        let file = file.into_inner().map_err(|error| failed(error.into()))?;
        file.file.sync_all().map_err(failed)?;
        Ok(file.file.metadata().map_err(failed)?.len())
    }
}

/// Zapisuje na dysk po trochu. Inaczej wolny pendrive stałby na końcu kilka minut na 99%.
struct Steady {
    file: File,
    waiting: usize,
    step: usize,
}

impl Steady {
    const SMALLEST: usize = 4 << 20;
    const LARGEST: usize = 64 << 20;

    fn new(file: File) -> Self {
        Self {
            file,
            waiting: 0,
            step: Self::SMALLEST,
        }
    }

    /// W trakcie zapisu na dysk nie da się przerwać pracy, więc na wolnym pendrivie porcje są
    /// mniejsze.
    fn sync(&mut self) -> io::Result<()> {
        let start = Instant::now();
        self.file.sync_data()?;
        self.waiting = 0;
        self.step = if start.elapsed() > Duration::from_secs(1) {
            (self.step / 2).max(Self::SMALLEST)
        } else {
            (self.step * 2).min(Self::LARGEST)
        };
        Ok(())
    }
}

impl Write for Steady {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.file.write(bytes)?;
        self.waiting += count;
        if self.waiting >= self.step {
            self.sync()?;
        }
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Seek for Steady {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

/// Bez tego po zaniku prądu nowa nazwa pliku mogłaby zniknąć.
fn sync_folder(file: &Path) {
    #[cfg(unix)]
    if let Some(folder) = file.parent()
        && let Err(error) = File::open(folder).and_then(|folder| folder.sync_all())
    {
        tracing::warn!("{}: {error}", folder.display());
    }
    #[cfg(windows)]
    let _ = file;
}
