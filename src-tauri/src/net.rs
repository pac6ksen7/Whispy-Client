//! Połączenia z serwerami Mojang, Fabric i Modrinth.

use std::future::Future;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::{Client, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use sha2::Sha512;

use crate::error::{AppError, Result};
use crate::paths::write_atomic;

/// Modrinth wymaga nazwy programu. Nie ma w niej żadnych danych użytkownika.
const USER_AGENT: &str = concat!("whispy-client/", env!("CARGO_PKG_VERSION"));
const ATTEMPTS: u32 = 5;
/// Tyle plików pobiera się naraz.
pub const PARALLEL: usize = 16;

#[derive(Clone)]
pub struct Http {
    client: Arc<OnceLock<Client>>,
    https_only: bool,
}

impl Http {
    pub fn new() -> Self {
        Self {
            client: Arc::default(),
            https_only: true,
        }
    }

    /// Dla testów bez internetu: każde połączenie od razu się nie udaje.
    #[cfg(test)]
    pub fn offline() -> Self {
        let proxy = reqwest::Proxy::all("http://127.0.0.1:1").unwrap();
        let client = Client::builder().proxy(proxy).build().unwrap();
        Self {
            client: Arc::new(OnceLock::from(client)),
            https_only: true,
        }
    }

    /// Dla testów z serwerem na tym samym komputerze.
    #[cfg(test)]
    pub fn local() -> Self {
        Self {
            client: Arc::default(),
            https_only: false,
        }
    }

    /// Klient powstaje przy pierwszym użyciu, żeby nie wydłużać startu launchera.
    pub fn client(&self) -> Result<&Client> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .https_only(self.https_only)
            // Przy HTTP/2 wszystkie pliki szłyby jednym połączeniem i dzieliły jego limit.
            .http1_only()
            .pool_max_idle_per_host(PARALLEL)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(20))
            .build()?;
        Ok(self.client.get_or_init(|| client))
    }

    pub async fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let client = self.client()?;
        retry(|| async {
            let response = check(client.get(url).send().await?)?;
            Ok(response.bytes().await?.to_vec())
        })
        .await
    }

    pub async fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        parse(&self.bytes(url).await?, url)
    }

    /// Wysyła JSON i czyta JSON.
    pub async fn post<T: DeserializeOwned>(&self, url: &str, body: &impl Serialize) -> Result<T> {
        let client = self.client()?;
        let body = serde_json::to_vec(body)?;
        let bytes = retry(|| async {
            let request = client.post(url).body(body.clone());
            let request = request.header("content-type", "application/json");
            Ok(check(request.send().await?)?.bytes().await?)
        })
        .await?;
        parse(&bytes, url)
    }

    /// Mały plik ze znaną sumą SHA-1, z dysku albo z sieci. Zapisuje go dopiero wywołujący.
    pub async fn cached(&self, path: &Path, url: &str, sha1: &str) -> Result<Vec<u8>> {
        if let Ok(bytes) = tokio::fs::read(path).await
            && sha1_of(&bytes) == sha1
        {
            return Ok(bytes);
        }
        let client = self.client()?;
        retry(|| async {
            let response = check(client.get(url).send().await?)?;
            let bytes = response.bytes().await?.to_vec();
            if sha1_of(&bytes) == sha1 {
                Ok(bytes)
            } else {
                Err(AppError::Corrupt(url.to_owned()))
            }
        })
        .await
    }
}

/// Zapisuje mały plik i w razie potrzeby tworzy jego folder.
pub fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| AppError::file(folder, e))?;
    }
    write_atomic(path, bytes)
}

pub fn parse<T: DeserializeOwned>(bytes: &[u8], origin: &str) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| AppError::Unexpected(format!("{origin}: {e}")))
}

/// Zamienia odpowiedź z kodem błędu na `Err`.
pub fn check(response: Response) -> Result<Response> {
    let status = response.status();
    if status.is_success() || status == StatusCode::RANGE_NOT_SATISFIABLE {
        return Ok(response);
    }
    let seconds = |name: &str| response.headers().get(name)?.to_str().ok()?.parse().ok();
    // Modrinth dodaje ten nagłówek do każdej odpowiedzi, a znaczy coś tylko po przekroczeniu limitu.
    let limit = (status == StatusCode::TOO_MANY_REQUESTS).then(|| seconds("x-ratelimit-reset"));
    Err(AppError::Server {
        status: status.as_u16(),
        url: response.url().to_string(),
        retry_after: seconds("retry-after").or(limit.flatten()),
    })
}

/// Ponawia przy zerwanym połączeniu, przeciążonym serwerze i złej sumie kontrolnej.
pub async fn retry<T, F: Future<Output = Result<T>>>(mut attempt: impl FnMut() -> F) -> Result<T> {
    let mut tried = 1;
    loop {
        match attempt().await {
            Err(error) if error.is_temporary() && tried < ATTEMPTS => {
                let wait = match &error {
                    AppError::Server {
                        retry_after: Some(seconds),
                        ..
                    } => Duration::from_secs((*seconds).clamp(1, 60)),
                    _ => Duration::from_millis(300 << tried),
                };
                tracing::warn!("próba {tried}/{ATTEMPTS}: {error}");
                tokio::time::sleep(wait).await;
                tried += 1;
            }
            result => return result,
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub fn sha1_of(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

pub fn sha512_of(bytes: &[u8]) -> String {
    hex(&Sha512::digest(bytes))
}
