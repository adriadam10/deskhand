//! What the reply editor reads from the thread: the article it answers (and its selected text), and any article
//! to quote.

use deskhand_api::model::Article;

use super::THREAD;

/// What a reply answers and quotes.
pub struct Answer {
    /// The article answered: recipients, subject, `In-Reply-To`.
    pub article: Article,
    /// The text selected in the thread and the article holding it, to quote.
    pub selection: Option<(Article, String)>,
}

/// A reply answers the selected article when the customer can see it and it is not a note (an email, a call, a web
/// form); otherwise the newest such article: a selection in a note is quoted, but nobody is written to there.
pub fn answered() -> Option<Answer> {
    THREAD.with(|t| {
        let t = t.borrow();
        let thread = t.as_ref()?;
        let answerable = |(a, _): &(Article, String)| a.kind != "note" && !a.internal;
        let selected = thread.selected.and_then(|i| {
            let text = thread.views.get(i)?.selected_text()?;
            Some((i, text))
        });
        let index = match &selected {
            Some((i, _)) if thread.articles.get(*i).is_some_and(answerable) => *i,
            _ => thread.articles.iter().rposition(answerable)?,
        };
        let article = thread.articles.get(index)?.0.clone();
        let selection =
            selected.and_then(|(i, text)| Some((thread.articles.get(i)?.0.clone(), text)));
        Some(Answer { article, selection })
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
