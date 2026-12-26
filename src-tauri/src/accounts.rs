//! Konta In-Game Account Switchera i zapamiętana weryfikacja. Launcher nie czyta plików kont,
//! tylko pokazuje je wszystkim profilom w jednym miejscu.

use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::disk::rename;
use crate::error::{AppError, Result};
use crate::paths::Paths;

/// Tak nazywa swój folder In-Game Account Switcher. Kopie profili muszą go pomijać.
pub const FOLDER: &str = "_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE";

/// Kto uruchamia grę. Bez tokenu, bo loguje dopiero In-Game Account Switcher.
#[derive(Debug, Deserialize, PartialEq)]
pub struct Player {
    pub name: String,
    pub uuid: String,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            name: "Player".into(),
            // Taki identyfikator sama gra nadaje nickowi „Player” bez logowania.
            uuid: "a01e3843-e521-3998-958a-f459800e4d11".into(),
        }
    }
}

impl Player {
    /// Plik leży na dysku, a jego treść trafia do polecenia, więc sprawdzamy znaki.
    fn is_valid(&self) -> bool {
        let name = (1..=16).contains(&self.name.len())
            && self
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        let uuid = self.uuid.len() == 36
            && self.uuid.char_indices().all(|(index, letter)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    letter == '-'
                } else {
                    letter.is_ascii_hexdigit()
                }
            });
        name && uuid
    }
}

/// Zapisuje go `whispy-start`, gdy serwer Minecrafta potwierdzi, że konto ma grę.
pub fn verified_path(paths: &Paths) -> std::path::PathBuf {
    paths.accounts().join("verified.json")
}

/// Ostatnio zweryfikowane konto, a przed pierwszym logowaniem nick zastępczy.
pub fn player(paths: &Paths) -> Player {
    fs::read(verified_path(paths))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Player>(&bytes).ok())
        .filter(Player::is_valid)
        .unwrap_or_default()
}

/// Podstawia wspólny folder kont pod folder gry. Musi się to stać przed jej startem.
pub fn share(paths: &Paths, game: &Path) -> Result<()> {
    let shared = paths.accounts().join("igas");
    create_private(&shared)?;
    let link = game.join(FOLDER);
    if fs::canonicalize(&link)
        .is_ok_and(|current| fs::canonicalize(&shared).is_ok_and(|s| s == current))
    {
        return keep_private(&[&paths.accounts(), &shared]);
    }
    if let Err(error) = replace(&link, &shared) {
        // Bez dowiązania gra działa, tylko ten profil ma osobną listę kont.
        tracing::warn!("konta w {} nie są wspólne: {error}", link.display());
    }
    keep_private(&[&paths.accounts(), &shared])
}

/// Folder przywrócony z kopii albo utworzony przez grę mógłby być widoczny dla innych osób.
fn keep_private(folders: &[&Path]) -> Result<()> {
    #[cfg(unix)]
    for folder in folders {
        use std::os::unix::fs::PermissionsExt;
        let private = fs::Permissions::from_mode(0o700);
        // Dysk bez uniksowych praw nie może zablokować gry.
        if let Err(error) = fs::set_permissions(folder, private) {
            tracing::warn!("uprawnienia {}: {error}", folder.display());
        }
    }
    #[cfg(windows)]
    let _ = folders;
    Ok(())
}

fn replace(link: &Path, shared: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(link) {
        Ok(found) if found.file_type().is_symlink() => remove_link(link)?,
        // Prawdziwy folder powstał w grze uruchomionej poza launcherem. Kont nie wolno zgubić.
        Ok(_) if fs::read_dir(shared)?.next().is_none() => {
            fs::remove_dir(shared)?;
            return rename(link, shared).and_then(|()| create_link(shared, link));
        }
        Ok(_) => fs::remove_dir(link)?,
        Err(_) => {}
    }
    create_link(shared, link)
}

fn create_private(folder: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(folder)
        .map_err(|error| AppError::file(folder, error))
}

#[cfg(unix)]
pub fn create_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(unix)]
fn remove_link(link: &Path) -> std::io::Result<()> {
    fs::remove_file(link)
}

