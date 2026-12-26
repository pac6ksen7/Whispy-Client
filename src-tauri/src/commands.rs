use std::path::PathBuf;
use std::time::{Duration, Instant};

use rfd::AsyncFileDialog;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::backup::{
    self, Backups, Choice, Preview, ProfileSize, Restored, Running, Saved, Selection,
};
use crate::disk::blocking;
use crate::download::Progress;
use crate::error::{AppError, Result};
use crate::game::{self, Crash, GameLock};
use crate::graphics::Graphics;
use crate::install::{GameVersion, Installer};
use crate::java;
use crate::memory::{Assigned, Memory};
use crate::modrinth;
use crate::mods::{ModList, Mods};
use crate::net::Http;
use crate::paths::Paths;
use crate::probe::{self, Area};
use crate::profiles::{self, Contents, Profile};
use crate::settings::{AfterLaunch, Settings, SettingsStore};
use crate::window;

pub struct Started(pub Instant);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    first_run: bool,
    settings: Settings,
    game_versions: Vec<GameVersion>,
    app_version: &'static str,
    memory: Memory,
    /// Słaby komputer, na którym interfejs ma działać bez ozdób.
    simple_effects: bool,
    data_folder: PathBuf,
    /// Interfejs ma narysować wzór i wywołać `probe_rendering`.
    needs_probe: bool,
    profiles: Vec<Profile>,
    game_running: bool,
    crash: Option<Crash>,
}

#[tauri::command]
pub fn bootstrap(
    settings: State<'_, SettingsStore>,
    graphics: State<'_, Graphics>,
    installer: State<'_, Installer>,
    paths: State<'_, Paths>,
) -> Bootstrap {
    let traces = [paths.settings(), paths.profiles(), paths.versions()];
    Bootstrap {
        first_run: !traces.iter().any(|path| path.exists()),
        game_running: matches!(GameLock::hold(&paths), Err(AppError::GameRunning)),
        profiles: profiles::list(&paths),
        crash: game::crash(&paths),
        settings: settings.get(),
        game_versions: installer.list(),
        app_version: env!("CARGO_PKG_VERSION"),
        memory: settings.memory(),
        simple_effects: settings.memory().is_weak(),
        data_folder: paths.root().to_owned(),
        needs_probe: graphics.needs_probe(),
    }
}

#[tauri::command(async)]
pub fn update_settings(store: State<'_, SettingsStore>, settings: Settings) -> Result<Settings> {
    store.update(settings)
}

#[tauri::command]
pub fn check_java_args(args: String) -> Result<()> {
    java::split(&args).map(drop)
}

#[tauri::command(async)]
pub fn game_versions(installer: State<'_, Installer>) -> Vec<GameVersion> {
    installer.list()
}

/// Pobiera albo naprawia wersję gry. Postęp idzie kanałem kilka razy na sekundę.
#[tauri::command]
pub async fn install_version(
    installer: State<'_, Installer>,
    version: String,
    progress: Channel<Progress>,
) -> Result<()> {
    let send = |update| {
        if let Err(error) = progress.send(update) {
            tracing::warn!("nie wysłano postępu: {error}");
        }
    };
    installer.install(&version, &send).await
}

#[tauri::command]
pub fn cancel_install(installer: State<'_, Installer>) {
    installer.cancel();
}

#[tauri::command]
pub async fn removal_size(installer: State<'_, Installer>, version: String) -> Result<u64> {
    installer.removal_size(&version).await
}

#[tauri::command]
pub async fn remove_version(installer: State<'_, Installer>, version: String) -> Result<()> {
    installer.remove(&version).await
}

/// Pytanie przed startem: ile pamięci dostanie gra i czy tyle jest wolne.
#[tauri::command(async)]
pub fn memory_for(
    installer: State<'_, Installer>,
    settings: State<'_, SettingsStore>,
    profile: String,
) -> Result<Assigned> {
    installer.memory_for(&profile, settings.get().memory_gb, settings.memory())
}

