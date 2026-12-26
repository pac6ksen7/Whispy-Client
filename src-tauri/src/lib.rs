mod accounts;
mod backup;
mod base_mods;
mod commands;
mod disk;
mod download;
mod error;
mod fabric;
mod fabric_mod;
mod game;
mod graphics;
mod install;
mod java;
mod launch;
mod logging;
mod memory;
mod modrinth;
mod mods;
mod mojang;
mod net;
mod paths;
mod probe;
mod profiles;
mod resolve;
mod settings;
mod versions;
#[cfg(target_os = "linux")]
mod webkit;
mod window;

use std::process::ExitCode;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, RunEvent};

use crate::backup::Backups;
use crate::commands::Started;
use crate::error::Result;
use crate::graphics::Graphics;
use crate::install::Installer;
use crate::memory::Memory;
use crate::mods::Mods;
use crate::net::Http;
use crate::paths::Paths;
use crate::settings::SettingsStore;

pub fn run() -> ExitCode {
    let started = Instant::now();
    if game::is_watcher() {
        return watch_game();
    }
    exit_code(start(started))
}

/// Pilnuje gry uruchomionej przez launcher.
pub fn watch_game() -> ExitCode {
    exit_code(game::watch())
}

fn exit_code(result: Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("program zakończony błędem: {error}");
            eprintln!("Whispy Client: {error}");
            ExitCode::FAILURE
        }
    }
}

fn start(started: Instant) -> Result<()> {
    let paths = Paths::resolve()?;
    let (settings, settings_problem) = SettingsStore::load(paths.settings(), Memory::detect());

    // Zmienne środowiskowe trzeba ustawić, zanim powstanie jakikolwiek wątek.
    let (graphics, graphics_problem) = Graphics::prepare(&paths);

    logging::init(&paths);
    std::panic::set_hook(Box::new(|info| {
        tracing::error!("panika: {info}");
        eprintln!("{info}");
    }));
    tracing::info!(
        "Whispy Client {} | {} | tryb grafiki: {:?}",
        env!("CARGO_PKG_VERSION"),
        graphics.engine(),
        graphics.active
    );
    for problem in [settings_problem, graphics_problem].into_iter().flatten() {
        tracing::warn!("{problem}");
    }

    let http = Http::new();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::focus_main(app);
        }))
        .manage(Started(started))
        .manage(Installer::new(paths.clone(), http.clone()))
        .manage(Mods::new(paths.clone(), http.clone()))
        .manage(Backups::default())
        .manage(http)
        .manage(paths)
        .manage(settings)
        .manage(graphics)
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::update_settings,
            commands::show_window,
            commands::first_frame,
            commands::probe_rendering,
            commands::game_versions,
            commands::install_version,
            commands::cancel_install,
            commands::removal_size,
            commands::remove_version,
            commands::check_java_args,
            commands::memory_for,
            commands::play,
            commands::profiles,
            commands::create_profile,
            commands::rename_profile,
            commands::duplicate_profile,
            commands::profile_contents,
            commands::remove_profile,
            commands::open_profile_folder,
            commands::open_data_folder,
            commands::search_mods,
            commands::profile_mods,
            commands::add_mod,
            commands::add_mod_files,
            commands::enable_mod,
            commands::enable_base_mod,
            commands::remove_mod,
            commands::mod_updates,
            commands::update_mods,
            commands::profile_sizes,
            commands::choose_backup_target,
            commands::choose_backup,
            commands::save_backup,
            commands::inspect_backup,
            commands::restore_backup,
            commands::cancel_backup,
            commands::show_backup,
            commands::games_changed,
            commands::open_crash_report,
            commands::forget_crash,
        ])
        .setup(|app| {
            tauri::async_runtime::spawn(clean_up(app.handle().clone()));
            Ok(window::open_main(app.handle())?)
        })
        .build(tauri::generate_context!())?
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                stop_backup(app);
            }
        });
    Ok(())
}

/// Usuwa resztki operacji na profilach, które przerwało wyłączenie komputera.
async fn clean_up(app: AppHandle) {
    let mods = app.state::<Mods>();
    // Podczas gry niczego nie ruszamy, resztki poczekają do następnego startu.
    let Ok(_turn) = mods.turn().await else {
        return;
    };
    let paths = app.state::<Paths>().inner().clone();
    let cleaned = disk::blocking(move || {
        game::clean(&paths);
        backup::clean(&paths);
        Ok(())
    });
    if let Err(error) = cleaned.await {
        tracing::warn!("{error}");
    }
}

/// Zamknięcie launchera w trakcie zapisu nie może zostawić na pendrivie połowy kopii.
fn stop_backup(app: &AppHandle) {
    const LONGEST: Duration = Duration::from_secs(3);
    if !app.state::<Backups>().cancel() {
        return;
    }
    let mods = app.state::<Mods>();
    tauri::async_runtime::block_on(async {
        if tokio::time::timeout(LONGEST, mods.settled()).await.is_err() {
            tracing::warn!("kopia nie zdążyła się przerwać");
        }
    });
}
