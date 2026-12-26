use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::contents::{contents, has_token, sizes};
use super::open::{is_forbidden, open};
use super::restore::Restore;
use super::*;
#[cfg(unix)]
use crate::accounts;
use crate::java::Collector;
use crate::memory::Memory;
use crate::net::{hex, save as write_file};
use crate::paths::Paths;
use crate::profiles;
use crate::settings::{Language, Settings, SettingsStore};

/// Jeden komputer z launcherem i miejsce na pliki kopii.
struct Computer {
    dir: tempfile::TempDir,
    paths: Paths,
    store: SettingsStore,
}

impl Computer {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().join("dane")).unwrap();
        let (store, _) = SettingsStore::load(paths.settings(), Memory::for_total(16.0));
        Self { dir, paths, store }
    }

    fn write(&self, file: &str, bytes: impl AsRef<[u8]>) {
        write_file(&self.paths.profiles().join(file), bytes.as_ref()).unwrap();
    }

    fn target(&self) -> PathBuf {
        self.dir.path().join("kopia.whispy")
    }

    fn save(&self, profiles: &[&str], worlds: bool) -> Result<Saved> {
        let choice = Choice {
            profiles: profiles.iter().map(|id| (*id).to_owned()).collect(),
            worlds,
        };
        let (settings, target) = (self.store.get(), self.target());
        save(&self.paths, &settings, &target, &choice, quiet())
    }

    fn restore(&self, file: &Path, profiles: &[usize]) -> Result<Restored> {
        restore(&self.paths, &self.store, file, &all(profiles), quiet())
    }

    /// Wszystkie pliki profili razem z treścią.
    fn tree(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        read_tree(&self.paths.profiles(), "", &mut files);
        files
    }

    /// Archiwum przygotowane ręcznie, z dowolną listą plików.
    fn forge(&self, files: &[(&str, &[u8])], change: impl FnOnce(&mut Value)) -> PathBuf {
        let mut zip = ZipWriter::new(fs::File::create(self.target()).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        let list = files.iter().map(|(name, bytes)| {
            json!({ "path": name, "size": bytes.len(), "sha256": hex(&Sha256::digest(bytes)) })
        });
        let data = json!({ "format": 1, "name": "Cudzy", "version": "1.21.4" });
        let mut manifest = json!({
            "format": 1,
            "app": "0.1.0",
            "created": 0,
            "profiles": [{ "id": "x", "data": data }],
            "files": list.collect::<Vec<_>>(),
        });
        change(&mut manifest);
        zip.start_file(MANIFEST, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        zip.finish().unwrap();
        self.target()
    }
}

fn read_tree(folder: &Path, above: &str, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = format!("{above}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            read_tree(&entry.path(), &format!("{path}/"), files);
        } else {
            files.insert(path, fs::read(entry.path()).unwrap());
        }
    }
}

fn all(profiles: &[usize]) -> Selection {
    Selection {
        profiles: profiles.to_vec(),
        settings: true,
        default_name: "Domyślny".into(),
    }
}

fn quiet() -> Progress {
    Progress::new(CancellationToken::new(), |_| {})
}

/// Przerywa operację, gdy dojdzie do 40%.
fn interrupted() -> Progress {
    let cancel = CancellationToken::new();
    let same = cancel.clone();
    Progress::new(cancel, move |percent| {
        if percent >= 40 {
            same.cancel();
        }
    })
}

fn names(restored: &Restored) -> Vec<(&str, &str)> {
    let profiles = restored.profiles.iter();
    profiles
        .map(|profile| (profile.id.as_str(), profile.name.as_str()))
        .collect()
}

