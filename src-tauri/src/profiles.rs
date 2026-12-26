//! Profile: nazwa, wersja gry i osobny folder ze światami, ustawieniami i modami.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::accounts;
use crate::disk::{folder_size, read_json, remove_folder, rename as move_folder};
use crate::error::{AppError, Result};
use crate::mods::Source;
use crate::net::save;
use crate::paths::Paths;
use crate::versions::{self, SUPPORTED};

const FORMAT: u32 = 1;
const LONGEST_NAME: usize = 40;
/// Początek nazwy folderów, które czekają na usunięcie. Kropka oznacza, że to nie profil.
pub const DOOMED: &str = ".whispy-deleted";

/// Profil widziany przez interfejs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Profile {
    pub id: String,
    /// Pusta nazwa oznacza profil domyślny. Interfejs nazywa go w swoim języku.
    pub name: String,
    pub version: String,
}

/// Zawartość `profile.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    format: u32,
    pub name: String,
    pub version: String,
    /// Projekty modów podstawowych, które użytkownik wyłączył w tym profilu.
    #[serde(default)]
    pub disabled_base: BTreeSet<String>,
    /// Skąd pochodzą mody. Kluczem jest nazwa pliku. Pliku dodanego ręcznie może tu nie być.
    #[serde(default)]
    pub mods: BTreeMap<String, Source>,
}

/// Co zniknie razem z profilem.
#[derive(Debug, PartialEq, Serialize)]
pub struct Contents {
    size: u64,
    worlds: usize,
}

impl Data {
    fn new(name: &str, version: &str) -> Self {
        Self {
            format: FORMAT,
            name: name.to_owned(),
            version: version.to_owned(),
            disabled_base: BTreeSet::new(),
            mods: BTreeMap::new(),
        }
    }

    /// Odczytuje z nazwy folderu to, co da się ustalić bez `profile.json`. Dzięki temu
    /// uszkodzony plik nie ukrywa światów.
    fn guess(id: &str) -> Option<Self> {
        SUPPORTED.iter().find_map(|version| {
            let rest = id.strip_prefix(version)?;
            if rest.is_empty() {
                return Some(Self::new("", version));
            }
            Some(Self::new(rest.strip_prefix('-')?, version))
        })
    }

    pub fn load(paths: &Paths, id: &str) -> Result<Self> {
        let unknown = || AppError::Unexpected(format!("nieznany profil {id:?}"));
        let guess = Self::guess(id).ok_or_else(unknown)?;
        if id.contains(['/', '\\', ':']) {
            return Err(unknown());
        }
        if !paths.profiles().join(id).is_dir() && id != guess.version {
            return Err(unknown());
        }
        let saved = read_json(&paths.profiles().join(id).join("profile.json"));
        let mut data = saved
            .filter(|data: &Self| data.format == FORMAT && data.version == guess.version)
            .unwrap_or(guess);
        data.name = fitted_name(&data.name);
        if data.name.is_empty() && id != data.version {
            data.name = fitted_name(id);
        }
        Ok(data)
    }

    /// Opis z kopii zapasowej, którą mógł przygotować ktoś inny.
    pub fn from_backup(saved: &str) -> Option<Self> {
        const LONGEST_VERSION: usize = 32;
        let mut data: Self = serde_json::from_str(saved).ok()?;
        let is_named = data.name.is_empty() || trimmed_name(&data.name).ok()? == data.name;
        // Pochodzenie modów launcher ustala sam po sumach plików, bo cudza kopia mogłaby
        // przedstawić dowolny plik jako znany mod.
        data.mods.clear();
        (is_named && data.format == FORMAT && data.version.len() <= LONGEST_VERSION).then_some(data)
    }

    pub fn save(&self, paths: &Paths, id: &str) -> Result<()> {
        let path = paths.profiles().join(id).join("profile.json");
        save(&path, &serde_json::to_vec_pretty(self)?)
    }

