//! Instalowanie, naprawa i usuwanie wersji gry razem z Javą, Fabric i modami podstawowymi.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::try_join_all;
use serde::{Deserialize, Serialize};
use tokio::try_join;
use tokio_util::sync::CancellationToken;

use crate::base_mods::{self, BaseMod};
use crate::disk::{blocking, folder_size, read_json, remove_folder};
use crate::download::{self, Counter, Job, Phase, Progress, part_of, report, until_cancelled};
use crate::error::{AppError, Result};
use crate::fabric;
use crate::fabric_mod::Platform;
use crate::game::GameLock;
use crate::launch::{self, Installed, Launch};
use crate::memory::{Assigned, Memory};
use crate::mojang::{
    self, AssetIndex, Download, JavaFile, JavaList, JavaManifest, Manifest, Version,
};
use crate::net::{Http, parse, save};
use crate::paths::{Paths, safe_join};
use crate::profiles::Data;
use crate::settings::Settings;
use crate::versions;

const FORMAT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    None,
    /// Pobieranie zostało przerwane.
    Partial,
    Ready,
}

/// Stan jednej wersji gry dla interfejsu.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameVersion {
    id: String,
    status: Status,
    /// Wszystkie pliki wersji, także te wspólne z innymi wersjami.
    size: u64,
    loader: String,
    java: u32,
    mods: Vec<BaseMod>,
    /// Mody podstawowe, które nie mają wydania dla tej wersji gry.
    missing_mods: Vec<String>,
}

/// Zawartość `install.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Record {
    format: u32,
    complete: bool,
    loader: String,
    java: Java,
    size: u64,
    mods: Vec<BaseMod>,
    missing_mods: Vec<String>,
    /// Lista modów podstawowych, z której wybrano `mods`. Wersja 0.1.0 jej nie zapisywała.
    #[serde(default)]
    base: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Java {
    major: u32,
    /// Ścieżka względem folderu danych.
    folder: String,
}

/// Wszystko, co wiadomo o wersji po odczytaniu list z serwerów.
struct Plan {
    jobs: Vec<Job>,
    /// Pliki w folderach wspólnych dla wszystkich wersji.
    shared: Vec<String>,
    /// Małe pliki JSON. Zapisywane na końcu, żeby przerwana naprawa nie zmieniła działającej gry.
    metadata: Vec<(PathBuf, Vec<u8>)>,
    links: Vec<(PathBuf, String)>,
    loader: String,
    java: Java,
}

/// To, na czym opierają się mody użytkownika.
pub struct Base {
    pub platform: Platform,
    /// Mody podstawowe i ich pliki.
    pub mods: Vec<(BaseMod, PathBuf)>,
}

/// `None`, gdy wersja gry nie jest w całości pobrana.
pub fn base(paths: &Paths, id: &str) -> Option<Base> {
    let record = record(paths, id).filter(|record| record.complete)?;
    let folder = paths.version(id).join("mods");
    let mods = record.mods.into_iter();
    Some(Base {
        platform: Platform::new(id, &record.loader, record.java.major),
        mods: mods
            .filter_map(|item| {
                let path = safe_join(&folder, &item.file).ok()?;
                Some((item, path))
            })
            .collect(),
    })
}

fn record(paths: &Paths, id: &str) -> Option<Record> {
    read_json(&record_path(paths, id)).filter(|record: &Record| record.format == FORMAT)
}

fn record_path(paths: &Paths, id: &str) -> PathBuf {
    paths.version(id).join("install.json")
}

pub struct Installer {
    paths: Paths,
    http: Http,
    running: Mutex<Option<CancellationToken>>,
}

/// Dopóki istnieje, nie można zacząć drugiej operacji.
struct Running<'a> {
    installer: &'a Installer,
    cancel: CancellationToken,
    _lock: Arc<GameLock>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        *self.installer.running() = None;
    }
}

