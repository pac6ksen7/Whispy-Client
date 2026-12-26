//! Mody w profilach: lista z ostrzeżeniami, dodawanie, włączanie, usuwanie i aktualizacje.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, MutexGuard};

use crate::backup::names::numbered;
use crate::disk::{blocking, rename};
use crate::error::{AppError, Result};
use crate::fabric_mod::{ModInfo, Problem, ProblemKind, problems};
use crate::game::GameLock;
use crate::install::{self, Base};
use crate::modrinth::{self, Channel, File, Hashes, Project, Version};
use crate::net::{Http, PARALLEL, save, sha512_of};
use crate::paths::Paths;
use crate::profiles::Data;
use crate::resolve::{self, Found, Picked, Setting};

/// Dopisek do nazwy, po którym Fabric pomija plik.
const DISABLED: &str = ".disabled";
/// Rozpoznanie pliku w Modrinth to dodatek, więc bez internetu nie może wstrzymywać dodawania.
const IDENTIFY_TIMEOUT: Duration = Duration::from_secs(5);

/// Skąd pochodzi mod w profilu.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    project_id: String,
    version_id: String,
    title: String,
    icon_url: Option<String>,
    channel: Channel,
    published: String,
    sha512: String,
    /// Projekty, z którymi według autora ten mod nie działa.
    incompatible: Vec<String>,
}

impl Source {
    fn new(project: Project, version: &Version, sha512: String) -> Self {
        Self {
            project_id: project.id,
            version_id: version.id.clone(),
            title: project.title,
            icon_url: project.icon_url,
            channel: version.version_type,
            published: version.date_published.clone(),
            sha512,
            incompatible: version.incompatible().map(str::to_owned).collect(),
        }
    }
}

/// Mody jednego profilu dla interfejsu.
#[derive(Debug, Serialize)]
pub struct ModList {
    base: Vec<Entry>,
    mods: Vec<Entry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    /// Nazwa pliku bez dopisku o wyłączeniu.
    file: String,
    /// Puste, gdy plik nie pochodzi z Modrinth.
    project_id: Option<String>,
    title: String,
    version: String,
    icon_url: Option<String>,
    enabled: bool,
    issues: Vec<Issue>,
}

/// Dlaczego z tym modem gra może się nie uruchomić.
#[derive(Debug, PartialEq, Serialize)]
struct Issue {
    kind: IssueKind,
    /// Nazwa drugiego moda.
    other: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(untagged)]
enum IssueKind {
    Problem(ProblemKind),
    /// `game`: mod do innej wersji gry, `notAMod`: plik nie jest modem Fabric.
    Other(&'static str),
}

/// Jeden plik `.jar` z folderu modów.
struct ModFile {
    name: String,
    enabled: bool,
    path: PathBuf,
    /// `None`, gdy to nie jest mod Fabric.
    info: Option<ModInfo>,
}

/// Wszystko, co jest na dysku w jednym profilu.
struct State {
    id: String,
    folder: PathBuf,
    data: Data,
    files: Vec<ModFile>,
    /// `None`, gdy wersja gry nie jest pobrana.
    base: Option<Base>,
    base_infos: Vec<Option<ModInfo>>,
}

impl State {
    fn read(paths: &Paths, id: &str) -> Result<Self> {
        let data = Data::load(paths, id)?;
        let folder = paths.game(id).join("mods");
        let mut files = Vec::new();
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let plain = name.strip_suffix(DISABLED).unwrap_or(name);
            if !plain.ends_with(".jar") || !path.is_file() {
                continue;
            }
            files.push(ModFile {
                enabled: plain == name,
                name: plain.to_owned(),
                info: read_info(&path),
                path,
            });
        }
        // Gdy plik jest w obu postaciach, liczy się włączony.
        files.sort_by(|a, b| a.name.cmp(&b.name).then(b.enabled.cmp(&a.enabled)));
        files.dedup_by(|a, b| a.name == b.name);
        let base = install::base(paths, &data.version);
        let base_infos = base.iter().flat_map(|base| &base.mods);
        let base_infos = base_infos.map(|(_, path)| read_info(path)).collect();
        Ok(Self {
            id: id.to_owned(),
            folder,
            data,
            files,
            base,
            base_infos,
        })
    }

    /// Bez pobranej wersji gry nie wiadomo, do czego dobierać mody.
    fn base(&self) -> Result<&Base> {
        self.base.as_ref().ok_or(AppError::NotInstalled)
    }

    fn position(&self, file: &str) -> Result<usize> {
        let position = self.files.iter().position(|item| item.name == file);
        position.ok_or_else(|| AppError::Unexpected(format!("nie ma pliku {file:?}")))
    }

    fn project_of(&self, file: &ModFile) -> Option<&str> {
        let source = self.data.mods.get(&file.name)?;
        Some(&source.project_id)
    }

    /// Mody podstawowe z informacją, czy są włączone.
    fn base_mods(&self) -> impl Iterator<Item = (&str, bool, Option<&ModInfo>)> {
        let mods = self.base.iter().flat_map(|base| &base.mods);
        mods.zip(&self.base_infos).map(|((item, _), info)| {
            let id = item.project_id.as_str();
            (id, !self.data.disabled_base.contains(id), info.as_ref())
        })
    }

