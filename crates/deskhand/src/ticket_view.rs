//! The ticket pane: fetches a ticket's articles and inline images, lays each article out with Blitz and paints only
//! the tiles the list asks for (the visible ones), keeping a few painted tiles and dropping the rest.
//!
//! Blitz documents are not `Send`, so they live on the UI thread; the network work runs on Tokio.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use deskhand_api::Client;
use deskhand_api::model::{Article, Ticket};
use deskhand_html::{ArticleView, TILE_HEIGHT, inline_image_paths, plain_to_html, sanitize};
use slint::{ComponentHandle, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};

use crate::{App, MainWindow, ThreadRow};

const HEADER_HEIGHT: f32 = 52.0;
/// Painted tiles kept at once: a screen shows two or three; the rest are repainted when scrolled back to.
const MAX_PAINTED: usize = 12;

const ROW_HEADER: i32 = 0;
const ROW_TILE: i32 = 1;

struct Thread {
    ticket_id: u64,
    views: Vec<ArticleView>,
    model: Rc<VecModel<ThreadRow>>,
    /// Rows whose tile is painted, oldest first.
    painted: VecDeque<usize>,
    /// Article holding the selection, if any.
    selected: Option<usize>,
}

thread_local! {
    static THREAD: RefCell<Option<Thread>> = const { RefCell::new(None) };
    /// Relayout after the pane stops being resized, not on every pixel.
    static RELAYOUT: slint::Timer = slint::Timer::default();
}

/// A fetched article: its sanitized HTML and the bytes of its inline images.
struct Fetched {
    article: Article,
    html: String,
    images: HashMap<String, Vec<u8>>,
}

pub fn open(ui: &MainWindow, app: &Arc<App>, ticket_id: u64) {
    let Some(client) = app.client.lock().unwrap().clone() else {
        return;
    };
    THREAD.with(|t| t.borrow_mut().take());
    ui.set_thread_rows(ModelRc::default());
    ui.set_thread_heading(SharedString::new());
    ui.set_thread_status("Loading…".into());
    let weak = ui.as_weak();
    app.runtime.spawn(async move {
        let result = fetch(&client, ticket_id).await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if ui.get_current_ticket() != ticket_id as i32 {
                return; // The agent moved on to another ticket meanwhile.
            }
            match result {
                Ok((ticket, fetched)) => show(&ui, ticket, fetched),
                Err(e) => ui.set_thread_status(format!("Could not load the ticket: {e}").into()),
            }
        });
    });
}

pub fn clear(ui: &MainWindow) {
    THREAD.with(|t| t.borrow_mut().take());
    ui.set_thread_rows(ModelRc::default());
    ui.set_thread_heading(SharedString::new());
    ui.set_thread_status(SharedString::new());
}

async fn fetch(client: &Client, ticket_id: u64) -> deskhand_api::Result<(Ticket, Vec<Fetched>)> {
    let (ticket, articles) = tokio::join!(client.ticket(ticket_id), client.articles(ticket_id));
    let (ticket, articles) = (ticket?, articles?);
    let mut fetched = Vec::with_capacity(articles.len());
    for article in articles {
        let html = if article.is_html() {
            sanitize(&article.body)
        } else {
            plain_to_html(&article.body)
        };
        let mut images = HashMap::new();
        for path in inline_image_paths(&html) {
            match image_ids(&path) {
                Some((t, a, id)) => match client.attachment(t, a, id).await {
                    Ok(bytes) => {
                        images.insert(path, bytes);
                    }
                    Err(e) => eprintln!("deskhand: inline image {path}: {e}"),
                },
                None => eprintln!("deskhand: unexpected inline image path {path}"),
            }
        }
        fetched.push(Fetched {
            article,
            html,
            images,
        });
    }
    Ok((ticket, fetched))
}

/// `/api/v1/ticket_attachment/T/A/ID` → (T, A, ID).
fn image_ids(path: &str) -> Option<(u64, u64, u64)> {
    let mut parts = path
        .strip_prefix(deskhand_html::ATTACHMENT_PREFIX)?
        .split('/');
    let mut next = || parts.next()?.parse().ok();
    Some((next()?, next()?, next()?))
}

fn show(ui: &MainWindow, ticket: Ticket, fetched: Vec<Fetched>) {
    let width = body_width(ui);
    let scale = ui.window().scale_factor();
    let mut views = Vec::with_capacity(fetched.len());
    let mut rows = Vec::new();
    for (index, f) in fetched.into_iter().enumerate() {
        let view = ArticleView::new(&f.html, f.images, width, scale);
        push_rows(&mut rows, index, &f.article, &view);
        views.push(view);
    }
    let total: f32 = rows.iter().map(|r| r.height).sum();
    let model = Rc::new(VecModel::from(rows));
    // Stored before the rows reach the UI: the list may create rows (and ask for their tiles) as soon as it gets them.
    THREAD.with(|t| {
        *t.borrow_mut() = Some(Thread {
            ticket_id: ticket.id,
            views,
            model: model.clone(),
            painted: VecDeque::new(),
            selected: None,
        })
    });
    ui.set_thread_heading(format!("#{} {}", ticket.number, ticket.title).into());
    ui.set_thread_status(SharedString::new());
    ui.set_thread_rows(ModelRc::from(model));
    // Oldest first, and the newest article in view.
    ui.set_thread_scroll_y(-(total - ui.get_thread_viewport_height()).max(0.0));
}