/// Uruchamia grę i czeka, aż się wczyta. Potem launcher robi to, co wybrano w ustawieniach.
#[tauri::command]
pub async fn play(
    app: AppHandle,
    installer: State<'_, Installer>,
    mods: State<'_, Mods>,
    settings: State<'_, SettingsStore>,
    paths: State<'_, Paths>,
    profile: String,
) -> Result<()> {
    let _settled = mods.settled().await;
    let chosen = settings.get();
    let after = chosen.after_launch;
    let launch = installer
        .launch(&profile, chosen, settings.memory())
        .await?;
    let mut watcher = game::start(&paths, &launch)?;
    let ready = game::until_ready(&paths, &mut watcher).await?;
    // W trybie deweloperskim interfejs serwuje polecenie, które kończy się razem z launcherem.
    if ready && after != AfterLaunch::Keep && !tauri::is_dev() {
        window::quit(&app);
    } else {
        std::thread::spawn(move || watcher.wait());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn profiles(paths: State<'_, Paths>) -> Vec<Profile> {
    profiles::list(&paths)
}

#[tauri::command(async)]
pub fn create_profile(paths: State<'_, Paths>, name: String, version: String) -> Result<Profile> {
    profiles::create(&paths, &name, &version)
}

#[tauri::command(async)]
pub fn rename_profile(paths: State<'_, Paths>, id: String, name: String) -> Result<()> {
    profiles::rename(&paths, &id, &name)
}

#[tauri::command]
pub async fn duplicate_profile(
    paths: State<'_, Paths>,
    mods: State<'_, Mods>,
    id: String,
    name: String,
) -> Result<Profile> {
    let _turn = mods.turn().await?;
    let paths = paths.inner().clone();
    blocking(move || profiles::duplicate(&paths, &id, &name)).await
}

#[tauri::command(async)]
pub fn profile_contents(paths: State<'_, Paths>, id: String) -> Result<Contents> {
    profiles::contents(&paths, &id)
}

#[tauri::command]
pub async fn remove_profile(
    paths: State<'_, Paths>,
    mods: State<'_, Mods>,
    id: String,
) -> Result<()> {
    let _turn = mods.turn().await?;
    let paths = paths.inner().clone();
    blocking(move || profiles::remove(&paths, &id)).await
}

#[tauri::command(async)]
pub fn open_profile_folder(paths: State<'_, Paths>, id: String) -> Result<()> {
    game::open_file(&profiles::folder(&paths, &id)?)
}

#[tauri::command(async)]
pub fn open_data_folder(paths: State<'_, Paths>) -> Result<()> {
    game::open_file(paths.root())
}

#[tauri::command]
pub async fn search_mods(
    http: State<'_, Http>,
    version: String,
    query: modrinth::Query,
) -> Result<modrinth::Page> {
    modrinth::search(&http, &version, query).await
}

#[tauri::command]
pub async fn profile_mods(mods: State<'_, Mods>, profile: String) -> Result<ModList> {
    mods.list(&profile).await
}

#[tauri::command]
pub async fn add_mod(mods: State<'_, Mods>, profile: String, project: String) -> Result<ModList> {
    mods.add(&profile, &project).await
}

/// Pliki przeciągnięte na okno.
#[tauri::command]
pub async fn add_mod_files(
    mods: State<'_, Mods>,
    profile: String,
    files: Vec<PathBuf>,
) -> Result<ModList> {
    mods.add_files(&profile, files).await
}

#[tauri::command]
pub async fn enable_mod(
    mods: State<'_, Mods>,
    profile: String,
    file: String,
    enabled: bool,
) -> Result<ModList> {
    mods.enable(&profile, &file, enabled).await
}

#[tauri::command]
pub async fn enable_base_mod(
    mods: State<'_, Mods>,
    profile: String,
    project: String,
    enabled: bool,
) -> Result<ModList> {
    mods.enable_base(&profile, &project, enabled).await
}

#[tauri::command]
pub async fn remove_mod(mods: State<'_, Mods>, profile: String, file: String) -> Result<ModList> {
    mods.remove(&profile, &file).await
}

/// Nazwy plików, do których jest nowsze wydanie.
#[tauri::command]
pub async fn mod_updates(mods: State<'_, Mods>, profile: String) -> Result<Vec<String>> {
    mods.updates(&profile).await
}

#[tauri::command]
pub async fn update_mods(
    mods: State<'_, Mods>,
    profile: String,
    files: Vec<String>,
) -> Result<ModList> {
    mods.update(&profile, &files).await
}

#[tauri::command]
pub async fn profile_sizes(
    paths: State<'_, Paths>,
    mods: State<'_, Mods>,
) -> Result<Vec<ProfileSize>> {
    let _settled = mods.settled().await;
    let paths = paths.inner().clone();
    blocking(move || backup::sizes(&paths)).await
}

/// Systemowe okno wyboru pliku. `None`, gdy użytkownik je zamknął.
#[tauri::command]
pub async fn choose_backup_target(
    window: WebviewWindow,
    title: String,
    name: String,
) -> Option<PathBuf> {
    let name = format!("{name}.{}", backup::EXTENSION);
    let chosen = backup_dialog(&window, title)
        .set_file_name(name)
        .save_file()
        .await?;
    Some(backup::with_extension(chosen.path()))
}

#[tauri::command]
pub async fn choose_backup(window: WebviewWindow, title: String) -> Option<PathBuf> {
    let chosen = backup_dialog(&window, title).pick_file().await?;
    Some(chosen.path().to_owned())
}

fn backup_dialog(window: &WebviewWindow, title: String) -> AsyncFileDialog {
    let dialog = AsyncFileDialog::new()
        .set_parent(window)
        .set_title(title)
        .add_filter("Whispy Client", &[backup::EXTENSION]);
    // Windows sam pamięta ostatni folder, a okno GTK zaczyna tam, skąd uruchomiono program.
    match dirs::home_dir() {
        Some(home) if cfg!(target_os = "linux") => dialog.set_directory(home),
        _ => dialog,
    }
}

#[tauri::command]
pub async fn save_backup(
    paths: State<'_, Paths>,
    mods: State<'_, Mods>,
    settings: State<'_, SettingsStore>,
    backups: State<'_, Backups>,
    path: PathBuf,
    choice: Choice,
    progress: Channel<u32>,
) -> Result<Saved> {
    let running = backups.begin();
    let _turn = mods.turn().await?;
    let progress = backup_progress(&running, progress);
    let (paths, settings) = (paths.inner().clone(), settings.get());
    blocking(move || backup::save(&paths, &settings, &path, &choice, progress)).await
}

#[tauri::command]
pub async fn inspect_backup(path: PathBuf) -> Result<Preview> {
    blocking(move || backup::inspect(&path)).await
}

#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    mods: State<'_, Mods>,
    backups: State<'_, Backups>,
    path: PathBuf,
    selection: Selection,
    progress: Channel<u32>,
) -> Result<Restored> {
    let running = backups.begin();
    let _turn = mods.turn().await?;
    let progress = backup_progress(&running, progress);
    let app = app.clone();
    blocking(move || {
        let (paths, settings) = (app.state::<Paths>(), app.state::<SettingsStore>());
        backup::restore(&paths, &settings, &path, &selection, progress)
    })
    .await
}

fn backup_progress(running: &Running, channel: Channel<u32>) -> backup::Progress {
    backup::Progress::new(running.cancel.clone(), move |percent| {
        if let Err(error) = channel.send(percent) {
            tracing::warn!("nie wysłano postępu: {error}");
        }
    })
}

#[tauri::command]
pub fn cancel_backup(backups: State<'_, Backups>) {
    backups.cancel();
}

/// Otwiera folder, w którym leży kopia.
#[tauri::command(async)]
pub fn show_backup(path: PathBuf) -> Result<()> {
    game::open_file(path.parent().unwrap_or(&path))
}

/// Czeka na koniec gry i zwraca opis awarii, jeśli do niej doszło.
#[tauri::command]
pub async fn game_ended(paths: State<'_, Paths>) -> Result<Option<Crash>> {
    let paths = paths.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        game::wait_until_ended(&paths)?;
        Ok(game::crash(&paths))
    })
    .await?
}

