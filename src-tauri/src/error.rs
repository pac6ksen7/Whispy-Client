use std::io::ErrorKind;

use serde::Serialize;
use serde::ser::SerializeStruct;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("nie znaleziono folderu danych użytkownika")]
    NoDataDir,
    #[error("błąd pliku {path}: {source}")]
    File {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("brak miejsca na dysku: {0}")]
    DiskFull(String),
    #[error("dysk nie przyjmuje tak dużych plików: {0}")]
    TooLarge(String),
    #[error("nieprawidłowy JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("błąd okna: {0}")]
    Window(#[from] tauri::Error),
    #[error("błąd połączenia: {0}")]
    Network(String),
    #[error("serwer odpowiedział kodem {status}: {url}")]
    Server {
        status: u16,
        url: String,
        /// Po ilu sekundach serwer pozwala spróbować ponownie.
        retry_after: Option<u64>,
    },
    #[error("suma kontrolna się nie zgadza: {0}")]
    Corrupt(String),
    #[error("nieoczekiwane dane z serwera: {0}")]
    Unexpected(String),
    #[error("przerwane przez użytkownika")]
    Cancelled,
    #[error("trwa już inna operacja na wersjach gry")]
    Busy,
    #[error("gra już działa")]
    GameRunning,
    #[error("brakuje plików gry, na przykład {0}")]
    MissingFiles(String),
    #[error("program pilnujący gry zakończył się błędem: {0}")]
    Watcher(String),
    #[error("ta wersja gry nie jest pobrana")]
    NotInstalled,
    #[error("ten mod nie ma wydania dla tej wersji gry")]
    NoRelease,
    #[error("nowsze wydania nie pasują do pozostałych modów")]
    NoBetter,
    #[error("to nie jest mod Fabric: {0}")]
    NotAMod(String),
    #[error("nieprawidłowe argumenty Javy")]
    BadJavaArgs,
    #[error("nieprawidłowa nazwa profilu")]
    BadName,
    #[error("profil o tej nazwie już istnieje")]
    NameTaken,
    #[error("to nie jest kopia zapasowa: {0}")]
    NotABackup(String),
    #[error("za dużo plików na jedną kopię")]
    TooManyFiles,
    #[error("kopia w folderze launchera: {0}")]
    BadTarget(String),
    #[error("kopię zapisał nowszy launcher")]
    BackupTooNew,
    #[error("uszkodzona kopia: {0}")]
    BrokenBackup(String),
    #[error("nie udało się sprawdzić renderowania: {0}")]
    #[cfg(target_os = "linux")]
    Probe(String),
}

impl AppError {
    pub fn file(path: &std::path::Path, source: std::io::Error) -> Self {
        let path = path.display().to_string();
        match source.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::DiskFull(path),
            ErrorKind::FileTooLarge => Self::TooLarge(path),
            _ => Self::File { path, source },
        }
    }

    /// Czy ponowna próba za chwilę może się udać.
    pub fn is_temporary(&self) -> bool {
        match self {
            Self::Network(_) | Self::Corrupt(_) => true,
            Self::Server { status, .. } => *status >= 500 || matches!(status, 408 | 429),
            _ => false,
        }
    }

    /// Stały kod, po którym interfejs wybiera przetłumaczony komunikat.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoDataDir => "noDataDir",
            Self::File { .. } => "file",
            Self::DiskFull(_) => "diskFull",
            Self::TooLarge(_) => "tooLarge",
            Self::Json(_) => "json",
            Self::Network(_) => "network",
            Self::Server { .. } => "server",
            Self::Corrupt(_) => "corrupt",
            Self::Unexpected(_) => "unexpected",
            Self::Cancelled => "cancelled",
            Self::Busy => "busy",
            Self::GameRunning => "gameRunning",
            Self::MissingFiles(_) => "missingFiles",
            Self::Watcher(_) => "watcher",
            Self::NotInstalled => "notInstalled",
            Self::NoRelease => "noRelease",
            Self::NoBetter => "noBetter",
            Self::NotAMod(_) => "notAMod",
            Self::BadJavaArgs => "badJavaArgs",
            Self::BadName => "badName",
            Self::NameTaken => "nameTaken",
            Self::NotABackup(_) => "notABackup",
            Self::TooManyFiles => "tooManyFiles",
            Self::BadTarget(_) => "badTarget",
            Self::BackupTooNew => "backupTooNew",
            Self::BrokenBackup(_) => "brokenBackup",
            Self::Window(_) => "window",
            #[cfg(target_os = "linux")]
            Self::Probe(_) => "probe",
        }
    }
}

impl AppError {
    /// Szczegół, który znaczy to samo w każdym języku: ścieżka, adres albo opis z systemu.
    /// Polskie opisy trafiają tylko do dziennika.
    fn detail(&self) -> String {
        match self {
            Self::File { path, source } => format!("{path}: {source}"),
            Self::Server { status, url, .. } => format!("HTTP {status}: {url}"),
            Self::Json(error) => error.to_string(),
            Self::Window(error) => error.to_string(),
            Self::DiskFull(text)
            | Self::TooLarge(text)
            | Self::BadTarget(text)
            | Self::NotABackup(text)
            | Self::Network(text)
            | Self::Corrupt(text)
            | Self::MissingFiles(text)
            | Self::NotAMod(text) => text.clone(),
            _ => String::new(),
        }
    }
}

impl From<reqwest::Error> for AppError {
    fn from(error: reqwest::Error) -> Self {
        // Sam opis błędu jest ogólny, przyczyna siedzi głębiej.
        let error = error.without_url();
        let mut text = error.to_string();
        let mut source = std::error::Error::source(&error);
        while let Some(cause) = source {
            text = format!("{text}: {cause}");
            source = cause.source();
        }
        Self::Network(text)
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        // Tędy przechodzi każdy błąd, który zobaczy użytkownik.
        if !matches!(self, Self::Cancelled) {
            tracing::warn!("{self}");
        }
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("detail", &self.detail())?;
        state.end()
    }
}