impl Installer {
    pub fn new(paths: Paths, http: Http) -> Self {
        Self {
            paths,
            http,
            running: Mutex::new(None),
        }
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Option<CancellationToken>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `lock` zajmuje blokadę gry: na wyłączność albo wspólnie z działającymi grami.
    fn begin(
        &self,
        id: &str,
        lock: impl FnOnce(&Paths) -> Result<Arc<GameLock>>,
    ) -> Result<Running<'_>> {
        if !versions::is_supported(id) {
            return Err(AppError::Unexpected(format!("nieobsługiwana wersja {id}")));
        }
        let mut running = self.running();
        if running.is_some() {
            return Err(AppError::Busy);
        }
        let lock = lock(&self.paths)?;
        let cancel = running.insert(CancellationToken::new()).clone();
        Ok(Running {
            installer: self,
            cancel,
            _lock: lock,
        })
    }

    pub fn cancel(&self) {
        if let Some(cancel) = &*self.running() {
            cancel.cancel();
        }
    }

    pub fn list(&self) -> Vec<GameVersion> {
        versions::SUPPORTED.map(|id| self.state(id)).into()
    }

    fn state(&self, id: &str) -> GameVersion {
        let record = self.record(id);
        GameVersion {
            id: id.to_owned(),
            status: match &record {
                None => Status::None,
                Some(record) if record.complete => Status::Ready,
                Some(_) => Status::Partial,
            },
            size: record.as_ref().map_or(0, |record| record.size),
            loader: record
                .as_ref()
                .map_or_else(String::new, |record| record.loader.clone()),
            java: record.as_ref().map_or(0, |record| record.java.major),
            mods: record
                .as_ref()
                .map_or_else(Vec::new, |record| record.mods.clone()),
            missing_mods: record.map_or_else(Vec::new, |record| record.missing_mods),
        }
    }

    fn record(&self, id: &str) -> Option<Record> {
        record(&self.paths, id)
    }

    fn record_path(&self, id: &str) -> PathBuf {
        record_path(&self.paths, id)
    }

    /// Lista plików wspólnych jest duża, więc leży osobno i czytana jest tylko przy sprzątaniu.
    fn shared_path(&self, id: &str) -> PathBuf {
        self.paths.version(id).join("files.json")
    }

    fn shared(&self, id: &str) -> Vec<String> {
        read_json(&self.shared_path(id)).unwrap_or_default()
    }

    /// Lista trwającego albo przerwanego pobierania. Do gry wystarczy ta z ostatniego udanego.
    fn unfinished_path(&self, id: &str) -> PathBuf {
        self.paths.version(id).join("unfinished.json")
    }

    /// Wszystkie pliki wspólne, które mogły powstać dla tej wersji.
    fn known(&self, id: &str) -> Vec<String> {
        let mut known = self.shared(id);
        known.extend(read_json::<Vec<String>>(&self.unfinished_path(id)).unwrap_or_default());
        known.sort_unstable();
        known.dedup();
        known
    }

