//! Article HTML to pixels: sanitizing (ammonia), layout and painting with Blitz, inline images served from bytes the
//! caller fetched from the Zammad API, and remote content blocked.
//!
//! Independent of Slint, so rendering changes can be checked by writing PNGs, without opening a window
//! (`cargo run -p deskhand-html --example render`).

mod net;
mod render;
mod sanitize;
mod select;

pub use render::{ArticleView, TILE_HEIGHT, Tile};
pub use sanitize::{ATTACHMENT_PREFIX, inline_image_paths, plain_to_html, sanitize};
