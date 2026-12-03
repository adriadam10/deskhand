//! Follow and tags: changes that are not ticket attributes, so they go through their own endpoints and the ticket
//! is loaded again afterwards to show the result.

use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, SharedString};

use super::fields::strings;
use super::{SIDE, client, current_id, load, show_error};
use crate::{App, MainWindow};

pub fn follow_toggled(ui: &MainWindow, app: &Arc<App>) {
    let me = app.me.lock().unwrap().as_ref().map_or(0, |u| u.id);
    let (Some(client), Some(id)) = (client(app), current_id()) else {
        return;
    };
    let mention = SIDE.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|s| s.detail.mention_of(me).map(|m| m.id))
    });
    after(ui, app, id, async move {
        match mention {
            Some(mention) => client.unfollow(mention).await,
            None => client.follow(id).await,
        }
    });
}

pub fn tag_added(ui: &MainWindow, app: &Arc<App>, tag: &str) {
    let tag = tag.trim().to_owned();
    let (Some(client), Some(id)) = (client(app), current_id()) else {
        return;
    };
    if tag.is_empty() {
        return;
    }
    ui.set_side_tag_suggestions(ModelRc::default());
    after(ui, app, id, async move { client.add_tag(id, &tag).await });
}

pub fn tag_removed(ui: &MainWindow, app: &Arc<App>, tag: &str) {
    let tag = tag.to_owned();
    let (Some(client), Some(id)) = (client(app), current_id()) else {
        return;
    };
    after(
        ui,
        app,
        id,
        async move { client.remove_tag(id, &tag).await },
    );
}

/// Runs a follow or tag change, then reloads the ticket (the answer does not carry the new state).
fn after(
    ui: &MainWindow,
    app: &Arc<App>,
    id: u64,
    request: impl Future<Output = deskhand_api::Result<()>> + Send + 'static,
) {
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = request.await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if current_id() != Some(id) {
                return;
            }
            match result {
                Ok(()) => {
                    ui.set_side_status(SharedString::new());
                    load(&ui, &app_c, id);
                }
                Err(e) => show_error(&ui, &e),
            }
        });
    });
}

/// Suggestions for the tag being typed, from two letters on; tags the ticket has are left out.
pub fn tag_typed(ui: &MainWindow, app: &Arc<App>, text: &str) {
    let term = text.trim().to_owned();
    if term.chars().count() < 2 {
        ui.set_side_tag_suggestions(ModelRc::default());
        return;
    }
    let Some(client) = client(app) else {
        return;
    };
    let weak = ui.as_weak();
    app.runtime.spawn(async move {
        let Ok(found) = client.search_tags(&term).await else {
            return;
        };
        let _ = weak.upgrade_in_event_loop(move |ui| {
            let have = SIDE.with(|s| {
                s.borrow()
                    .as_ref()
                    .map(|s| s.detail.tags.clone())
                    .unwrap_or_default()
            });
            let found: Vec<String> = found
                .into_iter()
                .filter(|t| !have.contains(t))
                .take(6)
                .collect();
            ui.set_side_tag_suggestions(strings(found));
        });
    });
}