    /// Wszystkie mody z Modrinth, także wyłączone.
    fn projects(&self) -> HashSet<String> {
        let own = self.files.iter().filter_map(|file| self.project_of(file));
        let base = self.base_mods().map(|(id, _, _)| id);
        own.chain(base).map(str::to_owned).collect()
    }

    fn enabled(&self) -> Vec<&ModInfo> {
        self.present(|_| false)
    }

    /// Włączone mody i te wyłączone, które są w `needed`.
    fn present(&self, needed: impl Fn(&str) -> bool) -> Vec<&ModInfo> {
        let base = self
            .base_mods()
            .filter(|(id, enabled, _)| *enabled || needed(id))
            .filter_map(|(_, _, info)| info);
        let own = self
            .files
            .iter()
            .filter(|file| file.enabled || self.project_of(file).is_some_and(&needed))
            .filter_map(|file| file.info.as_ref());
        base.chain(own).collect()
    }

    fn problems(&self) -> Vec<Problem> {
        let platform = self.base.as_ref().map(|base| &base.platform);
        platform.map_or_else(Vec::new, |platform| problems(&self.enabled(), platform))
    }

    fn list(&self) -> ModList {
        let mut titles: HashMap<&str, String> = HashMap::from([
            ("fabricloader", "Fabric Loader".to_owned()),
            ("java", "Java".to_owned()),
        ]);
        let mut projects: HashMap<&str, String> = HashMap::new();
        let base_mods = || self.base.iter().flat_map(|base| &base.mods);
        for ((item, _), (id, enabled, info)) in base_mods().zip(self.base_mods()) {
            titles.extend(info.map(|info| (info.id.as_str(), item.title.clone())));
            if enabled {
                projects.insert(id, item.title.clone());
            }
        }
        let title = |file: &ModFile| {
            let source = self.data.mods.get(&file.name);
            let source = source.map(|source| source.title.clone());
            let info = file.info.as_ref();
            source
                .or_else(|| info.map(|info| info.name.clone().unwrap_or_else(|| info.id.clone())))
                .unwrap_or_else(|| file.name.clone())
        };
        for file in &self.files {
            titles.extend(
                file.info
                    .as_ref()
                    .map(|info| (info.id.as_str(), title(file))),
            );
            if file.enabled {
                projects.extend(self.project_of(file).map(|id| (id, title(file))));
            }
        }

        let problems = self.problems();
        let issues = |info: Option<&ModInfo>, enabled: bool| {
            let own = problems
                .iter()
                .filter(|problem| enabled && info.is_some_and(|info| info.id == problem.id));
            // Dwa wydania tego samego moda mają te same problemy, a każdy wystarczy pokazać raz.
            let mut issues = Vec::new();
            for issue in own.map(|problem| Issue {
                kind: if problem.other == "minecraft" {
                    IssueKind::Other("game")
                } else {
                    IssueKind::Problem(problem.kind)
                },
                other: titles
                    .get(problem.other.as_str())
                    .unwrap_or(&problem.other)
                    .clone(),
            }) {
                if !issues.contains(&issue) {
                    issues.push(issue);
                }
            }
            issues
        };
        let base = base_mods()
            .zip(self.base_mods())
            .map(|((item, _), (id, enabled, info))| Entry {
                file: item.file.clone(),
                project_id: Some(id.to_owned()),
                title: item.title.clone(),
                version: item.version.clone(),
                icon_url: None,
                enabled,
                issues: issues(info, enabled),
            });
        let own = self.files.iter().map(|file| {
            let source = self.data.mods.get(&file.name);
            let mut issues = issues(file.info.as_ref(), file.enabled);
            if file.info.is_none() {
                issues.push(Issue {
                    kind: IssueKind::Other("notAMod"),
                    other: String::new(),
                });
            }
            let declared = source.map_or(&[][..], |source| &source.incompatible);
            for other in declared.iter().filter_map(|id| projects.get(id.as_str())) {
                let issue = Issue {
                    kind: IssueKind::Problem(ProblemKind::Conflict),
                    other: other.clone(),
                };
                if file.enabled && !issues.contains(&issue) {
                    issues.push(issue);
                }
            }
            let version = file.info.as_ref().map(|info| info.version.short());
            Entry {
                file: file.name.clone(),
                project_id: self.project_of(file).map(str::to_owned),
                title: title(file),
                version: version.unwrap_or_default().to_owned(),
                icon_url: source.and_then(|source| source.icon_url.clone()),
                enabled: file.enabled,
                issues,
            }
        });
        let mut mods: Vec<Entry> = own.collect();
        mods.sort_by_cached_key(|entry| entry.title.to_lowercase());
        ModList {
            base: base.collect(),
            mods,
        }
    }

    /// Pierwsza nazwa, pod którą nie leży inny mod. Pliki z `old` i tak znikną.
    fn free_name(&self, name: &str, id: &str, old: &[String]) -> String {
        let is_other = |name: &str| {
            let paths = [name.to_owned(), format!("{name}{DISABLED}")];
            let mut files = paths.iter().map(|name| self.folder.join(name));
            let other = |path: PathBuf| {
                path.is_file() && read_info(&path).is_some_and(|info| info.id != id)
            };
            files.any(other)
        };
        let mut free = name.to_owned();
        let mut number = 1;
        while !old.contains(&free) && is_other(&free) {
            number += 1;
            free = numbered(name, number);
        }
        free
    }

