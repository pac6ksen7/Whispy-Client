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
    /// Java i jej biblioteki. To ten sam folder, chyba że Java nie umie odczytać jego nazwy.
    programs: PathBuf,
    /// Blokada gry, dopóki korzysta z niej choć jedna operacja launchera.
    pub held: Arc<Mutex<Weak<GameLock>>>,
    names: Arc<Mutex<()>>,
}

impl Paths {
    pub fn resolve() -> Result<Self> {
        // Na Windowsie to %APPDATA% (Roaming), na Linuxie $XDG_DATA_HOME lub ~/.local/share.
        let base = shared_data_dir()
            .or_else(dirs::data_dir)
            .ok_or(AppError::NoDataDir)?;
        let root = base.join(DIR_NAME);
        fs::create_dir_all(&root).map_err(|error| AppError::file(&root, error))?;
        #[cfg(windows)]
        let (root, programs) = simple::folders(root);
        #[cfg(not(windows))]
        let programs = root.clone();
        Ok(Self {
            programs,
            ..Self::at(root)?
        })
    }

    pub fn at(root: PathBuf) -> Result<Self> {
        let paths = Self {
            programs: root.clone(),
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

    /// Biblioteki systemowe, które gra rozpakowuje przy starcie.
    pub fn natives(&self, id: &str) -> PathBuf {
        self.programs.join("versions").join(id).join("natives")
    }

    pub fn java(&self) -> PathBuf {
        self.programs.join("java")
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
        let apart = relative.starts_with("java/");
        safe_join(if apart { &self.programs } else { &self.root }, relative)
    }

    pub fn graphics(&self) -> PathBuf {
        self.root.join("graphics.json")
    }
}

/// We Flatpaku `$XDG_DATA_HOME` prowadzi do osobnego folderu paczki. Launcher ma jednak dostęp do
/// swojego zwykłego folderu, więc profile z wersji 0.1.0 są na miejscu. Bez tego dostępu dane
/// w tym folderze zniknęłyby po zamknięciu programu.
#[cfg(target_os = "linux")]
fn shared_data_dir() -> Option<PathBuf> {
    std::env::var_os("FLATPAK_ID")?;
    let base = std::env::var_os("HOST_XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(dirs::home_dir()?.join(".local/share")))?;
    base.join(DIR_NAME).is_dir().then_some(base)
}

#[cfg(not(target_os = "linux"))]
fn shared_data_dir() -> Option<PathBuf> {
    None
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

/// Java na Windowsie zna tylko litery ze strony kodowej systemu, więc z folderu „Łukasz” na
/// angielskim Windowsie by nie ruszyła.
#[cfg(windows)]
mod simple {
    use std::ffi::OsString;
    use std::hash::{BuildHasher, Hasher, RandomState};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::{fs, io, ptr};

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Globalization::{
        CP_ACP, CP_UTF8, GetACP, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{CreateDirectoryW, GetShortPathNameW};

    /// Pełny dostęp mają tylko właściciel, system i administratorzy.
    const PRIVATE: &str = "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

    /// Zwraca ścieżkę danych, którą można podać Javie, i folder na samą Javę i jej biblioteki.
    pub fn folders(root: PathBuf) -> (PathBuf, PathBuf) {
        if is_ascii(&root) {
            return (root.clone(), root);
        }
        let short = short_name(&root);
        if is_known(&root) {
            let root = short.unwrap_or(root);
            return (root.clone(), root);
        }
        let common = std::env::var_os("ProgramData").map(PathBuf::from);
        let Some(programs) = common
            .filter(|common| is_ascii(common))
            .and_then(|common| programs(&root, &common).ok())
        else {
            let root = short.unwrap_or(root);
            return (root.clone(), root);
        };
        // Krótkie nazwy bywają na dysku wyłączone. Wtedy do danych prowadzi połączenie folderów.
        let data = short.or_else(|| link(&root, &programs).ok());
        (data.unwrap_or(root), programs)
    }

    fn is_ascii(path: &Path) -> bool {
        path.to_str().is_some_and(str::is_ascii)
    }

    fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    /// Krótka nazwa tego samego folderu, na przykład `UYTKOW~1`.
    fn short_name(folder: &Path) -> Option<PathBuf> {
        let long = wide(folder);
        let mut short = [0; 1024];
        let length =
            unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) };
        let short = short.get(..length as usize).filter(|_| length > 0)?;
        Some(PathBuf::from(OsString::from_wide(short))).filter(|short| is_ascii(short))
    }

    /// Czy strona kodowa systemu ma wszystkie litery tej ścieżki.
    pub fn is_known(path: &Path) -> bool {
        if unsafe { GetACP() } == CP_UTF8 {
            return true;
        }
        let text = wide(path);
        let mut replaced = 0;
        let length = unsafe {
            WideCharToMultiByte(
                CP_ACP,
                WC_NO_BEST_FIT_CHARS,
                text.as_ptr(),
                text.len() as i32,
                ptr::null_mut(),
                0,
                ptr::null(),
                &mut replaced,
            )
        };
        length > 0 && replaced == 0
    }

    /// Java sama zamienia krótkie nazwy i połączenia na pełną ścieżkę, zanim wczyta biblioteki,
    /// więc musi naprawdę leżeć gdzie indziej. Nazwa jest losowa i zapisana w danych, bo folder
    /// `common` jest wspólny i ktoś inny mógłby podstawić tam własne pliki.
    pub fn programs(root: &Path, common: &Path) -> io::Result<PathBuf> {
        let note = root.join("java-folder.txt");
        let saved = fs::read_to_string(&note).map(PathBuf::from);
        if let Ok(saved) = saved
            && saved.parent() == Some(common)
            && saved.is_dir()
        {
            return Ok(saved);
        }
        let number = RandomState::new().build_hasher().finish();
        let folder = common.join(format!("{}-{number:016x}", super::DIR_NAME));
        create_private(&folder)?;
        fs::write(&note, folder.as_os_str().as_encoded_bytes())?;
        Ok(folder)
    }

    /// Nie udaje się, gdy folder już istnieje.
    fn create_private(folder: &Path) -> io::Result<()> {
        let (rules, name) = (wide(PRIVATE), wide(folder));
        let mut security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: ptr::null_mut(),
            bInheritHandle: 0,
        };
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                rules.as_ptr(),
                SDDL_REVISION_1,
                &mut security.lpSecurityDescriptor,
                ptr::null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let created = CreateDirectoryW(name.as_ptr(), &security);
            let error = io::Error::last_os_error();
            LocalFree(security.lpSecurityDescriptor);
            if created == 0 { Err(error) } else { Ok(()) }
        }
    }

    pub fn link(root: &Path, programs: &Path) -> io::Result<PathBuf> {
        let link = programs.join("data");
        if fs::symlink_metadata(&link).is_err() {
            crate::accounts::create_link(root, &link)?;
        }
        Ok(link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn java_gets_its_own_simple_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Użytkownik 日本");
        let common = dir.path().join("common");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&common).unwrap();
        assert!(simple::is_known(&common));

        let programs = simple::programs(&root, &common).unwrap();
        assert_eq!(simple::programs(&root, &common).unwrap(), programs);
        fs::create_dir_all(programs.join("java/x")).unwrap();
        fs::write(programs.join("java/x/plik"), "x").unwrap();

        let link = simple::link(&root, &programs).unwrap();
        assert_eq!(simple::link(&root, &programs).unwrap(), link);
        fs::write(link.join("plik"), "x").unwrap();
        assert!(root.join("plik").exists());
    }

    #[test]
    fn only_java_and_its_libraries_live_apart() {
        let mut paths = Paths::at(tempfile::tempdir().unwrap().path().to_owned()).unwrap();
        paths.programs = PathBuf::from("/java");
        assert!(paths.inside("java/x/bin").unwrap().starts_with("/java"));
        assert!(paths.natives("26.2").starts_with("/java"));
        for file in ["libraries/a.jar", "javafx/a.jar"] {
            assert!(paths.inside(file).unwrap().starts_with(paths.root()));
        }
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
