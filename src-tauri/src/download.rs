//! Pobieranie wielu plików naraz: sprawdzanie SHA-1, wznawianie, ponawianie, postęp i anulowanie.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::{Client, StatusCode, header};
use serde::Serialize;
use sha1::{Digest, Sha1};
use tokio::fs::OpenOptions;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio_util::sync::CancellationToken;

use crate::disk::{blocking, rename};
use crate::error::{AppError, Result};
use crate::net::{Http, PARALLEL, check, hex, retry};

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub url: String,
    pub path: PathBuf,
    pub sha1: String,
    /// Fabric nie podaje rozmiaru wszystkich plików.
    pub size: Option<u64>,
    pub executable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Preparing,
    Checking,
    Downloading,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub done: u64,
    pub total: u64,
    /// Bajty na sekundę.
    pub speed: u64,
}

#[derive(Default)]
pub struct Counter {
    total: AtomicU64,
    done: AtomicU64,
    /// Bajty z sieci. W odróżnieniu od `done` nigdy nie maleją, więc nadają się do prędkości.
    received: AtomicU64,
}

/// Wysyła postęp kilka razy na sekundę, dopóki trwa `work`.
pub async fn report<T>(
    phase: Phase,
    counter: &Counter,
    send: &(dyn Fn(Progress) + Sync),
    work: impl Future<Output = T>,
) -> T {
    const WINDOW: Duration = Duration::from_secs(2);
    let mut samples = VecDeque::from([(Instant::now(), 0)]);
    let mut ticks = tokio::time::interval(Duration::from_millis(125));
    tokio::pin!(work);
    loop {
        tokio::select! {
            result = &mut work => return result,
            _ = ticks.tick() => {
                let now = Instant::now();
                let received = counter.received.load(Relaxed);
                samples.push_back((now, received));
                while samples.len() > 2 && now - samples[1].0 >= WINDOW {
                    samples.pop_front();
                }
                let (since, before) = samples[0];
                let seconds = (now - since).as_secs_f64().max(0.1);
                send(Progress {
                    phase,
                    done: counter.done.load(Relaxed),
                    total: counter.total.load(Relaxed),
                    speed: ((received - before) as f64 / seconds) as u64,
                });
            }
        }
    }
}

/// Przerywa `work`, gdy użytkownik kliknie „Anuluj”.
pub async fn until_cancelled<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(AppError::Cancelled),
        result = work => result,
    }
}

/// Ile wątków liczy sumy kontrolne: połowa wątków procesora, na 6-rdzeniowym z HT to 6.
fn hashing_threads() -> usize {
    std::thread::available_parallelism().map_or(2, |threads| (threads.get() / 2).clamp(2, 6))
}

/// Zwraca tylko te pliki, których brakuje na dysku albo są uszkodzone.
pub async fn missing(
    jobs: Vec<Job>,
    counter: &Arc<Counter>,
    cancel: &CancellationToken,
) -> Result<Vec<Job>> {
    let total = jobs.iter().filter_map(|job| job.size).sum();
    counter.total.store(total, Relaxed);
    let jobs = Arc::new(jobs);
    let next = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (0..hashing_threads())
        .map(|_| {
            let (jobs, next) = (Arc::clone(&jobs), Arc::clone(&next));
            let (counter, cancel) = (Arc::clone(counter), cancel.clone());
            tokio::task::spawn_blocking(move || {
                let mut missing = Vec::new();
                while let Some(job) = jobs.get(next.fetch_add(1, Relaxed)) {
                    if cancel.is_cancelled() {
                        return Err(AppError::Cancelled);
                    }
                    if is_good(job) {
                        set_executable(&job.path, job.executable)?;
                    } else {
                        missing.push(job.clone());
                    }
                    counter.done.fetch_add(job.size.unwrap_or(0), Relaxed);
                }
                Ok(missing)
            })
        })
        .collect();
    let mut all = Vec::new();
    for thread in threads {
        let found = thread
            .await
            .map_err(|e| AppError::Unexpected(e.to_string()))?;
        all.extend(found?);
    }
    Ok(all)
}

fn is_good(job: &Job) -> bool {
    let Ok(file) = File::open(&job.path) else {
        return false;
    };
    let same_size = match (job.size, file.metadata()) {
        (Some(size), Ok(metadata)) => metadata.len() == size,
        (None, Ok(_)) => true,
        (_, Err(_)) => false,
    };
    let mut hasher = Sha1::new();
    same_size && hash_into(file, &mut hasher).is_ok() && hex(&hasher.finalize()) == job.sha1
}

fn hash_into(mut file: File, hasher: &mut Sha1) -> std::io::Result<u64> {
    let mut buffer = vec![0; 128 * 1024];
    let mut total = 0;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(total);
        }
        hasher.update(&buffer[..count]);
        total += count as u64;
    }
}

