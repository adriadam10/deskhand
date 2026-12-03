//! What the agent sends: an email reply, a note or a phone call, as `POST /ticket_articles` (or the `article` of
//! `PUT /tickets/:id`) expects it.

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::User;
use super::assets::Assets;

/// The kind of article, which decides what Zammad does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArticleKind {
    /// Zammad sends it to `to` and `cc` from the group's address.
    Email,
    /// Only stored; internal ones are only seen by agents.
    Note,
    /// A call, only stored.
    Phone,
}

/// A new article. The body is HTML: the client turns its markdown into it and adds signature and quote.
#[derive(Clone, Debug, Serialize)]
pub struct NewArticle {
    /// Set by [`crate::Client::create_article`]; left out inside a ticket update, which names the ticket itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket_id: Option<u64>,
    #[serde(rename = "type")]
    pub kind: ArticleKind,
    /// `Agent`, or `Customer` for an incoming call.
    pub sender: &'static str,
    pub internal: bool,
    /// Comma-separated addresses (emails only).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub body: String,
    pub content_type: &'static str,
    /// `Message-ID` of the email being answered, so the reply stays in the customer's thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    /// `reply` for answers to an article (the web sets it too).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtype: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<NewAttachment>,
    /// Time spent, in the instance's unit (only when time accounting is on).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_unit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accounted_time_type_id: Option<u64>,
}

impl NewArticle {
    /// An HTML article of the given kind with the defaults Zammad's web uses: emails and calls are public, a note
    /// is internal unless `internal` says otherwise.
    pub fn new(kind: ArticleKind, body: String) -> Self {
        Self {
            ticket_id: None,
            kind,
            sender: "Agent",
            internal: kind == ArticleKind::Note,
            to: String::new(),
            cc: String::new(),
            subject: None,
            body,
            content_type: "text/html",
            in_reply_to: None,
            subtype: None,
            attachments: Vec::new(),
            time_unit: None,
            accounted_time_type_id: None,
        }
    }
}

/// A file sent along with the article, base64 inside the same request.
#[derive(Clone, Debug, Serialize)]
pub struct NewAttachment {
    pub filename: String,
    #[serde(rename = "mime-type")]
    pub mime_type: String,
    pub data: String,
}

impl NewAttachment {
    pub fn new(filename: impl Into<String>, mime_type: impl Into<String>, bytes: &[u8]) -> Self {
        Self {
            filename: filename.into(),
            mime_type: mime_type.into(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }
}

/// The ticket's shared draft (the web's "Save as draft"): one per ticket, seen by every agent of the group.
#[derive(Clone, Debug)]
pub struct SharedDraft {
    pub id: u64,
    /// The article as the web saved it: `body` (HTML), `type`, `to`, `cc`, `internal`, `subject`…
    pub new_article: Map<String, Value>,
    /// Ticket changes saved with it (`state_id`…), applied by the web on send.
    pub ticket_attributes: Map<String, Value>,
    /// Who saved it last, when the answer names them.
    pub author: Option<User>,
    pub updated_at: String,
}

impl SharedDraft {
    pub fn body(&self) -> &str {
        self.new_article
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
}

#[derive(Deserialize)]
pub(crate) struct RawSharedDraft {
    shared_draft_id: Option<u64>,
    assets: Option<RawDraftAssets>,
}

#[derive(Deserialize)]
struct RawDraftAssets {
    #[serde(
        rename = "TicketSharedDraftZoom",
        deserialize_with = "super::assets::by_id"
    )]
    drafts: std::collections::HashMap<u64, RawDraft>,
    #[serde(flatten)]
    rest: Assets,
}

#[derive(Deserialize)]
struct RawDraft {
    #[serde(default)]
    new_article: Map<String, Value>,
    #[serde(default)]
    ticket_attributes: Map<String, Value>,
    updated_by_id: u64,
    updated_at: String,
}

impl RawSharedDraft {
    pub(crate) fn into_draft(self) -> Option<SharedDraft> {
        let id = self.shared_draft_id?;
        let mut assets = self.assets?;
        let draft = assets.drafts.remove(&id)?;
        Some(SharedDraft {
            id,
            author: assets.rest.users.remove(&draft.updated_by_id),
            new_article: draft.new_article,
            ticket_attributes: draft.ticket_attributes,
            updated_at: draft.updated_at,
        })
    }
}
