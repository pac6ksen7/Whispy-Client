//! Ustawienia Javy: sposób odśmiecania pamięci i własne argumenty użytkownika.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

const G1: [&str; 6] = [
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+UseG1GC",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:G1HeapRegionSize=32M",
];
/// Od tej Javy nagłówki obiektów mogą zajmować mniej pamięci.
const MODERN: u32 = 25;

/// Który sposób odśmiecania pamięci wybrał użytkownik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Collector {
    /// ZGC, a gdy pamięci albo wątków jest mało, G1. W pomiarach podczas lotu przez nowe tereny
    /// ZGC zatrzymywał grę najwyżej na 6 ms, a G1 na 37 ms, ale zajmował dwa razy więcej pamięci.
    #[default]
    Auto,
    G1,
    Zgc,
}

/// Argumenty odśmiecania i na końcu własne, bo Java bierze ostatnią wartość.
/// `roomy` mówi, czy komputer ma zapas pamięci i wątków.
pub fn arguments(collector: Collector, own: &str, java: u32, roomy: bool) -> Result<Vec<String>> {
    let own = split(own)?;
    let chosen = |flag: &String| flag.starts_with("-XX:+Use") && flag.ends_with("GC");
    // Dwa sposoby odśmiecania naraz nie pozwalają Javie wystartować.
    let mut args = if own.iter().any(chosen) {
        Vec::new()
    } else {
        flags(collector, java, roomy, zgc_works())
    };
    args.extend(own);
    Ok(args)
}

fn flags(collector: Collector, java: u32, roomy: bool, zgc_works: bool) -> Vec<String> {
    let is_modern = java >= MODERN;
    let zgc = match collector {
        Collector::Auto => roomy && zgc_works,
        Collector::G1 => false,
        Collector::Zgc => zgc_works,
    };
    let mut flags = if !zgc {
        G1.to_vec()
    } else if is_modern {
        vec!["-XX:+UseZGC"]
    } else {
        // W Javie 21 odmiana, która osobno traktuje młode obiekty, nie jest jeszcze domyślna.
        vec!["-XX:+UseZGC", "-XX:+ZGenerational"]
    };
    if is_modern {
        flags.push("-XX:+UseCompactObjectHeaders");
    }
    flags.into_iter().map(str::to_owned).collect()
}

/// ZGC potrzebuje Windowsa 10 w wersji 1803 albo nowszego.
fn zgc_works() -> bool {
    const WINDOWS_1803: u32 = 17134;
    !cfg!(windows)
        || sysinfo::System::kernel_version()
            .and_then(|build| build.parse::<u32>().ok())
            .is_some_and(|build| build >= WINDOWS_1803)
}

