//! The sidebar's form, without any UI: the ticket's values as Zammad has them and as the agent left them, what the
//! core workflow allows, and which changes go out. Every change is saved at once, except when it leaves a mandatory
//! field empty (a pending state without its date): then it waits for that field and both go in one request.

use deskhand_api::model::{Attribute, Ticket, TicketDetail, Workflow, text};
use serde_json::{Map, Value};

/// Attributes of the edit screen that the sidebar does not show as a field: the number and title live in the
/// ticket's heading, the customer in its card, and tags have their own box.
const NOT_FIELDS: [&str; 5] = ["number", "title", "customer_id", "organization_id", "tags"];

pub struct Form {
    pub ticket_id: u64,
    /// The sidebar's fields in Zammad's order.
    pub fields: Vec<Attribute>,
    saved: Map<String, Value>,
    values: Map<String, Value>,
    pub workflow: Workflow,
}

impl Form {
    pub fn new(detail: &TicketDetail) -> Self {
        let fields: Vec<Attribute> = detail
            .attributes
            .iter()
            .filter(|a| a.on_edit_screen() && !NOT_FIELDS.contains(&a.name.as_str()))
            .cloned()
            .collect();
        let saved = values_of(&detail.ticket, &fields);
        Self {
            ticket_id: detail.ticket.id,
            values: saved.clone(),
            saved,
            fields,
            workflow: Workflow::default(),
        }
    }

    pub fn field(&self, name: &str) -> Option<&Attribute> {
        self.fields.iter().find(|a| a.name == name)
    }

    pub fn value(&self, name: &str) -> &Value {
        self.values.get(name).unwrap_or(&Value::Null)
    }

    /// The form's values, for `core_workflows/perform`.
    pub fn params(&self) -> &Map<String, Value> {
        &self.values
    }

    /// The agent changed a field. `input` is what the widget gives: a choice's value, typed text, `true`/`false`, a
    /// date `2026-12-24` or a time `2026-12-24T09:00:00Z`; multiselects give their values one per line.
    pub fn set(&mut self, name: &str, input: &str) {
        let Some(attribute) = self.field(name) else {
            return;
        };
        let value = parse(attribute, input);
        self.values.insert(name.to_owned(), value);
    }

    /// Takes in what the workflow says for the current values: a select whose value it no longer allows falls back
    /// to the value the workflow picks, or to empty; values it selects or fills in are taken.
    pub fn apply(&mut self, workflow: Workflow) {
        for (name, value) in workflow.select.iter().chain(&workflow.fill_in) {
            if self.field(name).is_some() {
                let parsed = parse(self.field(name).unwrap(), &text(value));
                self.values.insert(name.clone(), parsed);
            }
        }
        for field in &self.fields {
            let Some(allowed) = workflow.allowed(&field.name) else {
                continue;
            };
            let current = self.values.get(&field.name).map(text).unwrap_or_default();
            if field.multiple || current.is_empty() || allowed.contains(&current) {
                continue;
            }
            self.values.insert(field.name.clone(), Value::Null);
        }
        self.workflow = workflow;
    }

    /// Fields that differ from what Zammad has, leaving out those the workflow hides or removes.
    pub fn changes(&self) -> Map<String, Value> {
        self.values
            .iter()
            .filter(|(name, value)| {
                self.workflow.shows(name)
                    && self.saved.get(*name).map(text) != Some(text(value))
                    && !(self.saved.get(*name).is_none() && value.is_null())
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }

    /// Shown, mandatory fields left empty: the changes wait for them.
    pub fn missing(&self) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|f| self.workflow.shows(&f.name) && self.workflow.is_mandatory(&f.name))
            .filter(|f| is_empty(self.value(&f.name)))
            .map(|f| f.name.as_str())
            .collect()
    }

    pub fn has_changes(&self) -> bool {
        !self.changes().is_empty()
    }

    /// Zammad saved the changes: its answer is the new reference.
    pub fn saved(&mut self, ticket: &Ticket) {
        self.saved = values_of(ticket, &self.fields);
        self.values = self.saved.clone();
    }

