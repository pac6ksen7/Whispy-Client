//! Przywracanie kopii. Obecnych profili nigdy nie zmienia, a nowe pojawiają się dopiero, gdy
//! wszystkie pliki są rozpakowane i sprawdzone.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipReadOptions;

use super::names::{create, is_same};
use super::open::{Opened, inner_path, is_forbidden, open, profile_data, settings};
use super::{BUFFER, Item, MOST_FILES, Progress};
use crate::accounts;
use crate::disk::remove_folder;
use crate::error::{AppError, Result};
use crate::java;
use crate::net::hex;
use crate::paths::Paths;
use crate::profiles::{self, Profile};
use crate::settings::{Settings, SettingsStore};
use crate::versions;

/// Folder z kropką na początku nie jest profilem.
pub const UNFINISHED: &str = ".import";

/// Co użytkownik wybrał w podglądzie.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    /// Numery profili z podglądu.
    pub profiles: Vec<usize>,
    pub settings: bool,
    /// Jak interfejs nazywa profil domyślny. Potrzebne, gdy taki już jest.
    pub default_name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub profiles: Vec<Profile>,
    /// `None`, gdy ustawień nie było, ich nie wybrano albo nie udało się ich zapisać.
    pub settings: Option<Settings>,
    pub settings_failed: bool,
    /// Pliki, którym trzeba było zmienić nazwę: „stara → nowa”.
    pub renamed: Vec<String>,
    /// Pliki pominięte, bo mogły zawierać dane logowania.
    pub skipped: Vec<String>,
    /// Argumenty Javy z kopii, których launcher nie włączył sam.
    pub java_args: Option<String>,
}

pub fn restore(
    paths: &Paths,
    store: &SettingsStore,
    file: &Path,
    selection: &Selection,
    progress: Progress,
) -> Result<Restored> {
    let staging = paths.profiles().join(UNFINISHED);
    remove_folder(&staging)?;
    let restored = Restore {
        paths,
        staging: &staging,
        progress,
        windows: cfg!(windows),
    }
    .run(store, file, selection);
    // Po sukcesie jest tu już tylko pusty folder.
    if let Err(error) = remove_folder(&staging) {
        tracing::warn!("{error}");
    }
    if restored.is_err() {
        // Pusty folder profili oznaczałby, że launcher był już używany. Innego to nie usunie.
        let _ = fs::remove_dir(paths.profiles());
    }
    restored
}

pub(super) struct Restore<'a> {
    pub paths: &'a Paths,
    pub staging: &'a Path,
    pub progress: Progress,
    pub windows: bool,
}

/// Rozpakowane pliki, które jeszcze nie są profilami.
#[derive(Default)]
pub(super) struct Unpacked {
    /// Numer profilu i opis pliku.
    pub renamed: Vec<(usize, String)>,
    pub skipped: Vec<(usize, String)>,
}

