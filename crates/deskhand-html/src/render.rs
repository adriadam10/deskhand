//! Layout and painting. A tall email is painted in tiles, so the app keeps only the visible ones in memory (a full
//! 800 px wide article measured up to 24 tiles, about 1.2 MB each).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyrender::{AntiAliasing, PaintScene as _, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{DocumentConfig, UserAgentStylesheet, util::Color};
use blitz_html::HtmlDocument;
use blitz_paint::paint_scene;
use blitz_traits::shell::{ColorScheme, Viewport};
use peniko::Fill;
use peniko::kurbo::Rect;

use crate::net::{BASE_URL, InlineOnly};

/// Tile height in logical pixels.
pub const TILE_HEIGHT: f32 = 512.0;
/// Emails are written for a white page: they are painted on white in dark mode too, as mail clients do.
/// Fixed widths (a 600 px signature, a report table) are made to fit the pane: `!important` in the user-agent sheet
/// wins over the email's own styles and width attributes. What still does not fit (a table with many columns)
/// scrolls sideways in the app, from [`ArticleView::content_width`].
const EXTRA_CSS: &str = "body { font-family: sans-serif; font-size: 14px; margin: 8px; overflow-wrap: break-word; } \
    img, div, p, blockquote, center { max-width: 100% !important; box-sizing: border-box; } \
    img { height: auto !important; } \
    table { width: auto !important; } \
    pre { white-space: pre-wrap !important; }";

/// Opaque RGB pixels of one tile, `width * height * 3` bytes.
pub struct Tile {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// One article laid out at a width, ready to paint and select.
pub struct ArticleView {
    pub(crate) doc: HtmlDocument,
    pub(crate) width: f32,
    scale: f32,
    provider: Arc<InlineOnly>,
}

impl ArticleView {
    /// `html` must already be sanitized ([`crate::sanitize`] or [`crate::plain_to_html`]). `width` is in logical
    /// pixels, `scale` the window's scale factor.
    pub fn new(html: &str, images: HashMap<String, Vec<u8>>, width: f32, scale: f32) -> Self {
        let provider = Arc::new(InlineOnly::new(images));
        let config = DocumentConfig {
            base_url: Some(BASE_URL.into()),
            net_provider: Some(provider.clone()),
            ua_stylesheets: vec![
                UserAgentStylesheet::default_sheet(),
                UserAgentStylesheet::parse(EXTRA_CSS),
            ],
            viewport: Some(viewport(width, scale)),
            ..Default::default()
        };
        let mut doc = HtmlDocument::from_html(html, config);
        // Images are answered synchronously through the provider; the second pass lays them out.
        doc.resolve(0.0);
        doc.resolve(0.0);
        Self {
            doc,
            width,
            scale,
            provider,
        }
    }

    /// Lays the article out again at a new width (the ticket pane was resized).
    pub fn set_width(&mut self, width: f32) {
        if (width - self.width).abs() < 0.5 {
            return;
        }
        self.width = width;
        self.doc.set_viewport(viewport(width, self.scale));
        self.doc.resolve(0.0);
    }

    /// Height of the laid out article, in logical pixels.
    pub fn height(&self) -> f32 {
        self.doc.root_element().final_layout().size.height
    }

    /// Width of the laid out content, in logical pixels: the layout width, or more when something did not fit.
    pub fn content_width(&self) -> f32 {
        // CSSOM's scrollWidth of the root: the whole content, overflow included.
        self.doc
            .root_element()
            .scroll_width()
            .max(self.width)
            .ceil()
    }

    pub fn tile_count(&self) -> usize {
        (self.height() / TILE_HEIGHT).ceil().max(1.0) as usize
    }

    /// Remote resources refused (images, fonts, style sheets): the UI can say so.
    pub fn blocked_count(&self) -> usize {
        self.provider.blocked.load(Ordering::Relaxed)
    }

    /// Paints tile `index` (logical y from `index * TILE_HEIGHT`), selection highlight included, as wide as the
    /// content.
    pub fn paint_tile(&mut self, index: usize) -> Tile {
        let top = index as f32 * TILE_HEIGHT;
        let width = (self.content_width() * self.scale) as u32;
        let tile_h = TILE_HEIGHT.min(self.height() - top).max(1.0);
        let height = (tile_h * self.scale).ceil() as u32;
        self.doc.set_viewport_scroll(blitz_dom::Point {
            x: 0.0,
            y: f64::from(top),
        });
        let scale = f64::from(self.scale);
        let doc = &mut self.doc;
        let rgba = render_to_buffer::<VelloCpuImageRenderer, _>(
            |scene| {
                let canvas = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
                scene.fill(
                    Fill::NonZero,
                    Default::default(),
                    Color::WHITE,
                    Default::default(),
                    &canvas,
                    AntiAliasing::Enabled,
                );
                paint_scene(scene, doc, scale, width, height, 0, 0);
            },
            width,
            height,
        );
        self.doc
            .set_viewport_scroll(blitz_dom::Point { x: 0.0, y: 0.0 });
        // Painted over an opaque white canvas, so alpha is always 255 and RGBA drops to RGB as is.
        let rgb = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, _]| [r, g, b])
            .collect();
        Tile { width, height, rgb }
    }
}

fn viewport(width: f32, scale: f32) -> Viewport {
    Viewport::new(
        (width * scale) as u32,
        (800.0 * scale) as u32,
        scale,
        ColorScheme::Light,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanitize;

    #[test]
    fn lays_out_paints_and_blocks_remote_images() {
        let html = sanitize(
            r#"<p>Hello</p><table border="1"><tr><td>a</td><td>b</td></tr></table>
               <img src="https://example.com/tracker.png">"#,
        );
        let mut view = ArticleView::new(&html, HashMap::new(), 400.0, 1.0);
        assert!(view.height() > 20.0);
        assert_eq!(view.tile_count(), 1);
        let tile = view.paint_tile(0);
        assert_eq!(tile.width, 400);
        assert_eq!(tile.rgb.len(), (tile.width * tile.height * 3) as usize);
        // Not all white: the text was painted.
        assert!(tile.rgb.iter().any(|&b| b < 128));
        assert_eq!(view.blocked_count(), 1);
    }

    #[test]
    fn fixed_widths_fit_and_what_cannot_widens_the_content() {
        // A 600 px signature table and a 900 px image fit a 400 px pane.
        let html = sanitize(
            r#"<table width="600" style="width:600px"><tr><td>Signature with a long line of text</td></tr></table>
               <div style="width:900px">wide block of text</div>"#,
        );
        let mut view = ArticleView::new(&html, HashMap::new(), 400.0, 1.0);
        assert_eq!(view.content_width(), 400.0);
        assert_eq!(view.paint_tile(0).width, 400);

        // Twenty columns of unbreakable numbers cannot.
        let row: String = (0..20)
            .map(|i| format!("<td>{}</td>", 1_000_000 + i))
            .collect();
        let html = sanitize(&format!("<table><tr>{row}</tr></table>"));
        let mut view = ArticleView::new(&html, HashMap::new(), 400.0, 1.0);
        assert!(view.content_width() > 600.0, "{}", view.content_width());
        assert_eq!(view.paint_tile(0).width as f32, view.content_width());
    }
}
