//! The ticket's sidebar: loads the ticket's form, asks Zammad's core workflow what it allows after every change,
//! and saves each change at once with only the fields it touched. A failed save puts the old value back and says
//! why; the 30 s refresh leaves the sidebar alone while the agent is typing or a change waits to be saved.
//!
//! Like the thread, its state lives on the UI thread; requests run on Tokio.

mod fields;
mod follow_tags;
mod form;

pub use follow_tags::{follow_toggled, tag_added, tag_removed, tag_typed};

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use deskhand_api::model::{TicketDetail, User, Workflow};
use deskhand_api::{Client, Error};
use serde_json::{Map, Value};
use slint::{ComponentHandle, ModelRc, SharedString};

use crate::{App, Date, MainWindow, Texts, Time};
use fields::{Names, strings};
use form::Form;

struct Side {
    detail: TicketDetail,
    form: Form,
    /// A save is on its way: further changes wait for its answer.
    saving: bool,
}

/// Changes wait this long for the next one before they are checked and saved: Slint's ComboBox reports every
/// arrow key press as a selection, and stepping through the states with the keyboard must not save each state on
/// the way ("closed" can send the customer an email).
const SETTLE: std::time::Duration = std::time::Duration::from_millis(700);

thread_local! {
    static SIDE: RefCell<Option<Side>> = const { RefCell::new(None) };
    static SETTLE_TIMER: slint::Timer = slint::Timer::default();
}

pub(super) fn client(app: &App) -> Option<Client> {
    app.client.lock().unwrap().clone()
}

/// The open ticket as the sidebar loaded it (customer, owner…), for the reply's placeholders.
pub fn detail() -> Option<TicketDetail> {
    SIDE.with(|s| s.borrow().as_ref().map(|s| s.detail.clone()))
}

/// Reloads the sidebar after something else changed the ticket (a reply that closed it).
pub fn load_after_change(ui: &MainWindow, app: &Arc<App>, ticket_id: u64) {
    load(ui, app, ticket_id);
}

/// A pending date shortcut ("tomorrow", "monday", "week") as Zammad's value, shared with the reply's Send menu.
pub fn pending_shortcut(which: &str, now: &jiff::ZonedDateTime) -> Option<String> {
    fields::shortcut(which, now)
}

/// A picked date and time as Zammad's datetime value.
pub fn picked_datetime(date: &Date, time: &Time) -> Option<String> {
    fields::picked("datetime", date, time)
}

pub(super) fn current_id() -> Option<u64> {
    SIDE.with(|s| s.borrow().as_ref().map(|s| s.form.ticket_id))
}

/// Loads the ticket's form and what the workflow allows for it.
pub fn open(ui: &MainWindow, app: &Arc<App>, ticket_id: u64) {
    // A change still settling belongs to the ticket being left: it is dropped, not saved on the new one.
    SETTLE_TIMER.with(slint::Timer::stop);
    SIDE.with(|s| s.borrow_mut().take());
    ui.set_side_ready(false);
    ui.set_thread_title(SharedString::new());
    ui.set_side_status(SharedString::new());
    ui.set_side_tag_suggestions(ModelRc::default());
    load(ui, app, ticket_id);
}

pub fn clear(ui: &MainWindow) {
    SETTLE_TIMER.with(slint::Timer::stop);
    SIDE.with(|s| s.borrow_mut().take());
    ui.set_side_ready(false);
    ui.set_thread_title(SharedString::new());
}

/// Every 30 s with the list: the ticket again, unless the agent is in the middle of a change.
pub fn refresh(ui: &MainWindow, app: &Arc<App>) {
    let busy = SIDE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|s| s.saving || s.form.has_changes())
    });
    if busy == Some(false)
        && !ui.get_side_editing()
        && let Some(id) = current_id()
    {
        load(ui, app, id);
    }
}

