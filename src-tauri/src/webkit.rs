//! Ustawienia WebKitGTK, których Tauri nie udostępnia.

use std::ffi::{CStr, c_char, c_int, c_void};

use gtk::glib::translate::ToGlibPtr;
use tauri::WebviewWindow;
use webkit2gtk::WebViewExt;

/// WebKit domyślnie odświeża stronę około 60 razy na sekundę, także na monitorze 240 Hz.
const LIMIT_60_FPS: &CStr = c"PreferPageRenderingUpdatesNear60FPS";

type GetAll = unsafe extern "C" fn() -> *mut c_void;
type ListLen = unsafe extern "C" fn(*mut c_void) -> usize;
type ListGet = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
type ListFree = unsafe extern "C" fn(*mut c_void);
type FeatureId = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type SetEnabled = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int);

/// Funkcje istnieją od WebKitGTK 2.42. Szukamy ich dopiero w trakcie działania, żeby ten sam
/// pakiet uruchamiał się też na starszych systemach.
fn symbol(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: nazwa jest poprawnym napisem C.
    let address = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!address.is_null()).then_some(address)
}

fn disable_feature(settings: *mut c_void, wanted: &CStr) -> Option<()> {
    // SAFETY: sygnatury odpowiadają nagłówkom WebKitSettings.h i WebKitFeature.h.
    unsafe {
        let get_all: GetAll = std::mem::transmute(symbol(c"webkit_settings_get_all_features")?);
        let len: ListLen = std::mem::transmute(symbol(c"webkit_feature_list_get_length")?);
        let get: ListGet = std::mem::transmute(symbol(c"webkit_feature_list_get")?);
        let free: ListFree = std::mem::transmute(symbol(c"webkit_feature_list_unref")?);
        let id: FeatureId = std::mem::transmute(symbol(c"webkit_feature_get_identifier")?);
        let set: SetEnabled = std::mem::transmute(symbol(c"webkit_settings_set_feature_enabled")?);

        let list = get_all();
        if list.is_null() {
            return None;
        }
        let feature = (0..len(list)).map(|i| get(list, i)).find(|&feature| {
            let name = id(feature);
            !name.is_null() && CStr::from_ptr(name) == wanted
        });
        if let Some(feature) = feature {
            set(settings, feature, 0);
        }
        free(list);
        feature.map(|_| ())
    }
}

pub fn tune(window: &WebviewWindow) -> tauri::Result<()> {
    window.with_webview(|webview| {
        let Some(settings) = webview.inner().settings() else {
            return;
        };
        let settings: *mut webkit2gtk::ffi::WebKitSettings = settings.to_glib_none().0;
        if disable_feature(settings.cast(), LIMIT_60_FPS).is_none() {
            tracing::info!("ta wersja WebKitGTK nie pozwala zdjąć limitu 60 kl./s");
        }
    })
}

/// Kończy proces strony od razu, zanim zacznie sam po sobie sprzątać. Przy zwykłym zamykaniu
/// wysypuje się on w sterowniku NVIDIA (libnvidia-eglcore 620.73), co przy każdym zamknięciu
/// okna zostawia w systemie zrzut awarii. Interfejs nie trzyma żadnych niezapisanych danych.
pub fn end_process(window: &WebviewWindow) {
    if let Err(error) = window.with_webview(|webview| webview.inner().terminate_web_process()) {
        tracing::warn!("nie udało się zakończyć procesu WebKit: {error}");
    }
}
