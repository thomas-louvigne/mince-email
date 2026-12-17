//! Which link targets are images.

const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp"];

/// Whether a link target is an image file (by its extension).
pub fn is_image(target: &str) -> bool {
    target.rsplit_once('.').is_some_and(|(_, ext)| EXTENSIONS.contains(&ext.to_lowercase().as_str()))
}

#[cfg(test)]
#[test]
fn images_by_extension() {
    assert!(is_image("assets/Photo.PNG"));
    assert!(!is_image("report.pdf"));
    assert!(!is_image("png"));
}
