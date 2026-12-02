use serde::Deserialize;
use serde_json::{Map, Value};

/// A ticket's attributes. Dates are kept as Zammad sends them (RFC 3339, UTC).
#[derive(Clone, Debug, Deserialize)]
pub struct Ticket {
    pub id: u64,
    pub number: String,
    pub title: String,
    pub group_id: u64,
    pub state_id: u64,
    pub priority_id: u64,
    pub owner_id: u64,
    pub customer_id: u64,
    pub organization_id: Option<u64>,
    pub created_at: String,
    pub updated_at: String,
    pub last_contact_at: Option<String>,
    pub pending_time: Option<String>,
    pub article_count: Option<u32>,
    /// Every other attribute, custom fields included; overview columns can show any of them.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
