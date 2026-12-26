//! Odczyt `fabric.mod.json` i sprawdzanie zgodności modów według reguł Fabric Loadera.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use crate::error::{AppError, Result};

/// Wersja moda. Napisy niezgodne z semver Fabric porównuje jak zwykły tekst.
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    text: String,
    parts: Option<Vec<u32>>,
    prerelease: Option<String>,
}

impl Version {
    pub fn new(text: &str) -> Self {
        // Część po „+” nie wpływa na porównanie.
        let core = text.split('+').next().unwrap_or_default();
        let (numbers, prerelease) = match core.split_once('-') {
            Some((numbers, prerelease)) => (numbers, Some(prerelease)),
            None => (core, None),
        };
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
        let parts = numbers
            .split('.')
            .map(|part| part.parse().ok())
            .collect::<Option<Vec<u32>>>()
            .filter(|_| prerelease.is_none_or(|text| text.chars().all(valid)));
        Self {
            text: text.to_owned(),
            prerelease: prerelease.filter(|_| parts.is_some()).map(str::to_owned),
            parts,
        }
    }

    /// Najniższa możliwa wersja o tych numerach, na przykład `1.21-`.
    fn lowest(parts: Vec<u32>) -> Self {
        Self {
            text: String::new(),
            parts: Some(parts),
            prerelease: Some(String::new()),
        }
    }

    /// Bez dopisku po „+”, który dla gracza nic nie znaczy.
    pub fn short(&self) -> &str {
        self.text.split('+').next().unwrap_or_default()
    }

    fn part(&self, index: usize) -> u32 {
        let parts = self.parts.as_deref().unwrap_or_default();
        parts.get(index).copied().unwrap_or(0)
    }