fn push_rows(rows: &mut Vec<ThreadRow>, index: usize, article: &Article, view: &ArticleView) {
    let header = ThreadRow {
        kind: ROW_HEADER,
        article: index as i32,
        tile: -1,
        from: article.from.clone().unwrap_or_default().into(),
        when: crate::columns::local_time(&article.created_at).into(),
        channel: article.kind.clone().into(),
        internal: article.internal,
        blocked: view.blocked_count() as i32,
        attachments: SharedString::new(),
        image: slint::Image::default(),
        height: HEADER_HEIGHT,
    };
    rows.push(header);
    let height = view.height();
    for tile in 0..view.tile_count() {
        rows.push(ThreadRow {
            kind: ROW_TILE,
            article: index as i32,
            tile: tile as i32,
            height: TILE_HEIGHT.min(height - tile as f32 * TILE_HEIGHT).max(1.0),
            ..Default::default()
        });
    }
}

fn body_width(ui: &MainWindow) -> f32 {
    ui.get_thread_body_width().max(200.0)
}

/// A tile row came into view: paint it, and drop the oldest painted tile beyond the cap.
pub fn need_tile(row: usize) {
    THREAD.with(|t| {
        let mut t = t.borrow_mut();
        let Some(thread) = t.as_mut() else { return };
        paint_row(thread, row);
        thread.painted.retain(|&r| r != row);
        thread.painted.push_back(row);
        while thread.painted.len() > MAX_PAINTED {
            let Some(old) = thread.painted.pop_front() else {
                break;
            };
            if let Some(mut data) = thread.model.row_data(old) {
                data.image = slint::Image::default();
                thread.model.set_row_data(old, data);
            }
        }
    });
}

fn paint_row(thread: &mut Thread, row: usize) {
    let Some(mut data) = thread.model.row_data(row) else {
        return;
    };
    if data.kind != ROW_TILE {
        return;
    }
    let Some(view) = thread.views.get_mut(data.article as usize) else {
        return;
    };
    let tile = view.paint_tile(data.tile as usize);
    let buffer =
        SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(&tile.rgb, tile.width, tile.height);
    data.image = slint::Image::from_rgb8(buffer);
    thread.model.set_row_data(row, data);
}

/// Mouse down or drag over a tile: select text in that article, clearing any selection in another one.
pub fn pointer(row: usize, kind: &str, x: f32, y: f32) {
    THREAD.with(|t| {
        let mut t = t.borrow_mut();
        let Some(thread) = t.as_mut() else { return };
        let Some(data) = thread.model.row_data(row) else {
            return;
        };
        let article = data.article as usize;
        let doc_y = data.tile as f32 * TILE_HEIGHT + y;
        let mut repaint = vec![article];
        if kind == "down" {
            if let Some(previous) = thread.selected.filter(|&p| p != article) {
                thread.views[previous].clear_selection();
                repaint.push(previous);
            }
            thread.views[article].select_start(x, doc_y);
            thread.selected = Some(article);
        } else if !thread.views[article].select_extend(x, doc_y) {
            return;
        }
        let rows: Vec<usize> = thread.painted.iter().copied().collect();
        for r in rows {
            if thread
                .model
                .row_data(r)
                .is_some_and(|d| repaint.contains(&(d.article as usize)))
            {
                paint_row(thread, r);
            }
        }
    });
}

/// Ctrl+A: selects the whole article holding the selection (the newest one if none).
pub fn select_all() {
    THREAD.with(|t| {
        let mut t = t.borrow_mut();
        let Some(thread) = t.as_mut() else { return };
        let Some(article) = thread.selected.or(thread.views.len().checked_sub(1)) else {
            return;
        };
        thread.views[article].select_all();
        thread.selected = Some(article);
        let rows: Vec<usize> = thread.painted.iter().copied().collect();
        for r in rows {
            if thread
                .model
                .row_data(r)
                .is_some_and(|d| d.article as usize == article)
            {
                paint_row(thread, r);
            }
        }
    });
}

/// The selected text of the thread, for the clipboard.
pub fn selected_text() -> Option<String> {
    THREAD.with(|t| {
        let t = t.borrow();
        let thread = t.as_ref()?;
        thread.views.get(thread.selected?)?.selected_text()
    })
}

/// The pane was resized: lay the articles out again once the drag settles.
pub fn width_changed(ui: &MainWindow) {
    let weak = ui.as_weak();
    RELAYOUT.with(|timer| {
        timer.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(200),
            move || {
                let Some(ui) = weak.upgrade() else { return };
                let width = body_width(&ui);
                THREAD.with(|t| {
                    let mut t = t.borrow_mut();
                    let Some(thread) = t.as_mut() else { return };
                    let headers: Vec<ThreadRow> = (0..thread.model.row_count())
                        .filter_map(|i| thread.model.row_data(i))
                        .filter(|r| r.kind == ROW_HEADER)
                        .collect();
                    let mut rows = Vec::new();
                    for (index, view) in thread.views.iter_mut().enumerate() {
                        view.set_width(width);
                        if let Some(header) = headers.get(index) {
                            rows.push(header.clone());
                        }
                        let height = view.height();
                        for tile in 0..view.tile_count() {
                            rows.push(ThreadRow {
                                kind: ROW_TILE,
                                article: index as i32,
                                tile: tile as i32,
                                height: TILE_HEIGHT
                                    .min(height - tile as f32 * TILE_HEIGHT)
                                    .max(1.0),
                                ..Default::default()
                            });
                        }
                    }
                    thread.painted.clear();
                    thread.model.set_vec(rows);
                });
            },
        )
    });
}

/// The ticket currently shown, if any.
pub fn current() -> Option<u64> {
    THREAD.with(|t| t.borrow().as_ref().map(|t| t.ticket_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_image_ids_from_path() {
        assert_eq!(
            image_ids("/api/v1/ticket_attachment/12/34/56"),
            Some((12, 34, 56))
        );
        assert_eq!(image_ids("/api/v1/ticket_attachment/12/x/56"), None);
    }
}
