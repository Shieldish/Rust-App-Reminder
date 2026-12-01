use anyhow::{Context, Result};
use egui::IconData;
use image::imageops::FilterType;

const APP_ICON_JPEG: &[u8] = include_bytes!(
    "../../live-notification-bell-solid-icon-stream-alert-glyph-illustration-vector.jpg"
);

/// Décode et redimensionne l'icône fournie vers un tampon RGBA carré.
pub fn load_rgba(size: u32) -> Result<Vec<u8>> {
    let image = image::load_from_memory(APP_ICON_JPEG)
        .context("Impossible de décoder l'image de l'icône StreamAlert")?;
    let rgba = image
        .resize_exact(size, size, FilterType::Lanczos3)
        .into_rgba8();
    Ok(rgba.into_raw())
}

pub fn load_window_icon() -> Result<IconData> {
    const SIZE: u32 = 64;
    Ok(IconData {
        rgba: load_rgba(SIZE)?,
        width: SIZE,
        height: SIZE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_square_rgba_icon() {
        let rgba = load_rgba(32).unwrap();
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert_eq!(load_window_icon().unwrap().rgba.len(), 64 * 64 * 4);
    }
}