impl Restore<'_> {
    fn run(
        mut self,
        store: &SettingsStore,
        file: &Path,
        selection: &Selection,
    ) -> Result<Restored> {
        let mut opened = open(file)?;
        let mut chosen = Vec::new();
        for index in &selection.profiles {
            let saved = opened.manifest.profiles.get(*index);
            let saved = saved.ok_or_else(|| AppError::Unexpected(format!("profil {index}")))?;
            let data = profile_data(&saved.data)?;
            if !versions::is_supported(&data.version) {
                return Err(AppError::Unexpected(format!("wersja {:?}", data.version)));
            }
            chosen.push((*index, saved.id.clone(), data));
        }
        let unpacked = self.unpack(&mut opened, &selection.profiles)?;
        // Od tego miejsca profile pojawiają się na dysku i przerwać już nie można.
        self.progress.check()?;

        let mut added: Vec<Profile> = Vec::new();
        let mut new_ids = BTreeMap::new();
        let mut folders = HashMap::new();
        for (index, old_id, data) in chosen {
            let folder = self.staging.join(index.to_string());
            match profiles::adopt(self.paths, &folder, data, &selection.default_name) {
                Ok(profile) => {
                    new_ids.insert(old_id, profile.id.clone());
                    folders.insert(index, profile.id.clone());
                    added.push(profile);
                }
                Err(error) => {
                    self.take_back(&added);
                    return Err(error);
                }
            }
        }

        // Światy są już na miejscu, więc kłopot z ustawieniami nie może ich cofnąć.
        let settings = settings(&opened.manifest).filter(|_| selection.settings);
        let java_args = settings.as_ref().map(|settings| &settings.java_args);
        let java_args = java_args.filter(|args| !java::are_harmless(args)).cloned();
        let had_settings = settings.is_some();
        let settings = match settings {
            Some(settings) => match store.update(merge(settings, store.get(), &new_ids)) {
                Ok(settings) => Some(settings),
                // Wybrano same ustawienia, więc nic się nie udało.
                Err(error) if added.is_empty() => return Err(error),
                Err(error) => {
                    tracing::error!("{error}");
                    None
                }
            },
            None => None,
        };
        // Dwa profile mogą mieć plik o tej samej nazwie, więc widać też folder profilu.
        let named = |files: Vec<(usize, String)>| {
            let files = files.into_iter();
            files
                .map(|(profile, file)| match folders.get(&profile) {
                    Some(id) => format!("{id}/{file}"),
                    None => file,
                })
                .collect()
        };
        Ok(Restored {
            profiles: added,
            settings_failed: had_settings && settings.is_none(),
            settings,
            renamed: named(unpacked.renamed),
            skipped: named(unpacked.skipped),
            java_args,
        })
    }

    fn take_back(&self, added: &[Profile]) {
        for profile in added {
            if let Err(error) = profiles::remove(self.paths, &profile.id) {
                tracing::error!("nie cofnięto profilu {}: {error}", profile.id);
            }
        }
    }

    /// Rozpakowuje wybrane profile do folderu tymczasowego na tym samym dysku.
    pub(super) fn unpack(&mut self, opened: &mut Opened, chosen: &[usize]) -> Result<Unpacked> {
        fs::create_dir_all(self.staging).map_err(|error| AppError::file(self.staging, error))?;
        let files = opened.manifest.files.iter().zip(&opened.places);
        let files = files.filter(|(_, (_, profile))| chosen.contains(profile));
        let sizes: Vec<u64> = files.map(|(item, _)| item.size).collect();
        self.progress.total = sizes.iter().sum();
        self.check_space(sizes.len() as u64)?;

        let mut folders = HashMap::new();
        for profile in chosen {
            let root = format!("profiles/{profile}/game");
            let game = self.staging.join(profile.to_string()).join("game");
            fs::create_dir_all(&game).map_err(|error| AppError::file(&game, error))?;
            folders.insert(root, game);
        }
        let mut unpacked = Unpacked::default();
        let mut buffer = vec![0; BUFFER];
        let Opened {
            zip,
            manifest,
            places,
        } = opened;
        for (item, (index, profile)) in manifest.files.iter().zip(places) {
            if !chosen.contains(profile) {
                continue;
            }
            self.progress.check()?;
            if is_forbidden(&item.path, self.windows) {
                tracing::warn!("kopia zawiera niedozwolony plik {:?}", item.path);
                let inner = inner_path(&item.path).unwrap_or(&item.path);
                unpacked.skipped.push((*profile, inner.to_owned()));
                self.progress.advance(item.size)?;
                continue;
            }
            let (target, file) = self.place(item, *profile, &mut folders, &mut unpacked)?;
            // Nagłówek przy samym pliku musi zgadzać się ze spisem na końcu archiwum.
            let options = ZipReadOptions::new().enforce_header_consistency(true);
            let entry = zip.by_index_with_options(*index, options);
            let entry = entry.map_err(|error| AppError::BrokenBackup(error.to_string()))?;
            self.write(item, entry, &target, file, &mut buffer)?;
        }
        self.check_accounts(chosen)?;
        self.sync()?;
        Ok(unpacked)
    }

    fn check_space(&self, files: u64) -> Result<()> {
        /// Tyle zajmuje na dysku nawet najmniejszy plik.
        const BLOCK: u64 = 4096;
        let free = fs4::available_space(self.staging)
            .map_err(|error| AppError::file(self.staging, error))?;
        if self.progress.total.saturating_add(files * BLOCK) > free {
            return Err(AppError::DiskFull(self.staging.display().to_string()));
        }
        Ok(())
    }

    /// Tworzy pusty plik i brakujące foldery nad nim. Nigdy nie otwiera czegoś, co już istnieje.
    fn place(
        &self,
        item: &Item,
        profile: usize,
        folders: &mut HashMap<String, PathBuf>,
        unpacked: &mut Unpacked,
    ) -> Result<(PathBuf, File)> {
        let lost = || AppError::BrokenBackup(format!("ścieżka {:?}", item.path));
        let (above, name) = item.path.rsplit_once('/').ok_or_else(lost)?;
        // Od folderu gry w dół. Klucze to oryginalne ścieżki, wartości to utworzone foldery.
        let inner = above.match_indices('/').map(|(at, _)| at).skip(2);
        let mut folder = None;
        for end in inner.chain([above.len()]) {
            let path = &above[..end];
            if let Some(known) = folders.get(path) {
                folder = Some(known.clone());
                continue;
            }
            if folders.len() as u64 > MOST_FILES {
                return Err(AppError::BrokenBackup("za dużo folderów".into()));
            }
            let parent = folder.ok_or_else(lost)?;
            let name = path.rsplit('/').next().unwrap_or_default();
            let made = create(&parent, name, self.windows, |path| fs::create_dir(path));
            let (made, ()) = made.map_err(|error| AppError::file(&parent, error))?;
            note(profile, path, &made, unpacked);
            folders.insert(path.to_owned(), made.clone());
            folder = Some(made);
        }
        let parent = folder.ok_or_else(lost)?;
        let new = |path: &Path| File::options().write(true).create_new(true).open(path);
        let made = create(&parent, name, self.windows, new);
        let (made, file) = made.map_err(|error| AppError::file(&parent, error))?;
        note(profile, &item.path, &made, unpacked);
        Ok((made, file))
    }

    fn write(
        &mut self,
        item: &Item,
        mut entry: impl Read,
        target: &Path,
        mut file: File,
        buffer: &mut [u8],
    ) -> Result<()> {
        let broken = |reason: &str| AppError::BrokenBackup(format!("{:?}: {reason}", item.path));
        let failed = |error| AppError::file(target, error);
        let mut hash = Sha256::new();
        let mut left = item.size;
        loop {
            // Koniec pliku trzeba doczytać, bo dopiero wtedy biblioteka sprawdza sumę CRC.
            let count = entry
                .read(buffer)
                .map_err(|error| broken(&error.to_string()))?;
            if count == 0 {
                break;
            }
            left = left
                .checked_sub(count as u64)
                .ok_or_else(|| broken("dłuższy niż na liście"))?;
            hash.update(&buffer[..count]);
            file.write_all(&buffer[..count]).map_err(failed)?;
            self.progress.advance(count as u64)?;
        }
        if left > 0 {
            return Err(broken("krótszy niż na liście"));
        }
        if hex(&hash.finalize()) != item.sha256 {
            return Err(broken("zła suma kontrolna"));
        }
        if let Some(seconds) = item.modified
            && let Some(time) = UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
            && let Err(error) = file.set_modified(time)
        {
            tracing::warn!("czas pliku {}: {error}", target.display());
        }
        Ok(())
    }

    /// Ostatnie zabezpieczenie: o tym, czy powstał folder kont, rozstrzyga system plików.
    fn check_accounts(&self, chosen: &[usize]) -> Result<()> {
        for profile in chosen {
            let game = self.staging.join(profile.to_string()).join("game");
            if fs::symlink_metadata(game.join(accounts::FOLDER)).is_ok() {
                return Err(AppError::BrokenBackup("folder kont".into()));
            }
        }
        Ok(())
    }

    /// Jeden zapis całego dysku jest wielokrotnie szybszy niż osobny dla każdego pliku.
    fn sync(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let failed = |error| AppError::file(self.staging, error);
            let folder = File::open(self.staging).map_err(failed)?;
            // SAFETY: deskryptor jest otwarty przez cały czas wywołania.
            if unsafe { libc::syncfs(folder.as_raw_fd()) } != 0 {
                return Err(failed(std::io::Error::last_os_error()));
            }
        }
        Ok(())
    }
}