/// Pobiera wszystkie pliki. Przerwane zostają jako `.part` i następnym razem ruszą od tego miejsca.
pub async fn fetch(
    http: &Http,
    jobs: Vec<Job>,
    counter: &Counter,
    cancel: &CancellationToken,
) -> Result<()> {
    let client = http.client()?;
    let total = jobs.iter().filter_map(|job| job.size).sum();
    counter.total.store(total, Relaxed);
    let all = stream::iter(jobs)
        .map(|job| async move {
            if let Some(folder) = job.path.parent() {
                tokio::fs::create_dir_all(folder)
                    .await
                    .map_err(|e| AppError::file(folder, e))?;
            }
            retry(|| fetch_one(client, &job, counter)).await
        })
        .buffer_unordered(PARALLEL)
        .try_collect();
    until_cancelled(cancel, all).await
}

/// Postęp jednej próby. Jeśli próba się nie uda, jej bajty znikają z licznika.
struct Credit<'a> {
    counter: &'a Counter,
    bytes: u64,
}

impl Credit<'_> {
    fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.counter.done.fetch_add(bytes, Relaxed);
    }

    fn reset(&mut self) {
        self.counter.done.fetch_sub(self.bytes, Relaxed);
        self.bytes = 0;
    }
}

impl Drop for Credit<'_> {
    fn drop(&mut self) {
        self.reset();
    }
}

pub fn part_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

async fn fetch_one(client: &Client, job: &Job, counter: &Counter) -> Result<()> {
    let part = part_of(&job.path);
    let failed = |e| AppError::file(&part, e);
    let mut credit = Credit { counter, bytes: 0 };
    let mut hasher = Sha1::new();

    // Suma liczona jest w locie, więc przy wznawianiu trzeba najpierw doliczyć to, co już jest.
    if let Ok(file) = File::open(&part) {
        credit.add(hash_into(file, &mut hasher).map_err(failed)?);
    }
    if credit.bytes == 0 || job.size != Some(credit.bytes) {
        let mut request = client.get(&job.url);
        if credit.bytes > 0 {
            request = request.header(header::RANGE, format!("bytes={}-", credit.bytes));
        }
        let response = check(request.send().await?)?;
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            tokio::fs::remove_file(&part).await.map_err(failed)?;
            return Err(AppError::Corrupt(job.url.clone()));
        }
        let resumed = response.status() == StatusCode::PARTIAL_CONTENT;
        if !resumed {
            // Serwer wysyła plik od początku.
            credit.reset();
            hasher = Sha1::new();
        }
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(&part)
            .await
            .map_err(failed)?;
        let mut writer = BufWriter::with_capacity(256 * 1024, file);
        let mut body = response.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(error) => {
                    // To, co doszło, przyda się przy wznowieniu.
                    writer.flush().await.map_err(failed)?;
                    return Err(error.into());
                }
            };
            hasher.update(&chunk);
            writer.write_all(&chunk).await.map_err(failed)?;
            credit.add(chunk.len() as u64);
            counter.received.fetch_add(chunk.len() as u64, Relaxed);
        }
        writer.flush().await.map_err(failed)?;
    }

    if hex(&hasher.finalize()) != job.sha1 {
        tokio::fs::remove_file(&part).await.map_err(failed)?;
        return Err(AppError::Corrupt(job.url.clone()));
    }
    set_executable(&part, job.executable)?;
    let (from, to) = (part.clone(), job.path.clone());
    blocking(move || rename(&from, &to).map_err(|error| AppError::file(&to, error))).await?;
    if job.size.is_none() {
        counter.total.fetch_add(credit.bytes, Relaxed);
    }
    // Udana próba zostaje w liczniku.
    credit.bytes = 0;
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !executable {
        return Ok(());
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| AppError::file(path, e))
}

