use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

use crate::paths::Paths;

/// Dziennik w pliku, jeden na dzień, najwyżej 7 ostatnich.
/// Brak możliwości zapisu logów nie blokuje startu launchera.
pub fn init(paths: &Paths) {
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("launcher")
        .filename_suffix("log")
        .max_log_files(7)
        .build(paths.logs());

    let filter = EnvFilter::try_from_env("WHISPY_LOG").unwrap_or_else(|_| EnvFilter::new("info"));

    match appender {
        Ok(writer) => {
            let subscriber = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(writer);
            if let Err(error) = subscriber.try_init() {
                eprintln!("Nie udało się uruchomić dziennika: {error}");
            }
        }
        Err(error) => eprintln!("Nie udało się utworzyć pliku dziennika: {error}"),
    }
}
