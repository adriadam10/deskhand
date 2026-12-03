//! Building and sending the article: the HTML body (markdown, signature, quote), the preview painted with Blitz,
//! and the request, with the ticket's state change when the agent picked one.

use std::sync::Arc;

use deskhand_api::model::{ArticleKind, NewArticle, User};
use deskhand_api::{Client, Error};
use serde_json::{Map, Value, json};
use slint::{ComponentHandle, SharedPixelBuffer, SharedString};

use super::compose::{self, Quote};
use super::editor::{self, EMAIL, NOTE, instance, with};
use super::{address, attach, tags};
use crate::{App, MainWindow, Reply, ReplyTexts};

/// What `#{…}` placeholders see: the agent as `user`, the ticket with its customer, owner, group and organization.
pub fn context(ui: &MainWindow, app: &App) -> Value {
    let person = |u: &User| {
        json!({
            "firstname": u.firstname, "lastname": u.lastname, "fullname": u.display_name(),
            "email": u.email, "phone": u.phone, "mobile": u.mobile, "login": u.login,
        })
    };
    let me = app
        .me
        .lock()
        .unwrap()
        .as_ref()
        .map(person)
        .unwrap_or_default();
    let mut ticket = Map::new();
    if let Some(detail) = crate::sidebar::detail() {
        let t = &detail.ticket;
        ticket.extend(t.extra.clone());
        ticket.insert("id".into(), t.id.into());
        ticket.insert("number".into(), t.number.clone().into());
        ticket.insert("title".into(), t.title.clone().into());
        if let Some(c) = detail.customer() {
            ticket.insert("customer".into(), person(c));
        }
        if let Some(o) = detail.assets.users.get(&t.owner_id) {
            ticket.insert("owner".into(), person(o));
        }
        if let Some(org) = detail.organization() {
            ticket.insert("organization".into(), json!({"name": org.name}));
        }
        let group = app
            .catalogs
            .lock()
            .unwrap()
            .groups
            .get(&t.group_id)
            .map(|g| g.name.clone());
        ticket.insert("group".into(), json!({"name": group}));
    } else {
        ticket.insert("title".into(), ui.get_thread_title().to_string().into());
    }
    json!({"user": me, "ticket": ticket})
}

/// The HTML Zammad gets: markdown as HTML, the signature (if wanted, filled in), the full quote.
fn body(ui: &MainWindow, app: &App) -> String {
    let reply = ui.global::<Reply>();
    let is_email = reply.get_kind() == EMAIL;
    let signature = (is_email && reply.get_signature())
        .then(|| {
            let group = with(|e| e.group_id)?;
            let template = instance(app)?.group_signature(group)?.body.clone();
            Some(tags::replace(&template, &context(ui, app)))
        })
        .flatten();
    let quoted = is_email
        .then(|| crate::ticket_view::article(with(|e| e.quote_article).flatten()?))
        .flatten();
    let header = quoted.as_ref().and_then(|(article, _)| {
        let wanted = instance(app).is_some_and(|i| i.settings.full_quote_header);
        wanted.then(|| editor::quote_header(ui, article))
    });
    let quote = quoted.as_ref().map(|(_, html)| Quote { html, header });
    compose::body(&reply.get_text(), signature.as_deref(), quote.as_ref())
}

/// Write ⇄ Preview: paints the body as Blitz lays it out, at the thread's width.
pub fn toggle_preview(ui: &MainWindow, app: &App) {
    let reply = ui.global::<Reply>();
    if reply.get_preview() {
        reply.set_preview(false);
        return;
    }
    let html = deskhand_html::sanitize(&body(ui, app));
    let width = (ui.get_thread_body_width() - 20.0).max(200.0);
    let scale = ui.window().scale_factor();
    let mut view = deskhand_html::ArticleView::new(&html, Default::default(), width, scale);
    let tiles: Vec<_> = (0..view.tile_count().min(20))
        .map(|i| view.paint_tile(i))
        .collect();
    let (w, h) = (tiles[0].width, tiles.iter().map(|t| t.height).sum::<u32>());
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for tile in &tiles {
        // Tiles are as wide as the content; a narrower one (never seen) is padded white.
        for row in tile.rgb.chunks(tile.width as usize * 3) {
            rgb.extend_from_slice(&row[..row.len().min(w as usize * 3)]);
            rgb.resize(rgb.len() + (w as usize * 3).saturating_sub(row.len()), 255);
        }
    }
    let buffer = SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(&rgb, w, h);
    reply.set_preview_image(slint::Image::from_rgb8(buffer));
    reply.set_preview_width(w as f32 / scale);
    reply.set_preview_height(h as f32 / scale);
    reply.set_preview(true);
}