/// Windows rozpoznaje programy po rozszerzeniu.
#[cfg(not(unix))]
fn set_executable(_path: &Path, _executable: bool) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    use super::*;
    use crate::net::sha1_of;

    /// Odpowiedź serwera na jedno zapytanie. `range` to pozycja, od której klient chce wznowić.
    type Answer = fn(range: Option<usize>, body: &[u8]) -> Vec<u8>;

    fn full(_range: Option<usize>, body: &[u8]) -> Vec<u8> {
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
        [head.as_bytes(), body].concat()
    }

    fn rest(range: Option<usize>, body: &[u8]) -> Vec<u8> {
        let Some(from) = range else {
            return full(None, body);
        };
        let rest = &body[from..];
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\n\r\n",
            rest.len()
        );
        [head.as_bytes(), rest].concat()
    }

    /// Obiecuje cały plik, ale urywa połączenie w połowie.
    fn cut(_range: Option<usize>, body: &[u8]) -> Vec<u8> {
        let mut answer = full(None, body);
        answer.truncate(answer.len() - body.len() / 2);
        answer
    }

    fn broken(_range: Option<usize>, _body: &[u8]) -> Vec<u8> {
        b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\n\r\n".to_vec()
    }

    fn garbage(_range: Option<usize>, body: &[u8]) -> Vec<u8> {
        full(None, &vec![b'x'; body.len()])
    }

    struct Setup {
        _dir: tempfile::TempDir,
        job: Job,
        ranges: Arc<Mutex<Vec<Option<usize>>>>,
        body: Vec<u8>,
    }

    /// Serwer odpowiada kolejno według `answers`, a ostatnią odpowiedź powtarza.
    async fn setup(answers: &'static [Answer]) -> Setup {
        let body: Vec<u8> = (0..300_000_u32).map(|i| (i % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let (served, seen) = (body.clone(), Arc::clone(&ranges));
        tokio::spawn(async move {
            let mut turn = 0;
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 4096];
                let count = socket.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..count]).to_lowercase();
                let range = request
                    .split_once("range: bytes=")
                    .and_then(|(_, rest)| rest.split('-').next()?.parse().ok());
                seen.lock().unwrap().push(range);
                let answer = answers[usize::min(turn, answers.len() - 1)](range, &served);
                let _ = socket.write_all(&answer).await;
                let _ = socket.shutdown().await;
                turn += 1;
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let job = Job {
            url: format!("http://{address}/plik"),
            path: dir.path().join("a/b/plik.jar"),
            sha1: sha1_of(&body),
            size: Some(body.len() as u64),
            executable: true,
        };
        Setup {
            _dir: dir,
            job,
            ranges,
            body,
        }
    }

    async fn run(setup: &Setup) -> (Result<()>, Counter) {
        let counter = Counter::default();
        let cancel = CancellationToken::new();
        let jobs = vec![setup.job.clone()];
        let result = fetch(&Http::local(), jobs, &counter, &cancel).await;
        (result, counter)
    }

    fn assert_complete(setup: &Setup, counter: &Counter) {
        assert_eq!(std::fs::read(&setup.job.path).unwrap(), setup.body);
        assert!(!part_of(&setup.job.path).exists());
        assert_eq!(counter.done.load(Relaxed), setup.body.len() as u64);
    }

    #[tokio::test]
    async fn downloads_and_verifies() {
        let setup = setup(&[full]).await;
        let (result, counter) = run(&setup).await;
        result.unwrap();
        assert_complete(&setup, &counter);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&setup.job.path).unwrap().permissions();
            assert_eq!(mode.mode() & 0o111, 0o111);
        }
    }

    #[tokio::test]
    async fn resumes_after_a_broken_connection() {
        let setup = setup(&[cut, rest]).await;
        let (result, counter) = run(&setup).await;
        result.unwrap();
        assert_complete(&setup, &counter);
        assert_eq!(*setup.ranges.lock().unwrap(), [None, Some(150_000)]);
    }

    #[tokio::test]
    async fn starts_over_when_the_server_cannot_resume() {
        let setup = setup(&[cut, full]).await;
        let (result, counter) = run(&setup).await;
        result.unwrap();
        assert_complete(&setup, &counter);
    }

    #[tokio::test]
    async fn retries_after_server_error_and_bad_checksum() {
        let setup = setup(&[broken, garbage, full]).await;
        let (result, counter) = run(&setup).await;
        result.unwrap();
        assert_complete(&setup, &counter);
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_on_a_file_that_never_matches() {
        let setup = setup(&[garbage]).await;
        let (result, counter) = run(&setup).await;
        assert!(matches!(result, Err(AppError::Corrupt(_))));
        assert!(!setup.job.path.exists());
        assert_eq!(counter.done.load(Relaxed), 0);
        assert_eq!(setup.ranges.lock().unwrap().len(), 5);
    }

    #[tokio::test]
    async fn cancelling_stops_at_once() {
        let setup = setup(&[broken]).await;
        let cancel = CancellationToken::new();
        cancel.cancel();
        let jobs = vec![setup.job.clone()];
        let result = fetch(&Http::local(), jobs, &Counter::default(), &cancel).await;
        assert!(matches!(result, Err(AppError::Cancelled)));
    }

    #[tokio::test]
    async fn finds_missing_and_damaged_files() {
        let dir = tempfile::tempdir().unwrap();
        let job = |name: &str, size| Job {
            url: String::new(),
            path: dir.path().join(name),
            sha1: sha1_of(b"dobry"),
            size,
            executable: false,
        };
        let jobs = vec![
            job("dobry", Some(5)),
            job("bez-rozmiaru", None),
            job("inna-tresc", Some(5)),
            job("inny-rozmiar", Some(5)),
            job("brak", Some(5)),
        ];
        std::fs::write(&jobs[0].path, b"dobry").unwrap();
        std::fs::write(&jobs[1].path, b"dobry").unwrap();
        std::fs::write(&jobs[2].path, b"zmien").unwrap();
        std::fs::write(&jobs[3].path, b"dobry i dluzszy").unwrap();
        let counter = Arc::new(Counter::default());
        let mut found = missing(jobs.clone(), &counter, &CancellationToken::new())
            .await
            .unwrap();
        found.sort_by_key(|job| jobs.iter().position(|other| other == job));
        assert_eq!(found, jobs[2..]);
    }
}