    fn profile(self, id: &str) -> Profile {
        Profile {
            id: id.to_owned(),
            name: self.name,
            version: self.version,
        }
    }
}

/// Wszystkie profile. Każda wersja gry ma co najmniej jeden, nawet gdy nie ma go jeszcze na dysku.
pub fn list(paths: &Paths) -> Vec<Profile> {
    let folders = fs::read_dir(paths.profiles()).into_iter().flatten();
    let mut profiles: Vec<Profile> = folders
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            Some(Data::load(paths, &id).ok()?.profile(&id))
        })
        .collect();
    for version in SUPPORTED {
        if !profiles.iter().any(|profile| profile.version == version) {
            profiles.push(Data::new("", version).profile(version));
        }
    }
    let order = |version: &str| SUPPORTED.iter().position(|known| *known == version);
    profiles.sort_by_cached_key(|profile| {
        let is_default = profile.id == profile.version;
        (
            order(&profile.version),
            !is_default,
            profile.name.to_lowercase(),
        )
    });
    profiles
}

pub fn create(paths: &Paths, name: &str, version: &str) -> Result<Profile> {
    if !versions::is_supported(version) {
        return Err(AppError::Unexpected(format!("wersja {version:?}")));
    }
    let name = checked_name(paths, name, version, None)?;
    keep_default(paths, version)?;
    let id = free_id(paths, &name, version);
    let data = Data::new(&name, version);
    data.save(paths, &id)?;
    Ok(data.profile(&id))
}

pub fn rename(paths: &Paths, id: &str, name: &str) -> Result<()> {
    let _names = paths.names();
    let mut data = Data::load(paths, id)?;
    data.name = checked_name(paths, name, &data.version, Some(id))?;
    data.save(paths, id)
}

/// Kopiuje cały profil oprócz kont i dzienników. Przerwane kopiowanie nie zostawia połowy profilu.
pub fn duplicate(paths: &Paths, id: &str, name: &str) -> Result<Profile> {
    let mut data = Data::load(paths, id)?;
    data.name = checked_name(paths, name, &data.version, None)?;
    keep_default(paths, &data.version)?;
    let new_id = free_id(paths, &data.name, &data.version);
    // Folder z kropką na początku nie jest profilem.
    let unfinished = paths.profiles().join(".new");
    remove_folder(&unfinished)?;
    let copy = || {
        let source = paths.game(id);
        if source.is_dir() {
            copy_folder(&source, &unfinished.join("game"), true)?;
        }
        let json = serde_json::to_vec_pretty(&data)?;
        save(&unfinished.join("profile.json"), &json)?;
        let target = paths.profiles().join(&new_id);
        move_folder(&unfinished, &target).map_err(|error| AppError::file(&target, error))
    };
    if let Err(error) = copy() {
        // Połowa kopii zajmowałaby miejsce, którego mogło właśnie zabraknąć.
        if let Err(error) = remove_folder(&unfinished) {
            tracing::warn!("{error}");
        }
        return Err(error);
    }
    Ok(data.profile(&new_id))
}

/// Robi profil z przygotowanego folderu. Istniejących nie rusza, więc przy zajętej nazwie nowy
/// dostaje numer. `default_name` to nazwa profilu domyślnego w języku interfejsu.
pub fn adopt(
    paths: &Paths,
    prepared: &Path,
    mut data: Data,
    default_name: &str,
) -> Result<Profile> {
    let default = paths.profiles().join(&data.version);
    // Usuwa tylko pusty folder, w innym mogą być światy albo konta.
    let is_free = || fs::remove_dir(&default).is_ok() || fs::symlink_metadata(&default).is_err();
    let id = if data.name.is_empty() && is_free() {
        data.version.clone()
    } else {
        if data.name.is_empty() {
            default_name.clone_into(&mut data.name);
        }
        data.name = free_name(paths, &data.name, &data.version, default_name);
        free_id(paths, &data.name, &data.version)
    };
    let json = serde_json::to_vec_pretty(&data)?;
    save(&prepared.join("profile.json"), &json)?;
    let target = paths.profiles().join(&id);
    move_folder(prepared, &target).map_err(|error| AppError::file(&target, error))?;
    Ok(data.profile(&id))
}

