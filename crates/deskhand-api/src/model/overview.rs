//! Overviews (views): the list in the left pane and the tickets of one of them.

use std::collections::HashMap;

use serde::Deserialize;

use super::{Organization, State, Ticket, User};

/// An entry of `GET /ticket_overviews`: a view the agent can open, with its ticket counter.
#[derive(Clone, Debug, Deserialize)]
pub struct OverviewSummary {
    pub id: u64,
    pub name: String,
    /// The `view` parameter to open it, such as `my_assigned`.
    pub link: String,
    pub count: u32,
    pub prio: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct OverviewRef {
    pub id: u64,
    pub name: String,
    pub view: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SortOrder {
    pub by: String,
    pub direction: String,
}

/// One overview opened: its tickets in Zammad's order, the columns the agent's Zammad defines for it, and the
/// users, organizations and states those tickets reference, by id.
#[derive(Clone, Debug)]
pub struct OverviewPage {
    pub overview: OverviewRef,
    /// Tickets in the view; may be more than `tickets` if Zammad caps the page.
    pub count: u32,
    pub tickets: Vec<Ticket>,
    /// Ticket attributes to show as list columns (`number`, `title`, `customer`, `group`, `created_at`…).
    pub columns: Vec<String>,
    pub order: SortOrder,
    pub group_by: Option<String>,
    pub users: HashMap<u64, User>,
    pub organizations: HashMap<u64, Organization>,
    pub states: HashMap<u64, State>,
}

/// The wire format: an index of ticket ids plus an `assets` bag of every referenced record, keyed by id.
#[derive(Deserialize)]
pub(super) struct RawOverviewPage {
    index: RawIndex,
    assets: RawAssets,
}

#[derive(Deserialize)]
struct RawIndex {
    overview: OverviewRef,
    count: u32,
    tickets: Vec<IdOnly>,
}

#[derive(Deserialize)]
struct IdOnly {
    id: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawAssets {
    #[serde(default)]
    ticket: HashMap<u64, Ticket>,
    #[serde(default)]
    user: HashMap<u64, User>,
    #[serde(default)]
    organization: HashMap<u64, Organization>,
    #[serde(default)]
    ticket_state: HashMap<u64, State>,
    #[serde(default)]
    overview: HashMap<u64, RawOverviewDef>,
}

#[derive(Deserialize)]
struct RawOverviewDef {
    view: RawViewColumns,
    #[serde(default)]
    order: SortOrder,
    group_by: Option<String>,
}

/// Columns per view mode: `s` (the list, which deskhand shows), `m` (medium), `d` (details).
#[derive(Deserialize)]
struct RawViewColumns {
    #[serde(default)]
    s: Vec<String>,
}

impl From<RawOverviewPage> for OverviewPage {
    fn from(raw: RawOverviewPage) -> Self {
        let RawOverviewPage { index, mut assets } = raw;
        let tickets = index
            .tickets
            .iter()
            .filter_map(|t| assets.ticket.remove(&t.id))
            .collect();
        let def = assets.overview.remove(&index.overview.id);
        let (columns, order, group_by) = match def {
            Some(d) => (d.view.s, d.order, d.group_by.filter(|g| !g.is_empty())),
            None => (Vec::new(), SortOrder::default(), None),
        };
        Self {
            overview: index.overview,
            count: index.count,
            tickets,
            columns,
            order,
            group_by,
            users: assets.user,
            organizations: assets.organization,
            states: assets.ticket_state,
        }
    }
}
