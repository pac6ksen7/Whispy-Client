//! Dobór wydań modów, które działają razem. Zasady są te same dla modów podstawowych,
//! dodawanych i aktualizowanych.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::path::Path;

use futures_util::stream::{self, StreamExt, TryStreamExt};

use crate::error::{AppError, Result};
use crate::fabric_mod::{ModInfo, Platform, Problem, problems};
use crate::modrinth::{self, File, Project, Version};
use crate::net::{Http, PARALLEL, check, retry, sha512_of};
use crate::paths::safe_join;

/// Ile wydań każdego moda wolno sprawdzić.
pub const CANDIDATES: usize = 6;
/// Po tylu zestawach szukanie się kończy, żeby nie trwało bez końca.
const MOST_SETS: usize = 500;

/// Mod do zainstalowania i jego możliwe wydania, od najlepszego.
pub struct Found {
    pub project: Project,
    pub versions: Vec<Version>,
}

pub struct Loaded {
    pub info: ModInfo,
    pub bytes: Vec<u8>,
}

/// Wybrane wydanie jednego moda.
pub struct Picked {
    pub project: Project,
    pub version: Version,
    pub loaded: Loaded,
}

#[derive(Default)]
pub struct Selection {
    pub picked: Vec<Picked>,
    /// Mody z `roots`, dla których nie ma pasującego wydania.
    pub missing: Vec<String>,
}

/// To, do czego muszą pasować nowe mody.
pub struct Setting<'a> {
    pub platform: &'a Platform,
    /// Mody, które już są i się nie zmieniają.
    pub present: Vec<&'a ModInfo>,
    /// Problemy sprzed zmiany. Nie mogą blokować dodawania czegoś, co z nimi nie ma związku.
    pub known: Vec<Problem>,
    /// Lepiej pominąć mod, niż zostawić zestaw, który się nie uruchomi.
    pub may_skip: bool,
}

/// Dokłada do listy wszystko, czego mody wymagają. Projekty z `present` już są na miejscu.
pub async fn with_required(
    http: &Http,
    game: &str,
    mut found: Vec<(String, Vec<Version>)>,
    present: &HashSet<String>,
) -> Result<Vec<Found>> {
    let mut known: HashSet<String> = present.clone();
    known.extend(found.iter().map(|(id, _)| id.clone()));
    let mut done = 0;
    while done < found.len() {
        let mut next = Vec::new();
        for id in found[done..]
            .iter()
            .flat_map(|(_, versions)| versions)
            .flat_map(Version::required)
        {
            if known.insert(id.to_owned()) {
                next.push(id.to_owned());
            }
        }
        done = found.len();
        found.extend(available(http, next, game).await?);
    }
    let ids: Vec<String> = found.iter().map(|(id, _)| id.clone()).collect();
    let mut projects = modrinth::projects(http, &ids).await?;
    found
        .into_iter()
        .map(|(id, versions)| {
            let position = projects.iter().position(|project| project.id == id);
            let project = position
                .map(|position| projects.swap_remove(position))
                .ok_or_else(|| AppError::Unexpected(format!("brak projektu {id} w Modrinth")))?;
            Ok(Found { project, versions })
        })
        .collect()
}

/// Wydania wymaganych modów. Autor mógł któryś ukryć, a wymagają go nieraz tylko stare wydania,
/// więc taki jest pomijany. Jeśli naprawdę jest potrzebny, wykryje to dobór.
pub async fn available(
    http: &Http,
    projects: Vec<String>,
    game: &str,
) -> Result<Vec<(String, Vec<Version>)>> {
    let find = |id: String| async move {
        match candidates(http, &id, game).await {
            Err(AppError::Server { status: 404, .. }) => {
                tracing::warn!("wymaganego projektu {id} nie ma w Modrinth");
                Ok(None)
            }
            versions => versions.map(|versions| Some((id, versions))),
        }
    };
    let all: Vec<_> = projects.into_iter().map(find).collect();
    let found = stream::iter(all).buffered(PARALLEL);
    found
        .try_filter_map(|found| async { Ok(found) })
        .try_collect()
        .await
}

pub async fn candidates(http: &Http, project: &str, game: &str) -> Result<Vec<Version>> {
    let mut versions = modrinth::versions(http, project, game).await?;
    versions.truncate(CANDIDATES);
    Ok(versions)
}

