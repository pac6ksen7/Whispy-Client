//! Składa polecenie, które uruchamia grę, z plików JSON Mojang i Fabric.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::accounts;
use crate::error::{AppError, Result};
use crate::fabric;
use crate::game::ready_path;
use crate::java;
use crate::mojang::{Argument, Version};
use crate::paths::{Paths, write_atomic};
use crate::settings::{AfterLaunch, Settings};
use crate::versions;

/// Wszystko, czego potrzebuje proces pilnujący gry.
#[derive(Debug, Serialize, Deserialize)]
pub struct Launch {
    /// Odróżnia pliki tej gry od plików innych, które działają w tym samym czasie.
    pub id: String,
    /// Program, który otworzy się po grze.
    pub launcher: PathBuf,
    pub version: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub folder: PathBuf,
    /// Nazwy plików modów, do raportu po awarii.
    pub mods: Vec<String>,
    pub after: AfterLaunch,
}

/// Pobrana wersja gry odczytana z dysku.
pub struct Installed {
    pub id: String,
    pub java: PathBuf,
    pub java_major: u32,
    pub version: Version,
    pub fabric: fabric::Profile,
    /// Mody podstawowe.
    pub mods: Vec<PathBuf>,
}

/// `assign` dla liczby modów zwraca przydział pamięci w GB i to, czy komputer ma jej zapas.
pub fn prepare(
    paths: &Paths,
    profile: &str,
    installed: &Installed,
    assign: impl FnOnce(usize) -> (u32, bool),
    settings: &Settings,
) -> Result<Launch> {
    let id = &installed.id;
    let game = paths.game(profile);
    let natives = paths.natives(id);
    for folder in [&game, &natives] {
        fs::create_dir_all(folder).map_err(|error| AppError::file(folder, error))?;
    }
    accounts::share(paths, &game)?;

    let mut mods = installed.mods.clone();
    mods.push(start_mod(paths, id)?);
    let own = own_mods(&game.join("mods"));
    let (memory, roomy) = assign(mods.len() + own.len());
    let tuning = java::arguments(
        settings.collector,
        &settings.java_args,
        installed.java_major,
        roomy,
    )?;
    let names = mods.iter().chain(&own).filter_map(|path| path.file_name());
    let names = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();

    let launcher = std::env::current_exe()
        .map_err(|error| AppError::file(Path::new("whispy-client"), error))?;
    let launcher = without_deleted(launcher);
    let run = new_id();
    Ok(Launch {
        launcher,
        version: id.clone(),
        program: program(&installed.java),
        args: arguments(paths, &game, installed, &mods, memory, tuning, &run)?,
        id: run,
        folder: game,
        mods: names,
        after: settings.after_launch,
    })
}

/// Numer procesu by nie wystarczył, bo we Flatpaku każde uruchomienie liczy je od nowa.
fn new_id() -> String {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    format!("{:x}", since.unwrap_or_default().as_nanos())
}

/// Po aktualizacji pakietu przy otwartym launcherze Linux dopisuje do ścieżki „ (deleted)”,
/// a pod dawną nazwą leży już nowy plik.
fn without_deleted(path: PathBuf) -> PathBuf {
    let current = path
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"));
    current.map_or(path.clone(), PathBuf::from)
}

/// `javaw` nie otwiera na Windowsie czarnego okna konsoli.
fn program(folder: &Path) -> PathBuf {
    folder
        .join("bin")
        .join(if cfg!(windows) { "javaw.exe" } else { "java" })
}

/// Bez tego moda nie byłoby blokady przed pierwszym logowaniem, więc plik jest porównywany
/// z tym wbudowanym w launcher przed każdym startem.
fn start_mod(paths: &Paths, version: &str) -> Result<PathBuf> {
    let (name, bytes) = versions::start_mod(version);
    let path = paths.run().join(name);
    write_changed(&path, bytes)?;
    Ok(path)
}

/// Z tego samego pliku może właśnie korzystać inna gra, więc zapis tylko wtedy, gdy jest po co.
fn write_changed(path: &Path, bytes: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|current| current == bytes) {
        return Ok(());
    }
    write_atomic(path, bytes)
}

/// Ile modów wczyta gra: podstawowe, `whispy-start` i własne.
pub fn mod_count(paths: &Paths, profile: &str, installed: &Installed) -> usize {
    installed.mods.len() + 1 + own_mods(&paths.game(profile).join("mods")).len()
}

fn own_mods(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jar"))
        .collect()
}

