//! Formaty plików Mojang: lista wersji, wersja gry, zasoby i Java.

use std::collections::HashMap;

use serde::Deserialize;

pub const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
/// Lista wydań Javy, z której korzysta oficjalny launcher.
pub const JAVA_LIST: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const ASSETS: &str = "https://resources.download.minecraft.net";

/// Nazwa systemu w liście Javy. Launcher działa tylko na x86_64.
pub const JAVA_PLATFORM: &str = if cfg!(windows) {
    "windows-x64"
} else {
    "linux"
};
const OS_NAME: &str = if cfg!(windows) { "windows" } else { "linux" };

#[derive(Deserialize)]
pub struct Manifest {
    pub versions: Vec<ManifestEntry>,
}

#[derive(Deserialize)]
pub struct ManifestEntry {
    pub id: String,
    pub url: String,
    pub sha1: String,
}

#[derive(Deserialize)]
pub struct Download {
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub arguments: Arguments,
    pub asset_index: Named,
    pub downloads: Client,
    pub java_version: JavaVersion,
    pub libraries: Vec<Library>,
    pub logging: Option<Logging>,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Deserialize)]
pub struct Arguments {
    pub game: Vec<Argument>,
    pub jvm: Vec<Argument>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Always(String),
    Conditional { rules: Vec<Rule>, value: Values },
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Values {
    One(String),
    Many(Vec<String>),
}

impl Argument {
    /// Argumenty potrzebne w tym systemie.
    pub fn values(&self) -> &[String] {
        match self {
            Self::Always(value) => std::slice::from_ref(value),
            Self::Conditional { rules, .. } if !allowed(rules) => &[],
            Self::Conditional { value, .. } => match value {
                Values::One(value) => std::slice::from_ref(value),
                Values::Many(values) => values,
            },
        }
    }
}

/// Plik do pobrania, który ma też własną nazwę.
#[derive(Deserialize)]
pub struct Named {
    pub id: String,
    #[serde(flatten)]
    pub file: Download,
}

#[derive(Deserialize)]
pub struct Client {
    pub client: Download,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Deserialize)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Deserialize)]
pub struct LoggingClient {
    /// Argument Javy ze ścieżką do pliku w miejscu `${path}`.
    pub argument: String,
    pub file: Named,
}

#[derive(Deserialize)]
pub struct Library {
    /// `grupa:nazwa:wersja[:odmiana]`
    pub name: String,
    pub downloads: LibraryDownloads,
    #[serde(default)]
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<Artifact>,
}

#[derive(Deserialize)]
pub struct Artifact {
    pub path: String,
    #[serde(flatten)]
    pub file: Download,
}

#[derive(Deserialize)]
pub struct Rule {
    action: Action,
    os: Option<Os>,
    /// Dodatki, z których launcher nie korzysta, na przykład wersja demonstracyjna.
    features: Option<serde_json::Value>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Allow,
    Disallow,
}

#[derive(Deserialize)]
struct Os {
    name: Option<String>,
    arch: Option<String>,
}

impl Rule {
    fn matches(&self) -> bool {
        self.features.is_none()
            && self.os.as_ref().is_none_or(|os| {
                os.name.as_deref().is_none_or(|name| name == OS_NAME)
                    && os.arch.as_deref().is_none_or(|arch| arch == "x86_64")
            })
    }
}

/// Ostatnia pasująca reguła decyduje. Bez reguł zgoda jest zawsze.
fn allowed(rules: &[Rule]) -> bool {
    rules
        .iter()
        .rfind(|rule| rule.matches())
        .map_or(rules.is_empty(), |rule| rule.action == Action::Allow)
}

impl Library {
    pub fn is_needed(&self) -> bool {
        allowed(&self.rules)
    }
}

#[derive(Deserialize)]
pub struct AssetIndex {
    pub objects: HashMap<String, Asset>,
}

#[derive(Deserialize)]
pub struct Asset {
    pub hash: String,
    pub size: u64,
}

impl Asset {
    pub fn path(&self) -> String {
        format!("assets/objects/{}/{}", self.prefix(), self.hash)
    }

    pub fn url(&self) -> String {
        format!("{ASSETS}/{}/{}", self.prefix(), self.hash)
    }

    fn prefix(&self) -> &str {
        self.hash.get(..2).unwrap_or_default()
    }
}

/// System → składnik (na przykład `java-runtime-epsilon`) → wydania.
pub type JavaList = HashMap<String, HashMap<String, Vec<JavaRelease>>>;

#[derive(Deserialize)]
pub struct JavaRelease {
    pub manifest: Download,
    pub version: JavaName,
}

#[derive(Deserialize)]
pub struct JavaName {
    pub name: String,
}

#[derive(Deserialize)]
pub struct JavaManifest {
    pub files: HashMap<String, JavaFile>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum JavaFile {
    File {
        downloads: JavaDownloads,
        #[serde(default)]
        executable: bool,
    },
    Directory,
    Link {
        target: String,
    },
}

#[derive(Deserialize)]
pub struct JavaDownloads {
    pub raw: Download,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(rules: &str) -> Library {
        serde_json::from_str(&format!(
            r#"{{"name":"a:b:1","downloads":{{}},"rules":{rules}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn rules_pick_libraries_for_this_system() {
        let other = if cfg!(windows) { "linux" } else { "windows" };
        assert!(library("[]").is_needed());
        let allow = |os: &str| format!(r#"[{{"action":"allow","os":{{"name":"{os}"}}}}]"#);
        assert!(library(&allow(OS_NAME)).is_needed());
        assert!(!library(&allow(other)).is_needed());
        assert!(!library(&allow("osx")).is_needed());
        let except = r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#;
        assert!(library(except).is_needed());
    }

    #[test]
    fn optional_features_are_never_passed_to_the_game() {
        let arguments: Vec<Argument> = serde_json::from_str(
            r#"["--username",
                {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"},
                {"rules":[{"action":"allow","os":{"arch":"x86"}}],"value":"-Xss1M"},
                {"rules":[{"action":"allow","os":{"arch":"x86_64"}}],"value":["-a","-b"]}]"#,
        )
        .unwrap();
        let values: Vec<_> = arguments.iter().flat_map(Argument::values).collect();
        assert_eq!(values, ["--username", "-a", "-b"]);
    }

    #[test]
    fn reads_java_files() {
        let manifest: JavaManifest = serde_json::from_str(
            r#"{"files":{
                "bin":{"type":"directory"},
                "bin/java":{"type":"file","executable":true,"downloads":{
                    "lzma":{"sha1":"a","size":1,"url":"u"},"raw":{"sha1":"b","size":2,"url":"w"}}},
                "legal/x":{"type":"link","target":"../java.base/x"}}}"#,
        )
        .unwrap();
        assert!(matches!(
            &manifest.files["bin/java"],
            JavaFile::File { downloads, executable: true } if downloads.raw.sha1 == "b"
        ));
        assert!(matches!(&manifest.files["legal/x"], JavaFile::Link { .. }));
    }
}
