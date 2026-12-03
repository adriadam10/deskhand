//! The local draft kept in step with the editor: saved a second after the last change, at once when switching
//! tickets, folding or quitting, and put back into the editor when the ticket is opened again.

use std::time::Duration;

use slint::ComponentHandle;

use super::drafts::{self, Draft};
use super::editor::{clear, set_text, with};
use crate::{App, MainWindow, Reply};

thread_local! {
    static SAVE_TIMER: slint::Timer = slint::Timer::default();
}

/// A draft about to be thrown away must not be written back a second later.
pub(super) fn cancel() {
    SAVE_TIMER.with(slint::Timer::stop);
}

pub(super) fn schedule_save(ui: &MainWindow) {
    let weak = ui.as_weak();
    SAVE_TIMER.with(|t| {
        t.start(
            slint::TimerMode::SingleShot,
            Duration::from_secs(1),
            move || {
                if let Some(ui) = weak.upgrade() {
                    save(&ui);
                }
            },
        )
    });
}

/// Saves a pending draft now (switching tickets, folding, quitting).
pub fn flush(ui: &MainWindow) {
    let pending = SAVE_TIMER.with(|t| {
        let running = t.running();
        t.stop();
        running
    });
    if pending {
        save(ui);
    }
}

fn save(ui: &MainWindow) {
    let draft = current(ui);
    let Some((Some(dir), ticket)) = with(|e| (e.dir.clone(), e.ticket_id)) else {
        return;
    };
    let empty = draft.text.trim().is_empty() && draft.attachments.is_empty();
    let result = if empty {
        drafts::remove(&dir, ticket);
        Ok(())
    } else {
        drafts::save(&dir, ticket, &draft)
    };
    if let Err(e) = result {
        eprintln!("deskhand: could not save the draft of ticket {ticket}: {e}");
    }
}

/// What the editor holds now, as a draft.
pub(super) fn current(ui: &MainWindow) -> Draft {
    let reply = ui.global::<Reply>();
    let mut draft = Draft {
        kind: reply.get_kind(),
        to: reply.get_to().into(),
        cc: reply.get_cc().into(),
        subject: reply.get_subject().into(),
        text: reply.get_text().into(),
        internal: reply.get_internal(),
        incoming: reply.get_incoming(),
        signature: reply.get_signature(),
        time: reply.get_time().into(),
        time_type: reply.get_time_type(),
        ..Default::default()
    };
    with(|e| {
        draft.attachments = e.attachments.clone();
        draft.in_reply_to = e.in_reply_to.clone();
        draft.quote_article = e.quote_article;
        draft.shared_draft_id = e.shared_draft_id;
    });
    draft
}

pub(super) fn apply(ui: &MainWindow, app: &App, draft: &Draft) {
    let reply = ui.global::<Reply>();
    clear(ui, app);
    reply.set_kind(draft.kind);
    reply.set_to(draft.to.clone().into());
    reply.set_cc(draft.cc.clone().into());
    reply.set_subject(draft.subject.clone().into());
    reply.set_internal(draft.internal);
    reply.set_incoming(draft.incoming);
    reply.set_signature(draft.signature && reply.get_has_signature());
    reply.set_time(draft.time.clone().into());
    reply.set_time_type(draft.time_type);
    set_text(ui, draft.text.clone(), draft.text.len());
    with(|e| {
        e.attachments = draft
            .attachments
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect();
        e.in_reply_to = draft.in_reply_to.clone();
        e.quote_article = draft.quote_article;
        e.shared_draft_id = draft.shared_draft_id;
    });
    super::attach::show(ui);
}