    /// Zapisuje plik moda `id` i jego pochodzenie. Zastępuje pliki `old`. Zwraca nazwę pliku.
    fn put(
        &mut self,
        name: &str,
        id: &str,
        bytes: &[u8],
        source: Option<Source>,
        old: &[String],
    ) -> Result<String> {
        let simple = name.ends_with(".jar") && !name.contains(['/', '\\', ':', '\0']);
        if !simple || name.starts_with('.') {
            return Err(AppError::Unexpected(format!("nazwa pliku {name:?}")));
        }
        let name = &self.free_name(name, id, old);
        save(&self.folder.join(name), bytes)?;
        // Od razu, bo stary plik może się nie dać usunąć, a nowy już jest.
        self.data.mods.remove(name);
        if let Some(source) = source {
            self.data.mods.insert(name.clone(), source);
        }
        remove_file(&self.folder.join(format!("{name}{DISABLED}")))?;
        let folder = self.folder.clone();
        let real = |name: &str| fs::canonicalize(folder.join(name)).ok();
        let saved = real(name);
        for old in old.iter().filter(|old| *old != name) {
            // Windows nie rozróżnia wielkości liter, więc `Mapa.jar` i `mapa.jar` to jeden plik.
            if real(old) != saved {
                self.delete(old)?;
            }
            self.data.mods.remove(old);
        }
        Ok(name.clone())
    }

    fn delete(&mut self, name: &str) -> Result<()> {
        remove_file(&self.folder.join(name))?;
        remove_file(&self.folder.join(format!("{name}{DISABLED}")))?;
        self.data.mods.remove(name);
        Ok(())
    }

    fn enable(&mut self, position: usize, enabled: bool) -> Result<()> {
        let folder = self.folder.clone();
        let file = &mut self.files[position];
        if file.enabled != enabled {
            let suffix = if enabled { "" } else { DISABLED };
            let target = folder.join(format!("{}{suffix}", file.name));
            rename(&file.path, &target).map_err(|error| AppError::file(&target, error))?;
            file.path = target;
            file.enabled = enabled;
        }
        Ok(())
    }

    /// Włącza mod z Modrinth, jeśli jest w profilu wyłączony.
    fn enable_project(&mut self, project: &str) -> Result<()> {
        self.data.disabled_base.remove(project);
        let own = |file: &ModFile| self.project_of(file) == Some(project);
        match self.files.iter().position(own) {
            Some(position) => self.enable(position, true),
            None => Ok(()),
        }
    }

    /// Zapisuje dane o plikach, które nadal istnieją.
    fn save(&mut self, paths: &Paths) -> Result<()> {
        let folder = self.folder.clone();
        self.data.mods.retain(|name, _| {
            folder.join(name).exists() || folder.join(format!("{name}{DISABLED}")).exists()
        });
        // Pobieranie modów trwa, a nazwę profilu można w tym czasie zmienić.
        let _names = paths.names();
        self.data.name = Data::load(paths, &self.id)?.name;
        self.data.save(paths, &self.id)
    }

    fn finish(mut self, paths: &Paths) -> Result<ModList> {
        self.save(paths)?;
        Ok(Self::read(paths, &self.id)?.list())
    }
}

fn read_info(path: &Path) -> Option<ModInfo> {
    ModInfo::open(path)
        .inspect_err(|error| tracing::warn!("{}: {error}", path.display()))
        .ok()
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(AppError::file(path, error)),
        _ => Ok(()),
    }
}

pub struct Mods {
    paths: Paths,
    http: Http,
    queue: Mutex<()>,
}

/// Zmiany idą po kolei, a w tym czasie nie można uruchomić gry.
pub struct Turn<'a> {
    _turn: MutexGuard<'a, ()>,
    _lock: Arc<GameLock>,
}

impl Mods {
    pub fn new(paths: Paths, http: Http) -> Self {
        Self {
            paths,
            http,
            queue: Mutex::new(()),
        }
    }

