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

    /// Selects from the first to the last text found scanning the page: Blitz has no select-all yet, and on very
    /// long logs this still stops short of the end.
    pub fn select_all(&mut self) {
        let height = self.height() as u32;
        let xs = [10.0, self.width * 0.25, self.width * 0.5];
        let hit = |y: u32| {
            xs.iter()
                .find_map(|&x| self.doc.find_text_position(x, y as f32))
        };
        let first = (0..height).step_by(4).find_map(hit);
        let last = (0..height).rev().step_by(4).find_map(hit);
        if let (Some((start, start_offset)), Some((end, _))) = (first, last) {
            let end_offset = self.doc.get_node(end).map_or(0, |n| n.text_content().len());
            self.doc
                .set_text_selection(start, start_offset, end, end_offset);
        }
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
        assert!(
            text.contains("First line") && text.contains("Second line"),
            "{text}"
        );
        view.clear_selection();
        assert_eq!(view.selected_text(), None);
    }
}