    /// Pobiera brakujące i uszkodzone pliki. Dla gotowej wersji to naprawa i aktualizacja.
    pub async fn install(&self, id: &str, send: &(dyn Fn(Progress) + Sync)) -> Result<()> {
        let running = self.begin(id, GameLock::hold)?;
        let cancel = &running.cancel;
        let started = std::time::Instant::now();
        let folder = self.paths.version(id);
        let before = self.record(id);

        let prepare = async {
            let plan = self.plan(id).await?;
            // Od teraz przerwane pobieranie da się dokończyć albo usunąć.
            let mut unfinished = self.known(id);
            unfinished.extend(plan.shared.iter().cloned());
            save(&self.unfinished_path(id), &serde_json::to_vec(&unfinished)?)?;
            let mut record = Record {
                format: FORMAT,
                complete: false,
                loader: plan.loader.clone(),
                java: plan.java.clone(),
                size: 0,
                mods: Vec::new(),
                missing_mods: Vec::new(),
                base: base_mods::list(),
            };
            if before.as_ref().is_none_or(|before| !before.complete) {
                save(&self.record_path(id), &serde_json::to_vec_pretty(&record)?)?;
            }
            let platform = Platform::new(id, &record.loader, record.java.major);
            let mods = folder.join("mods");
            let selection = base_mods::install(&self.http, &mods, id, &platform).await?;
            record.mods = selection.mods;
            record.missing_mods = selection.missing;
            Ok((plan, record))
        };
        let nothing = Counter::default();
        let prepare = until_cancelled(cancel, prepare);
        let (plan, mut record) = report(Phase::Preparing, &nothing, send, prepare).await?;

        let checked = Arc::new(Counter::default());
        let check = download::missing(plan.jobs, &checked, cancel);
        let missing = report(Phase::Checking, &checked, send, check).await?;
        let count = missing.len();

        let fetched = Counter::default();
        let fetch = download::fetch(&self.http, missing, &fetched, cancel);
        report(Phase::Downloading, &fetched, send, fetch).await?;

        let paths = self.paths.clone();
        let others = self.others(id);
        let known = self.known(id);
        let (record_path, shared_path) = (self.record_path(id), self.shared_path(id));
        let unfinished_path = self.unfinished_path(id);
        blocking(move || {
            for (path, bytes) in &plan.metadata {
                save(path, bytes)?;
            }
            for (path, target) in &plan.links {
                link(path, target)?;
            }
            let java = paths.inside(&record.java.folder)?;
            record.size =
                files_size(&paths, &plan.shared) + folder_size(&folder) + folder_size(&java);
            record.complete = true;
            save(&shared_path, &serde_json::to_vec(&plan.shared)?)?;
            save(&record_path, &serde_json::to_vec_pretty(&record)?)?;

            // Zostały pliki po starszym Fabric, Javie i modach.
            let mut keep = others;
            keep.files.extend(plan.shared.iter().cloned());
            keep.java.insert(record.java.folder.clone());
            sweep(&paths, &known, &keep.files);
            sweep_java(&paths, &keep.java);
            remove_old_mods(&folder.join("mods"), &record.mods);
            fs::remove_file(&unfinished_path)
                .map_err(|error| AppError::file(&unfinished_path, error))
        })
        .await?;
        tracing::info!(
            "wersja {id} gotowa po {:.1} s, pobrano plików: {count}",
            started.elapsed().as_secs_f32()
        );
        Ok(())
    }

    /// Przygotowuje start profilu.
    pub async fn launch(&self, id: &str, settings: Settings, memory: Memory) -> Result<Launch> {
        let profile = Data::load(&self.paths, id)?;
        let shared = |paths: &Paths| GameLock::share(paths).map(Arc::new);
        let _running = self.begin(&profile.version, shared)?;
        let installed = self.installed(&profile)?;
        let (paths, id) = (self.paths.clone(), id.to_owned());
        blocking(move || {
            let assign = |mods| {
                let assigned = memory.assign(settings.memory_gb, mods);
                (assigned.gb, memory.is_roomy(&assigned))
            };
            launch::prepare(&paths, &id, &installed, assign, &settings)
        })
        .await
    }

    /// Ile pamięci dostałaby teraz gra i czy to nie za dużo dla komputera.
    pub fn memory_for(&self, id: &str, chosen: Option<u32>, memory: Memory) -> Result<Assigned> {
        let installed = self.installed(&Data::load(&self.paths, id)?)?;
        Ok(memory.assign(chosen, launch::mod_count(&self.paths, id, &installed)))
    }

    /// Sprawdza też, czy nic nie zniknęło z dysku. Sumy kontrolne liczy dopiero naprawa.
    fn installed(&self, profile: &Data) -> Result<Installed> {
        let id = profile.version.as_str();
        let missing = |path: &Path| AppError::MissingFiles(path.display().to_string());
        let folder = self.paths.version(id);
        let record = self
            .record(id)
            // Nowszy launcher może mieć więcej modów. Interfejs dociągnie je, tak jak każdy brak.
            .filter(|record| record.complete && record.base == base_mods::list())
            .ok_or_else(|| missing(&self.record_path(id)))?;
        let version_path = folder.join(format!("{id}.json"));
        let fabric_path = folder.join("fabric.json");
        let installed = Installed {
            id: id.to_owned(),
            java: self.paths.inside(&record.java.folder)?,
            java_major: record.java.major,
            version: read_json(&version_path).ok_or_else(|| missing(&version_path))?,
            fabric: read_json(&fabric_path).ok_or_else(|| missing(&fabric_path))?,
            mods: record
                .mods
                .iter()
                .filter(|item| !profile.disabled_base.contains(&item.project_id))
                .map(|item| safe_join(&folder.join("mods"), &item.file))
                .collect::<Result<_>>()?,
        };
        let shared = self.shared(id);
        let shared = shared.iter().map(|file| self.paths.inside(file));
        let needed = [
            self.shared_path(id),
            folder.join(format!("{id}.jar")),
            installed.java.join("release"),
        ];
        for path in needed
            .into_iter()
            .chain(installed.mods.clone())
            .map(Ok)
            .chain(shared)
        {
            let path = path?;
            if !path.is_file() {
                return Err(missing(&path));
            }
        }
        Ok(installed)
    }

