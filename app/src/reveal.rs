//! A file saved shown in the file manager of the system.

use mince_backend::{Error, Result};
use std::path::Path;

/// The folder of `file` opened, the file selected where the file manager can.
pub fn show(file: &Path) -> Result<()> {
    if !file.exists() { return Err(Error::NotFound); }
    if tauri_plugin_opener::reveal_item_in_dir(file).is_ok() { return Ok(()); }
    tauri_plugin_opener::open_path(file.parent().unwrap_or(file), None::<&str>).map_err(|e| Error::Storage(e.to_string()))
}

#[cfg(test)]
#[test]
fn a_file_gone_is_told() { assert_eq!(show(Path::new("/nowhere/a.pdf")), Err(Error::NotFound)); }