/// Ta sama nazwa albo z numerem, gdy wersja gry ma już taki profil.
fn free_name(paths: &Paths, name: &str, version: &str, default_name: &str) -> String {
    let profiles = list(paths).into_iter();
    let same_version = profiles.filter(|profile| profile.version == version);
    let taken: Vec<String> = same_version
        .map(|profile| match profile.name.as_str() {
            "" => default_name.to_lowercase(),
            name => name.to_lowercase(),
        })
        .collect();
    let mut free = name.to_owned();
    let mut number = 1;
    while taken.contains(&free.to_lowercase()) {
        number += 1;
        let ending = format!(" ({number})");
        let start = name.chars().take(LONGEST_NAME - ending.len());
        free = start.collect::<String>().trim_end().to_owned() + &ending;
    }
    free
}

/// Usuwa profil razem ze światami. Wspólnych kont nie rusza, bo są tu tylko dowiązane.
pub fn remove(paths: &Paths, id: &str) -> Result<()> {
    Data::load(paths, id)?;
    let folder = paths.profiles().join(id);
    // W poprzednim mogło zostać coś, czego nie da się usunąć. To nie może blokować następnych.
    let mut number = 1;
    let mut doomed = paths.profiles().join(DOOMED);
    while fs::symlink_metadata(&doomed).is_ok() {
        number += 1;
        doomed = paths.profiles().join(format!("{DOOMED}-{number}"));
    }
    match move_folder(&folder, &doomed) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(AppError::file(&folder, error));
        }
        // Profilu już nie ma. Resztki launcher spróbuje usunąć jeszcze raz przy starcie.
        _ => {
            if let Err(error) = remove_folder(&doomed) {
                tracing::warn!("{error}");
            }
        }
    }
    Ok(())
}

pub fn contents(paths: &Paths, id: &str) -> Result<Contents> {
    Data::load(paths, id)?;
    let worlds = fs::read_dir(paths.game(id).join("saves"));
    let worlds = worlds.into_iter().flatten().flatten();
    Ok(Contents {
        size: folder_size(&paths.profiles().join(id)),
        worlds: worlds
            .filter(|entry| entry.path().join("level.dat").is_file())
            .count(),
    })
}

/// Folder gry profilu, utworzony, jeśli jeszcze go nie było.
pub fn folder(paths: &Paths, id: &str) -> Result<PathBuf> {
    Data::load(paths, id)?;
    let folder = paths.game(id);
    fs::create_dir_all(&folder).map_err(|error| AppError::file(&folder, error))?;
    Ok(folder)
}

/// Folder nazwany ręcznie albo zmieniony plik nie musi spełniać zasad, które obowiązują w oknie.
fn fitted_name(name: &str) -> String {
    let name = name.replace(char::is_control, "");
    let short: String = name.trim().chars().take(LONGEST_NAME).collect();
    short.trim_end().to_owned()
}

fn trimmed_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > LONGEST_NAME || name.contains(char::is_control) {
        return Err(AppError::BadName);
    }
    Ok(name)
}

fn checked_name(paths: &Paths, name: &str, version: &str, own: Option<&str>) -> Result<String> {
    let name = trimmed_name(name)?;
    let taken = list(paths).iter().any(|profile| {
        profile.version == version
            && own != Some(&profile.id)
            && profile.name.to_lowercase() == name.to_lowercase()
    });
    if taken {
        return Err(AppError::NameTaken);
    }
    Ok(name.to_owned())
}

/// Profil domyślny istnieje bez pliku tylko wtedy, gdy jest jedyny. Zanim powstanie drugi,
/// trzeba go zapisać.
fn keep_default(paths: &Paths, version: &str) -> Result<()> {
    let only_default = list(paths)
        .iter()
        .filter(|profile| profile.version == version)
        .all(|profile| profile.id == version);
    if only_default {
        Data::load(paths, version)?.save(paths, version)?;
    }
    Ok(())
}