    /// Ile miejsca zwolni usunięcie, bez plików potrzebnych innym wersjom.
    pub async fn removal_size(&self, id: &str) -> Result<u64> {
        let removal = self.removal(id)?;
        blocking(move || Ok(removal.size())).await
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        let _running = self.begin(id, GameLock::hold)?;
        let removal = self.removal(id)?;
        blocking(move || removal.run()).await?;
        tracing::info!("usunięto wersję {id}");
        Ok(())
    }

    fn removal(&self, id: &str) -> Result<Removal> {
        if !versions::is_supported(id) {
            return Err(AppError::Unexpected(format!("nieobsługiwana wersja {id}")));
        }
        let others = self.others(id);
        let java = self
            .record(id)
            .map(|record| record.java.folder)
            .filter(|folder| !others.java.contains(folder));
        Ok(Removal {
            natives: self.paths.natives(id),
            paths: self.paths.clone(),
            files: self.known(id),
            keep: others.files,
            java: java.map(|folder| self.paths.inside(&folder)).transpose()?,
            keep_java: others.java,
            folder: self.paths.version(id),
        })
    }

    /// Co jest potrzebne pozostałym wersjom.
    fn others(&self, id: &str) -> Used {
        let mut used = Used::default();
        for other in versions::SUPPORTED.into_iter().filter(|other| *other != id) {
            used.files.extend(self.known(other));
            used.java
                .extend(self.record(other).map(|record| record.java.folder));
        }
        used
    }

    async fn plan(&self, id: &str) -> Result<Plan> {
        let http = &self.http;
        let manifest = http.json::<Manifest>(mojang::MANIFEST);
        let (manifest, java_list, loader) = try_join!(
            manifest,
            http.json::<JavaList>(mojang::JAVA_LIST),
            fabric::latest_stable(http)
        )?;
        let entry = manifest
            .versions
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| AppError::Unexpected(format!("Mojang nie ma wersji {id}")))?;
        let folder = self.paths.version(id);
        let version_path = folder.join(format!("{id}.json"));
        let profile_url = fabric::profile_url(id, &loader);
        let (version_json, fabric_json) = try_join!(
            http.cached(&version_path, &entry.url, &entry.sha1),
            http.bytes(&profile_url)
        )?;
        let version: Version = parse(&version_json, &entry.url)?;
        let profile: fabric::Profile = parse(&fabric_json, &profile_url)?;

        let component = &version.java_version.component;
        let release = java_list
            .get(mojang::JAVA_PLATFORM)
            .and_then(|components| components.get(component)?.first())
            .ok_or_else(|| AppError::Unexpected(format!("brak Javy {component}")))?;
        let java = Java {
            major: version.java_version.major_version,
            folder: format!("java/{component}-{}", release.version.name),
        };
        let index = &version.asset_index;
        let index_path = format!("assets/indexes/{}.json", index.id);
        let index_file = self.paths.inside(&index_path)?;
        let (assets_json, java_json, sums) = try_join!(
            http.cached(&index_file, &index.file.url, &index.file.sha1),
            http.bytes(&release.manifest.url),
            try_join_all(
                profile
                    .libraries
                    .iter()
                    .map(|library| fabric::sha1(http, library))
            )
        )?;
        let assets: AssetIndex = parse(&assets_json, &index.file.url)?;
        let java_files: JavaManifest = parse(&java_json, &release.manifest.url)?;

