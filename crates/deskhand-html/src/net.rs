//! What Blitz may load: only the inline images the caller fetched; anything else (remote images, fonts, CSS) is
//! refused and counted, so the UI can offer to show it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};

use crate::sanitize::ATTACHMENT_PREFIX;

/// Documents get this origin, so Zammad's relative attachment URLs resolve to a host nothing else uses.
pub const BASE_URL: &str = "https://zammad.invalid/";
const HOST: &str = "zammad.invalid";

pub struct InlineOnly {
    images: HashMap<String, Bytes>,
    pub blocked: AtomicUsize,
}

impl InlineOnly {
    /// `images` maps attachment paths (`/api/v1/ticket_attachment/T/A/ID`) to their bytes.
    pub fn new(images: HashMap<String, Vec<u8>>) -> Self {
        let images = images
            .into_iter()
            .map(|(k, v)| (k, Bytes::from(v)))
            .collect();
        Self {
            images,
            blocked: AtomicUsize::new(0),
        }
    }
}

impl NetProvider for InlineOnly {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url;
        if url.host_str() == Some(HOST)
            && url.path().starts_with(ATTACHMENT_PREFIX)
            && let Some(bytes) = self.images.get(url.path())
        {
            handler.bytes(url.to_string(), bytes.clone());
            return;
        }
        self.blocked.fetch_add(1, Ordering::Relaxed);
        handler.error(url.to_string(), "blocked".into());
    }
}
