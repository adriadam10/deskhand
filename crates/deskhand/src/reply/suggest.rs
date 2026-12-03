//! `::` text modules while typing: the suggestions under the cursor and the module put in place of the query.

use std::sync::Arc;

use slint::{ComponentHandle, SharedString};

use super::editor::{instance, model, set_text, with};
use super::persist::schedule_save;
use super::text_modules;
use crate::{App, MainWindow, Reply};

/// Every edit: save the draft a second later and look for a `::` text module query.
pub fn edited(ui: &MainWindow, app: &Arc<App>, text: &str, cursor: usize) {
    schedule_save(ui);
    let reply = ui.global::<Reply>();
    let instance = instance(app);
    let group = with(|e| e.group_id).unwrap_or_default();
    let found = text_modules::trigger(text, cursor).and_then(|(range, query)| {
        let modules = text_modules::matching(instance.as_ref()?.text_modules_for(group), query, 8);
        (!modules.is_empty()).then(|| {
            let names: Vec<SharedString> = modules
                .iter()
                .map(|m| match m.keywords.as_deref().filter(|k| !k.is_empty()) {
                    Some(k) => format!("{} · {k}", m.name).into(),
                    None => m.name.clone().into(),
                })
                .collect();
            (
                range,
                modules.iter().map(|m| m.id).collect::<Vec<_>>(),
                names,
            )
        })
    });
    let (range, ids, names) =
        found.map_or((None, Vec::new(), Vec::new()), |(r, i, n)| (Some(r), i, n));
    with(|e| {
        e.suggestion_range = range;
        e.suggestion_ids = ids;
    });
    if names.len() != slint::Model::row_count(&reply.get_suggestions()) {
        reply.set_suggestion(0);
    }
    reply.set_suggestions(model(names));
}

/// A text module picked from the list: its text, placeholders filled, in place of the `::query`.
pub fn suggestion_chosen(ui: &MainWindow, app: &Arc<App>, index: usize) {
    let reply = ui.global::<Reply>();
    let Some((range, id)) =
        with(|e| Some((e.suggestion_range.clone()?, *e.suggestion_ids.get(index)?))).flatten()
    else {
        return;
    };
    let Some(module) =
        instance(app).and_then(|i| i.text_modules.iter().find(|m| m.id == id).cloned())
    else {
        return;
    };
    let filled = super::tags::replace(&module.content, &super::send::context(ui, app));
    let insert = text_modules::html_to_text(&filled);
    let (text, cursor) = text_modules::apply(&reply.get_text(), range, &insert);
    with(|e| {
        e.suggestion_range = None;
        e.suggestion_ids.clear();
    });
    reply.set_suggestions(model(Vec::new()));
    set_text(ui, text, cursor);
    schedule_save(ui);
}