        let mut files = Files::new(&self.paths);
        files.shared.push(index_path);
        files.own(&folder.join(format!("{id}.jar")), &version.downloads.client);
        for artifact in version
            .libraries
            .iter()
            .filter(|library| library.is_needed())
            .filter_map(|library| library.downloads.artifact.as_ref())
        {
            files.shared(format!("libraries/{}", artifact.path), &artifact.file)?;
        }
        for (library, sha1) in profile.libraries.iter().zip(sums) {
            let path = format!("libraries/{}", library.path()?);
            files.add_shared(path, library.url()?, sha1, library.size)?;
        }
        for asset in assets.objects.values() {
            files.add_shared(
                asset.path(),
                asset.url(),
                asset.hash.clone(),
                Some(asset.size),
            )?;
        }
        if let Some(log) = version.logging.as_ref().and_then(|log| log.client.as_ref()) {
            files.shared(
                format!("assets/log_configs/{}", log.file.id),
                &log.file.file,
            )?;
        }
        let links = files.java(&self.paths.inside(&java.folder)?, java_files.files)?;

        Ok(Plan {
            jobs: files.jobs,
            shared: files.shared,
            metadata: vec![
                (version_path, version_json),
                (folder.join("fabric.json"), fabric_json),
                (index_file, assets_json),
            ],
            links,
            loader,
            java,
        })
    }
}

/// Zbiera pliki do pobrania. Ten sam plik wymieniony dwa razy trafia na listę raz.
struct Files<'a> {
    paths: &'a Paths,
    seen: HashSet<String>,
    shared: Vec<String>,
    jobs: Vec<Job>,
}

impl<'a> Files<'a> {
    fn new(paths: &'a Paths) -> Self {
        Self {
            paths,
            seen: HashSet::new(),
            shared: Vec::new(),
            jobs: Vec::new(),
        }
    }

    fn own(&mut self, path: &Path, file: &Download) {
        self.jobs.push(Job {
            url: file.url.clone(),
            path: path.to_owned(),
            sha1: file.sha1.clone(),
            size: Some(file.size),
            executable: false,
        });
    }

    fn shared(&mut self, path: String, file: &Download) -> Result<()> {
        self.add_shared(path, file.url.clone(), file.sha1.clone(), Some(file.size))
    }

    fn add_shared(
        &mut self,
        path: String,
        url: String,
        sha1: String,
        size: Option<u64>,
    ) -> Result<()> {
        if self.seen.insert(path.clone()) {
            self.jobs.push(Job {
                url,
                path: self.paths.inside(&path)?,
                sha1,
                size,
                executable: false,
            });
            self.shared.push(path);
        }
        Ok(())
    }

    /// Dodaje pliki Javy i zwraca dowiązania, które trzeba utworzyć po ich pobraniu.
    fn java(
        &mut self,
        folder: &Path,
        files: HashMap<String, JavaFile>,
    ) -> Result<Vec<(PathBuf, String)>> {
        let mut links = Vec::new();
        for (name, file) in files {
            let path = safe_join(folder, &name)?;
            match file {
                JavaFile::Directory => {}
                JavaFile::File {
                    downloads,
                    executable,
                } => {
                    self.own(&path, &downloads.raw);
                    if let Some(job) = self.jobs.last_mut() {
                        job.executable = executable;
                    }
                }
                JavaFile::Link { target } if stays_inside(&name, &target) => {
                    links.push((path, target));
                }
                JavaFile::Link { target } => {
                    return Err(AppError::Unexpected(format!(
                        "dowiązanie {name} do {target}"
                    )));
                }
            }
        }
        Ok(links)
    }
}

/// Czy dowiązanie `name` wskazuje na coś w tym samym folderze Javy.
fn stays_inside(name: &str, target: &str) -> bool {
    let mut depth = name.split('/').count() - 1;
    target.split('/').all(|part| match part {
        "" => false,
        "." => true,
        ".." if depth == 0 => false,
        ".." => {
            depth -= 1;
            true
        }
        _ => {
            depth += 1;
            true
        }
    })
}

