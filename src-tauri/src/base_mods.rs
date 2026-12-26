//! Mody podstawowe, wspólne dla wszystkich profili jednej wersji gry.

use std::collections::HashSet;
use std::path::Path;

use futures_util::future::try_join_all;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::fabric_mod::Platform;
use crate::net::{Http, save};
use crate::paths::safe_join;
use crate::resolve::{self, Setting};

/// In-Game Account Switcher. Bez niego nie da się zalogować w grze.
pub const ACCOUNTS: &str = "cudtvDnd";
/// Identyfikatory projektów na Modrinth. Wymagane przez nie mody dochodzą same, a te bez wydania
/// dla którejś wersji gry są w niej pomijane. Zmiana listy sama aktualizuje pobrane wersje gry.
const BASE: [&str; 29] = [
    "AANobbMI", // Sodium
    "PtjYWJkn", // Sodium Extra
    "Bh37bMuy", // Reese's Sodium Options
    ACCOUNTS, "zV5r3pPn", // 3D Skin Layers
    "EsAfCjCV", // AppleSkin
    "g96Z4WVZ", // BadOptimizations
    "M08ruV16", // Bobby
    "UIexcMP1", // Borderless Fullscreen
    "89Wsn8GD", // Capes
    "Wnxd13zP", // Clumps
    "LQ3K71Q1", // Dynamic FPS
    "NNAgCjsB", // Entity Culling
    "uXXizFIs", // FerriteCore
    "g4pR0Fmy", // Freelook
    "wdLuzzEP", // Gamma Utils
    "5ZwdcRci", // ImmediatelyFast
    "fQEb0iXm", // Krypton
    "gvQqBUqZ", // Lithium
    "mOgUt4GM", // Mod Menu
    "QdG47OkI", // Model Gap Fix
    "nmDcB62a", // ModernFix
    "8qkXwOnk", // More Chat History
    "qQyHxfxd", // No Chat Reports
    "ZP7xHXtw", // Remove Reloading Screen
    "2M01OLQq", // Shulker Box Tooltip
    "kYuIpRLv", // Wavey Capes
    "lvqPItJV", // Widgets
    "w7ThoJFB", // Zoomify
];

/// Lista modów, z którą pobrano wersję gry. Po niej widać, że launcher ma już inną.
pub fn list() -> Vec<String> {
    BASE.map(String::from).into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BaseMod {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub version_id: String,
    pub version: String,
    pub file: String,
    pub sha512: String,
    pub size: u64,
}

#[derive(Debug, Default)]
pub struct Selection {
    pub mods: Vec<BaseMod>,
    /// Nazwy modów, które nie mają zgodnego wydania.
    pub missing: Vec<String>,
}

/// Wybiera wydania, sprawdza je i zapisuje w `folder`. Nie rusza plików, które już tam są.
pub async fn install(
    http: &Http,
    folder: &Path,
    game: &str,
    platform: &Platform,
) -> Result<Selection> {
    let roots = list();
    let versions = roots.iter().map(|id| resolve::candidates(http, id, game));
    let versions = try_join_all(versions).await?;
    let found = roots.iter().cloned().zip(versions).collect();
    let found = resolve::with_required(http, game, found, &HashSet::new()).await?;
    let setting = Setting {
        platform,
        present: Vec::new(),
        known: Vec::new(),
        may_skip: true,
    };
    let load = |file| resolve::load(http, folder, file);
    let chosen = resolve::select(found, &roots, &setting, load).await?;

    let mut selection = Selection {
        mods: Vec::new(),
        missing: chosen.missing,
    };
    for picked in chosen.picked {
        let file = picked.version.file()?;
        save(&safe_join(folder, &file.filename)?, &picked.loaded.bytes)?;
        selection.mods.push(BaseMod {
            project_id: picked.project.id,
            slug: picked.project.slug,
            title: picked.project.title,
            version: picked.loaded.info.version.short().to_owned(),
            file: file.filename.clone(),
            sha512: file.hashes.sha512.clone(),
            size: picked.loaded.bytes.len() as u64,
            version_id: picked.version.id,
        });
    }
    Ok(selection)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prawdziwe pliki z Modrinth. Uruchamiane osobno: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "pobiera pliki z internetu"]
    async fn real_mods_fit_together() {
        let http = Http::new();
        let loader = crate::fabric::latest_stable(&http).await.unwrap();
        for (game, java) in [("26.2", 25), ("1.21.11", 21), ("1.21.4", 21)] {
            let folder = tempfile::tempdir_in(".").unwrap();
            let platform = Platform::new(game, &loader, java);
            let selection = install(&http, folder.path(), game, &platform)
                .await
                .unwrap();
            for item in &selection.mods {
                println!("{game}: {} {}", item.title, item.version);
            }
            println!("{game}: brakuje {:?}", selection.missing);
            let without = ["Model Gap Fix", "ModernFix"];
            assert!(
                selection
                    .missing
                    .iter()
                    .all(|title| without.contains(&&**title))
            );
            assert!(selection.mods.len() + selection.missing.len() >= BASE.len());
        }
    }
}
