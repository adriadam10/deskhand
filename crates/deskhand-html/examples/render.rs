//! Renders saved articles to PNG, to check layout changes in seconds without the app.
//!
//! Usage: cargo run --release -p deskhand-html --example render -- SAMPLES_DIR OUT_DIR [WIDTH]
//!
//! SAMPLES_DIR holds one directory per article with `body.html` and its inline images as
//! `img-<ticket>-<article>-<attachment>` (the parts of `/api/v1/ticket_attachment/T/A/ID`). Prints one line per
//! article: id, layout and paint times, height, tiles, images loaded, remote resources blocked and the characters
//! "select all" copies; with `SELECT_ALL_DIR` set, the copied text is also saved there as `<id>.txt`.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use deskhand_html::{ATTACHMENT_PREFIX, ArticleView, inline_image_paths, sanitize};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(samples), Some(out)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: render SAMPLES_DIR OUT_DIR [WIDTH]");
        std::process::exit(2);
    };
    let width: f32 = args.get(3).map_or(Ok(800.0), |w| w.parse())?;
    std::fs::create_dir_all(out)?;

    let mut dirs: Vec<_> = std::fs::read_dir(samples)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    dirs.sort();
    let dump = std::env::var("SELECT_ALL_DIR").ok();
    println!("id\tlayout_ms\tpaint_ms\theight\ttiles\timages\tblocked\tselect_all_chars");
    for dir in dirs.iter().filter(|d| d.join("body.html").is_file()) {
        let id = dir.file_name().unwrap().to_string_lossy();
        let html = sanitize(&std::fs::read_to_string(dir.join("body.html"))?);
        let images = load_images(dir, &inline_image_paths(&html));
        let loaded = images.len();

        let start = Instant::now();
        let mut view = ArticleView::new(&html, images, width, 1.0);
        let layout_ms = start.elapsed().as_millis();

        let start = Instant::now();
        let tiles: Vec<_> = (0..view.tile_count()).map(|i| view.paint_tile(i)).collect();
        let paint_ms = start.elapsed().as_millis();

        let total_h: u32 = tiles.iter().map(|t| t.height).sum();
        let mut page = Vec::with_capacity((tiles[0].width * total_h * 3) as usize);
        for tile in &tiles {
            page.extend_from_slice(&tile.rgb);
        }
        image::RgbImage::from_raw(tiles[0].width, total_h, page)
            .ok_or("tile sizes do not add up")?
            .save(Path::new(out).join(format!("{id}.png")))?;
        view.select_all();
        let selected = view.selected_text().unwrap_or_default();
        if let Some(dump) = &dump {
            std::fs::write(Path::new(dump).join(format!("{id}.txt")), &selected)?;
        }
        println!(
            "{id}\t{layout_ms}\t{paint_ms}\t{:.0}\t{}\t{loaded}\t{}\t{}",
            view.height(),
            tiles.len(),
            view.blocked_count(),
            selected.chars().count()
        );
    }
    Ok(())
}

/// Reads the saved bytes of each inline image the body references.
fn load_images(dir: &Path, paths: &[String]) -> HashMap<String, Vec<u8>> {
    paths
        .iter()
        .filter_map(|path| {
            let name = format!("img-{}", path[ATTACHMENT_PREFIX.len()..].replace('/', "-"));
            std::fs::read(dir.join(name))
                .ok()
                .map(|bytes| (path.clone(), bytes))
        })
        .collect()
}