#[test]
fn everything_comes_back_on_another_computer() {
    let old = Computer::new();
    old.write("1.21.4/game/options.txt", "fov:1.0");
    #[cfg(unix)]
    old.write("1.21.4/game/config/a:b\\c.json", "{}");
    old.write("1.21.4/game/logs/latest.log", "zbędne");
    old.write("1.21.4/game/.fabric/x.jar", "zbędne");
    let made = profiles::create(&old.paths, "Serwer ze znajomymi", "1.21.11").unwrap();
    let game = format!("{}/game", made.id);
    old.write(&format!("{game}/saves/Świat/level.dat"), "świat");
    old.write(&format!("{game}/saves/Świat/region/r.0.0.mca"), [7; 9000]);
    old.write(&format!("{game}/backups/Świat.zip"), "kopia gry");
    old.write(&format!("{game}/mods/a.jar"), "mod");
    old.write(&format!("{game}/mods/b.jar.disabled"), "mod");
    let world = old.paths.game(&made.id).join("saves/Świat/level.dat");
    let time = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    let file = fs::File::options().write(true).open(&world).unwrap();
    file.set_modified(time).unwrap();
    let settings = Settings {
        language: Language::Pl,
        game_version: "1.21.11".into(),
        profiles: [("1.21.11".into(), made.id.clone())].into(),
        memory_gb: Some(7),
        collector: Collector::Zgc,
        java_args: "-XX:MaxGCPauseMillis=30".into(),
        ..Settings::default()
    };
    old.store.update(settings.clone()).unwrap();

    let saved = old.save(&["1.21.4", "1.21.11", &made.id], true).unwrap();
    assert!(saved.skipped.is_empty());
    let mut expected = old.tree();
    expected.retain(|path, _| !path.contains("/logs/") && !path.contains("/.fabric/"));

    let preview = inspect(&old.target()).unwrap();
    assert!(preview.settings);
    let server = &preview.profiles[2];
    assert_eq!((server.mods, server.worlds), (2, 1));
    assert_eq!(server.name, "Serwer ze znajomymi");

    let new = Computer::new();
    let restored = new.restore(&old.target(), &[0, 1, 2]).unwrap();
    assert!(restored.renamed.is_empty() && restored.skipped.is_empty());
    let mut tree = new.tree();
    // Jedyny profil wersji nie musiał mieć tego pliku.
    assert!(tree.remove("1.21.4/profile.json").is_some());
    assert_eq!(tree, expected);
    assert_eq!(profiles::list(&new.paths), profiles::list(&old.paths));
    let world = new.paths.game(&made.id).join("saves/Świat/level.dat");
    assert_eq!(fs::metadata(world).unwrap().modified().unwrap(), time);
    let restored = new.store.get();
    assert_eq!(
        restored,
        Settings {
            memory_gb: None,
            ..settings
        }
    );
}

/// `-XX:OnError` uruchamia dowolne polecenie, a ustawienia nie wyglądają na nic groźnego.
#[test]
fn java_arguments_that_run_programs_are_only_shown() {
    let old = Computer::new();
    let bad = "-XX:OnError=program";
    let change = |computer: &Computer, args: &str| {
        let java_args = args.to_owned();
        let settings = Settings {
            java_args,
            ..Settings::default()
        };
        computer.store.update(settings).unwrap();
    };
    change(&old, bad);
    old.write("26.2/game/options.txt", "fov");
    old.save(&["26.2"], true).unwrap();

    let new = Computer::new();
    change(&new, "-Xss2M");
    let restored = restore(&new.paths, &new.store, &old.target(), &all(&[0]), quiet()).unwrap();
    assert_eq!(restored.java_args.as_deref(), Some(bad));
    assert_eq!(new.store.get().java_args, "-Xss2M");
}

#[test]
fn worlds_are_optional() {
    let computer = Computer::new();
    computer.write("26.2/game/saves/A/level.dat", "świat");
    computer.write("26.2/game/saves/bez-poziomu/x", "śmieć");
    computer.write("26.2/game/backups/A.zip", "12345");
    computer.write("26.2/game/options.txt", "fov");
    let size = ProfileSize {
        id: "26.2".into(),
        size: 3,
        worlds: 1,
        worlds_size: 18,
        unreadable: None,
    };
    // Pozostałe wersje nie mają nic na dysku, więc nie ma czego kopiować.
    assert_eq!(sizes(&computer.paths).unwrap(), [size]);
    computer.save(&["26.2"], false).unwrap();
    let preview = inspect(&computer.target()).unwrap();
    assert_eq!(preview.profiles[0].size, 3);
    assert_eq!(preview.profiles[0].worlds, 0);
}

#[test]
#[cfg(unix)]
fn accounts_never_get_into_a_backup() {
    let computer = Computer::new();
    computer.write("1.21.4/game/options.txt", "fov");
    computer.write("1.21.4/game/config/ias.json", "tajne");
    let game = computer.paths.game("1.21.4");
    accounts::share(&computer.paths, &game).unwrap();
    let accounts = computer.paths.accounts();
    fs::write(accounts.join("igas/konta"), "tajne").unwrap();
    fs::write(accounts::verified_path(&computer.paths), "tajne").unwrap();
    // Ten sam folder pod innymi nazwami.
    let link = |target: &Path, name: &str| accounts::create_link(target, &game.join(name)).unwrap();
    link(&accounts, "niewinny");
    link(&accounts.join("igas"), "config/niewinny");
    link(&accounts.join("igas/konta"), "config/konta.txt");
    link(computer.dir.path(), "wszystko");
    // Gra uruchomiona poza launcherem zostawia prawdziwy folder.
    computer.write(
        "26.2/game/_ias_accounts_do_not_send_to_anyone/.hidden/k",
        "tajne",
    );

    let saved = computer.save(&["1.21.4", "26.2"], true).unwrap();
    let mut skipped = saved.skipped;
    skipped.sort();
    assert_eq!(
        skipped,
        [
            "1.21.4/config/konta.txt",
            "1.21.4/config/niewinny",
            "1.21.4/niewinny",
            "1.21.4/wszystko"
        ]
    );
    let opened = open(&computer.target()).unwrap();
    let files: Vec<_> = opened.manifest.files.iter().collect();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "profiles/0/game/options.txt");
}

