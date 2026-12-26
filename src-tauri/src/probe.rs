//! Próba renderowania: interfejs rysuje mały wzór, a my odczytujemy prawdziwe piksele okna.
//! Na niektórych sterownikach WebKitGTK działa poprawnie, tylko okno zostaje puste,
//! i sam interfejs nie ma jak tego zauważyć.

use serde::Deserialize;
use tauri::WebviewWindow;

use crate::error::Result;

/// Położenie wzoru w pikselach CSS.
#[derive(Debug, Clone, Copy, Deserialize)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Na Windowsie WebView2 nie ma tego problemu, a interfejs nie zleca tam próby.
#[cfg(not(target_os = "linux"))]
pub async fn is_drawn(_window: &WebviewWindow, _area: Area) -> Result<bool> {
    Ok(true)
}

#[cfg(target_os = "linux")]
pub async fn is_drawn(window: &WebviewWindow, area: Area) -> Result<bool> {
    use gtk::prelude::*;

    use crate::error::AppError;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    window.with_webview(move |webview| {
        let view = webview.inner();
        let grab = || {
            let top = view.toplevel()?;
            let (x, y) = view.translate_coordinates(&top, area.x as i32, area.y as i32)?;
            let shot = top
                .window()?
                .pixbuf(x, y, area.width as i32, area.height as i32)?;
            Some(Pixels {
                width: usize::try_from(shot.width()).ok()?,
                height: usize::try_from(shot.height()).ok()?,
                stride: usize::try_from(shot.rowstride()).ok()?,
                channels: usize::try_from(shot.n_channels()).ok()?,
                data: shot.read_pixel_bytes().to_vec(),
            })
        };
        // Odbiorca mógł już zniknąć razem z oknem, wtedy wynik nie jest potrzebny.
        let _ = sender.send(grab());
    })?;
    receiver
        .await
        .ok()
        .flatten()
        .map(|pixels| pixels.show_pattern())
        .ok_or_else(|| AppError::Probe("brak obrazu okna".into()))
}

/// Wycinek okna ze wzorem.
#[cfg(target_os = "linux")]
struct Pixels {
    width: usize,
    height: usize,
    stride: usize,
    channels: usize,
    data: Vec<u8>,
}

#[cfg(target_os = "linux")]
impl Pixels {
    /// Jasność piksela podanego jako ułamek szerokości i wysokości.
    fn luma(&self, fx: f64, fy: f64) -> Option<u32> {
        let x = (self.width as f64 * fx) as usize;
        let y = (self.height as f64 * fy) as usize;
        let start = y * self.stride + x * self.channels;
        let pixel = self.data.get(start..start + 3)?;
        Some(pixel.iter().map(|&c| u32::from(c)).sum::<u32>() / 3)
    }

    /// Wzór ma lewą połowę czarną, a prawą białą.
    fn show_pattern(&self) -> bool {
        [0.25, 0.75].into_iter().all(|fy| {
            self.luma(0.2, fy).is_some_and(|l| l < 64)
                && self.luma(0.8, fy).is_some_and(|l| l > 190)
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn picture(color: impl Fn(usize) -> u8) -> Pixels {
        let (width, height) = (64, 32);
        let data = (0..width * height)
            .flat_map(|i| [color(i % width); 3])
            .collect();
        Pixels {
            width,
            height,
            stride: width * 3,
            channels: 3,
            data,
        }
    }

    #[test]
    fn sees_the_pattern() {
        assert!(picture(|x| if x < 32 { 0 } else { 255 }).show_pattern());
    }

    #[test]
    fn uniform_window_is_blank() {
        for value in [0, 8, 128, 255] {
            assert!(!picture(|_| value).show_pattern());
        }
    }

    #[test]
    fn truncated_data_is_blank_not_a_crash() {
        let mut cut = picture(|x| if x < 32 { 0 } else { 255 });
        cut.data.truncate(100);
        assert!(!cut.show_pattern());
    }
}
