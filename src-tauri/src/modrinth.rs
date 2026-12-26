//! Modrinth API v2: <https://docs.modrinth.com/api/>.

use std::collections::HashMap;

use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::net::Http;

const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Release,
    Beta,
    Alpha,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub version_type: Channel,
    /// Data w zapisie ISO 8601, więc kolejność alfabetyczna to kolejność w czasie.
    pub date_published: String,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dependency {
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct File {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub hashes: Hashes,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Hashes {
    pub sha512: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub icon_url: Option<String>,
}

/// Czego szuka użytkownik.
#[derive(Debug, Deserialize)]
pub struct Query {
    text: String,
    category: Option<String>,
    sort: Sort,
    offset: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Sort {
    Relevance,
    Downloads,
    Newest,
    Updated,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Page {
    pub hits: Vec<Hit>,
    #[serde(rename(serialize = "total"))]
    total_hits: u32,
}

/// Mod na liście wyników.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Hit {
    project_id: String,
    title: String,
    author: String,
    description: String,
    downloads: u64,
    icon_url: Option<String>,
}

impl Version {
    pub fn file(&self) -> Result<&File> {
        self.files
            .iter()
            .find(|file| file.primary)
            .or_else(|| self.files.first())
            .ok_or_else(|| AppError::Unexpected(format!("wydanie {} bez pliku", self.id)))
    }

    /// Projekty, bez których to wydanie nie działa.
    pub fn required(&self) -> impl Iterator<Item = &str> {
        self.related("required")
    }

    /// Projekty, z którymi według autora to wydanie nie działa.
    pub fn incompatible(&self) -> impl Iterator<Item = &str> {
        self.related("incompatible")
    }

    fn related(&self, kind: &'static str) -> impl Iterator<Item = &str> {
        self.dependencies
            .iter()
            .filter(move |dependency| dependency.dependency_type == kind)
            .filter_map(|dependency| dependency.project_id.as_deref())
    }
}

fn address(path: &str, query: &[(&str, String)]) -> Result<String> {
    Url::parse_with_params(&format!("{API}/{path}"), query)
        .map(String::from)
        .map_err(|e| AppError::Unexpected(format!("{path}: {e}")))
}

/// Wydania dla Fabric i dokładnie tej wersji gry: najpierw stabilne, w nich od najnowszego.
pub async fn versions(http: &Http, project: &str, game: &str) -> Result<Vec<Version>> {
    let query = [
        ("loaders", r#"["fabric"]"#.to_owned()),
        ("game_versions", format!(r#"["{game}"]"#)),
        ("include_changelog", "false".to_owned()),
    ];
    let url = address(&format!("project/{project}/version"), &query)?;
    let mut versions: Vec<Version> = http.json(&url).await?;
    versions.sort_by(|a, b| {
        (a.version_type.cmp(&b.version_type)).then_with(|| b.date_published.cmp(&a.date_published))
    });
    Ok(versions)
}

pub async fn projects(http: &Http, ids: &[String]) -> Result<Vec<Project>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids = serde_json::to_string(ids)?;
    http.json(&address("projects", &[("ids", ids)])?).await
}

/// Mody dla Fabric i dokładnie tej wersji gry, bez tych, które działają tylko na serwerze.
pub async fn search(http: &Http, game: &str, query: Query) -> Result<Page> {
    const PAGE: u32 = 20;
    let mut facets = vec![
        ["project_type:mod".to_owned()],
        ["categories:fabric".to_owned()],
        [format!("versions:{game}")],
        ["environment!=server_only".to_owned()],
        ["environment!=dedicated_server_only".to_owned()],
    ];
    facets.extend(query.category.map(|name| [format!("categories:{name}")]));
    let sort = serde_json::to_value(query.sort)?;
    let query = [
        ("query", query.text),
        ("facets", serde_json::to_string(&facets)?),
        ("index", sort.as_str().unwrap_or_default().to_owned()),
        ("offset", query.offset.to_string()),
        ("limit", PAGE.to_string()),
    ];
    http.json(&address("search", &query)?).await
}

/// Pyta o wiele plików naraz. Kluczem w pytaniu i w odpowiedzi jest suma SHA-512.
#[derive(Serialize)]
struct Hashes512<'a> {
    hashes: &'a [String],
    algorithm: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    loaders: Option<[&'static str; 1]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_versions: Option<[&'a str; 1]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version_types: Option<&'a [Channel]>,
}

/// Rozpoznaje pliki. W odpowiedzi nie ma tych, których Modrinth nie zna.
pub async fn identify(http: &Http, hashes: &[String]) -> Result<HashMap<String, Version>> {
    let body = Hashes512 {
        hashes,
        algorithm: "sha512",
        loaders: None,
        game_versions: None,
        version_types: None,
    };
    by_hash(http, "version_files", &body).await
}

/// Najnowsze wydania modów, z których pochodzą te pliki. Bez `channels` także wydania alfa.
pub async fn latest(
    http: &Http,
    hashes: &[String],
    game: &str,
    channels: Option<&[Channel]>,
) -> Result<HashMap<String, Version>> {
    let body = Hashes512 {
        hashes,
        algorithm: "sha512",
        loaders: Some(["fabric"]),
        game_versions: Some([game]),
        version_types: channels,
    };
    by_hash(http, "version_files/update", &body).await
}

async fn by_hash(
    http: &Http,
    path: &str,
    body: &Hashes512<'_>,
) -> Result<HashMap<String, Version>> {
    if body.hashes.is_empty() {
        return Ok(HashMap::new());
    }
    http.post(&format!("{API}/{path}"), body).await
}
