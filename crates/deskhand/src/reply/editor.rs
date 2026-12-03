//! The reply editor's state on the UI thread: which ticket and article it answers, its attachments, the `::`
//! suggestions, and the local draft kept in step with what the agent types. Sending is in `send.rs`.

use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use deskhand_api::model::Instance;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::drafts;
use super::persist::{self, apply, flush, schedule_save};
use super::recipients::{self, Answered};
use super::shared::{self, check_shared_draft};
use super::{address, compose, text_modules};
use crate::{App, MainWindow, Reply, ReplyTexts};

pub const EMAIL: i32 = 0;
pub const NOTE: i32 = 1;
pub const PHONE: i32 = 2;

/// The editor of the open ticket.
pub(super) struct Editor {
    pub ticket_id: u64,
    pub group_id: u64,
    /// This account's drafts directory (none if the system has no data directory).
    pub dir: Option<PathBuf>,
    pub attachments: Vec<PathBuf>,
    pub in_reply_to: Option<String>,
    /// Article quoted in full under the reply.
    pub quote_article: Option<u64>,
    pub shared_draft_id: Option<u64>,
    /// The `::query` being typed and the modules listed for it.
    pub suggestion_range: Option<Range<usize>>,
    pub suggestion_ids: Vec<u64>,
    /// Zammad asked for the time once: a second Send goes without it.
    pub time_asked: bool,
}

thread_local! {
    pub(super) static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) };
}

pub(super) fn instance(app: &App) -> Option<Arc<Instance>> {
    app.catalogs.lock().unwrap().instance.clone()
}

pub(super) fn with<T>(f: impl FnOnce(&mut Editor) -> T) -> Option<T> {
    EDITOR.with(|e| e.borrow_mut().as_mut().map(f))
}

/// The thread of a ticket is on screen: set the editor up for it (once per ticket; the 30 s reload keeps it).
pub fn thread_loaded(ui: &MainWindow, app: &Arc<App>, ticket_id: u64, group_id: u64) {
    let reply = ui.global::<Reply>();
    let instance = instance(app);
    let group = instance.as_ref().and_then(|i| i.groups.get(&group_id));
    reply.set_can_email(group.is_some_and(|g| g.email_address_id.is_some()));
    reply.set_can_reply_all(can_reply_all(instance.as_deref()));
    if with(|e| e.ticket_id) == Some(ticket_id) {
        return;
    }
    flush(ui);
    let dir = app
        .config
        .lock()
        .unwrap()
        .account()
        .and_then(|a| Some(drafts::dir(&drafts::base()?, &a.url)));
    let draft = dir.as_deref().and_then(|d| drafts::load(d, ticket_id));
    EDITOR.with(|e| {
        *e.borrow_mut() = Some(Editor {
            ticket_id,
            group_id,
            dir,
            attachments: Vec::new(),
            in_reply_to: None,
            quote_article: None,
            shared_draft_id: None,
            suggestion_range: None,
            suggestion_ids: Vec::new(),
            time_asked: false,
        })
    });
    clear(ui, app);
    reply.set_available(true);
    reply.set_shared_draft(SharedString::new());
    if let Some(draft) = draft {
        apply(ui, app, &draft);
        reply.set_open(true);
    }
    if group.is_some_and(|g| g.shared_drafts) {
        check_shared_draft(ui, app, ticket_id);
    }
}

/// No ticket open.
pub fn closed(ui: &MainWindow) {
    flush(ui);
    EDITOR.with(|e| e.borrow_mut().take());
    let reply = ui.global::<Reply>();
    reply.set_available(false);
    reply.set_open(false);
}

fn can_reply_all(instance: Option<&Instance>) -> bool {
    let Some(crate::ticket_view::Answer { article, .. }) = crate::ticket_view::answered() else {
        return false;
    };
    let is_system = |e: &str| instance.is_some_and(|i| i.is_system_address(e));
    recipients::can_reply_all(&answered(&article), &is_system)
}

