//! Typed models of the API answers. Only the fields deskhand uses are typed; tickets keep the rest (custom fields)
//! in `extra`.

mod article;
mod assets;
mod attribute;
mod catalog;
mod instance;
mod new_article;
mod overview;
mod ticket;
mod ticket_detail;
mod user;
mod workflow;

pub use article::{Article, Attachment};
pub use assets::{Assets, Mention};
pub use attribute::{Attribute, Choice, text};
pub use catalog::{Group, Organization, Priority, State};
pub use instance::{
    EmailAddress, Instance, ReplyGroup, ReplySettings, Signature, TextModule, TimeType,
};
pub use new_article::{ArticleKind, NewArticle, NewAttachment, SharedDraft};
pub use overview::{OverviewPage, OverviewRef, OverviewSummary, SortOrder};
pub use ticket::Ticket;
pub use ticket_detail::TicketDetail;
pub use user::User;
pub use workflow::Workflow;

use serde::{Deserialize, Deserializer};

/// Decodes the answer of `GET /ticket_overviews?view=…` (what [`crate::Client::overview`] does after the request).
pub fn decode_overview_page(json: &str) -> serde_json::Result<OverviewPage> {
    serde_json::from_str::<overview::RawOverviewPage>(json).map(Into::into)
}

/// Decodes the answer of `GET /tickets/:id?all=true` (what [`crate::Client::ticket_detail`] does).
pub fn decode_ticket_detail(json: &str) -> serde_json::Result<TicketDetail> {
    let raw: ticket_detail::RawTicketDetail = serde_json::from_str(json)?;
    TicketDetail::try_from(raw).map_err(serde::de::Error::custom)
}

/// Decodes the answer of `GET /signshow` (what [`crate::Client::instance`] does).
pub fn decode_instance(json: &str) -> serde_json::Result<Instance> {
    let raw: instance::RawSignShow = serde_json::from_str(json)?;
    Instance::try_from(raw)
}

/// Decodes the answer of `GET /tickets/:id/shared_draft`: `None` when the ticket has no shared draft.
pub fn decode_shared_draft(json: &str) -> serde_json::Result<Option<SharedDraft>> {
    serde_json::from_str::<new_article::RawSharedDraft>(json)
        .map(new_article::RawSharedDraft::into_draft)
}

/// Zammad sends some numbers as strings (attachment `size`); accepts both.
pub(crate) fn number_or_string<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Number(u64),
        Text(String),
    }
    match Either::deserialize(d)? {
        Either::Number(n) => Ok(n),
        Either::Text(s) => s.trim().parse().map_err(serde::de::Error::custom),
    }
}
