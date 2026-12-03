//! Text selection with the mouse, in logical article coordinates, and copying it out.

use crate::ArticleView;

impl ArticleView {
    /// Starts (or clears) a selection at a point.
    pub fn select_start(&mut self, x: f32, y: f32) {
        match self.doc.find_text_position(x, y) {
            Some((node, offset)) => self.doc.set_text_selection(node, offset, node, offset),
            None => self.doc.clear_text_selection(),
        }
    }

    /// Extends the selection to a point while dragging; false if nothing changed.
    pub fn select_extend(&mut self, x: f32, y: f32) -> bool {
        self.doc.extend_text_selection_to_point(x, y)
    }

    pub fn clear_selection(&mut self) {
        self.doc.clear_text_selection();
    }

    pub fn select_all(&mut self) {
        self.doc.select_all_text();
    }

    pub fn selected_text(&self) -> Option<String> {
        self.doc.get_selected_text().filter(|t| !t.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::{ArticleView, sanitize};

    #[test]
    fn select_all_copies_the_text() {
        let view_html = sanitize("<p>First line</p><p>Second line</p>");
        let mut view = ArticleView::new(&view_html, HashMap::new(), 400.0, 1.0);
        view.select_all();
        let text = view.selected_text().unwrap();
        assert_eq!(text, "First line\nSecond line");
        view.clear_selection();
        assert_eq!(view.selected_text(), None);
    }
}
