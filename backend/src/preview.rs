//! The attachments drawn to be looked at: images and the first page of PDFs.
//! They come from strangers: read by code without unsafe memory, within limits
//! of size and time, and what fails gives no picture instead of an end.

use crate::{Error, Result};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};
use mince_core::images::is_image;
use mince_core::preview::Preview;
use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

/// The longest side of what is drawn, in pixels.
const SIDE: u32 = 1200;
/// The largest side of an image read, and the memory to read it.
const WIDEST: u32 = 20_000;
const MEMORY: u64 = 400_000_000;
/// How long a file may take.
const PATIENCE: Duration = Duration::from_secs(15);
/// The name of the thread that draws: its panics are awaited, see the terminal.
pub const THREAD: &str = "preview";

/// `content` drawn, `SIDE` at most.
pub fn draw(kind: Preview, content: Vec<u8>) -> Result<DynamicImage> {
    let (done, drawn) = std::sync::mpsc::channel();
    std::thread::Builder::new().name(THREAD.into()).spawn(move || {
        let _ = done.send(match kind { Preview::Image => image(&content), Preview::Pdf => first_page(content) });
    })?;
    // Too long, or stopped by a broken file: nothing comes
    drawn.recv_timeout(PATIENCE).ok().flatten().ok_or(Error::Config("no_preview"))
}

/// The image of the file `path` of the user's, `side` at most, for the mail that shows it.
pub fn file(path: &Path, side: u32) -> Result<DynamicImage> {
    if !is_image(&path.to_string_lossy()) { return Err(Error::Config("no_preview")); }
    let picture = draw(Preview::Image, std::fs::read(path)?)?;
    Ok(if picture.width().max(picture.height()) > side { picture.thumbnail(side, side) } else { picture })
}

/// `picture` as a PNG in a `data:` address, for the window.
pub fn address(picture: &DynamicImage) -> Result<String> {
    use base64::Engine;
    let mut png = Cursor::new(vec![]);
    picture.write_to(&mut png, image::ImageFormat::Png).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner())))
}

fn image(content: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(content)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(WIDEST), Some(WIDEST), Some(MEMORY));
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    // Photos are often lying on their side, and say so
    let turned = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if picture.width().max(picture.height()) > SIDE { picture = picture.thumbnail(SIDE, SIDE); }
    if let Some(t) = turned { picture.apply_orientation(t); }
    Some(picture)
}

fn first_page(content: Vec<u8>) -> Option<DynamicImage> {
    let pdf = Pdf::new(content).ok()?;
    let page = pdf.pages().first()?;
    let (width, height) = page.render_dimensions();
    let longest = width.max(height);
    if !longest.is_finite() || width.min(height) <= 0.0 { return None; }
    let scale = SIDE as f32 / longest;
    // A page as thin as a line has no pixel
    if width.min(height) * scale < 1.0 { return None; }
    let drawn = hayro::render(page, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE });
    // On white, nothing is transparent
    RgbaImage::from_raw(drawn.width().into(), drawn.height().into(), drawn.data_as_u8_slice().to_vec()).map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{picture, PDF};

    #[test]
    fn images_made_small() {
        let small = draw(Preview::Image, picture(30, 20)).unwrap();
        assert_eq!((small.width(), small.height()), (30, 20));
        let large = draw(Preview::Image, picture(2400, 600)).unwrap();
        assert_eq!((large.width(), large.height()), (1200, 300));
        assert!(address(&small).unwrap().starts_with("data:image/png;base64,iVBOR"));
    }

    #[test]
    fn an_image_of_the_user() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        std::fs::write(&path, picture(900, 300)).unwrap();
        let size = |side| file(&path, side).map(|p| (p.width(), p.height()));
        assert_eq!((size(300), size(2000)), (Ok((300, 100)), Ok((900, 300))));
        std::fs::write(&path, "x").unwrap();
        assert_eq!(size(300), Err(Error::Config("no_preview")));
        assert!(matches!(file(&dir.path().join("gone.png"), 300), Err(Error::Storage(_))));
        // Only images are read
        assert_eq!(file(&dir.path().join("a.txt"), 300).err(), Some(Error::Config("no_preview")));
    }

    #[test]
    fn the_first_page_of_a_pdf() {
        let page = draw(Preview::Pdf, PDF.to_vec()).unwrap().to_rgba8();
        assert_eq!(page.dimensions(), (600, 1200));
        // A black square at the bottom left, on white
        assert_eq!((page.get_pixel(30, 1170).0, page.get_pixel(570, 30).0), ([0, 0, 0, 255], [255; 4]));
    }

    #[test]
    fn broken_files_have_none() {
        for kind in [Preview::Image, Preview::Pdf] {
            for content in [&b""[..], b"%PDF-1.4", b"\x89PNG\r\n\x1a\n", b"note"] { assert_eq!(draw(kind, content.to_vec()).unwrap_err(), Error::Config("no_preview")); }
        }
    }
}
