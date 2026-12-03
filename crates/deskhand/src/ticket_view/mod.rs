//! The ticket pane: fetches a ticket's articles and inline images, lays each article out with Blitz and paints only
//! the tiles in view (from the scroll offset, as ListView recycles its rows), keeping a few painted and dropping the
//! rest.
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

use crate::{App, MainWindow, Texts, ThreadRow};

mod answer;
mod select;

pub use answer::{Answer, answered, article};
pub use select::{pointer, select_all, selected_text};

const HEADER_HEIGHT: f32 = 52.0;
/// Painted tiles kept at once: a screen shows two to four plus the margin; the rest are repainted when scrolled back to.
const MAX_PAINTED: usize = 12;
/// Painted above and below the visible span, so a short scroll does not show blank tiles.
const MARGIN: f32 = TILE_HEIGHT;

const ROW_HEADER: i32 = 0;
const ROW_TILE: i32 = 1;

struct Thread {
    ticket_id: u64,
    /// The articles and their sanitized HTML, for replying to and quoting them.
    articles: Vec<(Article, String)>,
    views: Vec<ArticleView>,
    model: Rc<VecModel<ThreadRow>>,
    /// Top of each row in the list, in logical pixels.
    tops: Vec<f32>,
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
    ui.set_thread_status(ui.global::<Texts>().invoke_loading());
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = fetch(&client, ticket_id).await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if ui.get_current_ticket() != ticket_id as i32 {
                return; // The agent moved on to another ticket meanwhile.
            }
            match result {
                Ok((ticket, fetched)) => {
                    let group = ticket.group_id;
                    show(&ui, ticket, fetched);
                    crate::reply::thread_loaded(&ui, &app_c, ticket_id, group);
                }
                Err(e) => ui.set_thread_status(
                    ui.global::<Texts>()
                        .invoke_ticket_failed(e.to_string().into()),
                ),
            }
        });
    });
}

