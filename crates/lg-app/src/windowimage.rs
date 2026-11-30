//! The project's preview image, as Logic's: every save writes a picture of the main window into
//! the alternative's folder (Alternatives/<NNN>/WindowImage.jpg, at the window's size in points:
//! Logic's are 1390 × 836 for a full-screen window on a 2× display), which file managers' and
//! the Project Chooser's previews show.

use std::path::{Path, PathBuf};

pub const COMMANDS: &[&str] = &[];

/// The file a save writes in the alternative's folder.
pub const FILE: &str = "WindowImage.jpg";

/// The picture's size: the window in points (pixels / pixels per point).
pub fn point_size(px: [usize; 2], ppp: f32) -> (u32, u32) {
    let s = ppp.max(0.1);
    (((px[0] as f32 / s).round() as u32).max(1), ((px[1] as f32 / s).round() as u32).max(1))
}

/// A window screenshot as the JPEG Logic writes (scaled to points, quality 80).
pub fn encode(img: &egui::ColorImage, ppp: f32) -> Option<Vec<u8>> {
    let [w, h] = img.size;
    let rgb: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    let full = image::RgbImage::from_raw(w as u32, h as u32, rgb)?;
    let (pw, ph) = point_size(img.size, ppp);
    let pic = if (pw, ph) == (w as u32, h as u32) { full } else { image::imageops::resize(&full, pw, ph, image::imageops::FilterType::Triangle) };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&pic).ok()?;
    Some(out)
}

/// After a save: the window's next frame written as the alternative's WindowImage.jpg.
pub fn request(ctx: &egui::Context, alt: &Path) {
    let dest: PathBuf = alt.join(FILE);
    let ppp = ctx.pixels_per_point();
    let cb = egui::ScreenshotCallback::new(move |img: std::sync::Arc<egui::ColorImage>| {
        if let Some(jpg) = encode(&img, ppp) {
            let tmp = dest.with_extension("jpg.saving");
            if std::fs::write(&tmp, &jpg).is_ok() {
                let _ = std::fs::rename(&tmp, &dest);
            }
        }
    });
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_is_a_jpeg_at_the_windows_point_size() {
        assert_eq!(point_size([2780, 1672], 2.0), (1390, 836));
        assert_eq!(point_size([1600, 1000], 1.0), (1600, 1000));
        let img = egui::ColorImage::new([8, 6], vec![egui::Color32::from_rgb(10, 200, 30); 48]);
        let j = encode(&img, 2.0).unwrap();
        assert_eq!(&j[..2], &[0xFF, 0xD8], "a JPEG");
        let back = image::load_from_memory(&j).unwrap();
        assert_eq!((back.width(), back.height()), (4, 3));
    }
}