/// How the ticket changes with the article.
enum Change {
    None,
    State(&'static str, Option<String>),
}

/// "send", "close" or "pending:tomorrow|monday|week".
pub fn send(ui: &MainWindow, app: &Arc<App>, how: &str) {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    let change = match how {
        "close" => Change::State("closed", None),
        h if h.starts_with("pending:") => {
            match crate::sidebar::pending_shortcut(&h["pending:".len()..], &now) {
                Some(at) => Change::State("pending reminder", Some(at)),
                None => return,
            }
        }
        _ => Change::None,
    };
    go(ui, app, change);
}

/// "Send, pending until…" with the picked date and time.
pub fn pending_picked(ui: &MainWindow, app: &Arc<App>, date: &crate::Date, time: &crate::Time) {
    if let Some(at) = crate::sidebar::picked_datetime(date, time) {
        go(ui, app, Change::State("pending reminder", Some(at)));
    }
}

fn go(ui: &MainWindow, app: &Arc<App>, change: Change) {
    let reply = ui.global::<Reply>();
    let texts = ui.global::<ReplyTexts>();
    let fail = |message: SharedString| {
        reply.set_status(message);
        reply.set_status_is_error(true);
    };
    let Some((ticket_id, attachments, shared_draft_id, in_reply_to, time_asked)) = with(|e| {
        (
            e.ticket_id,
            e.attachments.clone(),
            e.shared_draft_id,
            e.in_reply_to.clone(),
            e.time_asked,
        )
    }) else {
        return;
    };
    let Some(client) = app.client.lock().unwrap().clone() else {
        return;
    };
    let kind = match reply.get_kind() {
        EMAIL => ArticleKind::Email,
        NOTE => ArticleKind::Note,
        _ => ArticleKind::Phone,
    };
    if reply.get_text().trim().is_empty() && attachments.is_empty() {
        return fail(texts.invoke_empty());
    }
    let to = address::emails(&reply.get_to());
    if kind == ArticleKind::Email && to.is_empty() {
        return fail(texts.invoke_no_recipient());
    }

    let mut article = NewArticle::new(kind, body(ui, app));
    article.internal = kind == ArticleKind::Note && reply.get_internal();
    if kind == ArticleKind::Phone && reply.get_incoming() {
        article.sender = "Customer";
    }
    if kind == ArticleKind::Email {
        article.to = address::join(&to);
        article.cc = address::join(&address::emails(&reply.get_cc()));
        article.in_reply_to = in_reply_to;
        article.subtype = Some("reply");
        if reply.get_show_subject() && !reply.get_subject().is_empty() {
            article.subject = Some(reply.get_subject().into());
        }
    }
    let instance = instance(app);
    let time = reply.get_time().trim().replace(',', ".");
    if reply.get_time_enabled() && !time.is_empty() {
        match time.parse::<f64>() {
            Ok(t) if t >= 0.0 => article.time_unit = Some(t),
            _ => return fail(texts.invoke_bad_time()),
        }
        let index = reply.get_time_type() - 1;
        article.accounted_time_type_id = instance.as_ref().and_then(|i| {
            let active: Vec<_> = i.time_types.iter().filter(|t| t.active).collect();
            Some(active.get(usize::try_from(index).ok()?)?.id)
        });
    }
    for path in &attachments {
        match attach::load(path) {
            Ok(a) => article.attachments.push(a),
            Err(e) => {
                return fail(
                    texts.invoke_not_attached(attach::file_name(path).into(), e.to_string().into()),
                );
            }
        }
    }

    let mut fields = Map::new();
    if let Change::State(name, pending) = &change {
        let state = app
            .catalogs
            .lock()
            .unwrap()
            .states
            .values()
            .find(|s| s.name == *name)
            .map(|s| s.id);
        let Some(state) = state else {
            return fail(texts.invoke_no_state((*name).into()));
        };
        fields.insert("state_id".into(), state.into());
        if let Some(at) = pending {
            fields.insert("pending_time".into(), at.clone().into());
        }
    }
    let ask_time = reply.get_time_enabled() && article.time_unit.is_none() && !time_asked;

    reply.set_busy(true);
    reply.set_status(texts.invoke_sending());
    reply.set_status_is_error(false);
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = deliver(
            &client,
            ticket_id,
            fields,
            article,
            shared_draft_id,
            ask_time,
        )
        .await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            let reply = ui.global::<Reply>();
            reply.set_busy(false);
            match result {
                Ok(true) => {
                    editor::sent(&ui, &app_c);
                    if ui.get_current_ticket() == ticket_id as i32 {
                        crate::ticket_view::open(&ui, &app_c, ticket_id);
                        crate::sidebar::load_after_change(&ui, &app_c, ticket_id);
                    }
                }
                Ok(false) => {
                    with(|e| e.time_asked = true);
                    reply.set_status(ui.global::<ReplyTexts>().invoke_ask_time());
                    reply.set_status_is_error(true);
                }
                Err(e) => {
                    reply.set_status(
                        ui.global::<ReplyTexts>()
                            .invoke_not_sent(e.to_string().into()),
                    );
                    reply.set_status_is_error(true);
                }
            }
        });
    });
}

/// Sends; `Ok(false)` when the time accounting condition matches and no time was given (asked once, like the
/// web's dialog).
async fn deliver(
    client: &Client,
    ticket_id: u64,
    fields: Map<String, Value>,
    article: NewArticle,
    shared_draft_id: Option<u64>,
    ask_time: bool,
) -> Result<bool, Error> {
    if ask_time {
        let mut params = fields.clone();
        params.insert(
            "article".into(),
            json!({"type": article.kind, "internal": article.internal, "body": article.body}),
        );
        let flow = client.workflow(ticket_id, &params).await?;
        if flow.flags.get("time_accounting").and_then(Value::as_bool) == Some(true) {
            return Ok(false);
        }
    }
    if fields.is_empty() && shared_draft_id.is_none() {
        client.create_article(ticket_id, &article).await?;
    } else {
        client
            .reply_and_update(ticket_id, &fields, &article, shared_draft_id)
            .await?;
    }
    Ok(true)
}