fn note(profile: usize, path: &str, made: &Path, unpacked: &mut Unpacked) {
    let name = path.rsplit('/').next().unwrap_or_default();
    if !is_same(made, name) {
        let new = made.file_name().unwrap_or_default().to_string_lossy();
        let old = inner_path(path).unwrap_or(path);
        unpacked.renamed.push((profile, format!("{old} → {new}")));
    }
}

/// Ustawienia z kopii. Wybrane profile wskazują nowe foldery, a pamięć dobierze się od nowa.
/// Argumenty Javy, które mogłyby uruchomić obcy program, zostają takie jak dotąd.
fn merge(mut saved: Settings, current: Settings, ids: &BTreeMap<String, String>) -> Settings {
    let restored = saved.profiles.into_iter();
    let restored = restored.filter(|(version, _)| versions::is_supported(version));
    let restored = restored.filter_map(|(version, id)| Some((version, ids.get(&id)?.clone())));
    let mut profiles = current.profiles;
    profiles.extend(restored);
    saved.profiles = profiles;
    saved.memory_gb = None;
    if !java::are_harmless(&saved.java_args) {
        saved.java_args = current.java_args;
    }
    saved
}

/// Usuwa to, co zostało po przerwanych operacjach na profilach.
pub fn clean(paths: &Paths) {
    let entries = fs::read_dir(paths.profiles()).into_iter().flatten();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_left = name == UNFINISHED || name == ".new" || name.starts_with(profiles::DOOMED);
        if is_left && let Err(error) = remove_folder(&entry.path()) {
            tracing::warn!("{error}");
        }
    }
}