/// Plik wydania z folderu, a gdy go tam nie ma, z sieci. Suma kontrolna zawsze się zgadza.
pub async fn load(http: &Http, folder: &Path, file: File) -> Result<Loaded> {
    let path = safe_join(folder, &file.filename)?;
    let matches = |bytes: &Vec<u8>| sha512_of(bytes) == file.hashes.sha512;
    let bytes = match tokio::fs::read(&path).await.ok().filter(matches) {
        Some(bytes) => bytes,
        None => {
            let client = http.client()?;
            retry(|| async {
                let response = check(client.get(&file.url).send().await?)?;
                let bytes = response.bytes().await?.to_vec();
                if matches(&bytes) {
                    Ok(bytes)
                } else {
                    Err(AppError::Corrupt(file.url.clone()))
                }
            })
            .await?
        }
    };
    let info = ModInfo::read(&bytes)?;
    Ok(Loaded { info, bytes })
}

/// Wybiera zestaw i zostawia w nim tylko mody z `roots` oraz to, czego naprawdę wymagają.
pub async fn select<F: Future<Output = Result<Loaded>>>(
    found: Vec<Found>,
    roots: &[String],
    setting: &Setting<'_>,
    load: impl Fn(File) -> F,
) -> Result<Selection> {
    let versions: Vec<&[Version]> = found
        .iter()
        .map(|found| found.versions.as_slice())
        .collect();
    // Mody z `roots` i to, czego wymagają akurat te wydania.
    let used = |ages: &[usize]| -> Vec<bool> {
        let mut needed: HashSet<&str> = roots.iter().map(String::as_str).collect();
        let mut waiting: Vec<&str> = needed.iter().copied().collect();
        while let Some(id) = waiting.pop() {
            let position = found.iter().position(|found| found.project.id == id);
            let version = position.and_then(|index| found[index].versions.get(ages[index]));
            for id in version.into_iter().flat_map(Version::required) {
                if needed.insert(id) {
                    waiting.push(id);
                }
            }
        }
        let is_used = |found: &Found| needed.contains(found.project.id.as_str());
        found.iter().map(is_used).collect()
    };
    let (ages, mut loaded) = choose(&versions, &used, setting, load).await?;
    let used = used(&ages);

    let mut selection = Selection::default();
    for ((found, age), used) in found.into_iter().zip(ages).zip(used) {
        if !used {
            continue;
        }
        let version = found.versions.into_iter().nth(age);
        let picked = version.and_then(|version| Some((loaded.remove(&version.id)?, version)));
        match picked {
            Some((loaded, version)) => selection.picked.push(Picked {
                project: found.project,
                version,
                loaded,
            }),
            // Autorzy podają też biblioteki potrzebne tylko poza Fabric. Takich braków nikt nie odczuje.
            None if roots.contains(&found.project.id) => {
                selection.missing.push(found.project.title);
            }
            None => tracing::info!("bez biblioteki {}", found.project.title),
        }
    }
    Ok(selection)
}

/// Dla każdego moda numer wydania, gdzie 0 to najnowsze. Numer za ostatnim oznacza „bez tego moda”.
type Ages = Vec<usize>;