#[cfg(unix)]
fn link(path: &Path, target: &str) -> Result<()> {
    if fs::read_link(path).is_ok_and(|current| current == Path::new(target)) {
        return Ok(());
    }
    let create = || {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        if fs::symlink_metadata(path).is_ok() {
            fs::remove_file(path)?;
        }
        std::os::unix::fs::symlink(target, path)
    };
    create().map_err(|e| AppError::file(path, e))
}

/// Java dla Windows nie zawiera dowiązań, a ich tworzenie wymagałoby tam uprawnień.
#[cfg(not(unix))]
fn link(_path: &Path, _target: &str) -> Result<()> {
    Ok(())
}

#[derive(Default)]
struct Used {
    files: HashSet<String>,
    java: HashSet<String>,
}

struct Removal {
    paths: Paths,
    files: Vec<String>,
    keep: HashSet<String>,
    java: Option<PathBuf>,
    keep_java: HashSet<String>,
    natives: PathBuf,
    folder: PathBuf,
}

impl Removal {
    fn size(&self) -> u64 {
        let files = self.files.iter().filter(|file| !self.keep.contains(*file));
        files_size(&self.paths, files)
            + folder_size(&self.folder)
            + self.java.as_deref().map_or(0, folder_size)
    }

    /// Folder wersji znika na końcu, bo jest w nim lista plików. Przerwane usuwanie da się powtórzyć.
    fn run(&self) -> Result<()> {
        sweep(&self.paths, &self.files, &self.keep);
        if let Some(java) = &self.java {
            remove_folder(java)?;
        }
        sweep_java(&self.paths, &self.keep_java);
        // Na Windowsie mogą leżeć poza folderem wersji.
        remove_folder(&self.natives)?;
        remove_folder(&self.folder)
    }
}

/// Kasuje Javy, z których nie korzysta żadna wersja, także po przerwanej naprawie. Plik, który
/// trzyma inny program, zniknie następnym razem.
fn sweep_java(paths: &Paths, keep: &HashSet<String>) {
    for entry in fs::read_dir(paths.java()).into_iter().flatten().flatten() {
        let name = format!("java/{}", entry.file_name().to_string_lossy());
        if !keep.contains(&name)
            && let Err(error) = remove_folder(&entry.path())
        {
            tracing::warn!("{error}");
        }
    }
}

/// Kasuje pliki, których nie ma w `keep`, razem z niedokończonymi i pustymi folderami po nich.
fn sweep(paths: &Paths, files: &[String], keep: &HashSet<String>) {
    for file in files.iter().filter(|file| !keep.contains(*file)) {
        let Ok(path) = paths.inside(file) else {
            continue;
        };
        for path in [part_of(&path), path.clone()] {
            if let Err(error) = fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!("nie usunięto {}: {error}", path.display());
            }
        }
        // Pełnego folderu system nie usunie, więc pętla sama się zatrzyma.
        let levels = file.split('/').count() - 1;
        for folder in path.ancestors().skip(1).take(levels) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
}

fn remove_old_mods(folder: &Path, current: &[BaseMod]) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if !current.iter().any(|item| name == item.file.as_str())
            && let Err(error) = fs::remove_file(entry.path())
        {
            tracing::warn!("nie usunięto {}: {error}", entry.path().display());
        }
    }
}