#[test]
fn accounts_cannot_be_smuggled_in() {
    let computer = Computer::new();
    let folder = "profiles/0/game/_IAS_accounts_DO_NOT_SEND_TO_ANYONE/.hidden/x";
    let file = computer.forge(
        &[
            (folder, b"cudze"),
            ("profiles/0/game/config/ias.json", b"cudze"),
            ("profiles/0/game/options.txt", b"fov"),
        ],
        |_| {},
    );
    let restored = computer.restore(&file, &[0]).unwrap();
    assert_eq!(restored.skipped.len(), 2);
    let files: Vec<_> = computer.tree().into_keys().collect();
    assert_eq!(
        files,
        ["1.21.4-cudzy/game/options.txt", "1.21.4-cudzy/profile.json"]
    );
}

#[test]
fn settings_with_tokens_stay_out() {
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJ0ZXN0b3d5In0.c2lnbmF0dXJl";
    for (text, expected) in [
        (format!("a = {jwt}"), true),
        ("x M.C507_BAY.0.U.-Cabc".into(), true),
        (r#"{"access_token": "0123456789abcdefghij"}"#.into(), true),
        ("refreshToken=0123456789abcdefghij".into(), true),
        (
            r#""{\"refreshToken\":\"0123456789abcdefghij\"}""#.into(),
            true,
        ),
        (
            "<refreshToken>0123456789abcdefghij</refreshToken>".into(),
            true,
        ),
        ("accessToken:\n\t0123456789abcdefghij".into(), true),
        (r#"{"accessToken": ""}"#.into(), false),
        (r#"{"accessTokenLifetime": 3600}"#.into(), false),
        ("lastServer:mc.example.org".into(), false),
        ("M.".into(), false),
        ("eyJ".into(), false),
        (String::new(), false),
    ] {
        assert_eq!(has_token(text.as_bytes()), expected, "{text}");
    }

    let computer = Computer::new();
    computer.write("26.2/game/config/jakis-mod.json", jwt);
    computer.write("26.2/game/config/zwykly.json", "{}");
    // W świecie taki ciąg niczego nie znaczy.
    computer.write("26.2/game/saves/A/level.dat", jwt);
    let saved = computer.save(&["26.2"], true).unwrap();
    assert_eq!(saved.skipped, ["26.2/config/jakis-mod.json"]);
    let opened = open(&computer.target()).unwrap();
    assert_eq!(opened.manifest.files.len(), 2);
}

#[test]
#[cfg(unix)]
fn links_are_followed_but_not_forever() {
    let computer = Computer::new();
    let elsewhere = computer.dir.path().join("inny dysk");
    write_file(&elsewhere.join("paczka.zip"), b"paczka").unwrap();
    computer.write("26.2/game/options.txt", "fov");
    let game = computer.paths.game("26.2");
    let link = |target: &Path, name: &str| accounts::create_link(target, &game.join(name)).unwrap();
    link(&elsewhere, "resourcepacks");
    link(&game, "petla");
    link(Path::new("siebie"), "siebie");
    link(Path::new("/nie/ma"), "urwane");
    let fifo = std::ffi::CString::new(game.join("kolejka").to_str().unwrap()).unwrap();
    // SAFETY: ścieżka jest poprawnym napisem C przez cały czas wywołania.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);

    let found = contents(&computer.paths, "26.2", true).unwrap();
    let files: Vec<_> = found.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(files, ["options.txt", "resourcepacks/paczka.zip"]);
    let mut skipped = found.skipped;
    skipped.sort();
    assert_eq!(skipped, ["kolejka", "petla", "siebie", "urwane"]);
}

#[test]
#[cfg(unix)]
fn names_that_are_not_text_are_kept_readable() {
    use std::os::unix::ffi::OsStrExt;
    let computer = Computer::new();
    computer.write("26.2/game/config/x", "");
    let config = computer.paths.game("26.2").join("config");
    for name in [&b"a\xff"[..], b"a\xfe", "a\u{fffd}".as_bytes()] {
        fs::write(config.join(std::ffi::OsStr::from_bytes(name)), name).unwrap();
    }
    computer.save(&["26.2"], true).unwrap();
    let opened = open(&computer.target()).unwrap();
    assert_eq!(opened.manifest.files.len(), 4);
}

#[test]
fn forbidden_names_are_replaced_on_windows() {
    let computer = Computer::new();
    let files: Vec<(String, Vec<u8>)> = [
        "config/a:b.json",
        "config/a?b.json",
        "config/nul.txt",
        "świat:/level.dat",
        "świat?/level.dat",
        "świat?/region/r.mca",
    ]
    .iter()
    .map(|name| (format!("profiles/0/game/{name}"), name.as_bytes().to_vec()))
    .collect();
    let list: Vec<_> = files.iter().map(|(a, b)| (a.as_str(), &b[..])).collect();
    let file = computer.forge(&list, |_| {});
    let staging = computer.paths.profiles().join("próba");
    let mut restore = Restore {
        paths: &computer.paths,
        staging: &staging,
        progress: quiet(),
        windows: true,
    };
    let unpacked = restore.unpack(&mut open(&file).unwrap(), &[0]).unwrap();
    let files: BTreeMap<_, _> = computer.tree();
    let expected = [
        ("config/_nul.txt", "config/nul.txt"),
        ("config/a_b (2).json", "config/a?b.json"),
        ("config/a_b.json", "config/a:b.json"),
        ("świat_ (2)/level.dat", "świat?/level.dat"),
        ("świat_ (2)/region/r.mca", "świat?/region/r.mca"),
        ("świat_/level.dat", "świat:/level.dat"),
    ];
    let expected = expected.map(|(path, text)| (format!("próba/0/game/{path}"), text.into()));
    assert_eq!(files, BTreeMap::from(expected));
    let renamed: Vec<_> = unpacked.renamed.into_iter().map(|(_, file)| file).collect();
    assert_eq!(
        renamed,
        [
            "config/a:b.json → a_b.json",
            "config/a?b.json → a_b (2).json",
            "config/nul.txt → _nul.txt",
            "świat: → świat_",
            "świat? → świat_ (2)",
        ]
    );
}

#[test]
fn existing_profiles_are_never_touched() {
    let old = Computer::new();
    old.write("1.21.4/game/options.txt", "z kopii");
    let long = "x".repeat(40);
    let made = profiles::create(&old.paths, &long, "1.21.4").unwrap();
    old.save(&["1.21.4", &made.id], true).unwrap();

    let new = Computer::new();
    new.write("1.21.4/game/options.txt", "obecne");
    profiles::create(&new.paths, &long, "1.21.4").unwrap();
    let before = new.tree();
    let restored = new.restore(&old.target(), &[0, 1]).unwrap();
    let short = format!("{} (2)", "x".repeat(36));
    let expected = [
        ("1.21.4-domy-lny-2", "Domyślny (2)"),
        (&format!("1.21.4-{}-2", "x".repeat(36)), &short),
    ];
    assert_eq!(names(&restored), expected);
    let after = new.tree();
    assert!(before.iter().all(|(path, text)| after[path] == *text));

    // Pusty folder domyślnego profilu nikomu nie jest potrzebny.
    let empty = Computer::new();
    fs::create_dir_all(empty.paths.profiles().join("1.21.4")).unwrap();
    let restored = empty.restore(&old.target(), &[0]).unwrap();
    assert_eq!(names(&restored), [("1.21.4", "")]);
}

#[test]
fn versions_the_launcher_does_not_know_are_marked() {
    let computer = Computer::new();
    let file = computer.forge(&[], |manifest| {
        manifest["profiles"][0]["data"]["version"] = "1.8.9".into();
    });
    assert!(!inspect(&file).unwrap().profiles[0].supported);
    assert!(computer.restore(&file, &[0]).is_err());
}

#[test]
fn failed_restore_takes_everything_back() {
    let computer = Computer::new();
    let one = "profiles/0/game/a";
    let two = "profiles/1/game/a";
    let file = computer.forge(&[(one, b"1"), (two, b"2")], |manifest| {
        let mut second = manifest["profiles"][0].clone();
        second["data"]["name"] = "Drugi".into();
        manifest["profiles"].as_array_mut().unwrap().push(second);
    });
    #[cfg(unix)]
    {
        // Na urwane dowiązanie nie da się przenieść folderu.
        let blocked = computer.paths.profiles().join("1.21.4-drugi");
        fs::create_dir_all(computer.paths.profiles()).unwrap();
        accounts::create_link(Path::new("/nie/ma"), &blocked).unwrap();
        let before = profiles::list(&computer.paths);
        assert!(computer.restore(&file, &[0, 1]).is_err());
        assert_eq!(profiles::list(&computer.paths), before);
        fs::remove_file(blocked).unwrap();
        assert!(computer.tree().is_empty());
    }
    assert_eq!(computer.restore(&file, &[0, 1]).unwrap().profiles.len(), 2);
}

#[test]
fn unreadable_settings_do_not_block_worlds() {
    let computer = Computer::new();
    let file = computer.forge(&[("profiles/0/game/a", b"1")], |manifest| {
        manifest["settings"] = json!({ "language": "eo" });
        manifest["nowe pole"] = json!([1, 2]);
    });
    assert!(!inspect(&file).unwrap().settings);
    let restored = computer.restore(&file, &[0]).unwrap();
    assert!(restored.settings.is_none());
    assert_eq!(restored.profiles.len(), 1);
}

#[test]
fn cancelling_leaves_nothing_behind() {
    let old = Computer::new();
    for number in 0..20 {
        old.write(&format!("26.2/game/saves/A/{number}"), [number; 5000]);
    }
    let choice = Choice {
        profiles: vec!["26.2".into()],
        worlds: true,
    };
    let (settings, target) = (Settings::default(), old.target());
    let result = save(&old.paths, &settings, &target, &choice, interrupted());
    assert!(matches!(result, Err(AppError::Cancelled)));
    let left: Vec<_> = fs::read_dir(old.dir.path()).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "{left:?}");

    old.save(&["26.2"], true).unwrap();
    let new = Computer::new();
    let result = restore(&new.paths, &new.store, &target, &all(&[0]), interrupted());
    assert!(matches!(result, Err(AppError::Cancelled)));
    // Pusty folder profili schowałby przy następnym starcie ekran powitalny.
    assert!(!new.paths.profiles().exists());
}

#[test]
fn leftovers_are_cleaned() {
    let computer = Computer::new();
    for name in [".import", ".new", ".whispy-deleted-2", ".old", "26.2"] {
        computer.write(&format!("{name}/game/a"), "x");
    }
    clean(&computer.paths);
    // `.old` mógł zostawić użytkownik.
    let left: Vec<String> = computer.tree().into_keys().collect();
    assert_eq!(left, [".old/game/a", "26.2/game/a"]);
}

/// Przeniesienie się z oficjalnego launchera przez skopiowanie całego `.minecraft`.
#[test]
fn official_launcher_accounts_stay_out() {
    let computer = Computer::new();
    for file in [
        "launcher_accounts.json",
        "Launcher_msa_credentials.bin",
        "webcache2/Default/Cookies",
        "config/konta.do_not_send_to_anyone.bak",
        "options.txt",
    ] {
        computer.write(&format!("26.2/game/{file}"), "x");
    }
    let found = contents(&computer.paths, "26.2", true).unwrap();
    let files: Vec<_> = found.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(files, ["options.txt"]);
}

#[test]
fn private_names_cannot_be_made_by_replacing_letters() {
    for path in [
        "essential/microsoft?accounts.json",
        "command:history.txt",
        "config/a.do?not_send_to_anyone",
    ] {
        let path = format!("profiles/0/game/{path}");
        assert!(is_forbidden(&path, true), "{path}");
        assert!(!is_forbidden(&path, false), "{path}");
    }
}

/// Folder nazwany ręcznie w menedżerze plików.
#[test]
fn profile_with_a_strange_folder_name_can_be_restored() {
    let old = Computer::new();
    let mut ids = vec!["1.21.4-kopia przed aktualizacją modów sodium i iris 2026"];
    // Windows sam obcina spację na końcu nazwy folderu.
    if cfg!(unix) {
        ids.extend(["1.21.4- kopia ", "1.21.4- "]);
    }
    for id in &ids {
        old.write(&format!("{id}/game/options.txt"), "fov");
    }
    old.save(&ids, true).unwrap();
    let new = Computer::new();
    let chosen: Vec<usize> = (0..ids.len()).collect();
    let restored = new.restore(&old.target(), &chosen).unwrap();
    assert_eq!(restored.profiles.len(), ids.len());
}

#[test]
fn backup_cannot_land_in_the_launcher_folder() {
    let computer = Computer::new();
    computer.write("26.2/game/options.txt", "fov");
    let choice = Choice {
        profiles: vec!["26.2".into()],
        worlds: true,
    };
    let target = computer.paths.game("26.2").join("kopia.whispy");
    let result = save(
        &computer.paths,
        &Settings::default(),
        &target,
        &choice,
        quiet(),
    );
    assert!(matches!(result, Err(AppError::BadTarget(_))));
}

#[test]
#[cfg(unix)]
fn unreadable_profile_does_not_hide_the_others() {
    let computer = Computer::new();
    computer.write("26.2/game/options.txt", "fov");
    computer.write("1.21.4/x", "");
    // Folder gry na dysku, który jest teraz odłączony.
    let game = computer.paths.game("1.21.4");
    accounts::create_link(Path::new("/nie/ma"), &game).unwrap();
    let sizes = sizes(&computer.paths).unwrap();
    let unreadable: Vec<_> = sizes.iter().map(|size| size.unreadable.is_some()).collect();
    assert_eq!(unreadable, [false, true]);
    assert!(computer.save(&["1.21.4"], true).is_err());
}

#[test]
fn names_that_zip_cannot_hold_are_skipped() {
    let computer = Computer::new();
    computer.write("26.2/game/options.txt", "fov");
    computer.write(&format!("26.2/game/{}x", "a/".repeat(70)), "głęboko");
    #[cfg(unix)]
    computer.write("26.2/game/koń\\", "x");
    let saved = computer.save(&["26.2"], true).unwrap();
    assert_eq!(saved.skipped.len(), if cfg!(unix) { 2 } else { 1 });
}

/// Pusty plik też jest chwilą, w której można przerwać.
#[test]
fn restoring_empty_files_can_be_cancelled() {
    let old = Computer::new();
    old.write("26.2/game/a", "");
    old.save(&["26.2"], true).unwrap();
    let new = Computer::new();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let progress = Progress::new(cancel, |_| {});
    let result = restore(&new.paths, &new.store, &old.target(), &all(&[0]), progress);
    assert!(matches!(result, Err(AppError::Cancelled)));
}

#[test]
fn failed_settings_are_reported() {
    let old = Computer::new();
    old.write("26.2/game/options.txt", "fov");
    let language = Language::Pl;
    let settings = Settings {
        language,
        ..Settings::default()
    };
    old.store.update(settings).unwrap();
    old.save(&["26.2"], true).unwrap();
    let new = Computer::new();
    // Na miejscu pliku z ustawieniami stoi folder, więc zapis się nie uda.
    fs::create_dir_all(new.paths.settings().join("x")).unwrap();
    let restored = new.restore(&old.target(), &[0]).unwrap();
    assert!(restored.settings.is_none() && restored.settings_failed);
    assert!(new.restore(&old.target(), &[]).is_err());
    assert_eq!(restored.profiles.len(), 1);
}

#[test]
fn origin_of_mods_is_not_trusted() {
    let old = Computer::new();
    let source = json!({ "projectId": "AANobbMI", "versionId": "v", "title": "Sodium",
        "sha512": "", "channel": "release", "published": "2026", "iconUrl": null, "incompatible": [] });
    let file = old.forge(&[("profiles/0/game/mods/zly.jar", b"x")], |manifest| {
        manifest["profiles"][0]["data"]["mods"] = json!({ "zly.jar": source });
    });
    let restored = old.restore(&file, &[0]).unwrap();
    let data = profiles::Data::load(&old.paths, &restored.profiles[0].id).unwrap();
    assert!(data.mods.is_empty());
}

#[test]
fn progress_only_grows() {
    let computer = Computer::new();
    computer.write("26.2/game/saves/A/x", vec![1; 3_000_000]);
    computer.save(&["26.2"], true).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let progress = Progress::new(CancellationToken::new(), move |percent| {
        sink.lock().unwrap().push(percent);
    });
    let target = computer.target();
    restore(
        &computer.paths,
        &computer.store,
        &target,
        &all(&[0]),
        progress,
    )
    .unwrap();
    let seen = seen.lock().unwrap();
    assert!(seen.len() > 5 && seen.is_sorted() && seen.last() == Some(&99));
}

#[test]
fn chosen_file_gets_the_extension() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name| dir.path().join(name);
    assert_eq!(with_extension(&at("a.WHISPY")), at("a.WHISPY"));
    assert_eq!(with_extension(&at("a 1.2")), at("a 1.2.whispy"));
    fs::write(at("a.whispy"), "").unwrap();
    assert_eq!(with_extension(&at("a")), at("a (2).whispy"));
    for shared in ["/run/user/1000/doc/ab12/a", "/run/flatpak/doc/ab12/a"] {
        assert_eq!(with_extension(Path::new(shared)), Path::new(shared));
    }
    let drive = with_extension(Path::new("/run/media/doc/a"));
    assert_eq!(drive, Path::new("/run/media/doc/a.whispy"));
}

fn patch(file: &Path, change: impl FnOnce(&mut Vec<u8>)) {
    let mut bytes = fs::read(file).unwrap();
    change(&mut bytes);
    fs::write(file, bytes).unwrap();
}

fn find(bytes: &[u8], mark: &[u8]) -> Vec<usize> {
    let windows = bytes.windows(mark.len()).enumerate();
    let found = windows.filter(|(_, window)| *window == mark);
    found.map(|(at, _)| at).collect()
}

const LOCAL: &[u8] = b"PK\x03\x04";
const CENTRAL: &[u8] = b"PK\x01\x02";
const END: usize = 22;

#[test]
fn hostile_archives_are_refused() {
    type Change = fn(&mut Value);
    type Patch = fn(&mut Vec<u8>);
    const A: &str = "profiles/0/game/aa";
    const B: &str = "profiles/0/game/ab";
    let same: Change = |_| {};
    let raw: Patch = |_| {};
    /// Rozmiar pierwszego pliku w obu nagłówkach.
    fn resize(bytes: &mut [u8], size: u32) {
        for (mark, field) in [(LOCAL, 22), (CENTRAL, 24)] {
            let at = find(bytes, mark)[0] + field;
            bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
        }
    }

    let cases: Vec<(&str, &str, Change, Patch)> = vec![
        ("wyjście w górę", "profiles/0/game/../../../x", same, raw),
        ("ścieżka bezwzględna", "/etc/x", same, raw),
        ("pusty człon", "profiles/0/game/a//b", same, raw),
        ("sam folder gry", "profiles/0/game", same, raw),
        ("poza folderem gry", "profiles/0/profile.json", same, raw),
        ("nieznany profil", "profiles/7/game/a", same, raw),
        ("numer z zerem", "profiles/00/game/a", same, raw),
        (
            "plik spoza listy",
            A,
            |m| drop(m["files"].as_array_mut().unwrap().pop()),
            raw,
        ),
        (
            "brak pliku z listy",
            A,
            |m| m["files"][0]["path"] = B.into(),
            raw,
        ),
        (
            "powtórka na liście",
            A,
            |m| m["files"][1] = m["files"][0].clone(),
            raw,
        ),
        (
            "zła suma",
            A,
            |m| m["files"][0]["sha256"] = "00".into(),
            raw,
        ),
        ("zły rozmiar", A, |m| m["files"][0]["size"] = 1.into(), raw),
        (
            "za dużo profili",
            A,
            |m| m["profiles"] = json!(vec![m["profiles"][0].clone(); 1001]),
            raw,
        ),
        (
            "ogromny opis profilu",
            A,
            |m| m["profiles"][0]["data"] = json!(vec![0; 600_000]),
            raw,
        ),
        ("lista bez plików", A, |m| m["files"] = Value::Null, raw),
        (
            "więcej danych niż w nagłówku",
            A,
            |m| m["files"][0]["size"] = 10.into(),
            |bytes| resize(bytes, 10),
        ),
        (
            "mniej danych niż w nagłówku",
            A,
            |m| m["files"][0]["size"] = 5000.into(),
            |bytes| resize(bytes, 5000),
        ),
        ("podstawiony spis ZIP64", A, same, |bytes| {
            let mut locator = b"PK\x06\x07".to_vec();
            locator.resize(20, 0);
            let end = bytes.len() - 22;
            bytes.splice(end..end, locator);
        }),
        ("dane na końcu", A, same, |bytes| bytes.extend(b"dopisek")),
        ("dane na początku", A, same, |bytes| {
            bytes.splice(4..4, *b"dopisek");
        }),
        ("ucięty", A, same, |bytes| bytes.truncate(bytes.len() / 2)),
        ("ucięty o bajt", A, same, |bytes| {
            bytes.truncate(bytes.len() - 1)
        }),
        ("fałszywa liczba wpisów", A, same, |bytes| {
            let end = bytes.len() - END;
            bytes[end + 8..end + 12].fill(0xee);
        }),
        ("powtórzona nazwa w zipie", A, same, |bytes| {
            for at in find(bytes, b"game/zz") {
                bytes[at..at + 7].copy_from_slice(b"game/aa");
            }
        }),
        ("inna nazwa przy pliku", A, same, |bytes| {
            let at = find(bytes, b"game/aa")[0];
            bytes[at + 5] = b'x';
        }),
        ("nakładające się wpisy", A, same, |bytes| {
            let second = find(bytes, CENTRAL)[1];
            bytes[second + 42..second + 46].fill(0);
        }),
        ("szyfrowany", A, same, |bytes| {
            for (mark, field) in [(LOCAL, 6), (CENTRAL, 8)] {
                let at = find(bytes, mark)[0] + field;
                bytes[at] |= 1;
            }
        }),
        ("dowiązanie", A, same, |bytes| {
            let first = find(bytes, CENTRAL)[0];
            // Zapisane na Linuksie, prawa dostępu dowiązania.
            bytes[first + 5] = 3;
            bytes[first + 38..first + 42].copy_from_slice(&(0o120_777_u32 << 16).to_le_bytes());
        }),
    ];
    for (name, path, change, raw) in cases {
        let computer = Computer::new();
        computer.write("1.21.4/game/options.txt", "obecne");
        let before = computer.tree();
        let content = [b'a'; 1000];
        let file = computer.forge(&[(path, &content), ("profiles/0/game/zz", b"zz")], change);
        patch(&file, raw);
        let result = computer.restore(&file, &[0]);
        assert!(
            matches!(result, Err(AppError::BrokenBackup(_))),
            "{name}: {result:?}"
        );
        assert_eq!(computer.tree(), before, "{name}");
        assert!(!computer.paths.profiles().join(".import").exists());
    }
}

#[test]
fn other_files_are_not_backups() {
    let computer = Computer::new();
    let file = computer.target();
    for bytes in [&b""[..], b"PK", b"zwykly tekst, a nie archiwum"] {
        fs::write(&file, bytes).unwrap();
        assert!(matches!(inspect(&file), Err(AppError::NotABackup(_))));
    }
    let mut zip = ZipWriter::new(fs::File::create(&file).unwrap());
    zip.start_file("x", SimpleFileOptions::default()).unwrap();
    zip.finish().unwrap();
    assert!(matches!(inspect(&file), Err(AppError::NotABackup(_))));

    // Nowszy format może mieć zupełnie inną listę.
    computer.forge(&[], |manifest| *manifest = json!({ "format": 2 }));
    assert!(matches!(inspect(&file), Err(AppError::BackupTooNew)));
}

/// Jeden przekłamany bit gdziekolwiek w pliku to albo błąd, albo dokładnie te same dane.
#[test]
fn damaged_bits_are_noticed() {
    let old = Computer::new();
    old.write("26.2/game/saves/A/level.dat", "świat ".repeat(40));
    old.write("26.2/game/mods/a.jar", "udawany mod");
    old.save(&["26.2"], true).unwrap();
    let healthy = fs::read(old.target()).unwrap();
    let expected = old.tree();
    let bits = healthy.len() * 8;
    let mut same = 0;
    // 97 jest względnie pierwsze z 8, więc trafia w różne bity kolejnych bajtów.
    for bit in (0..bits).step_by(97) {
        let mut damaged = healthy.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        fs::write(old.target(), damaged).unwrap();
        let new = Computer::new();
        if new.restore(&old.target(), &[0]).is_ok() {
            let mut tree = new.tree();
            tree.remove("26.2/profile.json");
            let mut described = tree.into_iter().map(|(path, text)| {
                // Uszkodzona nazwa profilu w opisie daje inny folder, ale treść jest cała.
                (path.split_once('/').unwrap().1.to_owned(), text)
            });
            let known: BTreeMap<_, _> = expected
                .iter()
                .map(|(path, text)| (path.split_once('/').unwrap().1, text))
                .collect();
            assert!(
                described.all(|(path, text)| known.get(&*path) == Some(&&text)),
                "bit {bit}"
            );
            same += 1;
        } else {
            assert!(new.tree().is_empty(), "bit {bit}");
        }
    }
    assert!(same < bits / 97, "żadne uszkodzenie nie wyszło na jaw");
}

/// Kopia zapisana pierwszą wersją formatu. Każdy późniejszy launcher musi ją przywrócić.
#[test]
fn first_format_can_always_be_restored() {
    let computer = Computer::new();
    let file = computer.target();
    fs::write(&file, include_bytes!("format-1.whispy")).unwrap();
    let restored = computer.restore(&file, &[0, 1]).unwrap();
    assert_eq!(
        names(&restored),
        [("1.21.4", ""), ("26.2-serwer", "Serwer")]
    );
    assert_eq!(restored.settings.unwrap().language, Language::Pl);
    let tree = computer.tree();
    assert_eq!(tree["1.21.4/game/options.txt"], b"fov:0.5\n");
    assert_eq!(
        tree["26.2-serwer/game/saves/Świat/level.dat"],
        "świat".as_bytes()
    );
    assert_eq!(tree["26.2-serwer/game/mods/a.jar"], b"udawany mod");
}

/// Tworzy powyższą próbkę. Istniejącej nie wolno zastępować, nowy format dostaje nową.
#[test]
#[ignore = "zapisuje plik w kodzie źródłowym"]
fn write_the_sample() {
    let computer = Computer::new();
    computer.write("1.21.4/game/options.txt", "fov:0.5\n");
    let made = profiles::create(&computer.paths, "Serwer", "26.2").unwrap();
    computer.write("26.2-serwer/game/saves/Świat/level.dat", "świat");
    computer.write("26.2-serwer/game/mods/a.jar", "udawany mod");
    let language = Language::Pl;
    let settings = Settings {
        language,
        ..Settings::default()
    };
    computer.store.update(settings).unwrap();
    computer.save(&["1.21.4", &made.id], true).unwrap();
    let sample = format!("src/backup/format-{FORMAT}.whispy");
    let mut file = fs::File::create_new(sample).unwrap();
    file.write_all(&fs::read(computer.target()).unwrap())
        .unwrap();
}

/// Powyżej 4 GB zip używa innych pól. `TMPDIR` musi wskazywać dysk z 15 GB wolnego miejsca.
#[test]
#[ignore = "zapisuje kilkanaście gigabajtów"]
fn files_over_4_gb_survive() {
    use std::io::{Read, Seek, SeekFrom};
    const SIZE: u64 = (4 << 30) + 12_345;
    let computer = Computer::new();
    // Osobno plik pakowany i taki, który trafia do kopii bez zmian.
    for name in ["r.0.0.mca", "kopia.zip"] {
        let path = format!("26.2/game/saves/A/{name}");
        computer.write(&path, "początek");
        let path = computer.paths.profiles().join(path);
        let mut file = fs::File::options().write(true).open(path).unwrap();
        file.set_len(SIZE).unwrap();
        file.seek(SeekFrom::End(-6)).unwrap();
        file.write_all(b"koniec").unwrap();
    }
    computer.save(&["26.2"], true).unwrap();
    assert!(fs::metadata(computer.target()).unwrap().len() > SIZE);
    let restored = computer.restore(&computer.target(), &[0]).unwrap();
    for name in ["r.0.0.mca", "kopia.zip"] {
        let game = computer.paths.game(&restored.profiles[0].id);
        let mut file = fs::File::open(game.join("saves/A").join(name)).unwrap();
        assert_eq!(file.seek(SeekFrom::End(-6)).unwrap(), SIZE - 6);
        let mut end = String::new();
        file.read_to_string(&mut end).unwrap();
        assert_eq!(end, "koniec");
    }
}