fn arguments(
    paths: &Paths,
    game: &Path,
    installed: &Installed,
    mods: &[PathBuf],
    memory_gb: u32,
    tuning: Vec<String>,
    run: &str,
) -> Result<Vec<String>> {
    let Installed {
        id,
        version,
        fabric,
        ..
    } = installed;
    let game = text(game)?;
    let natives = text(&paths.natives(id))?;
    let assets = text(&paths.assets())?;
    let classpath = join(&classpath(paths, installed)?)?;
    let player = accounts::player(paths);
    let values = HashMap::from([
        ("auth_player_name", player.name.as_str()),
        ("auth_uuid", player.uuid.as_str()),
        // Nie jest to token. Prawdziwy zna tylko In-Game Account Switcher, już w grze.
        ("auth_access_token", "0"),
        ("auth_xuid", ""),
        ("clientid", ""),
        ("user_type", "msa"),
        ("version_name", id.as_str()),
        ("version_type", version.kind.as_str()),
        ("game_directory", game.as_str()),
        ("assets_root", assets.as_str()),
        ("assets_index_name", version.asset_index.id.as_str()),
        ("natives_directory", natives.as_str()),
        ("launcher_name", "whispy-client"),
        ("launcher_version", env!("CARGO_PKG_VERSION")),
        ("classpath", classpath.as_str()),
    ]);
    let filled = |arguments: &[Argument]| {
        let needed = arguments.iter().flat_map(Argument::values);
        needed
            .map(|argument| fill(argument, &values))
            .collect::<Result<Vec<_>>>()
    };

    let mut args = vec!["-Xms1G".to_owned(), format!("-Xmx{memory_gb}G")];
    args.extend(tuning);
    if let Some(log) = version.logging.as_ref().and_then(|log| log.client.as_ref()) {
        let config = paths.assets().join("log_configs").join(&log.file.id);
        let config = text(&quiet_log(paths, id, &config)?)?;
        args.push(fill(
            &log.argument,
            &HashMap::from([("path", config.as_str())]),
        )?);
    }
    // Minecraft włącza to sam zaraz po starcie. Ustawione wcześniej sprawia, że Fabric nie otwiera
    // własnego okna z błędem, tylko kończy grę, a błąd pokazuje launcher.
    args.push("-Djava.awt.headless=true".to_owned());
    args.push(format!("-Dfabric.addMods={}", join(mods)?));
    args.push(format!("-Dwhispy.ready={}", text(&ready_path(paths, run))?));
    let verified = accounts::verified_path(paths);
    args.push(format!("-Dwhispy.verified={}", text(&verified)?));
    args.extend(filled(&version.arguments.jvm)?);
    args.extend(fabric.arguments.jvm.iter().cloned());
    args.push(fabric.main_class.clone());
    args.extend(filled(&version.arguments.game)?);
    Ok(args)
}

/// Ustawienia dziennika od Mojang bez drugiej kopii każdego wpisu na standardowym wyjściu.
/// Gra i tak zapisuje wszystko w `logs/latest.log`.
fn quiet_log(paths: &Paths, id: &str, original: &Path) -> Result<PathBuf> {
    const COPY: &str = r#"<AppenderRef ref="SysOut"/>"#;
    let text = fs::read_to_string(original).map_err(|error| AppError::file(original, error))?;
    let path = paths.run().join(format!("log4j2-{id}.xml"));
    write_changed(&path, text.replace(COPY, "").as_bytes())?;
    Ok(path)
}

/// Fabric i Mojang dostarczają niektóre biblioteki w różnych wydaniach. Gra z oboma się nie
/// uruchomi, więc zostaje wydanie Fabrica.
fn classpath(paths: &Paths, installed: &Installed) -> Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    let mut classpath = Vec::new();
    for library in &installed.fabric.libraries {
        if seen.insert(without_version(&library.name)) {
            classpath.push(paths.inside(&format!("libraries/{}", library.path()?))?);
        }
    }
    let needed = |library: &&crate::mojang::Library| library.is_needed();
    for library in installed.version.libraries.iter().filter(needed) {
        if let Some(artifact) = &library.downloads.artifact
            && seen.insert(without_version(&library.name))
        {
            classpath.push(paths.inside(&format!("libraries/{}", artifact.path))?);
        }
    }
    let id = &installed.id;
    classpath.push(paths.version(id).join(format!("{id}.jar")));
    Ok(classpath)
}

/// `grupa:nazwa:wersja:odmiana` bez wersji.
fn without_version(name: &str) -> String {
    let parts = name.split(':').enumerate();
    let parts = parts.filter(|(index, _)| *index != 2).map(|(_, part)| part);
    parts.collect::<Vec<_>>().join(":")
}

/// Podstawia wartości w miejsce `${nazwa}`. Nieznana nazwa przerywa start, bo gra dostałaby
/// ją dosłownie.
fn fill(template: &str, values: &HashMap<&str, &str>) -> Result<String> {
    let mut result = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once("${") {
        let known = after
            .split_once('}')
            .and_then(|(name, after)| Some((values.get(name)?, after)));
        let Some((value, after)) = known else {
            return Err(AppError::Unexpected(format!("argument gry {template}")));
        };
        result.push_str(before);
        result.push_str(value);
        rest = after;
    }
    result.push_str(rest);
    Ok(result)
}

