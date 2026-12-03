use serde::Deserialize;

use super::{Assets, Attribute, Mention, Organization, Ticket, User};

/// Everything the ticket's sidebar needs, from one `GET /tickets/:id?all=true`: the ticket, the form's attributes
/// (labels of custom fields included), tags, who follows it and the customer with their organization.
#[derive(Clone, Debug)]
pub struct TicketDetail {
    pub ticket: Ticket,
    pub attributes: Vec<Attribute>,
    pub tags: Vec<String>,
    pub mentions: Vec<Mention>,
    pub assets: Assets,
}

impl TicketDetail {
    pub fn customer(&self) -> Option<&User> {
        self.assets.users.get(&self.ticket.customer_id)
    }

    pub fn organization(&self) -> Option<&Organization> {
        let id = self.ticket.organization_id?;
        self.assets.organizations.get(&id)
    }

    /// The agent's own follow, if they follow the ticket (its id is what `DELETE /mentions/:id` needs).
    pub fn mention_of(&self, user_id: u64) -> Option<&Mention> {
        self.mentions.iter().find(|m| m.user_id == user_id)
    }
}

#[derive(Deserialize)]
pub(crate) struct RawTicketDetail {
    ticket_id: u64,
    #[serde(default)]
    assets: Assets,
    form_meta: FormMeta,
    #[serde(default)]
    tags: Vec<String>,
    /// Ids into `assets.Mention`.
    #[serde(default)]
    mentions: Vec<u64>,
}

#[derive(Deserialize)]
struct FormMeta {
    configure_attributes: Vec<Attribute>,
}

impl TryFrom<RawTicketDetail> for TicketDetail {
    type Error = String;

    fn try_from(raw: RawTicketDetail) -> Result<Self, String> {
        let ticket = raw
            .assets
            .tickets
            .get(&raw.ticket_id)
            .cloned()
            .ok_or_else(|| format!("ticket {} missing from its assets", raw.ticket_id))?;
        let mentions = raw
            .mentions
            .iter()
            .filter_map(|id| raw.assets.mentions.get(id).cloned())
            .collect();
        Ok(Self {
            ticket,
            attributes: raw.form_meta.configure_attributes,
            tags: raw.tags,
            mentions,
            assets: raw.assets,
        })
    }
}
