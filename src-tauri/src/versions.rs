/// Obsługiwane wersje gry, od najnowszej. To jedyne miejsce, w którym się je zmienia.
pub const SUPPORTED: [&str; 3] = ["26.2", "1.21.11", "1.21.4"];

pub fn is_supported(version: &str) -> bool {
    SUPPORTED.contains(&version)
}

/// Mod `whispy-start` wbudowany w launcher: nazwa pliku i treść. Jeden plik obsługuje całe 1.21.
pub fn start_mod(version: &str) -> (&'static str, &'static [u8]) {
    macro_rules! jar {
        ($name:literal) => {
            (
                concat!("whispy-start-", $name, ".jar"),
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../mod/",
                    $name,
                    "/build/libs/whispy-start-",
                    $name,
                    ".jar"
                )) as &[u8],
            )
        };
    }
    if version.starts_with("1.21.") {
        jar!("1.21")
    } else {
        jar!("26.2")
    }
}