fn text(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::Unexpected(format!("ścieżka {}", path.display())))
}

fn join(paths: &[PathBuf]) -> Result<String> {
    let separator = if cfg!(windows) { ";" } else { ":" };
    let paths: Vec<String> = paths.iter().map(|path| text(path)).collect::<Result<_>>()?;
    Ok(paths.join(separator))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(java_major: u32) -> Installed {
        let version = serde_json::from_str(
            r#"{"type":"release",
                "arguments":{
                    "game":["--username","${auth_player_name}","--gameDir","${game_directory}",
                        {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],
                    "jvm":["-cp","${classpath}"]},
                "assetIndex":{"id":"19","url":"u","sha1":"s","size":1},
                "downloads":{"client":{"url":"u","sha1":"s","size":1}},
                "javaVersion":{"component":"j","majorVersion":21},
                "logging":{"client":{"argument":"-Dlog=${path}","file":{"id":"l.xml","url":"u","sha1":"s","size":1}}},
                "libraries":[
                    {"name":"org.ow2.asm:asm:9.6","downloads":{"artifact":{"path":"asm-9.6.jar","url":"u","sha1":"s","size":1}}},
                    {"name":"org.lwjgl:lwjgl:3","downloads":{"artifact":{"path":"lwjgl.jar","url":"u","sha1":"s","size":1}}},
                    {"name":"org.lwjgl:lwjgl:3:natives","downloads":{"artifact":{"path":"natives.jar","url":"u","sha1":"s","size":1}}}]}"#,
        )
        .unwrap();
        let fabric = serde_json::from_str(
            r#"{"mainClass":"Knot","arguments":{"game":[],"jvm":["-DFabricMcEmu= net.minecraft.client.main.Main "]},
                "libraries":[{"name":"org.ow2.asm:asm:9.10","url":"https://x/"}]}"#,
        )
        .unwrap();
        Installed {
            id: versions::SUPPORTED[0].into(),
            java: "java/x".into(),
            java_major,
            version,
            fabric,
            mods: vec!["/m/sodium.jar".into()],
        }
    }

    fn launch(java_major: u32, roomy: bool) -> (tempfile::TempDir, Launch) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().into()).unwrap();
        let logs = paths.assets().join("log_configs");
        fs::create_dir_all(&logs).unwrap();
        let config = r#"<Root><AppenderRef ref="SysOut"/><AppenderRef ref="File"/></Root>"#;
        fs::write(logs.join("l.xml"), config).unwrap();
        let launch = prepare(
            &paths,
            "1.21.4-serwer",
            &installed(java_major),
            |_| (4, roomy),
            &Settings::default(),
        )
        .unwrap();
        (dir, launch)
    }

    #[test]
    fn command_has_game_mods_and_no_demo() {
        let (_dir, launch) = launch(25, true);
        let args = &launch.args;
        assert!(args.contains(&"-Xmx4G".to_owned()));
        assert!(args.contains(&"-XX:+UseZGC".to_owned()));
        assert!(!args.iter().any(|arg| arg == "--demo" || arg.contains("${")));
        let mods = args.iter().find(|arg| arg.starts_with("-Dfabric.addMods="));
        assert!(mods.unwrap().contains("sodium.jar") && mods.unwrap().contains("whispy-start"));
        let main = args.iter().position(|arg| arg == "Knot").unwrap();
        assert_eq!(args[main + 1..main + 3], ["--username", "Player"]);
        assert!(launch.folder.is_dir());
        let log = args.iter().find_map(|arg| arg.strip_prefix("-Dlog="));
        let log = fs::read_to_string(log.unwrap()).unwrap();
        assert_eq!(log, r#"<Root><AppenderRef ref="File"/></Root>"#);
    }

    #[test]
    fn fabric_libraries_replace_older_ones() {
        let (_dir, launch) = launch(21, false);
        let at = launch.args.iter().position(|arg| arg == "-cp").unwrap();
        let classpath = &launch.args[at + 1];
        assert!(classpath.contains("asm-9.10.jar") && !classpath.contains("asm-9.6.jar"));
        assert!(classpath.contains("lwjgl.jar") && classpath.contains("natives.jar"));
        assert!(launch.args.contains(&"-XX:+UseG1GC".to_owned()));
    }

    #[test]
    fn damaged_start_mod_is_restored() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().into()).unwrap();
        let path = start_mod(&paths, "1.21.4").unwrap();
        fs::write(&path, "podmieniony").unwrap();
        start_mod(&paths, "1.21.4").unwrap();
        assert_eq!(fs::read(&path).unwrap(), versions::start_mod("1.21.4").1);
    }

    #[test]
    fn unknown_placeholders_stop_the_launch() {
        let values = HashMap::from([("a", "${b}")]);
        assert_eq!(fill("x${a}y", &values).unwrap(), "x${b}y");
        assert!(fill("${c}", &values).is_err());
        assert!(fill("${a", &values).is_err());
    }
}
