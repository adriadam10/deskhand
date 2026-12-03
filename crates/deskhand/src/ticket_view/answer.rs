//! What the reply editor reads from the thread: the article it answers (and its selected text), and any article
//! to quote.

use deskhand_api::model::Article;

use super::THREAD;

/// The article a reply answers, with its HTML and the text selected in it: the article holding the selection, or
/// else the newest one the customer can see that is not a note (an email, a call, a web form).
pub fn answered() -> Option<(Article, String, Option<String>)> {
    THREAD.with(|t| {
        let t = t.borrow();
        let thread = t.as_ref()?;
        let selected = thread.selected.and_then(|i| {
            let text = thread.views.get(i)?.selected_text()?;
            Some((i, text))
        });
        let index = match &selected {
            Some((i, _)) => *i,
            None => thread
                .articles
                .iter()
                .rposition(|(a, _)| a.kind != "note" && !a.internal)?,
        };
        let (article, html) = thread.articles.get(index)?.clone();
        Some((article, html, selected.map(|(_, text)| text)))
    })
}

/// An article of the open thread and its HTML (to quote it).
pub fn article(id: u64) -> Option<(Article, String)> {
    THREAD.with(|t| {
        let t = t.borrow();
        t.as_ref()?
            .articles
            .iter()
            .find(|(a, _)| a.id == id)
            .cloned()
    })
}