    /// The change failed or was dropped: back to what Zammad has.
    pub fn revert(&mut self) {
        self.values = self.saved.clone();
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// The ticket's value of each field: Zammad's own ones are typed in [`Ticket`], the rest are in `extra`.
fn values_of(ticket: &Ticket, fields: &[Attribute]) -> Map<String, Value> {
    fields
        .iter()
        .map(|f| {
            let value = match f.name.as_str() {
                "group_id" => ticket.group_id.into(),
                "state_id" => ticket.state_id.into(),
                "priority_id" => ticket.priority_id.into(),
                // The system user 1 is Zammad's "nobody".
                "owner_id" if ticket.owner_id <= 1 => Value::Null,
                "owner_id" => ticket.owner_id.into(),
                "pending_time" => ticket.pending_time.clone().map_or(Value::Null, Value::from),
                other => ticket.extra.get(other).cloned().unwrap_or(Value::Null),
            };
            (f.name.clone(), value)
        })
        .collect()
}

/// A widget's text as the JSON value Zammad expects for that attribute; empty text is `null`.
fn parse(attribute: &Attribute, input: &str) -> Value {
    let input = input.trim();
    if attribute.multiple || attribute.tag.starts_with("multi") {
        let values: Vec<Value> = input
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(Value::from)
            .collect();
        return Value::Array(values);
    }
    if input.is_empty() {
        return Value::Null;
    }
    if attribute.relation.is_some() || attribute.name.ends_with("_id") {
        return input.parse::<u64>().map_or(Value::Null, Value::from);
    }
    match attribute.tag.as_str() {
        "boolean" => Value::Bool(input == "true"),
        "integer" => input
            .parse::<i64>()
            .map_or_else(|_| Value::from(input), Value::from),
        _ => Value::from(input),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn detail() -> TicketDetail {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../deskhand-api/tests/fixtures/ticket_all.json"
        );
        deskhand_api::model::decode_ticket_detail(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn workflow(value: Value) -> Workflow {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn sidebar_fields_leave_out_heading_customer_and_tags() {
        let form = Form::new(&detail());
        let names: Vec<_> = form.fields.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"state_id") && names.contains(&"producto"));
        assert!(!names.contains(&"title") && !names.contains(&"tags"));
        assert!(!form.has_changes());
    }

    #[test]
    fn a_change_is_typed_by_its_attribute() {
        let mut form = Form::new(&detail());
        form.set("priority_id", "3");
        form.set("urgente", "true");
        form.set("canales", "mail\nchat\n");
        form.set("horas", "7");
        let changes = form.changes();
        assert_eq!(changes["priority_id"], json!(3));
        assert_eq!(changes["urgente"], json!(true));
        assert_eq!(changes["canales"], json!(["mail", "chat"]));
        assert_eq!(changes["horas"], json!(7));
    }

    #[test]
    fn pending_state_waits_for_its_date() {
        let mut form = Form::new(&detail());
        form.set("state_id", "3");
        form.set("pending_time", "");
        form.apply(workflow(json!({
            "visibility": {"pending_time": "show"}, "mandatory": {"pending_time": true}
        })));
        assert_eq!(form.missing(), ["pending_time"]);
        form.set("pending_time", "2026-12-04T08:00:00Z");
        assert!(form.missing().is_empty());
        assert!(form.changes().contains_key("pending_time"));
    }

    #[test]
    fn an_owner_the_new_group_does_not_allow_is_cleared() {
        let mut form = Form::new(&detail());
        form.set("owner_id", "4");
        form.apply(workflow(
            json!({"restrict_values": {"owner_id": ["", "3"]}}),
        ));
        assert!(form.value("owner_id").is_null());
        form.set("owner_id", "3");
        form.apply(workflow(
            json!({"restrict_values": {"owner_id": ["", "3"]}}),
        ));
        assert_eq!(form.value("owner_id"), &json!(3));
    }

    #[test]
    fn hidden_fields_are_not_sent_and_revert_drops_changes() {
        let mut form = Form::new(&detail());
        form.set("referencia", "R-1");
        form.apply(workflow(json!({"visibility": {"referencia": "remove"}})));
        assert!(!form.has_changes());
        form.apply(Workflow::default());
        assert!(form.has_changes());
        form.revert();
        assert!(!form.has_changes());
    }
}