/// Dzieli wpisany tekst na argumenty. Spacje zostają tylko w cudzysłowie.
pub fn split(text: &str) -> Result<Vec<String>> {
    /// Windows ogranicza długość całego polecenia, a sama gra zajmuje z niego większość.
    const LONGEST: usize = 2000;
    if text.len() > LONGEST {
        return Err(AppError::BadJavaArgs);
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for letter in text.chars().chain([' ']) {
        match letter {
            '"' => quoted = !quoted,
            letter if letter.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            letter => current.push(letter),
        }
    }
    if quoted || !args.iter().all(|arg| is_allowed(arg)) {
        return Err(AppError::BadJavaArgs);
    }
    Ok(args)
}

/// Argument bez `-` Java uznałaby za nazwę programu. Pamięć ma jedno miejsce: suwak.
fn is_allowed(arg: &str) -> bool {
    let is_memory = ["-Xmx", "-Xms", "-XX:MaxHeapSize", "-XX:MaxRAM"];
    let replaces_game = [
        "-jar",
        "-cp",
        "-classpath",
        "--class-path",
        "-m",
        "--module",
    ];
    let name = arg.split('=').next().unwrap_or_default();
    arg.starts_with('-')
        && !is_memory.iter().any(|start| arg.starts_with(start))
        && !replaces_game.contains(&name)
}

/// Opcje, które biorą samą liczbę. Inne, na przykład `-XX:VMOptionsFile=1`, uznałyby ją
/// za nazwę pliku z kopii.
const NUMERIC: [&str; 13] = [
    "ConcGCThreads",
    "G1HeapRegionSize",
    "G1MixedGCCountTarget",
    "G1NewSizePercent",
    "G1MaxNewSizePercent",
    "G1ReservePercent",
    "InitiatingHeapOccupancyPercent",
    "MaxGCPauseMillis",
    "MaxTenuringThreshold",
    "ParallelGCThreads",
    "ReservedCodeCacheSize",
    "SoftMaxHeapSize",
    "SurvivorRatio",
];

/// Czy argumenty tylko coś przełączają albo ustawiają liczbę. Inne potrafią uruchomić dowolny
/// program, więc launcher nie bierze ich sam z cudzej kopii.
pub fn are_harmless(text: &str) -> bool {
    split(text).is_ok_and(|args| args.iter().all(|arg| is_harmless(arg)))
}

fn is_harmless(arg: &str) -> bool {
    let is_name =
        |name: &str| !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric());
    let is_number = |value: &str| {
        let digits = value.trim_end_matches(['k', 'K', 'm', 'M', 'g', 'G']);
        value.len() - digits.len() <= 1
            && !digits.is_empty()
            && digits.bytes().all(|digit| digit.is_ascii_digit())
    };
    if let Some(size) = arg.strip_prefix("-Xss").or(arg.strip_prefix("-Xmn")) {
        return is_number(size);
    }
    let Some(flag) = arg.strip_prefix("-XX:") else {
        return false;
    };
    match flag.split_once('=') {
        Some((name, value)) => NUMERIC.contains(&name) && is_number(value),
        None => flag.strip_prefix(['+', '-']).is_some_and(is_name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(collector: Collector, own: &str, java: u32) -> String {
        arguments(collector, own, java, true).unwrap().join(" ")
    }

    #[test]
    fn automatic_depends_on_the_computer() {
        let auto = |java, roomy| flags(Collector::Auto, java, roomy, true).join(" ");
        assert_eq!(auto(21, false), G1.join(" "));
        assert!(auto(25, false).contains("UseG1GC"));
        assert_eq!(auto(21, true), "-XX:+UseZGC -XX:+ZGenerational");
        let modern = "-XX:+UseZGC -XX:+UseCompactObjectHeaders";
        assert_eq!(joined(Collector::Auto, "", 25), modern);
        assert_eq!(joined(Collector::Zgc, "", 25), modern);
        let older = "-XX:+UseZGC -XX:+ZGenerational";
        assert_eq!(joined(Collector::Zgc, "", 21), older);
        assert!(joined(Collector::G1, "", 25).contains("UseG1GC"));
    }

    #[test]
    fn old_windows_gets_g1() {
        for collector in [Collector::Auto, Collector::Zgc] {
            assert!(flags(collector, 25, true, false).contains(&"-XX:+UseG1GC".into()));
        }
    }

    #[test]
    fn own_arguments_come_last() {
        let own = r#"  -Da="b c"   -XX:+UseStringDeduplication "#;
        let args = arguments(Collector::G1, own, 21, true).unwrap();
        assert_eq!(args[6..], ["-Da=b c", "-XX:+UseStringDeduplication"]);
        let own = "-XX:+UseParallelGC";
        assert_eq!(joined(Collector::Zgc, own, 25), own);
    }

    #[test]
    fn arguments_that_break_the_start_are_refused() {
        for bad in [
            "Xss2M",
            "-Da=\"b",
            "-Xmx8G",
            "-Dx=1 -Xms2G",
            "-XX:MaxRAMPercentage=80",
            "-cp x.jar",
            "-jar",
            "@plik",
        ] {
            let result = split(bad);
            assert!(matches!(result, Err(AppError::BadJavaArgs)), "{bad}");
        }
        assert!(split(" \n ").unwrap().is_empty());
    }

    #[test]
    fn only_switches_and_numbers_are_harmless() {
        let good = "-XX:+UseStringDeduplication -XX:-UsePerfData -XX:MaxGCPauseMillis=30 -Xss2M";
        assert!(are_harmless(good));
        assert!(are_harmless(""));
        for bad in [
            "-XX:OnError=program",
            "-XX:OnOutOfMemoryError=\"rm x\"",
            "-XX:Flags=plik",
            "-XX:Flags=1",
            "-XX:VMOptionsFile=1",
            "-XX:JVMCILibPath=1",
            "-javaagent:x.jar",
            "-Dfabric.addMods=x.jar",
            "-Xss2MM",
            "-XX:+",
            "-XX:+A -Xbootclasspath/a:x.jar",
        ] {
            assert!(!are_harmless(bad), "{bad}");
        }
    }
}
