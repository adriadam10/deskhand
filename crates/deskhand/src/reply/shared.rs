//! Colleagues' shared drafts (the web's "Save as draft"): shown above the reply buttons when the ticket has one,
//! loaded into the editor on request, deleted by Zammad when the reply built from it is sent.

use std::cell::RefCell;
use std::sync::Arc;

use deskhand_api::model::SharedDraft;
use slint::{ComponentHandle, SharedString};

use super::drafts::Draft;
use super::editor::{EMAIL, NOTE, PHONE, with};
use super::persist::{apply, schedule_save};
use super::text_modules;
use crate::{App, MainWindow, Reply, ReplyTexts};

pub(super) fn check_shared_draft(ui: &MainWindow, app: &Arc<App>, ticket_id: u64) {
    let Some(client) = app.client.lock().unwrap().clone() else {
        return;
    };
    let weak = ui.as_weak();
    app.runtime.spawn(async move {
        let found = client.shared_draft(ticket_id).await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if with(|e| e.ticket_id) != Some(ticket_id) {
                return;
            }
            match found {
                Ok(Some(draft)) => show_shared_draft(&ui, draft),
                Ok(None) => {}
                Err(e) => eprintln!("deskhand: could not check the shared draft: {e}"),
            }
        });
    });
}

thread_local! {
    static SHARED: RefCell<Option<SharedDraft>> = const { RefCell::new(None) };
}

fn show_shared_draft(ui: &MainWindow, draft: SharedDraft) {
    let author = draft
        .author
        .as_ref()
        .map(|u| u.display_name())
        .unwrap_or_default();
    let when = crate::columns::local_time(&draft.updated_at);
    ui.global::<Reply>().set_shared_draft(
        ui.global::<ReplyTexts>()
            .invoke_shared_draft(author.into(), when.into()),
    );
    SHARED.with(|s| *s.borrow_mut() = Some(draft));
}

/// "Use shared draft by …": its text, kind and recipients go into the editor; sending it deletes it in Zammad.
pub fn use_shared_draft(ui: &MainWindow, app: &App) {
    let Some(draft) = SHARED.with(|s| s.borrow().clone()) else {
        return;
    };
    let get = |key: &str| {
        draft
            .new_article
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let kind = match get("type").as_str() {
        "email" => EMAIL,
        "phone" => PHONE,
        _ => NOTE,
    };
    let text = text_modules::html_to_text(draft.body());
    let local = Draft {
        kind,
        to: get("to"),
        cc: get("cc"),
        subject: get("subject"),
        internal: draft
            .new_article
            .get("internal")
            .and_then(|v| v.as_bool())
            .unwrap_or(kind == NOTE),
        incoming: true,
        signature: true,
        text,
        shared_draft_id: Some(draft.id),
        ..Default::default()
    };
    apply(ui, app, &local);
    ui.global::<Reply>().set_open(true);
    schedule_save(ui);
}

/// The shared draft was sent (Zammad deleted it): the notice goes.
pub(super) fn forget(ui: &MainWindow) {
    ui.global::<Reply>().set_shared_draft(SharedString::new());

    SHARED.with(|s| s.borrow_mut().take());
}
