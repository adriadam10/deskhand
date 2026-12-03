//! Replying from a ticket: the editor under the thread (`ui/reply-editor.slint`), recipients worked out like
//! Zammad's web, placeholders, the HTML body built from the agent's markdown, local drafts and attachments.

pub mod address;
mod attach;
pub mod compose;
mod drafts;
mod editor;
mod persist;
pub mod recipients;
mod send;
mod shared;
mod suggest;
pub mod tags;
pub mod text_modules;

use std::sync::Arc;

use slint::ComponentHandle;

pub use editor::{closed, instance_loaded, thread_loaded};
pub use persist::flush;

use crate::{App, MainWindow, Reply};

/// Connects the `Reply` global's callbacks.
pub fn wire(ui: &MainWindow, app: &Arc<App>) {
    let reply = ui.global::<Reply>();
    macro_rules! on {
        ($setter:ident, |$ui:ident, $app:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, $app) = (ui.as_weak(), app.clone());
            reply.$setter(move |$($arg),*| {
                let Some($ui) = weak.upgrade() else { return Default::default() };
                let _ = &$app;
                $body
            });
        }};
    }
    on!(on_start, |ui, app, kind, all| editor::start(
        &ui, &app, kind, all
    ));
    on!(on_edited, |ui, app, text, cursor| suggest::edited(
        &ui,
        &app,
        &text,
        usize::try_from(cursor).unwrap_or_default()
    ));
    on!(on_suggestion_chosen, |ui, app, index| {
        suggest::suggestion_chosen(&ui, &app, usize::try_from(index).unwrap_or_default())
    });
    on!(on_paste_requested, |ui, app| attach::paste_requested(&ui));
    on!(on_attach, |ui, app| {
        let title = ui.global::<crate::ReplyTexts>().invoke_attach_title();
        attach::pick_files(&ui, &app, title.into())
    });
    on!(on_remove_attachment, |ui, app, index| {
        attach::remove(&ui, usize::try_from(index).unwrap_or_default())
    });
    on!(on_toggle_preview, |ui, app| send::toggle_preview(&ui, &app));
    on!(on_send, |ui, app, how| send::send(&ui, &app, &how));
    on!(on_pending_picked, |ui, app, date, time| {
        send::pending_picked(&ui, &app, &date, &time)
    });
    on!(on_fold, |ui, app| editor::fold(&ui));
    on!(on_discard, |ui, app| editor::discard(&ui, &app));
    on!(on_use_shared_draft, |ui, app| shared::use_shared_draft(
        &ui, &app
    ));
    on!(on_height_changed, |ui, app| {
        app.config.lock().unwrap().window.reply_height = ui.global::<Reply>().get_editor_height();
        app.save_config();
    });
}