/// Szuka od zestawu z samymi najnowszymi wydaniami. Gdy coś nie pasuje, cofa tylko mody, których
/// dotyczy problem, więc pobiera niewiele plików. Najpierw próbuje zestawów bez braków i z jak
/// najnowszymi wydaniami.
async fn choose<F: Future<Output = Result<Loaded>>>(
    found: &[&[Version]],
    used: impl Fn(&[usize]) -> Vec<bool>,
    setting: &Setting<'_>,
    load: impl Fn(File) -> F,
) -> Result<(Ages, HashMap<String, Loaded>)> {
    let rank = |ages: Ages| {
        let missing = ages
            .iter()
            .zip(found)
            .filter(|(age, all)| **age >= all.len());
        (missing.count(), ages.iter().sum::<usize>(), ages)
    };
    let newest = vec![0; found.len()];
    let mut loaded: HashMap<String, Loaded> = HashMap::new();
    let mut waiting = BTreeSet::from([rank(newest.clone())]);
    let mut tried = 0;
    while let Some((_, _, ages)) = waiting.pop_first() {
        let chosen: Vec<Option<&Version>> = ages
            .iter()
            .zip(found)
            // Nieużywana biblioteka nie może odrzucić wydania, które jej nie wymaga.
            .zip(used(&ages))
            .map(|((age, versions), used)| versions.get(*age).filter(|_| used))
            .collect();
        let new: Vec<&Version> = chosen
            .iter()
            .copied()
            .flatten()
            .filter(|version| !loaded.contains_key(&version.id))
            .collect();
        let downloads = new.iter().map(|version| {
            let file = version.file().cloned();
            let load = &load;
            async move { load(file?).await }
        });
        let downloads: Vec<_> = downloads.collect();
        let downloads = stream::iter(downloads).buffered(PARALLEL);
        let downloads: Vec<Loaded> = downloads.try_collect().await?;
        for (version, result) in new.iter().zip(downloads) {
            loaded.insert(version.id.clone(), result);
        }

        let info = |version: &Option<&Version>| Some(&loaded.get(&(*version)?.id)?.info);
        let infos: Vec<Option<&ModInfo>> = chosen.iter().map(info).collect();
        let mut all = setting.present.clone();
        all.extend(infos.iter().flatten());
        let mut found_problems = problems(&all, setting.platform);
        found_problems.retain(|problem| !setting.known.contains(problem));
        if found_problems.is_empty() {
            return Ok((ages, loaded));
        }
        tracing::info!("zestaw modów {ages:?} odpada: {found_problems:?}");
        tried += 1;
        if tried == MOST_SETS {
            break;
        }
        for (index, info) in infos.iter().enumerate() {
            let involved = info.is_some_and(|info| {
                let involves = |problem: &Problem| problem.involves(info);
                found_problems.iter().any(involves)
            });
            let last = found[index].len() + usize::from(setting.may_skip);
            if involved && ages[index] + 1 < last {
                let mut older = ages.clone();
                older[index] += 1;
                waiting.insert(rank(older));
            }
        }
    }
    if setting.may_skip {
        return Ok((
            found.iter().map(|versions| versions.len()).collect(),
            loaded,
        ));
    }
    // Nic nie pasuje w całości. Zostaje najnowszy zestaw, a lista modów pokaże ostrzeżenia.
    Ok((newest, loaded))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::fabric_mod::tests::jar;
    use crate::modrinth::{Channel, Dependency, Hashes};

    /// Wydanie, którego `fabric.mod.json` zapisany jest w nazwie pliku.
    fn version(id: &str, json: &str) -> Version {
        Version {
            id: id.into(),
            project_id: String::new(),
            version_type: Channel::Release,
            date_published: String::new(),
            dependencies: Vec::new(),
            files: vec![File {
                url: String::new(),
                filename: json.into(),
                primary: true,
                hashes: Hashes {
                    sha512: String::new(),
                },
            }],
        }
    }

    fn info(json: &str) -> ModInfo {
        ModInfo::read(&jar(json, &[])).unwrap()
    }

    async fn read(file: File) -> Result<Loaded> {
        let bytes = jar(&file.filename, &[]);
        let info = ModInfo::read(&bytes)?;
        Ok(Loaded { info, bytes })
    }

    async fn pick(found: &[Vec<Version>], present: &[ModInfo], may_skip: bool) -> (Ages, usize) {
        let count = Mutex::new(0);
        let load = |file: File| {
            *count.lock().unwrap() += 1;
            read(file)
        };
        let platform = Platform::new("26.2", "0.20.1", 25);
        let present: Vec<&ModInfo> = present.iter().collect();
        let setting = Setting {
            platform: &platform,
            known: problems(&present, &platform),
            present,
            may_skip,
        };
        let found: Vec<&[Version]> = found.iter().map(Vec::as_slice).collect();
        let (ages, _) = choose(&found, |ages| vec![true; ages.len()], &setting, load)
            .await
            .unwrap();
        (ages, count.into_inner().unwrap())
    }

    fn sodium() -> Vec<Version> {
        vec![
            version("s5", r#"{"id":"sodium","version":"0.9.5+mc26.2"}"#),
            version("s4", r#"{"id":"sodium","version":"0.9.4+mc26.2"}"#),
        ]
    }

    fn extra(depends: &str) -> Version {
        let json = format!(r#"{{"id":"e","version":"1","depends":{depends}}}"#);
        version("e", &json)
    }

    #[tokio::test]
    async fn takes_the_newest_when_they_fit() {
        let found = [sodium(), vec![extra(r#"{"sodium":">=0.9"}"#)]];
        assert_eq!(pick(&found, &[], true).await, (vec![0, 0], 2));
    }

    #[tokio::test]
    async fn steps_back_to_a_release_the_others_accept() {
        // Świeże Sodium, do którego dodatek jeszcze nie ma wydania.
        let found = [sodium(), vec![extra(r#"{"sodium":"0.9.4"}"#)]];
        assert_eq!(pick(&found, &[], true).await, (vec![1, 0], 3));
    }

    #[tokio::test]
    async fn leaves_out_a_mod_that_never_fits() {
        let found = [sodium(), vec![extra(r#"{"minecraft":"26.1"}"#)], Vec::new()];
        assert_eq!(pick(&found, &[], true).await.0, [0, 1, 0]);
    }

    #[tokio::test]
    async fn new_mods_fit_the_ones_already_there() {
        let present = [
            info(r#"{"id":"iris","version":"2","depends":{"sodium":"0.9.4"}}"#),
            // Problem sprzed zmiany nie może nic zablokować.
            info(r#"{"id":"stary","version":"1","depends":{"brak":"*"}}"#),
        ];
        assert_eq!(pick(&[sodium()], &present, false).await.0, [1]);
    }

    #[tokio::test]
    async fn keeps_the_newest_when_nothing_fits() {
        let present = [info(
            r#"{"id":"wrog","version":"1","breaks":{"sodium":"*"}}"#,
        )];
        assert_eq!(pick(&[sodium()], &present, false).await.0, [0]);
    }

    #[tokio::test]
    async fn only_unrelated_mods_stay_untouched() {
        // Przy wielu modach cofany jest tylko ten, którego dotyczy problem.
        let mut found: Vec<Vec<Version>> = (0..40)
            .map(|n| {
                let mod_version = |v| {
                    let json = format!(r#"{{"id":"m{n}","version":"{v}"}}"#);
                    version(&format!("m{n}-{v}"), &json)
                };
                vec![mod_version(2), mod_version(1)]
            })
            .collect();
        found.push(vec![extra(r#"{"m7":"1","m31":"1"}"#)]);
        let (ages, count) = pick(&found, &[], false).await;
        let older: Vec<usize> = (0..ages.len()).filter(|index| ages[*index] > 0).collect();
        assert_eq!((older, count), (vec![7, 31], 43));
    }

    #[tokio::test]
    async fn installs_only_what_the_chosen_releases_need() {
        let needs = |id: &str| Dependency {
            project_id: Some(id.into()),
            dependency_type: "required".into(),
        };
        let mut newest = version("a2", r#"{"id":"a","version":"2"}"#);
        newest.dependencies.push(needs("lib"));
        let mut older = version("a1", r#"{"id":"a","version":"1"}"#);
        older.dependencies.push(needs("stara-lib"));
        let row = |id: &str, versions| Found {
            project: Project {
                id: id.into(),
                title: id.into(),
                ..Project::default()
            },
            versions,
        };
        let found = vec![
            row("a", vec![newest, older]),
            row("lib", vec![version("l", r#"{"id":"l","version":"1"}"#)]),
            row("stara-lib", Vec::new()),
        ];
        let platform = Platform::new("26.2", "0.20.1", 25);
        let setting = Setting {
            platform: &platform,
            present: Vec::new(),
            known: Vec::new(),
            may_skip: false,
        };
        let selection = select(found, &["a".into()], &setting, read).await.unwrap();
        let picked: Vec<_> = selection.picked.iter().map(|p| &*p.version.id).collect();
        assert_eq!(picked, ["a2", "l"]);
        assert!(selection.missing.is_empty());
    }

    /// Starsze wydanie wymagało biblioteki, z którą nowsze się nie zgadza, ale już jej nie używa.
    #[tokio::test]
    async fn unused_libraries_do_not_matter() {
        for library in [
            r#"{"id":"l","version":"1","breaks":{"a":">=2"}}"#,
            "to nie jest mod",
        ] {
            let mut older = version("a1", r#"{"id":"a","version":"1"}"#);
            older.dependencies.push(Dependency {
                project_id: Some("l".into()),
                dependency_type: "required".into(),
            });
            let row = |id: &str, versions| Found {
                project: Project {
                    id: id.into(),
                    ..Project::default()
                },
                versions,
            };
            let newest = version("a2", r#"{"id":"a","version":"2"}"#);
            let found = vec![
                row("a", vec![newest, older]),
                row("l", vec![version("l1", library)]),
            ];
            let platform = Platform::new("26.2", "0.20.1", 25);
            let setting = Setting {
                platform: &platform,
                present: Vec::new(),
                known: Vec::new(),
                may_skip: false,
            };
            let selection = select(found, &["a".into()], &setting, read).await.unwrap();
            let picked: Vec<_> = selection.picked.iter().map(|p| &p.version.id).collect();
            assert_eq!(picked, ["a2"]);
        }
    }
}
