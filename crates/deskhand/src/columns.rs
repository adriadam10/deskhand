//! Overview columns: relative width and cell text for each ticket attribute Zammad can show in a list (the
//! translated headers are in `ui/texts.slint`).

use std::collections::HashMap;

use deskhand_api::model::{Attribute, Group, OverviewPage, Priority, State, Ticket, text};
use serde_json::Value;

/// Catalogs that turn ids into names. Overview pages bring users and organizations; states only for some agents
/// (an admin gets them, a plain agent does not), so the state catalog is the fallback.
#[derive(Default)]
pub struct Catalogs {
    pub groups: HashMap<u64, Group>,
    pub priorities: HashMap<u64, Priority>,
    pub states: HashMap<u64, State>,
    /// Ticket attributes by name, for the labels of custom columns and of their choices.
    pub attributes: HashMap<String, Attribute>,
    /// Reply settings and catalogs (signatures, text modules…), from `GET /signshow`.
    pub instance: Option<std::sync::Arc<deskhand_api::model::Instance>>,
}

/// The title takes the spare room; short values get less.
pub fn weight(column: &str) -> f32 {
    match column {
        "title" => 3.0,
        "customer" | "owner" | "organization" => 1.2,
        "number" | "article_count" | "priority" => 0.6,
        _ => 1.0,
    }
}

/// Logical pixels a column never shrinks below: a date ("02/12/2026 16:30") always fits whole.
pub fn min_width(column: &str) -> f32 {
    if is_time_column(column) { 120.0 } else { 40.0 }
}

fn is_time_column(column: &str) -> bool {
    column.ends_with("_at") || column == "pending_time"
}

pub fn cell(column: &str, ticket: &Ticket, page: &OverviewPage, catalogs: &Catalogs) -> String {
    let user = |id: u64| {
        page.users
            .get(&id)
            .map(|u| u.display_name())
            .unwrap_or_default()
    };
    match column {
        "number" => ticket.number.clone(),
        "title" => ticket.title.clone(),
        "customer" => user(ticket.customer_id),
        // Zammad's "unassigned" owner is the system user 1.
        "owner" if ticket.owner_id <= 1 => String::new(),
        "owner" => user(ticket.owner_id),
        "organization" => ticket
            .organization_id
            .and_then(|id| page.organizations.get(&id))
            .map(|o| o.name.clone())
            .unwrap_or_default(),
        "group" => catalogs
            .groups
            .get(&ticket.group_id)
            .map(|g| g.name.clone())
            .unwrap_or_default(),
        "state" => page
            .states
            .get(&ticket.state_id)
            .or_else(|| catalogs.states.get(&ticket.state_id))
            .map(|s| s.name.clone())
            .unwrap_or_default(),
        "priority" => catalogs
            .priorities
            .get(&ticket.priority_id)
            .map(|p| p.name.clone())
            .unwrap_or_default(),
        "created_at" => local_time(&ticket.created_at),
        "updated_at" => local_time(&ticket.updated_at),
        other => custom_cell(ticket.extra.get(other), catalogs.attributes.get(other)),
    }
}

/// A custom field's value: choices by their label ("Web" rather than "web"), lists joined, times local.
fn custom_cell(value: Option<&Value>, attribute: Option<&Attribute>) -> String {
    let label = |v: &Value| {
        let raw = text(v);
        attribute
            .and_then(|a| a.choices().into_iter().find(|c| c.value == raw))
            .map_or(raw, |c| c.label)
    };
    match value {
        Some(Value::String(s)) if looks_like_time(s) => local_time(s),
        Some(Value::Array(items)) => items.iter().map(label).collect::<Vec<_>>().join(", "),
        Some(Value::Null) | None => String::new(),
        Some(v) => label(v),
    }
}

fn looks_like_time(s: &str) -> bool {
    s.len() >= 20 && s.as_bytes().get(10) == Some(&b'T') && s.ends_with('Z')
}

/// "02/12/2026 16:30" in the desktop's time zone; the raw value if it does not parse.
pub fn local_time(rfc3339: &str) -> String {
    match rfc3339.parse::<jiff::Timestamp>() {
        Ok(ts) => ts
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%d/%m/%Y %H:%M")
            .to_string(),
        Err(_) => rfc3339.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_detected_and_shown_without_seconds() {
        assert!(looks_like_time("2026-12-02T15:30:31.166Z"));
        assert!(!looks_like_time("Printer"));
        assert_eq!(local_time("not a time"), "not a time");
        assert_eq!(
            local_time("2026-12-02T15:30:31.166Z").len(),
            "02/12/2026 16:30".len()
        );
    }

    #[test]
    fn custom_values_show_their_labels() {
        let attribute: Attribute = serde_json::from_value(serde_json::json!({
            "name": "producto", "display": "Producto", "tag": "select",
            "options": {"web": "Web", "app": "App"},
        }))
        .unwrap();
        let one = Value::from("web");
        assert_eq!(custom_cell(Some(&one), Some(&attribute)), "Web");
        let list = serde_json::json!(["app", "web"]);
        assert_eq!(custom_cell(Some(&list), Some(&attribute)), "App, Web");
        assert_eq!(custom_cell(Some(&one), None), "web");
        assert_eq!(custom_cell(None, Some(&attribute)), "");
    }

    #[test]
    fn title_takes_the_spare_room() {
        assert_eq!(weight("title"), 3.0);
    }
}