    fn compare(&self, other: &Self) -> Ordering {
        let (Some(a), Some(b)) = (&self.parts, &other.parts) else {
            return self.text.cmp(&other.text);
        };
        (0..a.len().max(b.len()))
            .map(|index| self.part(index).cmp(&other.part(index)))
            .find(|order| order.is_ne())
            .unwrap_or_else(|| match (&self.prerelease, &other.prerelease) {
                (Some(a), Some(b)) => compare_prerelease(a, b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            })
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let is_number = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let mut a = a.split('.').filter(|part| !part.is_empty());
    let mut b = b.split('.').filter(|part| !part.is_empty());
    loop {
        let order = match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (Some(_), None) => Ordering::Greater,
            (None, Some(_)) => Ordering::Less,
            (Some(a), Some(b)) => match (is_number(a), is_number(b)) {
                (true, true) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                (false, false) => a.cmp(b),
            },
        };
        if order.is_ne() {
            return order;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Operator {
    AtLeast,
    AtMost,
    Above,
    Below,
    Equal,
    SameMinor,
    SameMajor,
}

/// Dłuższe zapisy muszą być przed krótszymi.
const OPERATORS: [(&str, Operator); 7] = [
    (">=", Operator::AtLeast),
    ("<=", Operator::AtMost),
    (">", Operator::Above),
    ("<", Operator::Below),
    ("=", Operator::Equal),
    ("~", Operator::SameMinor),
    ("^", Operator::SameMajor),
];

#[derive(Debug, Clone)]
struct Condition {
    operator: Operator,
    version: Version,
}

impl Condition {
    fn accepts(&self, version: &Version) -> bool {
        // Gdy któraś wersja nie jest semver, Fabric uznaje tylko taki sam tekst.
        if version.parts.is_none() || self.version.parts.is_none() {
            return !matches!(self.operator, Operator::Above | Operator::Below)
                && version.text == self.version.text;
        }
        let order = version.compare(&self.version);
        let same = |index| version.part(index) == self.version.part(index);
        match self.operator {
            Operator::AtLeast => order.is_ge(),
            Operator::AtMost => order.is_le(),
            Operator::Above => order.is_gt(),
            Operator::Below => order.is_lt(),
            Operator::Equal => order.is_eq(),
            Operator::SameMinor => order.is_ge() && same(0) && same(1),
            Operator::SameMajor => order.is_ge() && same(0),
        }
    }
}

/// Dozwolone wersje: wystarczy jeden zestaw, ale w nim muszą pasować wszystkie warunki.
#[derive(Debug, Clone)]
pub struct Range(Vec<Vec<Condition>>);

impl Range {
    fn new(alternatives: &[String]) -> Self {
        Self(alternatives.iter().map(|text| conditions(text)).collect())
    }

    pub fn accepts(&self, version: &Version) -> bool {
        self.0
            .iter()
            .any(|all| all.iter().all(|condition| condition.accepts(version)))
    }
}

fn conditions(text: &str) -> Vec<Condition> {
    let mut found = Vec::new();
    for word in text.split_whitespace().filter(|word| *word != "*") {
        let (operator, rest) = OPERATORS
            .iter()
            .find_map(|(sign, operator)| Some((*operator, word.strip_prefix(sign)?)))
            .unwrap_or((Operator::Equal, word));
        let add = |operator, version| Condition { operator, version };
        if let Some(mut parts) = wildcard(rest) {
            // 1.x to ^1-, 1.21.x to ~1.21-, a dłuższe zapisy to przedział do następnego numeru.
            match parts.len() {
                1 => found.push(add(Operator::SameMajor, Version::lowest(parts))),
                2 => found.push(add(Operator::SameMinor, Version::lowest(parts))),
                _ => {
                    found.push(add(Operator::AtLeast, Version::lowest(parts.clone())));
                    if let Some(last) = parts.last_mut() {
                        *last += 1;
                    }
                    found.push(add(Operator::Below, Version::lowest(parts)));
                }
            }
            continue;
        }
        let version = Version::new(rest);
        let operator = if version.parts.is_some() {
            operator
        } else {
            Operator::Equal
        };
        found.push(add(operator, version));
    }
    found
}

/// Numery przed `x` w zapisach takich jak `1.21.x`.
fn wildcard(text: &str) -> Option<Vec<u32>> {
    let core = text.split('+').next()?;
    let parts: Vec<&str> = core.split('.').collect();
    let first = parts
        .iter()
        .position(|part| matches!(*part, "x" | "X" | "*"))
        .filter(|position| *position > 0)?;
    parts[..first]
        .iter()
        .map(|part| part.parse().ok())
        .collect()
}

/// Czytanie zagnieżdżonych archiwów ma granice, żeby uszkodzony plik nie zajął całej pamięci.
const MAX_JSON: u64 = 1024 * 1024;
const MAX_JAR: u64 = 64 * 1024 * 1024;
const MAX_DEPTH: u32 = 3;

/// Ile jeszcze wolno przeczytać z jednego pliku. Bez wspólnej granicy mały mod mógłby wymienić
/// ten sam duży plik tysiące razy.
struct Budget {
    json: u64,
    jars: u64,
}

impl Budget {
    fn new() -> Self {
        Self {
            json: 8 * MAX_JSON,
            jars: 4 * MAX_JAR,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModInfo {
    pub id: String,
    /// Nazwa dla ludzi. Autor moda nie musi jej podać.
    pub name: Option<String>,
    pub version: Version,
    provides: Vec<String>,
    depends: Vec<(String, Range)>,
    breaks: Vec<(String, Range)>,
    /// Moduły zapakowane w środku, na przykład części Fabric API.
    nested: Vec<ModInfo>,
}

#[derive(Deserialize)]
struct Raw {
    id: String,
    version: String,
    name: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: BTreeMap<String, OneOrMany>,
    #[serde(default)]
    breaks: BTreeMap<String, OneOrMany>,
    #[serde(default)]
    jars: Vec<RawJar>,
}

#[derive(Deserialize)]
struct RawJar {
    file: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn range(self) -> Range {
        match self {
            Self::One(text) => Range::new(&[text]),
            Self::Many(texts) => Range::new(&texts),
        }
    }
}

impl ModInfo {
    pub fn read(jar: &[u8]) -> Result<Self> {
        Self::read_nested(Cursor::new(jar), 0, &mut Budget::new())
    }

    /// Z dysku czytane są tylko potrzebne fragmenty pliku.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|error| AppError::file(path, error))?;
        Self::read_nested(BufReader::new(file), 0, &mut Budget::new())
    }

    fn read_nested<R: Read + Seek>(jar: R, depth: u32, budget: &mut Budget) -> Result<Self> {
        let broken = AppError::NotAMod;
        let mut archive = ZipArchive::new(jar).map_err(|e| broken(e.to_string()))?;
        let mut entry = |name: &str, limit: u64, left: &mut u64| -> Result<Vec<u8>> {
            let limit = limit.min(*left);
            let file = archive
                .by_name(name)
                .map_err(|e| broken(format!("{name}: {e}")))?;
            let mut bytes = Vec::new();
            file.take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| broken(format!("{name}: {e}")))?;
            if bytes.len() as u64 > limit {
                return Err(broken(format!("{name} jest za duży")));
            }
            *left -= bytes.len() as u64;
            Ok(bytes)
        };
        let mut json = entry("fabric.mod.json", MAX_JSON, &mut budget.json)?;
        // Fabric dopuszcza znaki nowej linii wewnątrz tekstów, a serde nie.
        for byte in &mut json {
            *byte = (*byte).max(b' ');
        }
        let json = json.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&json);
        let raw: Raw = serde_json::from_slice(json).map_err(|e| broken(e.to_string()))?;

        let mut nested = Vec::new();
        if depth < MAX_DEPTH {
            for inner in &raw.jars {
                let inner = Cursor::new(entry(&inner.file, MAX_JAR, &mut budget.jars)?);
                nested.push(Self::read_nested(inner, depth + 1, budget)?);
            }
        }
        let ranges = |all: BTreeMap<String, OneOrMany>| {
            all.into_iter()
                .map(|(id, range)| (id, range.range()))
                .collect()
        };
        Ok(Self {
            version: Version::new(&raw.version),
            id: raw.id,
            name: raw.name,
            provides: raw.provides,
            depends: ranges(raw.depends),
            breaks: ranges(raw.breaks),
            nested,
        })
    }

    /// Czy ten plik zawiera mod o takim identyfikatorze, także zapakowany w środku.
    fn has(&self, id: &str) -> bool {
        self.id == id
            || self.provides.iter().any(|provided| provided == id)
            || self.nested.iter().any(|inner| inner.has(id))
    }

    fn collect<'a>(&'a self, available: &mut HashMap<&'a str, Vec<&'a Version>>) {
        for id in std::iter::once(&self.id).chain(&self.provides) {
            available.entry(id).or_default().push(&self.version);
        }
        self.nested
            .iter()
            .for_each(|inner| inner.collect(available));
    }
}

/// To, co mody dostają od gry: wersja Minecrafta, Fabric Loadera i Javy.
pub struct Platform {
    pub versions: [(&'static str, Version); 4],
}

impl Platform {
    pub fn new(game: &str, loader: &str, java: u32) -> Self {
        Self {
            versions: [
                ("minecraft", Version::new(game)),
                ("fabricloader", Version::new(loader)),
                ("java", Version::new(&java.to_string())),
                // Fabric Loader ma tę bibliotekę w środku. Nowsze mają co najmniej takie wydanie.
                ("mixinextras", Version::new("0.5.5")),
            ],
        }
    }
}

/// Powód, dla którego gra by się nie uruchomiła. `id` to mod, który zgłasza problem.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub id: String,
    pub other: String,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
    /// Brakuje wymaganego moda.
    Missing,
    /// Wymagany mod jest, ale w innej wersji.
    Version,
    Conflict,
}

impl Problem {
    /// Czy inne wydanie tego moda mogłoby rozwiązać problem.
    pub fn involves(&self, info: &ModInfo) -> bool {
        info.id == self.id || info.has(&self.other)
    }
}

/// Wszystkie powody, dla których gra z tymi modami by się nie uruchomiła.
pub fn problems(mods: &[&ModInfo], platform: &Platform) -> Vec<Problem> {
    let mut available: HashMap<&str, Vec<&Version>> = HashMap::new();
    for (id, version) in &platform.versions {
        available.entry(id).or_default().push(version);
    }
    mods.iter().for_each(|info| info.collect(&mut available));

    let mut found = Vec::new();
    for info in mods {
        for (needs, range) in &info.depends {
            let versions = available.get(needs.as_str());
            if !versions.is_some_and(|all| all.iter().any(|version| range.accepts(version))) {
                found.push(Problem {
                    id: info.id.clone(),
                    other: needs.clone(),
                    kind: if versions.is_some() {
                        ProblemKind::Version
                    } else {
                        ProblemKind::Missing
                    },
                });
            }
        }
        for (with, range) in &info.breaks {
            let versions = available.get(with.as_str());
            if versions.is_some_and(|all| all.iter().all(|version| range.accepts(version))) {
                found.push(Problem {
                    id: info.id.clone(),
                    other: with.clone(),
                    kind: ProblemKind::Conflict,
                });
            }
        }
    }
    found
}

#[cfg(test)]
pub mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;

    use super::*;

    /// Plik moda z podanym `fabric.mod.json` i zagnieżdżonymi plikami.
    pub fn jar(json: &str, nested: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        writer.start_file("fabric.mod.json", options).unwrap();
        writer.write_all(json.as_bytes()).unwrap();
        for (name, bytes) in nested {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn accepts(range: &str, version: &str) -> bool {
        Range::new(&[range.to_owned()]).accepts(&Version::new(version))
    }

    /// Mały plik, który tysiące razy wymienia ten sam mod w środku.
    #[test]
    fn repeated_nested_mods_do_not_fill_the_memory() {
        let inner = jar(
            &format!(r#"{{"id":"b","version":"{}"}}"#, "1".repeat(900_000)),
            &[],
        );
        let list = vec![r#"{"file":"b.jar"}"#; 5000].join(",");
        let bomb = jar(
            &format!(r#"{{"id":"a","version":"1","jars":[{list}]}}"#),
            &[("b.jar", inner)],
        );
        assert!(ModInfo::read(&bomb).is_err());
    }

    #[test]
    fn ranges_work_like_in_fabric_loader() {
        for (range, version, expected) in [
            ("*", "cokolwiek", true),
            ("", "1.0", true),
            // Bez znaku i ze znakiem „=” musi się zgadzać dokładnie, ale bez dopisku po „+”.
            ("0.9.4+mc26.2", "0.9.4+inny", true),
            ("=0.9.4+mc26.2", "0.9.5+mc26.2", false),
            ("0.9.4", "0.9.4-beta.1", false),
            ("1.21", "1.21.0", true),
            (">=1.21.4- <1.21.5-", "1.21.4", true),
            (">=1.21.4- <1.21.5-", "1.21.5-rc.1", false),
            (">=1.21.4- <1.21.5-", "1.21.4-rc.1", true),
            ("~26.2-", "26.2", true),
            ("~26.2-", "26.3", false),
            ("~26.2", "26.2.1", true),
            ("^1.2.3", "1.9", true),
            ("^1.2.3", "2.0", false),
            ("1.21.x", "1.21.11", true),
            ("1.21.x", "1.22", false),
            ("1.x", "1.21.11", true),
            ("1.2.3.x", "1.2.3.9", true),
            ("1.2.3.x", "1.2.4", false),
            ("<1.6.0-beta.2", "1.6.0-beta.1", true),
            ("<1.6.0-beta.2", "1.6.0-beta.10", false),
            ("<1.6.0-beta.2", "1.6.0", false),
            (">=21", "25", true),
            // Nie semver: tylko dokładna zgodność tekstu.
            (">=r5_a", "r5_a", true),
            (">=r5_a", "r5_b", false),
            (">=1.0", "r5_a", false),
            ("^0.5", "v0.6", false),
            ("<2.0", "1.0_a", false),
        ] {
            assert_eq!(accepts(range, version), expected, "{range:?} {version:?}");
        }
        let either = Range::new(&["1.0".into(), "2.0".into()]);
        assert!(either.accepts(&Version::new("2.0")));
        assert!(!either.accepts(&Version::new("3.0")));
    }

    #[test]
    fn finds_missing_modules_and_conflicts() {
        let module = jar(r#"{"id":"fabric-screen-api-v1","version":"3.0"}"#, &[]);
        let api = ModInfo::read(&jar(
            r#"{"id":"fabric-api","version":"0.161.2+26.2","jars":[{"file":"a/m.jar"}],
                "depends":{"minecraft":"~26.2-","java":">=25"}}"#,
            &[("a/m.jar", module)],
        ))
        .unwrap();
        let accounts = ModInfo::read(&jar(
            r#"{"id":"ias","version":"9","depends":{"fabric-screen-api-v1":"*","minecraft":["26.2"]}}"#,
            &[],
        ))
        .unwrap();
        let old = ModInfo::read(&jar(
            "{\"id\":\"old\",\"version\":\"1\",\"description\":\"dwie\nlinie\",\"breaks\":{\"fabric-api\":\"<1\"}}",
            &[],
        ))
        .unwrap();
        let platform = Platform::new("26.2", "0.20.1", 25);
        assert_eq!(problems(&[&api, &accounts], &platform), []);
        let fps = r#"{"id":"dynamic_fps","version":"3","depends":{"mixinextras":">=0.3.2"}}"#;
        let fps = ModInfo::read(&jar(fps, &[])).unwrap();
        assert_eq!(problems(&[&fps], &platform), []);
        assert_eq!(
            problems(&[&accounts], &platform),
            [Problem {
                id: "ias".into(),
                other: "fabric-screen-api-v1".into(),
                kind: ProblemKind::Missing,
            }]
        );
        assert_eq!(
            problems(&[&api, &old], &platform),
            [Problem {
                id: "old".into(),
                other: "fabric-api".into(),
                kind: ProblemKind::Conflict,
            }]
        );
        assert_eq!(
            problems(&[&api], &Platform::new("26.2", "0.20.1", 21)).len(),
            1
        );
    }

    #[test]
    fn damaged_jars_are_errors() {
        assert!(ModInfo::read(b"to nie jest zip").is_err());
        assert!(ModInfo::read(&jar("{}", &[])).is_err());
        let missing = r#"{"id":"a","version":"1","jars":[{"file":"brak.jar"}]}"#;
        assert!(ModInfo::read(&jar(missing, &[])).is_err());
    }
}