/// Zwykłe dowiązanie wymaga na Windowsie uprawnień administratora, a połączenie folderów nie.
#[cfg(windows)]
pub fn create_link(target: &Path, link: &Path) -> std::io::Result<()> {
    junction::create(target, link)
}

/// Kopiuje dowiązanie `from`, które prowadzi do `target`.
#[cfg(unix)]
pub fn copy_link(_from: &Path, target: &Path, link: &Path) -> std::io::Result<()> {
    create_link(target, link)
}

/// Połączenie folderów nie zna ścieżek względnych ani plików.
#[cfg(windows)]
pub fn copy_link(from: &Path, target: &Path, link: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    if fs::metadata(from)?.is_dir() {
        symlink_dir(target, link).or_else(|_| {
            let above = from.parent().unwrap_or(from);
            create_link(&above.join(target), link)
        })
    } else {
        symlink_file(target, link).or_else(|_| fs::copy(from, link).map(|_| ()))
    }
}

#[cfg(windows)]
fn remove_link(link: &Path) -> std::io::Result<()> {
    fs::remove_dir(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        _dir: tempfile::TempDir,
        paths: Paths,
        game: std::path::PathBuf,
        shared: std::path::PathBuf,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path().join("dane")).unwrap();
        let game = paths.game("a");
        fs::create_dir_all(&game).unwrap();
        let shared = paths.accounts().join("igas");
        Setup {
            _dir: dir,
            paths,
            game,
            shared,
        }
    }

    #[test]
    fn profiles_see_the_same_accounts() {
        let Setup {
            _dir,
            paths,
            game,
            shared,
        } = setup();
        let other = paths.game("b");
        fs::create_dir_all(&other).unwrap();
        for folder in [&game, &other, &game] {
            share(&paths, folder).unwrap();
        }
        fs::write(game.join(FOLDER).join("konto"), "x").unwrap();
        assert!(other.join(FOLDER).join("konto").exists());
        assert!(shared.join("konto").exists());
    }

    #[test]
    fn existing_accounts_are_never_lost() {
        let Setup {
            _dir,
            paths,
            game,
            shared,
        } = setup();
        let own = game.join(FOLDER);
        fs::create_dir(&own).unwrap();
        fs::write(own.join("konto"), "pierwsze").unwrap();
        share(&paths, &game).unwrap();
        assert_eq!(fs::read(shared.join("konto")).unwrap(), b"pierwsze");
        assert!(fs::symlink_metadata(&own).unwrap().is_symlink());

        // Drugi profil ma już inne konta. Zostają na miejscu.
        let other = paths.game("b").join(FOLDER);
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("konto"), "drugie").unwrap();
        share(&paths, &paths.game("b")).unwrap();
        assert_eq!(fs::read(other.join("konto")).unwrap(), b"drugie");
        assert_eq!(fs::read(shared.join("konto")).unwrap(), b"pierwsze");
    }

    #[test]
    fn player_comes_only_from_a_valid_file() {
        let Setup { _dir, paths, .. } = setup();
        assert_eq!(player(&paths), Player::default());
        create_private(&paths.accounts()).unwrap();
        let write = |text: &str| fs::write(verified_path(&paths), text).unwrap();
        write(r#"{"name":"Ala_1","uuid":"a01e3843-e521-3998-958a-f459800e4d11","verifiedAt":"x"}"#);
        assert_eq!(player(&paths).name, "Ala_1");
        write(r#"{"name":"--demo x","uuid":"a01e3843-e521-3998-958a-f459800e4d11"}"#);
        assert_eq!(player(&paths), Player::default());
        write(r#"{"name":"Ala","uuid":"../../x"}"#);
        assert_eq!(player(&paths), Player::default());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_open_accounts() {
        use std::os::unix::fs::PermissionsExt;
        let Setup {
            _dir,
            paths,
            game,
            shared,
        } = setup();
        share(&paths, &game).unwrap();
        for folder in [paths.accounts(), shared] {
            let mode = fs::metadata(folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }
}