    /// Czeka, aż skończą się wcześniejsze zmiany w modach.
    pub async fn settled(&self) -> MutexGuard<'_, ()> {
        self.queue.lock().await
    }

    pub async fn turn(&self) -> Result<Turn<'_>> {
        let turn = self.settled().await;
        Ok(Turn {
            _turn: turn,
            _lock: GameLock::hold(&self.paths)?,
        })
    }

    async fn read(&self, id: &str) -> Result<State> {
        let (paths, id) = (self.paths.clone(), id.to_owned());
        blocking(move || State::read(&paths, &id)).await
    }

    async fn finish(&self, state: State) -> Result<ModList> {
        let paths = self.paths.clone();
        blocking(move || state.finish(&paths)).await
    }

    pub async fn list(&self, id: &str) -> Result<ModList> {
        Ok(self.read(id).await?.list())
    }

    pub async fn enable(&self, id: &str, file: &str, enabled: bool) -> Result<ModList> {
        let _turn = self.turn().await?;
        let mut state = self.read(id).await?;
        let (paths, file) = (self.paths.clone(), file.to_owned());
        blocking(move || {
            state.enable(state.position(&file)?, enabled)?;
            state.finish(&paths)
        })
        .await
    }

    pub async fn enable_base(&self, id: &str, project: &str, enabled: bool) -> Result<ModList> {
        let _turn = self.turn().await?;
        let mut state = self.read(id).await?;
        if enabled {
            state.data.disabled_base.remove(project);
        } else if state.base_mods().any(|(known, _, _)| known == project) {
            state.data.disabled_base.insert(project.to_owned());
        }
        self.finish(state).await
    }

    pub async fn remove(&self, id: &str, file: &str) -> Result<ModList> {
        let _turn = self.turn().await?;
        let mut state = self.read(id).await?;
        state.position(file)?;
        state.delete(file)?;
        self.finish(state).await
    }

    /// Dodaje mod z Modrinth i wszystko, czego wymaga.
    pub async fn add(&self, id: &str, project: &str) -> Result<ModList> {
        // Ten mod może już być w profilu jako plik, którego launcher jeszcze nie rozpoznał.
        self.recognize(self.read(id).await?).await?;
        let _turn = self.turn().await?;
        let mut state = self.read(id).await?;
        state.base()?;
        if state.projects().contains(project) {
            state.enable_project(project)?;
            return self.finish(state).await;
        }
        let versions = resolve::candidates(&self.http, project, &state.data.version).await?;
        if versions.is_empty() {
            return Err(AppError::NoRelease);
        }
        let wanted = vec![(project.to_owned(), versions)];
        self.install(&mut state, wanted, &[]).await?;
        self.finish(state).await
    }

    /// Dobiera wydania i zapisuje pliki. `replaced` to pliki, które nowe wydania zastępują.
    async fn install(
        &self,
        state: &mut State,
        wanted: Vec<(String, Vec<Version>)>,
        replaced: &[String],
    ) -> Result<bool> {
        let roots: Vec<String> = wanted.iter().map(|(id, _)| id.clone()).collect();
        let game = &state.data.version;
        let found = resolve::with_required(&self.http, game, wanted, &state.projects()).await?;
        let needed: HashSet<&str> = found
            .iter()
            .flat_map(|found| &found.versions)
            .flat_map(Version::required)
            .collect();
        let mut state_without = state.present(|id| needed.contains(id));
        let replaced_ids: HashSet<&str> = state
            .files
            .iter()
            .filter(|file| replaced.contains(&file.name))
            .filter_map(|file| Some(file.info.as_ref()?.id.as_str()))
            .collect();
        state_without.retain(|info| !replaced_ids.contains(info.id.as_str()));
        let setting = Setting {
            platform: &state.base()?.platform,
            present: state_without,
            known: state.problems(),
            may_skip: false,
        };
        let load = |file| resolve::load(&self.http, &state.folder, file);
        let found: Vec<Found> = found;
        let selection = resolve::select(found, &roots, &setting, load).await?;
        for title in &selection.missing {
            tracing::warn!("{}: brak wydania wymaganego moda {title}", state.id);
        }

        let mut changed = false;
        for picked in selection.picked {
            let Picked {
                project,
                version,
                loaded,
            } = picked;
            for project in version.required() {
                state.enable_project(project)?;
            }
            // Mod mógł trafić do profilu z innego źródła, a wtedy nie wiadomo, jaki to projekt.
            let id = &loaded.info.id;
            let same = |file: &&ModFile| {
                state.project_of(file) == Some(&project.id)
                    || file.info.as_ref().is_some_and(|info| info.id == *id)
            };
            let mut old: Vec<String> = state
                .files
                .iter()
                .filter(same)
                .map(|file| file.name.clone())
                .collect();
            let is_current = |name: &String| {
                let source = state.data.mods.get(name);
                source.is_some_and(|source| source.version_id == version.id)
            };
            if let Some(position) = old.iter().position(is_current) {
                let current = old.remove(position);
                for other in &old {
                    state.delete(other)?;
                    state.enable(state.position(&current)?, true)?;
                    changed = true;
                }
                continue;
            }
            let file = version.file()?.clone();
            let source = Source::new(project, &version, file.hashes.sha512);
            self.put(state, &file.filename, id, &loaded.bytes, Some(source), &old)?;
            changed = true;
        }
        Ok(changed)
    }

    /// Pliki zapisane przed błędem zostają w profilu, więc ich pochodzenie też musi.
    fn put(
        &self,
        state: &mut State,
        name: &str,
        id: &str,
        bytes: &[u8],
        source: Option<Source>,
        old: &[String],
    ) -> Result<String> {
        state.put(name, id, bytes, source, old).inspect_err(|_| {
            if let Err(error) = state.save(&self.paths) {
                tracing::warn!("{}: {error}", state.id);
            }
        })
    }

    /// Dodaje pliki z dysku. Mod, który już jest w profilu, zostaje zastąpiony.
    pub async fn add_files(&self, id: &str, files: Vec<PathBuf>) -> Result<ModList> {
        let _turn = self.turn().await?;
        let mut state = self.read(id).await?;
        let read = move || {
            files
                .iter()
                .map(|path| read_jar(path))
                .collect::<Result<Vec<_>>>()
        };
        let jars = blocking(read).await?;
        let hashes: Vec<String> = jars.iter().map(|jar| jar.sha512.clone()).collect();
        let mut sources = self.identify(&hashes).await;
        let mut required = Vec::new();
        // Dwa z tych plików mogą być wydaniami tego samego moda.
        let mut added: HashMap<String, String> = HashMap::new();
        for jar in jars {
            let same = |file: &&ModFile| {
                let info = file.info.as_ref();
                info.is_some_and(|info| info.id == jar.info.id)
            };
            let old: Vec<String> = state
                .files
                .iter()
                .filter(same)
                .map(|file| file.name.clone())
                .chain(added.remove(&jar.info.id))
                .collect();
            let source = sources.remove(&jar.sha512).map(|(version, source)| {
                required.extend(version.required().map(str::to_owned));
                source
            });
            let name = self.put(
                &mut state,
                &jar.name,
                &jar.info.id,
                &jar.bytes,
                source,
                &old,
            )?;
            added.insert(jar.info.id, name);
        }
        self.finish(state).await?;

        // Pliki już są. Wymagane mody dochodzą, jeśli wiadomo jakie i jest internet.
        let mut state = self.read(id).await?;
        if let Err(error) = self.add_required(&mut state, required).await {
            tracing::warn!("nie dodano wymaganych modów: {error}");
        }
        self.finish(state).await
    }

    async fn add_required(&self, state: &mut State, mut required: Vec<String>) -> Result<()> {
        let present = state.projects();
        for project in required.iter().filter(|id| present.contains(*id)) {
            state.enable_project(project)?;
        }
        required.sort_unstable();
        required.dedup();
        required.retain(|id| !present.contains(id));
        if required.is_empty() || state.base.is_none() {
            return Ok(());
        }
        let wanted = resolve::available(&self.http, required, &state.data.version).await?;
        self.install(state, wanted, &[]).await?;
        Ok(())
    }

    /// Rozpoznaje pliki po sumach. Nieznane pomija, a brak internetu nie jest błędem.
    async fn identify(&self, hashes: &[String]) -> HashMap<String, (Version, Source)> {
        let ask = async {
            let mut versions = modrinth::identify(&self.http, hashes).await?;
            let ids: Vec<String> = versions.values().map(|v| v.project_id.clone()).collect();
            let projects = modrinth::projects(&self.http, &ids).await?;
            let known = hashes.iter().filter_map(|hash| {
                let version = versions.remove(hash)?;
                let project = projects.iter().find(|p| p.id == version.project_id)?;
                let source = Source::new(project.clone(), &version, hash.clone());
                Some((hash.clone(), (version, source)))
            });
            Ok::<_, AppError>(known.collect())
        };
        match tokio::time::timeout(IDENTIFY_TIMEOUT, ask).await {
            Ok(Ok(known)) => known,
            Ok(Err(error)) => {
                tracing::warn!("nie rozpoznano plików: {error}");
                HashMap::new()
            }
            Err(_) => HashMap::new(),
        }
    }

    /// Ustala pochodzenie plików, o których launcher nic nie wie: dodanych ręcznie i z kopii.
    async fn recognize(&self, mut state: State) -> Result<State> {
        let unknown: Vec<(String, PathBuf)> = state
            .files
            .iter()
            .filter(|file| file.info.is_some() && !state.data.mods.contains_key(&file.name))
            .map(|file| (file.name.clone(), file.path.clone()))
            .collect();
        if !unknown.is_empty() {
            let hash = move || {
                let hash = |(name, path): (String, PathBuf)| {
                    let bytes = fs::read(&path).map_err(|error| AppError::file(&path, error))?;
                    Ok((sha512_of(&bytes), name))
                };
                unknown.into_iter().map(hash).collect::<Result<Vec<_>>>()
            };
            let hashed = blocking(hash).await?;
            let hashes: Vec<String> = hashed.iter().map(|(hash, _)| hash.clone()).collect();
            let mut sources = self.identify(&hashes).await;
            if !sources.is_empty() {
                let _turn = self.turn().await?;
                state = self.read(&state.id).await?;
                let mut is_new = false;
                for (hash, name) in hashed {
                    // Przez ten czas użytkownik mógł usunąć plik albo cały profil.
                    let is_left = state.position(&name).is_ok();
                    if let Some((_, source)) = sources.remove(&hash).filter(|_| is_left) {
                        state.data.mods.entry(name).or_insert(source);
                        is_new = true;
                    }
                }
                if is_new {
                    state.save(&self.paths)?;
                }
            }
        }
        Ok(state)
    }

    /// Nazwy plików, do których jest nowsze wydanie.
    pub async fn updates(&self, id: &str) -> Result<Vec<String>> {
        let state = self.read(id).await?;
        let state = self.recognize(state).await?;
        let installed: Vec<(&String, &Source)> = state
            .files
            .iter()
            .filter(|file| file.enabled)
            .filter_map(|file| state.data.mods.get_key_value(&file.name))
            .collect();
        let hashes = |filter: fn(&Source) -> bool| {
            let all = installed.iter().filter(|(_, source)| filter(source));
            all.map(|(_, source)| source.sha512.clone())
                .collect::<Vec<_>>()
        };
        let all = hashes(|_| true);
        // Kto ma wydanie beta, nie powinien dostać z tego powodu wydania alfa.
        let beta = hashes(|source| source.channel == Channel::Beta);
        let alpha = hashes(|source| source.channel == Channel::Alpha);
        let game = &state.data.version;
        let latest = |hashes, channels| modrinth::latest(&self.http, hashes, game, channels);
        let (stable, beta, any) = tokio::try_join!(
            latest(&all, Some(&[Channel::Release])),
            latest(&beta, Some(&[Channel::Release, Channel::Beta])),
            latest(&alpha, None)
        )?;
        let is_newer = |source: &Source, latest: &HashMap<String, Version>| {
            let latest = latest.get(&source.sha512);
            latest.is_some_and(|latest| {
                latest.id != source.version_id && latest.date_published > source.published
            })
        };
        Ok(installed
            .iter()
            .filter(|(_, source)| {
                [&stable, &beta, &any]
                    .iter()
                    .any(|latest| is_newer(source, latest))
            })
            .map(|(name, _)| (*name).clone())
            .collect())
    }

    /// Aktualizuje wybrane pliki razem, tak żeby nadal do siebie pasowały.
    pub async fn update(&self, id: &str, files: &[String]) -> Result<ModList> {
        let _turn = self.turn().await?;
        let mut state = self.read(id).await?;
        state.base()?;
        let mut chosen: Vec<(&ModFile, &Source)> = state
            .files
            .iter()
            // Nowe wydanie wyłączonego moda włączyłoby go z powrotem.
            .filter(|file| file.enabled && files.contains(&file.name))
            .filter_map(|file| Some((file, state.data.mods.get(&file.name)?)))
            .collect();
        if chosen.is_empty() {
            return Ok(state.list());
        }
        // Z dwóch plików tego samego projektu liczy się nowszy. Drugi zniknie przy zapisie.
        chosen.sort_by_key(|(_, source)| (&source.project_id, Reverse(&source.published)));
        chosen.dedup_by_key(|(_, source)| &source.project_id);
        let game = &state.data.version;
        let wanted = chosen.iter().map(|(file, source)| async move {
            let mut versions = modrinth::versions(&self.http, &source.project_id, game).await?;
            versions.retain(|version| {
                version.version_type <= source.channel && version.date_published > source.published
            });
            versions.truncate(resolve::CANDIDATES);
            // Gdy żadne nowsze wydanie nie pasuje do reszty, zostaje obecne.
            versions.push(current(file, source));
            Ok::<_, AppError>((source.project_id.clone(), versions))
        });
        let wanted: Vec<_> = wanted.collect();
        let wanted = stream::iter(wanted)
            .buffered(PARALLEL)
            .try_collect()
            .await?;
        if !self.install(&mut state, wanted, files).await? {
            return Err(AppError::NoBetter);
        }
        self.finish(state).await
    }
}

