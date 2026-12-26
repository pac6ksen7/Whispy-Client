use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::java::{self, Collector};
use crate::memory::Memory;
use crate::paths::write_atomic;
use crate::versions;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// Wcześniejsze wersje zapisywały też język systemowy.
    #[default]
    #[serde(alias = "system")]
    En,
    Pl,
}

/// Co robi launcher, gdy gra się wczyta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AfterLaunch {
    /// Znika i zwalnia pamięć, a po grze wraca.
    #[default]
    Hide,
    Keep,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: Language,
    pub animations: bool,
    pub game_version: String,
    /// Ostatnio wybrany profil każdej wersji gry.
    pub profiles: BTreeMap<String, String>,
    /// Pamięć dla Minecrafta w GB. `None` oznacza przydział automatyczny.
    pub memory_gb: Option<u32>,
    pub after_launch: AfterLaunch,
    pub collector: Collector,
    /// Własne argumenty Javy, tak jak je wpisano.
    pub java_args: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::En,
            animations: true,
            game_version: versions::SUPPORTED[0].to_owned(),
            profiles: BTreeMap::new(),
            memory_gb: None,
            after_launch: AfterLaunch::Hide,
            collector: Collector::Auto,
            java_args: String::new(),
        }
    }
}

impl Settings {
    fn normalized(mut self, memory: Memory) -> Self {
        if !versions::is_supported(&self.game_version) {
            self.game_version = versions::SUPPORTED[0].to_owned();
        }
        self.profiles
            .retain(|version, _| versions::is_supported(version));
        // Interfejs sprawdza je wcześniej. Tu chodzi o plik zmieniony ręcznie albo z kopii.
        if java::split(&self.java_args).is_err() {
            self.java_args.clear();
        }
        self.memory_gb = self
            .memory_gb
            .map(|gb| gb.clamp(memory.min_gb, memory.max_gb));
        self
    }
}

pub struct SettingsStore {
    path: PathBuf,
    memory: Memory,
    current: Mutex<Settings>,
}

impl SettingsStore {
    /// Uszkodzony plik nie blokuje startu: zostaje odłożony na bok, a launcher bierze domyślne.
    /// Druga wartość to opis problemu do zapisania w dzienniku, gdy ten już działa.
    pub fn load(path: PathBuf, memory: Memory) -> (Self, Option<String>) {
        let (settings, problem) = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes) {
                Ok(settings) => (settings.normalized(memory), None),
                Err(error) => {
                    let broken = path.with_extension("json.broken");
                    let moved = fs::rename(&path, &broken);
                    let problem = format!(
                        "uszkodzone ustawienia ({error}), odłożone do {}: {moved:?}",
                        broken.display()
                    );
                    (Settings::default(), Some(problem))
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => (Settings::default(), None),
            Err(error) => (
                Settings::default(),
                Some(format!("nie można odczytać ustawień: {error}")),
            ),
        };
        let store = Self {
            path,
            memory,
            current: Mutex::new(settings),
        };
        (store, problem)
    }

    pub fn memory(&self) -> Memory {
        self.memory
    }

    pub fn get(&self) -> Settings {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn update(&self, new: Settings) -> Result<Settings> {
        let new = new.normalized(self.memory);
        // Blokada trwa także podczas zapisu, więc dwa zapisy nie pomieszają się na dysku.
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        // Sam plik też coś znaczy: bez niego launcher pokazuje ekran pierwszego uruchomienia.
        if *current != new || !self.path.exists() {
            write_atomic(&self.path, &serde_json::to_vec_pretty(&new)?)?;
            *current = new.clone();
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(path: PathBuf) -> (SettingsStore, Option<String>) {
        SettingsStore::load(path, Memory::for_total(16.0))
    }

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let (store, problem) = load(path.clone());
        assert!(problem.is_none());
        let changed = Settings {
            language: Language::Pl,
            game_version: "1.21.4".into(),
            memory_gb: Some(6),
            ..Settings::default()
        };
        store.update(changed.clone()).unwrap();
        assert_eq!(load(path).0.get(), changed);
    }

    #[test]
    fn broken_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{ nie json").unwrap();
        let (store, problem) = load(path.clone());
        assert!(problem.is_some());
        assert_eq!(store.get(), Settings::default());
        assert!(dir.path().join("settings.json.broken").exists());
    }

    #[test]
    fn old_missing_and_bad_fields_are_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            br#"{"language":"system","graphics":"noDmabuf","gameVersion":"1.8.9","memoryGb":64,"javaArgs":"-Xmx9G"}"#,
        )
        .unwrap();
        let settings = load(path).0.get();
        assert_eq!(settings.game_version, versions::SUPPORTED[0]);
        assert!(settings.animations);
        assert_eq!(settings.language, Language::En);
        assert_eq!(settings.memory_gb, Some(14));
        assert_eq!(settings.java_args, "");
    }

    #[test]
    fn unknown_versions_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, br#"{"profiles":{"26.2":"a","9.9":"b"}}"#).unwrap();
        let profiles = load(path).0.get().profiles;
        assert_eq!(profiles.into_keys().collect::<Vec<_>>(), ["26.2"]);
    }
}