pub(super) fn load(ui: &MainWindow, app: &Arc<App>, ticket_id: u64) {
    let Some(client) = client(app) else {
        return;
    };
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = async {
            let detail = client.ticket_detail(ticket_id).await?;
            let mut form = Form::new(&detail);
            let flow = client.workflow(ticket_id, form.params()).await?;
            form.apply(flow);
            // Opening changes nothing: a value the workflow would no longer allow (an owner who left the group)
            // stays until the agent changes something.
            form.revert();
            Ok::<_, Error>((detail, form))
        }
        .await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if ui.get_current_ticket() != ticket_id as i32 {
                return;
            }
            match result {
                Ok((detail, form)) => {
                    // A refresh that lands while the agent started a change is dropped.
                    let busy = SIDE.with(|s| {
                        s.borrow()
                            .as_ref()
                            .is_some_and(|s| s.saving || s.form.has_changes())
                    });
                    if busy {
                        return;
                    }
                    SIDE.with(|s| {
                        *s.borrow_mut() = Some(Side {
                            detail,
                            form,
                            saving: false,
                        })
                    });
                    ui.set_side_ready(true);
                    render(&ui, &app_c);
                }
                Err(e) => show_error(&ui, &e),
            }
        });
    });
}

/// Draws the sidebar from the state.
fn render(ui: &MainWindow, app: &App) {
    let me = app.me.lock().unwrap().as_ref().map_or(0, |u| u.id);
    let catalogs = app.catalogs.lock().unwrap();
    SIDE.with(|s| {
        let s = s.borrow();
        let Some(side) = s.as_ref() else {
            return;
        };
        let mut users: HashMap<u64, User> = side.detail.assets.users.clone();
        users.extend(side.form.workflow.assets.users.clone());
        let names = Names {
            catalogs: &catalogs,
            users: &users,
        };
        let built = fields::build(ui, &side.form, &names);
        ui.set_side_fields(ModelRc::from(std::rc::Rc::new(slint::VecModel::from(
            built,
        ))));
        ui.set_thread_title(side.detail.ticket.title.clone().into());
        ui.set_side_following(side.detail.mention_of(me).is_some());
        ui.set_side_tags(strings(side.detail.tags.clone()));
        let customer = side.detail.customer();
        let text = |f: fn(&User) -> String| customer.map(f).unwrap_or_default().into();
        ui.set_side_customer_name(text(User::display_name));
        ui.set_side_customer_email(text(|u| u.email.clone()));
        ui.set_side_customer_phone(text(|u| {
            if u.phone.is_empty() {
                u.mobile.clone()
            } else {
                u.phone.clone()
            }
        }));
        ui.set_side_customer_organization(
            side.detail
                .organization()
                .map(|o| o.name.clone())
                .unwrap_or_default()
                .into(),
        );
        if !side.saving {
            let waiting = side
                .form
                .missing()
                .first()
                .filter(|_| side.form.has_changes())
                .and_then(|name| side.form.field(name));
            if let Some(attribute) = waiting {
                let label = fields::label(ui, attribute);
                ui.set_side_status(ui.global::<Texts>().invoke_fill_in(label.into()));
                ui.set_side_status_is_error(false);
            }
        }
    });
}

/// A select picked, text accepted or a date chosen.
pub fn field_changed(ui: &MainWindow, app: &Arc<App>, name: &str, value: &str) {
    let changed = SIDE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(side) = s.as_mut().filter(|s| !s.saving) else {
            return false;
        };
        side.form.set(name, value);
        true
    });
    if changed {
        ui.set_side_status(SharedString::new());
        let (weak, app_c) = (ui.as_weak(), app.clone());
        SETTLE_TIMER.with(|t| {
            t.start(slint::TimerMode::SingleShot, SETTLE, move || {
                if let Some(ui) = weak.upgrade() {
                    recheck(&ui, &app_c);
                }
            })
        });
    }
}

/// A multiselect box ticked or unticked.
pub fn field_toggled(ui: &MainWindow, app: &Arc<App>, name: &str, value: &str, on: bool) {
    let lines = SIDE.with(|s| {
        let s = s.borrow();
        let side = s.as_ref()?;
        let mut values: Vec<String> = match side.form.value(name) {
            Value::Array(items) => items.iter().map(deskhand_api::model::text).collect(),
            _ => Vec::new(),
        };
        values.retain(|v| v != value);
        if on {
            values.push(value.to_owned());
        }
        Some(values.join("\n"))
    });
    if let Some(lines) = lines {
        field_changed(ui, app, name, &lines);
    }
}

pub fn date_picked(ui: &MainWindow, app: &Arc<App>, name: &str, date: &Date, time: &Time) {
    let kind = SIDE.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|s| s.form.field(name).map(|a| a.tag.clone()))
    });
    if let Some(value) = kind.and_then(|k| fields::picked(&k, date, time)) {
        field_changed(ui, app, name, &value);
    }
}

