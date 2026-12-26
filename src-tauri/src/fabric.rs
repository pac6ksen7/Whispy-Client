//! Fabric Loader: najnowsze stabilne wydanie i jego biblioteki.

use serde::Deserialize;

use crate::error::{AppError, Result};
use crate::net::Http;

const META: &str = "https://meta.fabricmc.net/v2/versions/loader";

#[derive(Deserialize)]
struct Loader {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub main_class: String,
    pub arguments: Arguments,
    pub libraries: Vec<Library>,
}

#[derive(Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub jvm: Vec<String>,
}

#[derive(Deserialize)]
pub struct Library {
    pub name: String,
    /// Adres repozytorium Maven.
    url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

impl Library {
    /// `grupa:nazwa:wersja[:odmiana]` zamienione na ścieżkę w repozytorium Maven.
    pub fn path(&self) -> Result<String> {
        let parts: Vec<&str> = self.name.split(':').collect();
        let (group, name, version, variant) = match parts[..] {
            [group, name, version] => (group, name, version, String::new()),
            [group, name, version, variant] => (group, name, version, format!("-{variant}")),
            _ => return Err(AppError::Unexpected(format!("biblioteka {}", self.name))),
        };
        let group = group.replace('.', "/");
        Ok(format!(
            "{group}/{name}/{version}/{name}-{version}{variant}.jar"
        ))
    }

    pub fn url(&self) -> Result<String> {
        Ok(format!(
            "{}/{}",
            self.url.trim_end_matches('/'),
            self.path()?
        ))
    }
}

/// Lista zaczyna się od najnowszego wydania.
pub async fn latest_stable(http: &Http) -> Result<String> {
    let loaders: Vec<Loader> = http.json(META).await?;
    loaders
        .into_iter()
        .find(|loader| loader.stable)
        .map(|loader| loader.version)
        .ok_or_else(|| AppError::Unexpected("brak stabilnego Fabric Loadera".into()))
}

pub fn profile_url(game: &str, loader: &str) -> String {
    format!("{META}/{game}/{loader}/profile/json")
}

/// Suma SHA-1. Profil nie podaje jej dla samego loadera, ale leży ona obok pliku na serwerze.
pub async fn sha1(http: &Http, library: &Library) -> Result<String> {
    if let Some(sha1) = &library.sha1 {
        return Ok(sha1.clone());
    }
    let url = format!("{}.sha1", library.url()?);
    let bytes = http.bytes(&url).await?;
    let text = String::from_utf8_lossy(&bytes).trim().to_lowercase();
    if text.len() == 40 && text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(text)
    } else {
        Err(AppError::Unexpected(url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maven_names_become_paths() {
        let library = |name: &str| Library {
            name: name.into(),
            url: "https://maven.fabricmc.net/".into(),
            sha1: None,
            size: None,
        };
        assert_eq!(
            library("net.fabricmc:sponge-mixin:0.17.5+mixin.0.8.7")
                .url()
                .unwrap(),
            "https://maven.fabricmc.net/net/fabricmc/sponge-mixin/0.17.5+mixin.0.8.7/sponge-mixin-0.17.5+mixin.0.8.7.jar"
        );
        assert_eq!(library("a.b:c:1:x").path().unwrap(), "a/b/c/1/c-1-x.jar");
        assert!(library("a:b").path().is_err());
    }
}