fn answered(a: &deskhand_api::model::Article) -> Answered<'_> {
    Answered {
        kind: &a.kind,
        sender: &a.sender,
        from: a.from.as_deref().unwrap_or_default(),
        to: a.to.as_deref().unwrap_or_default(),
        cc: a.cc.as_deref().unwrap_or_default(),
        reply_to: a.reply_to.as_deref().unwrap_or_default(),
        author_email: a.created_by.as_deref().unwrap_or_default(),
    }
}

/// The instance settings arrived. They load once per connection, alongside the overviews, so a ticket opened (or a
/// draft restored) in the first second got the editor set up with the defaults: an untouched editor is set up
/// again, one in use keeps what was typed and only gets what comes from the instance.
pub fn instance_loaded(ui: &MainWindow, app: &Arc<App>) {
    let Some(group_id) = with(|e| e.group_id) else {
        return;
    };
    let reply = ui.global::<Reply>();
    let instance = instance(app);
    let group = instance.as_ref().and_then(|i| i.groups.get(&group_id));
    reply.set_can_email(group.is_some_and(|g| g.email_address_id.is_some()));
    reply.set_can_reply_all(can_reply_all(instance.as_deref()));
    if !reply.get_open() && reply.get_text().is_empty() {
        clear(ui, app);
    } else {
        apply_settings(ui, app);
    }
}

/// Empty editor with the instance's defaults.
pub(super) fn clear(ui: &MainWindow, app: &App) {
    let reply = ui.global::<Reply>();
    let instance = instance(app);
    let settings = instance
        .as_ref()
        .map(|i| i.settings.clone())
        .unwrap_or_default();
    reply.set_open(false);
    reply.set_preview(false);
    reply.set_to(SharedString::new());
    reply.set_cc(SharedString::new());
    reply.set_subject(SharedString::new());
    set_text(ui, String::new(), 0);
    apply_settings(ui, app);
    reply.set_signature(reply.get_has_signature());
    reply.set_internal(settings.note_internal);
    reply.set_incoming(true);
    reply.set_time(SharedString::new());
    let default_type = instance.as_ref().and_then(|i| {
        let id = i.settings.time_accounting_type_default?;
        i.time_types
            .iter()
            .filter(|t| t.active)
            .position(|t| t.id == id)
    });
    reply.set_time_type(default_type.map_or(0, |p| p as i32 + 1));
    reply.set_attachments(model(Vec::new()));
    reply.set_suggestions(model(Vec::new()));
    reply.set_status(SharedString::new());
    reply.set_status_is_error(false);
    reply.set_busy(false);
}

/// What the editor shows because of the instance, not of the reply: the subject field, the signature box, the time.
fn apply_settings(ui: &MainWindow, app: &App) {
    let reply = ui.global::<Reply>();
    let instance = instance(app);
    let settings = instance
        .as_ref()
        .map(|i| i.settings.clone())
        .unwrap_or_default();
    let group = with(|e| e.group_id).unwrap_or_default();
    reply.set_show_subject(settings.email_subject);
    reply.set_has_signature(
        instance
            .as_ref()
            .is_some_and(|i| i.group_signature(group).is_some()),
    );
    reply.set_time_enabled(settings.time_accounting);
    reply.set_time_unit(ui.global::<ReplyTexts>().invoke_time_unit(
        settings.time_accounting_unit.clone().into(),
        settings.time_accounting_unit_custom.clone().into(),
    ));
    let types: Vec<SharedString> = if settings.time_accounting_types {
        let list = instance
            .as_ref()
            .map(|i| i.time_types.as_slice())
            .unwrap_or_default();
        std::iter::once(SharedString::from("–"))
            .chain(
                list.iter()
                    .filter(|t| t.active)
                    .map(|t| t.name.clone().into()),
            )
            .collect()
    } else {
        Vec::new()
    };
    reply.set_time_types(model(types));
}

pub(super) fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

/// Puts text into the editor (typing broke the property's binding) with the cursor at `cursor`.
pub(super) fn set_text(ui: &MainWindow, text: String, cursor: usize) {
    let reply = ui.global::<Reply>();
    reply.set_text(text.into());
    reply.set_reset_cursor(cursor as i32);
    reply.set_text_reset(reply.get_text_reset() + 1);
}