/// Nazwa folderu: wersja gry i nazwa profilu z samych bezpiecznych znaków.
fn free_id(paths: &Paths, name: &str, version: &str) -> String {
    let words = name
        .to_lowercase()
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if words.is_empty() {
        format!("{version}-profil")
    } else {
        format!("{version}-{words}")
    };
    let mut id = base.clone();
    let mut number = 1;
    while paths.profiles().join(&id).exists() {
        number += 1;
        id = format!("{base}-{number}");
    }
    id
}

/// Dowiązania przenosi jako dowiązania, więc nigdy nie wychodzi poza kopiowany folder.
fn copy_folder(source: &Path, target: &Path, top: bool) -> Result<()> {
    const SKIPPED: [&str; 3] = [accounts::FOLDER, "logs", "crash-reports"];
    fs::create_dir_all(target).map_err(|error| AppError::file(target, error))?;
    let entries = fs::read_dir(source).map_err(|error| AppError::file(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| AppError::file(source, error))?;
        let name = entry.file_name();
        // Folder kont pomijany jest wszędzie, dzienniki tylko na głównym poziomie.
        if name == accounts::FOLDER || top && SKIPPED.iter().any(|skipped| name == *skipped) {
            continue;
        }
        let (from, to) = (entry.path(), target.join(&name));
        let kind = entry.file_type();
        let kind = kind.map_err(|error| AppError::file(&from, error))?;
        if kind.is_symlink() {
            let copied =
                fs::read_link(&from).and_then(|link| accounts::copy_link(&from, &link, &to));
            if let Err(error) = copied {
                tracing::warn!("pominięto dowiązanie {}: {error}", from.display());
            }
        } else if kind.is_dir() {
            copy_folder(&from, &to, false)?;
        } else {
            fs::copy(&from, &to).map_err(|error| AppError::file(&from, error))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().to_owned()).unwrap();
        (dir, paths)
    }

    fn write(paths: &Paths, file: &str) {
        save(&paths.profiles().join(file), b"12345").unwrap();
    }

    fn names(paths: &Paths) -> Vec<(String, String)> {
        let profiles = list(paths).into_iter();
        profiles.map(|profile| (profile.id, profile.name)).collect()
    }

    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        let all = all.iter();
        all.map(|(id, name)| ((*id).into(), (*name).into()))
            .collect()
    }

    #[test]
    fn every_version_has_a_default_profile() {
        let (_dir, paths) = setup();
        let defaults = pairs(&[("26.2", ""), ("1.21.11", ""), ("1.21.4", "")]);
        assert_eq!(names(&paths), defaults);
        // Folder z etapu 3 nie ma profile.json.
        write(&paths, "1.21.4/game/options.txt");
        assert_eq!(names(&paths), defaults);
    }

    #[test]
    fn creating_keeps_the_default_one() {
        let (_dir, paths) = setup();
        let made = create(&paths, "  Zażółć gęślą!  ", "1.21.11").unwrap();
        assert_eq!(made.name, "Zażółć gęślą!");
        assert_eq!(made.id, "1.21.11-za-g-l");
        create(&paths, "🐑", "1.21.11").unwrap();
        create(&paths, "🐄", "1.21.11").unwrap();
        create(&paths, "Aaa", "1.21.11").unwrap();
        let expected = pairs(&[
            ("26.2", ""),
            ("1.21.11", ""),
            ("1.21.11-aaa", "Aaa"),
            ("1.21.11-za-g-l", "Zażółć gęślą!"),
            ("1.21.11-profil-2", "🐄"),
            ("1.21.11-profil", "🐑"),
            ("1.21.4", ""),
        ]);
        assert_eq!(names(&paths), expected);
    }

    #[test]
    fn names_are_checked() {
        let (_dir, paths) = setup();
        let made = create(&paths, "Serwer", "26.2").unwrap();
        for bad in ["", "   ", "a\nb", &"x".repeat(41)] {
            let result = create(&paths, bad, "26.2");
            assert!(matches!(result, Err(AppError::BadName)), "{bad:?}");
        }
        let again = create(&paths, "SERWER", "26.2");
        assert!(matches!(again, Err(AppError::NameTaken)));
        create(&paths, "Serwer", "1.21.4").unwrap();
        rename(&paths, &made.id, "serwer").unwrap();
        rename(&paths, "26.2", "Główny").unwrap();
        let versions = list(&paths);
        assert_eq!(versions[0].name, "Główny");
        assert!(create(&paths, "x", "1.8.9").is_err());
    }

    #[test]
    fn unsafe_ids_are_refused() {
        let (_dir, paths) = setup();
        for bad in [
            "",
            "..",
            "26.2-/../../x",
            "26.2-..\\x",
            "1.8.9",
            "26.2-brak",
        ] {
            assert!(remove(&paths, bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn broken_file_does_not_hide_worlds() {
        let (_dir, paths) = setup();
        write(&paths, "26.2-serwer/profile.json");
        write(&paths, "26.2-serwer/game/saves/Swiat/level.dat");
        assert_eq!(list(&paths)[0].name, "serwer");
        let contents = contents(&paths, "26.2-serwer").unwrap();
        assert_eq!(
            contents,
            Contents {
                size: 10,
                worlds: 1
            }
        );
    }

    #[test]
    #[cfg(unix)]
    fn failures_do_not_block_later_work() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, paths) = setup();
        write(&paths, "1.21.4-a/game/saves/A/region/r.mca");
        write(&paths, "1.21.4-b/game/x");
        let region = paths.game("1.21.4-a").join("saves/A/region");
        let mode = |path: &Path, mode| {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        };
        // Nieczytelny plik przerywa kopiowanie, a połowa kopii znika.
        mode(&region.join("r.mca"), 0o000);
        assert!(duplicate(&paths, "1.21.4-a", "kopia").is_err());
        assert!(!paths.profiles().join(".new").exists());
        // Folderu tylko do odczytu nie da się opróżnić, ale profilu już nie widać.
        mode(&region, 0o555);
        remove(&paths, "1.21.4-a").unwrap();
        remove(&paths, "1.21.4-b").unwrap();
        assert!(
            names(&paths)
                .iter()
                .all(|(id, _)| !id.starts_with("1.21.4-"))
        );
        mode(
            &paths.profiles().join(DOOMED).join("game/saves/A/region"),
            0o755,
        );
    }

    #[test]
    fn accounts_are_neither_copied_nor_removed() {
        let (_dir, paths) = setup();
        write(&paths, "26.2/game/saves/Swiat/level.dat");
        write(&paths, "26.2/game/logs/latest.log");
        write(&paths, "26.2/game/config/logs/zostaje.txt");
        accounts::share(&paths, &paths.game("26.2")).unwrap();
        let secret = paths.accounts().join("igas/konta");
        fs::write(&secret, b"tajne").unwrap();

        let copy = duplicate(&paths, "26.2", "Kopia").unwrap();
        let game = paths.game(&copy.id);
        assert!(game.join("saves/Swiat/level.dat").is_file());
        assert!(game.join("config/logs/zostaje.txt").is_file());
        assert!(!game.join("logs").exists());
        assert!(fs::symlink_metadata(game.join(accounts::FOLDER)).is_err());
        assert!(paths.game("26.2").join("logs/latest.log").is_file());

        accounts::share(&paths, &game).unwrap();
        remove(&paths, &copy.id).unwrap();
        remove(&paths, "26.2").unwrap();
        assert_eq!(fs::read(&secret).unwrap(), b"tajne");
        assert_eq!(names(&paths).len(), 3);
        assert!(fs::read_dir(paths.profiles()).unwrap().next().is_none());
    }
}
