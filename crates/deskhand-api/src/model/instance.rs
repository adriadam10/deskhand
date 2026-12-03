//! What `GET /signshow` tells about the instance, loaded once per connection: ticket attributes, the settings that
//! shape a reply and the catalogs a reply needs (signatures, system addresses, text modules, time types).

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::Attribute;
use super::assets::by_id;

/// The instance as the agent's session sees it (the web UI loads the same answer at start).
#[derive(Clone, Debug, Default)]
pub struct Instance {
    /// Every ticket attribute with its label, custom fields included.
    pub attributes: Vec<Attribute>,
    pub settings: ReplySettings,
    pub groups: HashMap<u64, ReplyGroup>,
    pub signatures: HashMap<u64, Signature>,
    pub email_addresses: Vec<EmailAddress>,
    pub text_modules: Vec<TextModule>,
    pub time_types: Vec<TimeType>,
}

impl Instance {
    /// Whether an address is one of Zammad's own (left out of "reply all", like the web does).
    pub fn is_system_address(&self, email: &str) -> bool {
        self.email_addresses
            .iter()
            .any(|a| a.email.eq_ignore_ascii_case(email.trim()))
    }

    /// The active signature of a group, if it has one.
    pub fn group_signature(&self, group_id: u64) -> Option<&Signature> {
        let id = self.groups.get(&group_id)?.signature_id?;
        self.signatures.get(&id).filter(|s| s.active)
    }

    /// Active text modules usable in a group (no groups set means every group).
    pub fn text_modules_for(&self, group_id: u64) -> impl Iterator<Item = &TextModule> {
        self.text_modules.iter().filter(move |m| {
            m.active && (m.group_ids.is_empty() || m.group_ids.contains(&group_id))
        })
    }
}

/// Settings of the instance that change how a reply is written.
#[derive(Clone, Debug, Deserialize)]
pub struct ReplySettings {
    /// Whether the subject of an email reply can be edited.
    #[serde(default, rename = "ui_ticket_zoom_article_email_subject")]
    pub email_subject: bool,
    /// Whether a reply quotes the whole email (otherwise only the selected text).
    #[serde(default, rename = "ui_ticket_zoom_article_email_full_quote")]
    pub full_quote: bool,
    /// Whether the quote starts with "On <date>, <author> wrote:".
    #[serde(default, rename = "ui_ticket_zoom_article_email_full_quote_header")]
    pub full_quote_header: bool,
    /// Whether a new note starts as internal.
    #[serde(default = "yes", rename = "ui_ticket_zoom_article_note_new_internal")]
    pub note_internal: bool,
    /// Time accounting is on: an article may carry the minutes (or the unit below) spent.
    #[serde(default)]
    pub time_accounting: bool,
    /// `minute`, `hour`, `quarter`, `day`, `week`, `custom` or empty (no unit shown).
    #[serde(default)]
    pub time_accounting_unit: String,
    #[serde(default)]
    pub time_accounting_unit_custom: String,
    /// Whether each accounted time has a type (from [`Instance::time_types`]).
    #[serde(default)]
    pub time_accounting_types: bool,
    /// Preselected type id, if any (Zammad sends `""` when unset).
    #[serde(default, deserialize_with = "id_or_empty")]
    pub time_accounting_type_default: Option<u64>,
}

impl Default for ReplySettings {
    fn default() -> Self {
        Self {
            email_subject: false,
            full_quote: false,
            full_quote_header: true,
            note_internal: true,
            time_accounting: false,
            time_accounting_unit: String::new(),
            time_accounting_unit_custom: String::new(),
            time_accounting_types: false,
            time_accounting_type_default: None,
        }
    }
}

fn yes() -> bool {
    true
}

fn id_or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    })
}

/// A group as a reply needs it: its signature, its sending address and whether shared drafts are on.
#[derive(Clone, Debug, Deserialize)]
pub struct ReplyGroup {
    pub id: u64,
    pub name: String,
    pub signature_id: Option<u64>,
    /// Without one, Zammad refuses email articles in this group.
    pub email_address_id: Option<u64>,
    #[serde(default = "yes")]
    pub shared_drafts: bool,
}

/// A group signature: HTML with placeholders such as `#{user.firstname}`, filled in by the client.
#[derive(Clone, Debug, Deserialize)]
pub struct Signature {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub active: bool,
}

/// One of Zammad's own sending addresses.
#[derive(Clone, Debug, Deserialize)]
pub struct EmailAddress {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub active: bool,
}

/// A text module (`::keyword` in the editor): HTML with the same placeholders as signatures.
#[derive(Clone, Debug, Deserialize)]
pub struct TextModule {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub keywords: Option<String>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub group_ids: Vec<u64>,
}

/// A kind of accounted time (when the instance has types on).
#[derive(Clone, Debug, Deserialize)]
pub struct TimeType {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Deserialize)]
pub(crate) struct RawSignShow {
    models: RawModels,
    #[serde(default)]
    config: Map<String, Value>,
    #[serde(default)]
    assets: RawAssets,
}

#[derive(Deserialize)]
struct RawModels {
    #[serde(rename = "Ticket")]
    ticket: Vec<Attribute>,
}

#[derive(Default, Deserialize)]
struct RawAssets {
    #[serde(default, rename = "Group", deserialize_with = "by_id")]
    groups: HashMap<u64, ReplyGroup>,
    #[serde(default, rename = "Signature", deserialize_with = "by_id")]
    signatures: HashMap<u64, Signature>,
    #[serde(default, rename = "EmailAddress", deserialize_with = "by_id")]
    email_addresses: HashMap<u64, EmailAddress>,
    #[serde(default, rename = "TextModule", deserialize_with = "by_id")]
    text_modules: HashMap<u64, TextModule>,
    #[serde(
        default,
        rename = "TicketTimeAccountingType",
        deserialize_with = "by_id"
    )]
    time_types: HashMap<u64, TimeType>,
}

impl TryFrom<RawSignShow> for Instance {
    type Error = serde_json::Error;

    fn try_from(raw: RawSignShow) -> Result<Self, Self::Error> {
        let settings = serde_json::from_value(Value::Object(raw.config))?;
        let a = raw.assets;
        Ok(Self {
            attributes: raw.models.ticket,
            settings,
            groups: a.groups,
            signatures: a.signatures,
            email_addresses: sorted(a.email_addresses, |e| e.id),
            text_modules: sorted(a.text_modules, |m| m.id),
            time_types: sorted(a.time_types, |t| t.id),
        })
    }
}

/// The records of an `assets` map in id order (the map has none).
fn sorted<T>(by_id: HashMap<u64, T>, id: fn(&T) -> u64) -> Vec<T> {
    let mut v: Vec<T> = by_id.into_values().collect();
    v.sort_by_key(id);
    v
}