/// Wydanie, które jest już w profilu.
fn current(file: &ModFile, source: &Source) -> Version {
    let suffix = if file.enabled { "" } else { DISABLED };
    Version {
        id: source.version_id.clone(),
        project_id: source.project_id.clone(),
        version_type: source.channel,
        date_published: source.published.clone(),
        dependencies: Vec::new(),
        files: vec![File {
            url: String::new(),
            filename: format!("{}{suffix}", file.name),
            primary: true,
            hashes: Hashes {
                sha512: source.sha512.clone(),
            },
        }],
    }
}

struct Jar {
    name: String,
    bytes: Vec<u8>,
    sha512: String,
    info: ModInfo,
}

fn read_jar(path: &Path) -> Result<Jar> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_jar = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("jar"));
    if !is_jar || !path.is_file() {
        return Err(AppError::NotAMod(name.into_owned()));
    }
    let bytes = fs::read(path).map_err(|error| AppError::file(path, error))?;
    let info = ModInfo::read(&bytes).map_err(|error| {
        tracing::warn!("{}: {error}", path.display());
        AppError::NotAMod(name.clone().into_owned())
    })?;
    // Fabric pomija pliki z rozszerzeniem zapisanym wielkimi literami.
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    Ok(Jar {
        name: format!("{stem}.jar"),
        sha512: sha512_of(&bytes),
        bytes,
        info,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric_mod::tests::jar;
    use crate::{profiles, versions};

    struct Setup {
        dir: tempfile::TempDir,
        mods: Mods,
    }

    const GAME: &str = "26.2";

    impl Setup {
        /// Wersja 26.2 z jednym modem podstawowym, który udaje Sodium.
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::at(dir.path().join("dane")).unwrap();
            let record = r#"{"format":1,"complete":true,"loader":"0.20.1","size":1,
                "java":{"major":25,"folder":"java/x"},"missingMods":[],"mods":[
                {"projectId":"AANobbMI","slug":"sodium","title":"Sodium","versionId":"v","version":"0.9.5",
                 "file":"sodium.jar","sha512":"","size":1}]}"#;
            let version = paths.version(GAME);
            save(&version.join("install.json"), record.as_bytes()).unwrap();
            let sodium = jar(r#"{"id":"sodium","version":"0.9.5"}"#, &[]);
            save(&version.join("mods/sodium.jar"), &sodium).unwrap();
            Self {
                dir,
                mods: Mods::new(paths, Http::offline()),
            }
        }

        fn write(&self, name: &str, json: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            save(&path, &jar(json, &[])).unwrap();
            path
        }

        fn files(&self) -> Vec<String> {
            let folder = fs::read_dir(self.mods.paths.game(GAME).join("mods")).unwrap();
            let mut names: Vec<String> = folder
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    fn issues(entry: &Entry) -> String {
        serde_json::to_string(&entry.issues).unwrap()
    }

    #[tokio::test]
    async fn dropped_files_are_added_and_replaced() {
        let setup = Setup::new();
        let old = setup.write(
            "mapa-1.jar",
            r#"{"id":"mapa","name":"Mapa","version":"1+x"}"#,
        );
        let list = setup.mods.add_files(GAME, vec![old]).await.unwrap();
        assert_eq!(
            (&*list.mods[0].title, &*list.mods[0].version),
            ("Mapa", "1")
        );

        let new = setup.write("Mapa 2.JAR", r#"{"id":"mapa","version":"2"}"#);
        let list = setup.mods.add_files(GAME, vec![new]).await.unwrap();
        assert_eq!(
            (&*list.mods[0].title, &*list.mods[0].version),
            ("mapa", "2")
        );
        assert_eq!(setup.files(), ["Mapa 2.jar"]);

        // Jeden zły plik nie zostawia zmian po pozostałych.
        let good = setup.write("dobry.jar", r#"{"id":"dobry","version":"1"}"#);
        let bad = setup.dir.path().join("forge.jar");
        fs::write(&bad, b"nie zip").unwrap();
        let result = setup.mods.add_files(GAME, vec![good, bad]).await;
        assert!(matches!(result, Err(AppError::NotAMod(name)) if name == "forge.jar"));
        assert_eq!(setup.files(), ["Mapa 2.jar"]);
    }

    #[tokio::test]
    async fn turning_off_shows_what_stops_working() {
        let setup = Setup::new();
        let json = r#"{"id":"iris","name":"Iris","version":"1","depends":{"sodium":">=0.9"}}"#;
        let iris = setup.write("iris.jar", json);
        let list = setup.mods.add_files(GAME, vec![iris]).await.unwrap();
        assert_eq!(issues(&list.mods[0]), "[]");

        let list = setup.mods.enable_base(GAME, "AANobbMI", false).await;
        let list = list.unwrap();
        assert!(!list.base[0].enabled);
        let missing = r#"[{"kind":"missing","other":"Sodium"}]"#;
        assert_eq!(issues(&list.mods[0]), missing);

        let list = setup.mods.enable(GAME, "iris.jar", false).await.unwrap();
        assert_eq!(
            (list.mods[0].enabled, &*issues(&list.mods[0])),
            (false, "[]")
        );
        assert_eq!(setup.files(), ["iris.jar.disabled"]);
        let list = setup.mods.enable(GAME, "iris.jar", true).await.unwrap();
        assert!(list.mods[0].enabled);
        assert_eq!(setup.files(), ["iris.jar"]);

        let list = setup.mods.remove(GAME, "iris.jar").await.unwrap();
        assert!(list.mods.is_empty() && setup.files().is_empty());
        assert!(setup.mods.remove(GAME, "../profile.json").await.is_err());
    }

    #[tokio::test]
    async fn wrong_files_are_shown_with_a_reason() {
        let setup = Setup::new();
        let folder = setup.mods.paths.game(GAME).join("mods");
        save(&folder.join("forge.jar"), b"nie zip").unwrap();
        save(&folder.join("notatki.txt"), b"x").unwrap();
        let old = jar(
            r#"{"id":"stary","version":"1","depends":{"minecraft":"1.20"}}"#,
            &[],
        );
        save(&folder.join("stary.jar"), &old).unwrap();
        let list = setup.mods.list(GAME).await.unwrap();
        let shown: Vec<_> = list.mods.iter().map(|m| (&*m.title, issues(m))).collect();
        let not_a_mod = r#"[{"kind":"notAMod","other":""}]"#.to_owned();
        let game = r#"[{"kind":"game","other":"minecraft"}]"#.to_owned();
        assert_eq!(shown, [("forge.jar", not_a_mod), ("stary", game)]);
    }

    #[tokio::test]
    async fn changes_wait_until_the_game_ends() {
        let setup = Setup::new();
        let game = GameLock::acquire(&setup.mods.paths).unwrap();
        let result = setup.mods.enable_base(GAME, "AANobbMI", false).await;
        assert!(matches!(result, Err(AppError::GameRunning)));
        drop(game);
        // Własne operacje launchera dzielą blokadę, ale gra nie może wtedy ruszyć.
        let turn = setup.mods.turn().await.unwrap();
        assert!(GameLock::hold(&setup.mods.paths).is_ok());
        assert!(GameLock::acquire(&setup.mods.paths).is_err());
        drop(turn);
        assert!(GameLock::acquire(&setup.mods.paths).is_ok());
    }

    /// Prawdziwy Modrinth i pobrane wersje z folderu `WHISPY_DATA`. Uruchamiane osobno.
    #[tokio::test]
    #[ignore = "pobiera pliki z internetu"]
    async fn real_mods_are_added_and_updated() {
        const IRIS: &str = "YL57xq9U";
        const MOD_MENU: &str = "mOgUt4GM";
        const TEXT_API: &str = "eXts2L7r";
        let root = PathBuf::from(std::env::var_os("WHISPY_DATA").unwrap());
        let paths = Paths::at(root).unwrap();
        let mods = Mods::new(paths.clone(), Http::new());
        for version in versions::SUPPORTED {
            let profile = profiles::create(&paths, "Próba z Modrinth", version).unwrap();
            let id = profile.id.as_str();
            for project in [IRIS, MOD_MENU] {
                let started = std::time::Instant::now();
                mods.add(id, project).await.unwrap();
                println!("{version}: {project} po {:?}", started.elapsed());
            }
            let list = mods.list(id).await.unwrap();
            for item in &list.mods {
                println!("  {} {} {:?}", item.title, item.version, item.issues);
            }
            let has = |project: &str| {
                let project = Some(project.to_owned());
                list.mods.iter().any(|item| item.project_id == project)
            };
            assert!(has(IRIS) && has(MOD_MENU) && has(TEXT_API));
            assert!(list.mods.iter().all(|item| item.issues.is_empty()));
            assert_eq!(mods.updates(id).await.unwrap(), Vec::<String>::new());

            // Starsze wydanie, dodane jako zwykły plik, zostaje rozpoznane i zaktualizowane.
            let menu = |list: &ModList| {
                let item = list.mods.iter().find(|m| m.title == "Mod Menu").unwrap();
                (item.file.clone(), item.version.clone())
            };
            let newest = menu(&list);
            let versions = modrinth::versions(&mods.http, MOD_MENU, version)
                .await
                .unwrap();
            let Some(older) = versions.get(1) else {
                continue;
            };
            let file = older.file().unwrap();
            let bytes = mods.http.bytes(&file.url).await.unwrap();
            mods.remove(id, &newest.0).await.unwrap();
            let folder = paths.game(id).join("mods");
            save(&folder.join("menu.jar"), &bytes).unwrap();
            let updates = mods.updates(id).await.unwrap();
            println!("  starsze: {} {:?}", file.filename, updates);
            assert_eq!(updates, ["menu.jar"]);
            let list = mods.update(id, &updates).await.unwrap();
            assert_eq!(menu(&list), newest);
            assert!(!folder.join("menu.jar").exists());
            profiles::remove(&paths, id).unwrap();
        }
    }

    #[tokio::test]
    async fn changes_keep_the_new_profile_name() {
        let setup = Setup::new();
        let state = setup.mods.read(GAME).await.unwrap();
        profiles::rename(&setup.mods.paths, GAME, "Nowa nazwa").unwrap();
        setup.mods.finish(state).await.unwrap();
        let data = Data::load(&setup.mods.paths, GAME).unwrap();
        assert_eq!(data.name, "Nowa nazwa");
    }

    #[tokio::test]
    async fn different_mods_can_share_a_file_name() {
        let setup = Setup::new();
        let first = setup.write("a/mod.jar", r#"{"id":"a","version":"1"}"#);
        let second = setup.write("b/mod.jar", r#"{"id":"b","version":"1"}"#);
        let newer = setup.write("c/mod.jar", r#"{"id":"b","version":"2"}"#);
        setup.mods.add_files(GAME, vec![first]).await.unwrap();
        setup.mods.enable(GAME, "mod.jar", false).await.unwrap();
        // Dwa wydania jednego moda naraz: zostaje ostatnie.
        let list = setup.mods.add_files(GAME, vec![second, newer]).await;
        let list = list.unwrap();
        let shown: Vec<_> = list.mods.iter().map(|m| (&*m.title, &*m.version)).collect();
        assert_eq!(shown, [("a", "1"), ("b", "2")]);
        assert_eq!(setup.files(), ["mod (2).jar", "mod.jar.disabled"]);
    }

    #[tokio::test]
    async fn the_same_problem_is_shown_once() {
        let setup = Setup::new();
        let folder = setup.mods.paths.game(GAME).join("mods");
        for version in ["1", "2"] {
            let json = format!(r#"{{"id":"a","version":"{version}","depends":{{"b":"*"}}}}"#);
            save(&folder.join(format!("a{version}.jar")), &jar(&json, &[])).unwrap();
        }
        let list = setup.mods.list(GAME).await.unwrap();
        assert_eq!(issues(&list.mods[0]), r#"[{"kind":"missing","other":"b"}]"#);
    }

    #[tokio::test]
    async fn disabled_mods_are_not_updated() {
        let setup = Setup::new();
        let file = setup.write("a.jar", r#"{"id":"a","version":"1"}"#);
        setup.mods.add_files(GAME, vec![file]).await.unwrap();
        setup.mods.enable(GAME, "a.jar", false).await.unwrap();
        // Bez internetu każda próba aktualizacji skończyłaby się błędem.
        let list = setup.mods.update(GAME, &["a.jar".into()]).await.unwrap();
        assert!(!list.mods[0].enabled);
    }
}
