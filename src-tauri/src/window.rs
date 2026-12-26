use std::time::Duration;

use tauri::window::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::Result;
use crate::paths::Paths;

pub const MAIN: &str = "main";

/// Okno powstaje ukryte. Pokazuje je interfejs, gdy jest gotowy, więc nie widać pustego tła.
pub fn open_main(app: &AppHandle) -> Result<()> {
    let window = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title("Whispy Client")
        .inner_size(1040.0, 680.0)
        .min_inner_size(960.0, 600.0)
        .center()
        .decorations(false)
        .background_color(Color(0, 0, 0, 255))
        .shadow(false)
        .visible(false)
        .data_directory(app.state::<Paths>().webview())
        .build()?;

    #[cfg(target_os = "linux")]
    {
        crate::webkit::tune(&window)?;
        let closing = window.clone();
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                crate::webkit::end_process(&closing);
            }
        });
    }

    // Gdyby interfejs się nie zgłosił, i tak pokaż okno, zamiast zostawiać niewidoczny proces.
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(8)).await;
        if matches!(window.is_visible(), Ok(false)) {
            tracing::error!("interfejs nie zgłosił gotowości w 8 s");
            if let Err(error) = window.show() {
                tracing::error!("nie udało się pokazać okna: {error}");
            }
        }
    });
    Ok(())
}

/// Zamyka launcher na czas gry. Okno znika od razu, a proces strony zaraz po nim.
pub fn quit(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        if let Err(error) = window.hide() {
            tracing::warn!("nie udało się ukryć okna: {error}");
        }
        #[cfg(target_os = "linux")]
        crate::webkit::end_process(&window);
    }
    app.exit(0);
}

pub fn focus_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    let result = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = result {
        tracing::warn!("nie udało się przywołać okna: {error}");
    }
}
