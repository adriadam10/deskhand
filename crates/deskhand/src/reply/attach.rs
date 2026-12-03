//! Attachments: picked with the desktop's file chooser (XDG portal), or pasted (files copied in the file manager,
//! or an image). Slint cannot receive files dropped from another app on Wayland (Slint 1.19, winit 0.30), so copying
//! the file and pasting it is the way in from the file manager.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use deskhand_api::model::NewAttachment;
use slint::ComponentHandle;

use super::drafts;
use super::editor::{model, with};
use super::persist::schedule_save;
use crate::{App, MainWindow, Reply};

/// What Ctrl+V found on the clipboard, if it was something to attach.
pub enum Pasted {
    Files(Vec<PathBuf>),
    /// An image saved as PNG at this path.
    Image(PathBuf),
}

/// Looks at the clipboard: files first (a copy in Dolphin also offers their names as text), then an image. `None`
/// means plain text, which the editor pastes itself.
pub fn from_clipboard(images_dir: &Path) -> Option<Pasted> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    if let Ok(files) = clipboard.get().file_list() {
        let files: Vec<PathBuf> = files.into_iter().filter(|p| p.is_file()).collect();
        if !files.is_empty() {
            return Some(Pasted::Files(files));
        }
    }
    let image = clipboard.get_image().ok()?;
    let path = images_dir.join(format!("{}.png", unique_name()));
    match save_png(&path, image.width as u32, image.height as u32, &image.bytes) {
        Ok(()) => Some(Pasted::Image(path)),
        Err(e) => {
            eprintln!("deskhand: could not save the pasted image: {e}");
            None
        }
    }
}

/// `image-20261203-120301-036`: pasted images get a readable, sortable name.
fn unique_name() -> String {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    format!("image-{}", now.strftime("%Y%m%d-%H%M%S%.3f")).replace('.', "-")
}

fn save_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(rgba).map_err(std::io::Error::other)
}

/// Opens the file chooser; `None` if the agent cancelled. The future must be awaited to the end: dropping it does
/// not close the portal's dialog (measured).
pub async fn pick(title: &str) -> Option<Vec<PathBuf>> {
    let files = rfd::AsyncFileDialog::new()
        .set_title(title)
        .pick_files()
        .await?;
    Some(files.into_iter().map(|f| f.path().to_path_buf()).collect())
}

/// Reads a file for sending.
pub fn load(path: &Path) -> std::io::Result<NewAttachment> {
    let bytes = std::fs::read(path)?;
    let name = file_name(path);
    Ok(NewAttachment::new(name.clone(), mime_type(&name), &bytes))
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned())
}

/// `informe.pdf (120 KB)` for the list under the editor.
pub fn label(path: &Path) -> String {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let size = if size >= 1024 * 1024 {
        format!("{:.1} MB", size as f64 / 1024.0 / 1024.0)
    } else {
        format!("{} KB", size.div_ceil(1024))
    };
    format!("{} ({size})", file_name(path))
}

/// MIME type from the extension; Zammad and mail clients only need it to show or open the file.
fn mime_type(name: &str) -> String {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "eml" => "message/rfc822",
        _ => "application/octet-stream",
    }
    .into()
}

/// Ctrl+V: files or an image on the clipboard become attachments.
pub(super) fn paste_requested(ui: &MainWindow) -> bool {
    let Some((dir, ticket)) = with(|e| Some((e.dir.clone()?, e.ticket_id))).flatten() else {
        return false;
    };
    match from_clipboard(&drafts::files_dir(&dir, ticket)) {
        Some(Pasted::Files(files)) => add(ui, files),
        Some(Pasted::Image(path)) => add(ui, vec![path]),
        None => return false,
    }
    true
}

pub(super) fn pick_files(ui: &MainWindow, app: &Arc<App>, title: String) {
    let weak = ui.as_weak();
    app.runtime.spawn(async move {
        if let Some(files) = pick(&title).await {
            let _ = weak.upgrade_in_event_loop(move |ui| add(&ui, files));
        }
    });
}

fn add(ui: &MainWindow, files: Vec<PathBuf>) {
    with(|e| {
        for f in files {
            if !e.attachments.contains(&f) {
                e.attachments.push(f);
            }
        }
    });
    show(ui);
    schedule_save(ui);
}

pub(super) fn remove(ui: &MainWindow, index: usize) {
    with(|e| {
        if index < e.attachments.len() {
            e.attachments.remove(index);
        }
    });
    show(ui);
    schedule_save(ui);
}

pub(super) fn show(ui: &MainWindow) {
    let labels =
        with(|e| e.attachments.iter().map(|p| label(p).into()).collect()).unwrap_or_default();
    ui.global::<Reply>().set_attachments(model(labels));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_and_labels() {
        assert_eq!(mime_type("Informe.PDF"), "application/pdf");
        assert_eq!(mime_type("sin-extension"), "application/octet-stream");
        assert_eq!(file_name(Path::new("/a/b/c.txt")), "c.txt");
    }

    #[test]
    fn png_round_trip() {
        let path = std::env::temp_dir().join(format!("deskhand-png-{}.png", std::process::id()));
        save_png(&path, 2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        let attachment = load(&path).unwrap();
        assert_eq!(attachment.mime_type, "image/png");
        assert!(
            attachment.data.starts_with("iVBORw0KGgo"),
            "PNG signature in base64"
        );
        let _ = std::fs::remove_file(path);
    }
}
