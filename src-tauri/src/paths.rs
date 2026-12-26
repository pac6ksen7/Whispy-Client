use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::disk::rename;
use crate::error::{AppError, Result};
use crate::game::GameLock;

#[cfg(windows)]
const DIR_NAME: &str = "WhispyClient";
#[cfg(not(windows))]
const DIR_NAME: &str = "whispy-client";

/// Wszystkie pliki launchera leżą w jednym, własnym folderze.
#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
    /// Blokada gry, dopóki korzysta z niej choć jedna operacja launchera.
    pub held: Arc<Mutex<Weak<GameLock>>>,
    names: Arc<Mutex<()>>,
}

/// Java na Windowsie zna tylko litery ze strony kodowej systemu, więc z folderu „Łukasz” na
/// angielskim Windowsie by nie ruszyła. Krótka nazwa tego samego folderu ma same litery ASCII,
/// a gdy krótkie nazwy są na dysku wyłączone, zastępuje ją połączenie z prostą ścieżką.
#[cfg(windows)]
fn for_java(folder: PathBuf) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    if is_ascii(&folder) {
        return folder;
    }
    let long: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut short = [0; 1024];
    let length =
        unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) };
    let short = short.get(..length as usize).unwrap_or_default();
    let short = PathBuf::from(std::ffi::OsString::from_wide(short));
    if !short.as_os_str().is_empty() && is_ascii(&short) {
        return short;
    }
    let common = std::env::var_os("ProgramData").map(PathBuf::from);
    common
        .filter(|common| is_ascii(common))
        .and_then(|common| simple_link(&folder, &common).ok())
        .unwrap_or(folder)
}

#[cfg(windows)]
fn is_ascii(path: &Path) -> bool {
    path.to_str().is_some_and(str::is_ascii)
}

/// Połączenie w `common`, które prowadzi do `folder`. Każdy folder ma własne, zawsze to samo.
#[cfg(windows)]
fn simple_link(folder: &Path, common: &Path) -> std::io::Result<PathBuf> {
    // FNV-1a: wynik nie może się zmienić między wersjami launchera.
    let bytes = folder.as_os_str().as_encoded_bytes().iter();
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let link = common.join(format!("{DIR_NAME}-{hash:016x}"));
    if fs::symlink_metadata(&link).is_err() {
        // Launcher i strażnik gry mogą robić to naraz, więc liczy się tylko, dokąd prowadzi.
        let _ = crate::accounts::create_link(folder, &link);
    }
    // Folder jest wspólny dla wszystkich osób, więc pod tą nazwą mogłoby leżeć coś obcego.
    if fs::canonicalize(&link)? == fs::canonicalize(folder)? {
        Ok(link)
    } else {
        Err(std::io::ErrorKind::AlreadyExists.into())
    }
}

#[cfg(not(windows))]
fn for_java(folder: PathBuf) -> PathBuf {
    folder
}

impl Paths {
    pub fn resolve() -> Result<Self> {
        // Na Windowsie to %APPDATA% (Roaming), na Linuxie $XDG_DATA_HOME lub ~/.local/share.
        let base = dirs::data_dir().ok_or(AppError::NoDataDir)?;
        let root = base.join(DIR_NAME);
        fs::create_dir_all(&root).map_err(|error| AppError::file(&root, error))?;
        Self::at(for_java(root))
    }

    pub fn at(root: PathBuf) -> Result<Self> {
        let paths = Self {
            root,
            held: Arc::default(),
            names: Arc::default(),
        };
        for dir in [paths.root.clone(), paths.logs(), paths.run()] {
            fs::create_dir_all(&dir).map_err(|e| AppError::file(&dir, e))?;
        }
        Ok(paths)
    }

    /// Na czas „wczytaj, zmień i zapisz” pliku profilu, bo nazwę można zmienić w każdej chwili.
    pub fn names(&self) -> MutexGuard<'_, ()> {
        self.names.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn webview(&self) -> PathBuf {
        self.root.join("webview")
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    /// Pliki jednej wersji gry: JSON, jar, profil Fabric i mody podstawowe.
    pub fn version(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }

    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn profiles(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// Folder, w którym działa gra: światy, ustawienia i własne mody.
    pub fn game(&self, profile: &str) -> PathBuf {
        self.profiles().join(profile).join("game")
    }

    /// Konta wspólne dla wszystkich profili. Nigdy nie trafiają do kopii zapasowej.
    pub fn accounts(&self) -> PathBuf {
        self.root.join("accounts")
    }

    /// Pliki, przez które porozumiewają się launcher i proces pilnujący gry.
    pub fn run(&self) -> PathBuf {
        self.root.join("run")
    }

    /// Ścieżka podana przez serwer, względem folderu danych. Nie może z niego wyjść.
    pub fn inside(&self, relative: &str) -> Result<PathBuf> {
        safe_join(&self.root, relative)
    }

    pub fn graphics(&self) -> PathBuf {
        self.root.join("graphics.json")
    }
}

/// Dokleja ścieżkę z sieci. Odrzuca wszystko, co mogłoby wskazać miejsce poza `root`.
pub fn safe_join(root: &Path, relative: &str) -> Result<PathBuf> {
    let clean = !relative.contains(['\\', ':', '\0'])
        && relative
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."));
    if clean {
        Ok(root.join(relative))
    } else {
        Err(AppError::Unexpected(format!(
            "niedozwolona ścieżka {relative:?}"
        )))
    }
}

/// Zapis przez plik tymczasowy i zmianę nazwy: przerwany zapis nie psuje starego pliku.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        rename(&tmp, path)
    };
    write().map_err(|e| AppError::file(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn simple_link_leads_to_the_same_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Użytkownik Łukasz");
        let common = dir.path().join("common");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&common).unwrap();
        let link = simple_link(&folder, &common).unwrap();
        fs::write(link.join("plik"), "x").unwrap();
        assert!(folder.join("plik").exists());
        assert_eq!(simple_link(&folder, &common).unwrap(), link);

        // Cudzy folder pod tą nazwą nie może udawać danych launchera.
        fs::remove_dir(&link).unwrap();
        fs::create_dir(&link).unwrap();
        assert!(simple_link(&folder, &common).is_err());
    }

    #[test]
    fn paths_from_the_network_cannot_escape() {
        let root = Path::new("/dane");
        assert_eq!(
            safe_join(root, "libraries/a/b-1.0+x.jar").unwrap(),
            Path::new("/dane/libraries/a/b-1.0+x.jar")
        );
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "a/../../x",
            "a//b",
            "C:/x",
            "a\\..\\x",
            "a/.",
        ] {
            assert!(safe_join(root, bad).is_err(), "{bad:?}");
        }
    }
}
