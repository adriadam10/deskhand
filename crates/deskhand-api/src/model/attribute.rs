use serde::Deserialize;
use serde_json::{Map, Value};

/// A ticket attribute as the agent's edit form describes it (`form_meta.configure_attributes` of
/// `GET /tickets/:id?all=true`): Zammad's own fields (state, owner…) and the custom ones, with the label the
/// administrator gave them. Agents without admin rights can read these, unlike `object_manager_attributes`.
#[derive(Clone, Debug, Deserialize)]
pub struct Attribute {
    pub name: String,
    /// The label, as the administrator wrote it (Zammad's own fields come in English: `translate` says so).
    pub display: String,
    /// The widget: `select`, `multiselect`, `tree_select`, `multi_tree_select`, `boolean`, `input`, `textarea`,
    /// `integer`, `date`, `datetime`, `tag`, `user_autocompletion`…
    pub tag: String,
    /// For selects whose values are records (`TicketState`, `User`, `Group`…) instead of `options`.
    pub relation: Option<String>,
    /// Choices of a select: a map value → label, a list of `{value, name}` (custom order) or, for trees, a list
    /// of `{value, name, children}`.
    #[serde(default)]
    pub options: Value,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub nulloption: bool,
    #[serde(default)]
    pub translate: bool,
    /// Per-screen overrides (`edit`, `create_middle`…), such as `{"edit": {"null": false}}`.
    #[serde(default)]
    pub screen: Map<String, Value>,
    /// Keeps the order of `options` as given instead of sorting by label.
    #[serde(default)]
    pub customsort: Option<String>,
    pub maxlength: Option<u32>,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

/// One choice of a select or tree: `depth` is 0 for top-level entries and grows with each tree level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub depth: u32,
}

impl Attribute {
    /// Whether the edit screen shows this attribute at all.
    pub fn on_edit_screen(&self) -> bool {
        self.screen.contains_key("edit")
    }

    /// Choices from `options` (empty for relations: their records come from the catalogs). Maps are sorted by
    /// label, as the web UI does, unless the attribute keeps a custom order; trees keep their order, depth first.
    pub fn choices(&self) -> Vec<Choice> {
        let mut out = Vec::new();
        match &self.options {
            Value::Object(map) => {
                out.extend(map.iter().map(|(value, label)| Choice {
                    value: value.clone(),
                    label: text(label),
                    depth: 0,
                }));
                if self.customsort.as_deref() != Some("on") {
                    out.sort_by_key(|c| c.label.to_lowercase());
                }
            }
            Value::Array(items) => flatten(items, 0, &mut out),
            _ => {}
        }
        out
    }
}

fn flatten(items: &[Value], depth: u32, out: &mut Vec<Choice>) {
    for item in items {
        let value = item.get("value").map(text).unwrap_or_default();
        let label = item.get("name").map(text).unwrap_or_else(|| value.clone());
        out.push(Choice {
            value,
            label,
            depth,
        });
        if let Some(Value::Array(children)) = item.get("children") {
            flatten(children, depth + 1, out);
        }
    }
}

/// A JSON scalar as text: strings as they are, numbers and booleans in their JSON form, null as empty.
pub fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn attribute(options: Value, customsort: Option<&str>) -> Attribute {
        serde_json::from_value(json!({
            "name": "f", "display": "F", "tag": "select", "options": options, "customsort": customsort,
        }))
        .unwrap()
    }

    #[test]
    fn map_choices_sorted_by_label_unless_custom_order() {
        let options = json!({"b": "Zeta", "a": "alfa"});
        let sorted = attribute(options.clone(), None).choices();
        assert_eq!(sorted[0].value, "a");
        let list = json!([{"value": "b", "name": "Zeta"}, {"value": "a", "name": "alfa"}]);
        assert_eq!(attribute(list, Some("on")).choices()[0].value, "b");
    }

    #[test]
    fn tree_choices_depth_first() {
        let tree = json!([
            {"value": "S", "name": "S", "children": [{"value": "S::R", "name": "R"}]},
            {"value": "V", "name": "V"},
        ]);
        let choices = attribute(tree, None).choices();
        let got: Vec<_> = choices
            .iter()
            .map(|c| (c.value.as_str(), c.depth))
            .collect();
        assert_eq!(got, [("S", 0), ("S::R", 1), ("V", 0)]);
    }
}
