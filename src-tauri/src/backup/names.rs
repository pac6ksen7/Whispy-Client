//! Nazwy plików, które istniały na jednym systemie, a na drugim są niedozwolone.

use std::ffi::OsStr;
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

/// Tyle bajtów mieści nazwa pliku na dyskach Linuksa.
const LONGEST: usize = 255;

/// Najbliższa nazwa, którą przyjmie system. Zwykle ta sama.
pub fn allowed(name: &str, windows: bool) -> String {
    if windows {
        on_windows(name)
    } else {
        shortened(name)
    }
}

fn on_windows(name: &str) -> String {
    let mut name = name.replace(
        |letter: char| letter < ' ' || r#"<>:"/\|?*"#.contains(letter),
        "_",
    );
    if name.ends_with(['.', ' ']) {
        name.pop();
        name.push('_');
    }
    if is_device(&name) {
        name.insert(0, '_');
    }
    name
}

/// Windows traktuje te nazwy jak urządzenia, nawet gdy mają rozszerzenie.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|port| {
        let number = stem.strip_prefix(port).unwrap_or_default();
        let mut letters = number.chars();
        let is_port = letters
            .next()
            .is_some_and(|letter| "123456789¹²³".contains(letter));
        is_port && letters.next().is_none()
    });
    numbered || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
}

/// Windows liczy znaki, a Linux bajty, więc nazwa z polskimi literami może być za długa.
fn shortened(name: &str) -> String {
    if name.len() <= LONGEST {
        return name.to_owned();
    }
    const LONGEST_EXTENSION: usize = 16;
    let dot = name.rfind('.');
    let dot = dot.filter(|dot| name.len() - dot <= LONGEST_EXTENSION);
    let (stem, extension) = name.split_at(dot.unwrap_or(name.len()));
    // Zostaje miejsce na dopisek o kolejnym pliku.
    let end = stem.floor_char_boundary(LONGEST - LONGEST_EXTENSION - extension.len());
    format!("{}{extension}", &stem[..end])
}

/// `nazwa (2).txt`
pub fn numbered(name: &str, number: u32) -> String {
    match name.rfind('.').filter(|dot| *dot > 0) {
        Some(dot) => format!("{} ({number}){}", &name[..dot], &name[dot..]),
        None => format!("{name} ({number})"),
    }
}

/// Tworzy plik albo folder pod pierwszą wolną nazwą. O tym, czy dwie nazwy są takie same,
/// rozstrzyga system plików: Windows nie rozróżnia wielkości liter.
pub fn create<T>(
    folder: &Path,
    name: &str,
    windows: bool,
    make: impl Fn(&Path) -> Result<T>,
) -> Result<(PathBuf, T)> {
    const ATTEMPTS: u32 = 1000;
    let name = allowed(name, windows);
    let mut path = folder.join(&name);
    let mut number = 1;
    loop {
        match make(&path) {
            Ok(made) => return Ok((path, made)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && number < ATTEMPTS => {
                number += 1;
                path = folder.join(numbered(&name, number));
            }
            Err(error) => return Err(error),
        }
    }
}

pub fn is_same(path: &Path, name: &str) -> bool {
    path.file_name() == Some(OsStr::new(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_rules_of_windows() {
        for (name, expected) in [
            ("options.txt", "options.txt"),
            ("Zażółć gęślą.zip", "Zażółć gęślą.zip"),
            ("a:b?c.json", "a_b_c.json"),
            ("x\\y", "x_y"),
            ("kropka.", "kropka_"),
            ("spacja ", "spacja_"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("com¹.log", "_com¹.log"),
            ("COM10", "COM10"),
            ("console", "console"),
        ] {
            assert_eq!(allowed(name, true), expected);
        }
        assert_eq!(allowed("a:b?c.json", false), "a:b?c.json");
    }

    #[test]
    fn long_names_fit_on_linux() {
        let long = format!("{}.json", "ż".repeat(200));
        let short = allowed(&long, false);
        assert!(short.len() <= LONGEST - 8 && short.ends_with("ż.json"));
        assert_eq!(allowed(&long, true), long);
    }

    #[test]
    fn taken_names_get_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name| {
            let made = create(dir.path(), name, true, |path| std::fs::create_dir(path));
            made.unwrap().0
        };
        assert!(is_same(&make("a:b"), "a_b"));
        assert!(is_same(&make("a?b"), "a_b (2)"));
        assert!(is_same(&make("a?b.txt"), "a_b.txt"));
        assert!(is_same(&make("a*b.txt"), "a_b (2).txt"));
    }
}
