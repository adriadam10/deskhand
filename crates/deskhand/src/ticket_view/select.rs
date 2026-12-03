//! Text selection in the thread: drag to select inside one article, Ctrl+A for a whole article, and the selected
//! text for the clipboard.

use slint::Model;

use super::{THREAD, paint_row};
use deskhand_html::TILE_HEIGHT;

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