fn files_size<'a>(paths: &Paths, files: impl IntoIterator<Item = &'a String>) -> u64 {
    files
        .into_iter()
        .filter_map(|file| fs::metadata(paths.inside(file).ok()?).ok())
        .map(|metadata| metadata.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        dir: tempfile::TempDir,
        installer: Installer,
    }

    impl Setup {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::at(dir.path().to_owned()).unwrap();
            Self {
                dir,
                installer: Installer::new(paths, Http::new()),
            }
        }

        fn write(&self, file: &str, size: usize) {
            save(&self.dir.path().join(file), &vec![b'x'; size]).unwrap();
        }

        fn exists(&self, file: &str) -> bool {
            self.dir.path().join(file).exists()
        }

        /// Zapisuje wersję tak, jakby została pobrana.
        fn version(&self, id: &str, java: &str, shared: &[&str], complete: bool) {
            let record = Record {
                format: FORMAT,
                complete,
                loader: "0.20.1".into(),
                java: Java {
                    major: 21,
                    folder: java.into(),
                },
                size: 7,
                mods: Vec::new(),
                missing_mods: Vec::new(),
                base: base_mods::list(),
            };
            let installer = &self.installer;
            save(
                &installer.record_path(id),
                &serde_json::to_vec(&record).unwrap(),
            )
            .unwrap();
            save(
                &installer.shared_path(id),
                &serde_json::to_vec(shared).unwrap(),
            )
            .unwrap();
            shared.iter().for_each(|file| self.write(file, 100));
            self.write(&format!("{java}/bin/java"), 1000);
        }
    }

    #[tokio::test]
    async fn removing_keeps_files_of_other_versions() {
        let setup = Setup::new();
        let common = "libraries/a/b/1/b-1.jar";
        let old = "libraries/a/b/0/b-0.jar";
        setup.version("26.2", "java/25", &[common, "assets/objects/aa/aabb"], true);
        setup.version("1.21.4", "java/21", &[common, old], true);
        setup.write("libraries/a/b/0/b-0.jar.part", 5);
        let folder = folder_size(&setup.dir.path().join("versions/1.21.4"));

        let size = setup.installer.removal_size("1.21.4").await.unwrap();
        assert_eq!(size, 100 + 1000 + folder);
        setup.installer.remove("1.21.4").await.unwrap();
        assert_eq!(setup.installer.state("1.21.4").status, Status::None);
        assert!(setup.exists(common) && setup.exists("java/25/bin/java"));
        assert!(!setup.exists("libraries/a/b/0") && !setup.exists("java/21"));
        assert!(!setup.exists("versions/1.21.4"));

        setup.installer.remove("26.2").await.unwrap();
        assert!(!setup.exists("libraries") && !setup.exists("assets"));
        assert!(setup.exists("logs"));
    }

    #[tokio::test]
    async fn versions_can_share_one_java() {
        let setup = Setup::new();
        setup.version("1.21.11", "java/21", &[], true);
        setup.version("1.21.4", "java/21", &[], false);
        setup.installer.remove("1.21.4").await.unwrap();
        assert!(setup.exists("java/21/bin/java"));
    }

    #[test]
    fn list_shows_every_supported_version() {
        let setup = Setup::new();
        setup.version("1.21.11", "java/21", &[], false);
        setup.version("1.21.4", "java/21", &[], true);
        let list = setup.installer.list();
        let statuses: Vec<_> = list.iter().map(|state| state.status).collect();
        assert_eq!(statuses, [Status::None, Status::Partial, Status::Ready]);
        setup.write("versions/1.21.4/install.json", 10);
        assert_eq!(setup.installer.list()[2].status, Status::None);
    }

    #[tokio::test]
    async fn only_one_operation_at_a_time() {
        let setup = Setup::new();
        let running = setup.installer.begin("26.2", GameLock::hold).unwrap();
        let second = setup.installer.remove("1.21.4").await;
        assert!(matches!(second, Err(AppError::Busy)));
        setup.installer.cancel();
        assert!(running.cancel.is_cancelled());
        drop(running);
        setup.installer.remove("1.21.4").await.unwrap();
        assert!(setup.installer.remove("../x").await.is_err());
    }

    #[test]
    fn java_links_stay_in_their_folder() {
        assert!(stays_inside(
            "legal/java.xml/LICENSE",
            "../java.base/LICENSE"
        ));
        assert!(!stays_inside("legal/x", "../../etc/passwd"));
        assert!(!stays_inside("legal/x", "/etc/passwd"));
        assert!(!stays_inside("x", ".."));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_replaced_when_they_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legal/a/LICENSE");
        for target in ["../b/LICENSE", "../b/LICENSE", "../c/LICENSE"] {
            link(&path, target).unwrap();
            assert_eq!(fs::read_link(&path).unwrap(), Path::new(target));
        }
    }
}