pub fn shortcut(ui: &MainWindow, app: &Arc<App>, name: &str, which: &str) {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    if let Some(value) = fields::shortcut(which, &now) {
        field_changed(ui, app, name, &value);
    }
}

/// Asks the workflow about the new values, then saves if nothing mandatory is missing.
fn recheck(ui: &MainWindow, app: &Arc<App>) {
    let Some(client) = client(app) else {
        return;
    };
    let Some((id, params)) = SIDE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|s| (s.form.ticket_id, s.form.params().clone()))
    }) else {
        return;
    };
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = client.workflow(id, &params).await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if current_id() != Some(id) {
                return;
            }
            match result {
                Ok(flow) => {
                    let ready = SIDE.with(|s| {
                        let mut s = s.borrow_mut();
                        let side = s.as_mut()?;
                        side.form.apply(flow);
                        Some(side.form.missing().is_empty() && side.form.has_changes())
                    });
                    render(&ui, &app_c);
                    if ready == Some(true) {
                        save(&ui, &app_c);
                    }
                }
                Err(e) => fail(&ui, &app_c, &e),
            }
        });
    });
}

fn save(ui: &MainWindow, app: &Arc<App>) {
    let Some(client) = client(app) else {
        return;
    };
    let Some((id, changes)) = SIDE.with(|s| {
        let mut s = s.borrow_mut();
        let side = s.as_mut()?;
        side.saving = true;
        Some((side.form.ticket_id, side.form.changes()))
    }) else {
        return;
    };
    ui.set_side_status(ui.global::<Texts>().invoke_saving());
    ui.set_side_status_is_error(false);
    send(ui, app, id, async move {
        client.update_ticket(id, &changes).await
    });
}

/// The title, edited in the ticket's heading.
pub fn title_edited(ui: &MainWindow, app: &Arc<App>, title: &str) {
    let (Some(client), Some(id)) = (client(app), current_id()) else {
        return;
    };
    let mut changes = Map::new();
    changes.insert("title".into(), title.into());
    SIDE.with(|s| {
        if let Some(side) = s.borrow_mut().as_mut() {
            side.saving = true;
        }
    });
    ui.set_side_status(ui.global::<Texts>().invoke_saving());
    send(ui, app, id, async move {
        client.update_ticket(id, &changes).await
    });
}

/// Sends a ticket update and takes in Zammad's answer, or goes back to what Zammad has.
fn send(
    ui: &MainWindow,
    app: &Arc<App>,
    id: u64,
    request: impl Future<Output = deskhand_api::Result<deskhand_api::model::Ticket>> + Send + 'static,
) {
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = request.await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if current_id() != Some(id) {
                return;
            }
            match result {
                Ok(ticket) => {
                    SIDE.with(|s| {
                        if let Some(side) = s.borrow_mut().as_mut() {
                            side.saving = false;
                            side.form.saved(&ticket);
                            side.detail.ticket = ticket.clone();
                        }
                    });
                    ui.set_side_status(SharedString::new());
                    ui.set_thread_heading(format!("#{}", ticket.number).into());
                    render(&ui, &app_c);
                    // The list shows the new state, owner… without waiting for the next refresh.
                    crate::views::reload(&ui, &app_c);
                }
                Err(e) => fail(&ui, &app_c, &e),
            }
        });
    });
}

/// A change that did not go through: the old values come back, with the reason, and the workflow is asked again
/// for them.
fn fail(ui: &MainWindow, app: &Arc<App>, error: &Error) {
    SIDE.with(|s| {
        if let Some(side) = s.borrow_mut().as_mut() {
            side.saving = false;
            side.form.revert();
            side.form.apply(Workflow::default());
        }
    });
    render(ui, app);
    ui.set_thread_title_reset(ui.get_thread_title_reset().wrapping_add(1));
    show_error(ui, error);
    // The ticket and the workflow for the old values again (what shows and what each select allows); loading
    // leaves the error in place.
    if let Some(id) = current_id() {
        load(ui, app, id);
    }
}

pub(super) fn show_error(ui: &MainWindow, error: &Error) {
    ui.set_side_status(
        ui.global::<Texts>()
            .invoke_not_saved(error.to_string().into()),
    );
    ui.set_side_status_is_error(true);
}