/// Reply, Reply all, Note or Call. With text already written, only the kind (and for emails the recipients)
/// change: switching from a note to an email must not lose what was typed.
pub fn start(ui: &MainWindow, app: &Arc<App>, kind: i32, all: bool) {
    let reply = ui.global::<Reply>();
    let Some(group) = with(|e| e.group_id) else {
        return;
    };
    let instance = instance(app);
    let settings = instance
        .as_ref()
        .map(|i| i.settings.clone())
        .unwrap_or_default();
    let fresh = !reply.get_open() || reply.get_text().trim().is_empty();
    reply.set_kind(kind);
    reply.set_preview(false);
    let answered_article = crate::ticket_view::answered();
    if kind == EMAIL
        && let Some(crate::ticket_view::Answer { article, .. }) = &answered_article
    {
        let is_system = |e: &str| instance.as_ref().is_some_and(|i| i.is_system_address(e));
        let customer = crate::sidebar::detail()
            .and_then(|d| d.customer().map(|c| c.email.clone()))
            .unwrap_or_default();
        let to = recipients::reply(&answered(article), all, &is_system, &customer);
        reply.set_to(address::join(&to.to).into());
        reply.set_cc(address::join(&to.cc).into());
        if settings.email_subject {
            let subject = article
                .subject
                .clone()
                .unwrap_or_else(|| ui.get_thread_title().into());
            reply.set_subject(subject.into());
        }
        with(|e| {
            e.in_reply_to = (article.kind == "email")
                .then(|| article.message_id.clone())
                .flatten();
        });
    }
    if fresh {
        let mut text = String::new();
        if let Some(crate::ticket_view::Answer { article, selection }) = &answered_article {
            if let Some((quoted, selection)) = selection {
                let header = settings.full_quote_header.then(|| quote_header(ui, quoted));
                text = compose::quote_selection(selection, header.as_deref());
            } else if kind == EMAIL && settings.full_quote {
                with(|e| e.quote_article = Some(article.id));
            }
        }
        let has_signature = instance
            .as_ref()
            .is_some_and(|i| i.group_signature(group).is_some());
        reply.set_signature(has_signature);
        reply.set_internal(settings.note_internal);
        let end = text.len();
        set_text(ui, text, end);
    }
    if kind != EMAIL {
        with(|e| e.quote_article = None);
    }
    let was_open = reply.get_open();
    reply.set_open(true);
    schedule_save(ui);
    if !was_open && crate::ticket_view::answered().is_some_and(|a| a.selection.is_none()) {
        // Once the editor took its room: the newest article in view above it.
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(80), move || {
            if let Some(ui) = weak.upgrade() {
                crate::ticket_view::scroll_to_end(&ui);
            }
        });
    }
}

/// "On 03/12/2026 12:03, Nicole Braun wrote:".
pub(super) fn quote_header(ui: &MainWindow, article: &deskhand_api::model::Article) -> String {
    let from = article.from.clone().unwrap_or_default();
    let name = from
        .split('<')
        .next()
        .map(|n| n.trim().trim_matches('"').to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or(from);
    ui.global::<ReplyTexts>()
        .invoke_wrote(
            crate::columns::local_time(&article.created_at).into(),
            name.into(),
        )
        .into()
}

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

/// Esc: folds the editor; the draft stays.
pub fn fold(ui: &MainWindow) {
    flush(ui);
    let reply = ui.global::<Reply>();
    reply.set_suggestions(model(Vec::new()));
    reply.set_open(false);
}

/// Throws the draft away.
pub fn discard(ui: &MainWindow, app: &App) {
    persist::cancel();
    if let Some((Some(dir), ticket)) = with(|e| (e.dir.clone(), e.ticket_id)) {
        drafts::remove(&dir, ticket);
    }
    with(|e| {
        e.attachments.clear();
        e.in_reply_to = None;
        e.quote_article = None;
        e.shared_draft_id = None;
        e.time_asked = false;
    });
    clear(ui, app);
}

/// After sending: nothing left to keep.
pub(super) fn sent(ui: &MainWindow, app: &App) {
    // Zammad deleted the shared draft only if this article came from it.
    if with(|e| e.shared_draft_id.is_some()) == Some(true) {
        shared::forget(ui);
    }
    discard(ui, app);
}