#[tauri::command(async)]
pub fn open_crash_report(paths: State<'_, Paths>) -> Result<()> {
    let report = game::report_path(&paths);
    // Programy otwierające pliki nie mówią launcherowi, że pliku nie ma.
    std::fs::metadata(&report).map_err(|error| AppError::file(&report, error))?;
    game::open_file(&report)
}

#[tauri::command(async)]
pub fn forget_crash(paths: State<'_, Paths>) -> Result<()> {
    game::forget_crash(&paths)
}

#[tauri::command]
pub fn show_window(window: WebviewWindow) -> Result<()> {
    window.show()?;
    window.set_focus()?;
    Ok(())
}

/// Interfejs zgłasza pierwszą narysowaną klatkę. To jest czas startu widziany przez użytkownika.
#[tauri::command]
pub fn first_frame(started: State<'_, Started>) {
    tracing::info!(
        "pierwsza klatka po {} ms od startu procesu",
        started.0.elapsed().as_millis()
    );
}

/// Sprawdza, czy okno naprawdę coś rysuje. Puste kończy się restartem z obejściem.
#[tauri::command]
pub async fn probe_rendering(
    app: AppHandle,
    window: WebviewWindow,
    graphics: State<'_, Graphics>,
    area: Area,
) -> Result<()> {
    const ATTEMPTS: u32 = 4;
    for attempt in 1..=ATTEMPTS {
        if probe::is_drawn(&window, area).await? {
            tracing::info!("próba renderowania: okno działa");
            return graphics.confirm();
        }
        tracing::warn!("próba renderowania {attempt}/{ATTEMPTS}: wzoru nie widać");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if graphics.report_blank()? {
        tracing::warn!("puste okno, uruchamiam ponownie z obejściem");
        app.request_restart();
    }
    Ok(())
}