pub fn clear(ui: &MainWindow) {
    crate::reply::closed(ui);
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
        // All of an article's images at once: a mail with a dozen screenshots would otherwise wait for each in turn.
        let mut downloads = tokio::task::JoinSet::new();
        for path in inline_image_paths(&html) {
            match image_ids(&path) {
                Some((t, a, id)) => {
                    let client = client.clone();
                    downloads.spawn(async move { (client.attachment(t, a, id).await, path) });
                }
                None => eprintln!("deskhand: unexpected inline image path {path}"),
            }
        }
        let mut images = HashMap::new();
        while let Some(done) = downloads.join_next().await {
            match done {
                Ok((Ok(bytes), path)) => {
                    images.insert(path, bytes);
                }
                Ok((Err(e), path)) => eprintln!("deskhand: inline image {path}: {e}"),
                Err(e) => eprintln!("deskhand: inline image download failed: {e}"),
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
    let mut articles = Vec::with_capacity(fetched.len());
    let mut rows = Vec::new();
    for (index, f) in fetched.into_iter().enumerate() {
        let view = ArticleView::new(&f.html, f.images, width, scale);
        push_rows(&mut rows, index, &f.article, &view);
        views.push(view);
        articles.push((f.article, f.html));
    }
    let (tops, total) = row_tops(&rows);
    let model = Rc::new(VecModel::from(rows));
    // Stored before the rows reach the UI: the list may create rows (and ask for their tiles) as soon as it gets them.
    THREAD.with(|t| {
        *t.borrow_mut() = Some(Thread {
            ticket_id: ticket.id,
            articles,
            views,
            model: model.clone(),
            tops,
            painted: VecDeque::new(),
            selected: None,
        })
    });
    ui.set_thread_heading(format!("#{}", ticket.number).into());
    // The sidebar sets it too once its form is in; until then the title shows read-only.
    if ui.get_thread_title().is_empty() {
        ui.set_thread_title(ticket.title.clone().into());
    }
    ui.set_thread_status(SharedString::new());
    ui.set_thread_rows(ModelRc::from(model));
    // Oldest first, and the newest article in view.
    ui.set_thread_scroll_y(-(total - ui.get_thread_viewport_height()).max(0.0));
    paint_visible(ui);
}

/// The visible height changed (window resized, reply editor opened or closed): paint the tiles now in view.
pub fn height_changed(ui: &MainWindow) {
    paint_visible(ui);
}

/// Scrolls to the newest article (the reply editor opened under it). Measured: keeping the end in place while the
/// list shrinks does not hold, as ListView moves its own offset during the resize; so this runs once it settled.
pub fn scroll_to_end(ui: &MainWindow) {
    let total = THREAD.with(|t| {
        let t = t.borrow();
        let thread = t.as_ref()?;
        let last = thread.model.row_count().checked_sub(1)?;
        Some(thread.tops[last] + thread.model.row_data(last)?.height)
    });
    if let Some(total) = total {
        ui.set_thread_scroll_y(-(total - ui.get_thread_viewport_height()).max(0.0));
        paint_visible(ui);
    }
}

/// Top of each row and the total height.
fn row_tops(rows: &[ThreadRow]) -> (Vec<f32>, f32) {
    let mut y = 0.0;
    let tops = rows
        .iter()
        .map(|r| {
            let top = y;
            y += r.height;
            top
        })
        .collect();
    (tops, y)
}

/// Rows overlapping `[top, bottom)`.
fn rows_in(
    tops: &[f32],
    rows_height: impl Fn(usize) -> f32,
    top: f32,
    bottom: f32,
) -> std::ops::Range<usize> {
    let first = tops.partition_point(|&t| t <= top).saturating_sub(1);
    let first = (first..tops.len())
        .find(|&r| tops[r] + rows_height(r) > top)
        .unwrap_or(tops.len());
    let end = tops.partition_point(|&t| t < bottom);
    first..end.max(first)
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
        height: HEADER_HEIGHT,
        ..Default::default()
    };
    rows.push(header);
    push_tiles(rows, index, view);
}

fn push_tiles(rows: &mut Vec<ThreadRow>, index: usize, view: &ArticleView) {
    let (height, count) = (view.height(), view.tile_count());
    for tile in 0..count {
        rows.push(ThreadRow {
            kind: ROW_TILE,
            article: index as i32,
            tile: tile as i32,
            height: TILE_HEIGHT.min(height - tile as f32 * TILE_HEIGHT).max(1.0),
            content_width: view.content_width(),
            last: tile + 1 == count,
            ..Default::default()
        });
    }
}

/// Scrolls an article sideways to `offset` (clamped to its content), on every tile of it.
pub fn hscroll(ui: &MainWindow, row: usize, offset: f32) {
    let width = body_width(ui);
    THREAD.with(|t| {
        let t = t.borrow();
        let Some(thread) = t.as_ref() else { return };
        let Some(data) = thread.model.row_data(row) else {
            return;
        };
        let offset = offset.clamp(0.0, (data.content_width - width).max(0.0));
        for r in 0..thread.model.row_count() {
            if let Some(mut d) = thread.model.row_data(r)
                && d.kind == ROW_TILE
                && d.article == data.article
                && d.offset_x != offset
            {
                d.offset_x = offset;
                thread.model.set_row_data(r, d);
            }
        }
    });
}

fn body_width(ui: &MainWindow) -> f32 {
    ui.get_thread_body_width().max(200.0)
}

/// The list scrolled or was resized: paint the tiles in view (plus a margin) that are not painted yet, and drop the
/// oldest painted tiles beyond the cap.
pub fn paint_visible(ui: &MainWindow) {
    let top = -ui.get_thread_scroll_y() - MARGIN;
    let bottom = -ui.get_thread_scroll_y() + ui.get_thread_viewport_height() + MARGIN;
    THREAD.with(|t| {
        let mut t = t.borrow_mut();
        let Some(thread) = t.as_mut() else { return };
        let model = thread.model.clone();
        let height = |r: usize| model.row_data(r).map_or(0.0, |d| d.height);
        let visible = rows_in(&thread.tops, height, top, bottom);
        for row in visible.clone() {
            if thread.painted.contains(&row) {
                continue;
            }
            if paint_row(thread, row) {
                thread.painted.push_back(row);
            }
        }
        // Oldest first, but never a tile still in view.
        while thread.painted.len() > MAX_PAINTED {
            let Some(pos) = thread.painted.iter().position(|r| !visible.contains(r)) else {
                break;
            };
            let Some(old) = thread.painted.remove(pos) else {
                break;
            };
            if let Some(mut data) = thread.model.row_data(old) {
                data.image = slint::Image::default();
                thread.model.set_row_data(old, data);
            }
        }
    });
}

/// Paints a tile row; false for a header row or a row that no longer exists.
fn paint_row(thread: &mut Thread, row: usize) -> bool {
    let Some(mut data) = thread.model.row_data(row) else {
        return false;
    };
    if data.kind != ROW_TILE {
        return false;
    }
    let Some(view) = thread.views.get_mut(data.article as usize) else {
        return false;
    };
    let tile = view.paint_tile(data.tile as usize);
    let buffer =
        SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(&tile.rgb, tile.width, tile.height);
    data.image = slint::Image::from_rgb8(buffer);
    thread.model.set_row_data(row, data);
    true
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
                        push_tiles(&mut rows, index, view);
                    }
                    thread.tops = row_tops(&rows).0;
                    thread.painted.clear();
                    thread.model.set_vec(rows);
                });
                paint_visible(&ui);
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

    #[test]
    fn rows_overlapping_a_span() {
        // Rows 0..4 of height 52, 512, 512, 100 → tops 0, 52, 564, 1076.
        let heights = [52.0, 512.0, 512.0, 100.0];
        let tops = [0.0, 52.0, 564.0, 1076.0];
        let h = |r: usize| heights[r];
        assert_eq!(rows_in(&tops, h, 0.0, 10.0), 0..1);
        assert_eq!(rows_in(&tops, h, 60.0, 600.0), 1..3);
        assert_eq!(rows_in(&tops, h, 564.0, 565.0), 2..3);
        assert_eq!(rows_in(&tops, h, -500.0, 5000.0), 0..4);
        assert_eq!(rows_in(&tops, h, 2000.0, 3000.0), 4..4);
    }
}
