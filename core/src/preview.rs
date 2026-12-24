//! Which attachments can be seen without another program: images and PDFs.

use crate::mail::Attachment;

/// What is drawn of an attachment: the image itself, or the first page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview { Image, Pdf }

/// Past this size, an attachment is not drawn.
pub const LARGEST: usize = 40_000_000;

impl Attachment {
    /// How it can be shown; none for the files that can't be, or are too heavy.
    pub fn preview(&self) -> Option<Preview> {
        if self.size > LARGEST { return None; }
        by_type(&self.mime).or_else(|| by_name(&self.name))
    }
}

fn by_type(mime: &str) -> Option<Preview> {
    match mime.to_ascii_lowercase().as_str() {
        "image/png" | "image/jpeg" | "image/jpg" | "image/gif" | "image/webp" | "image/bmp" => Some(Preview::Image),
        "application/pdf" | "application/x-pdf" => Some(Preview::Pdf),
        _ => None,
    }
}

/// Many programs send all their files as `application/octet-stream`.
fn by_name(name: &str) -> Option<Preview> {
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Some(Preview::Image),
        "pdf" => Some(Preview::Pdf),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_by_their_type_or_their_name() {
        let of = |name: &str, mime: &str, size| Attachment { index: 0, name: name.into(), mime: mime.into(), size }.preview();
        assert_eq!(of("x", "IMAGE/PNG", 1), Some(Preview::Image));
        assert_eq!(of("x", "application/pdf", 1), Some(Preview::Pdf));
        assert_eq!(of("Bill.PDF", "application/octet-stream", 1), Some(Preview::Pdf));
        assert_eq!(of("a.b.jpg", "application/octet-stream", 1), Some(Preview::Image));
        for (name, mime) in [("pdf", "application/octet-stream"), ("a.txt", "text/plain"), ("a.svg", "image/svg+xml")] { assert_eq!(of(name, mime, 1), None, "{name}"); }
        assert_eq!(of("a.pdf", "application/pdf", LARGEST + 1), None);
    }
}
