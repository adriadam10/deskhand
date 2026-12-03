use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::Assets;
use super::attribute::text;

/// What Zammad's core workflow says about a form with the given values (`POST /core_workflows/perform`): which
/// fields show, which are mandatory or read-only, and which values each select may take. The web UI asks the same
/// after every change, so following it keeps deskhand's sidebar in line with the web.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Workflow {
    /// Field → allowed values (as Zammad sends them: ids of relations as strings, `""` for "none").
    #[serde(default)]
    pub restrict_values: HashMap<String, Vec<Value>>,
    /// Field → `show`, `hide` or `remove`.
    #[serde(default)]
    pub visibility: HashMap<String, String>,
    #[serde(default)]
    pub mandatory: HashMap<String, bool>,
    #[serde(default)]
    pub readonly: HashMap<String, bool>,
    /// Values the workflow sets on its own (for example the only group left).
    #[serde(default)]
    pub select: Map<String, Value>,
    #[serde(default)]
    pub fill_in: Map<String, Value>,
    /// Extra answers of custom workflow modules, such as `time_accounting` (an article sent with these values
    /// should say how long it took).
    #[serde(default)]
    pub flags: Map<String, Value>,
    /// The records the restricted values point to (the owners a group allows, for their names).
    #[serde(default)]
    pub assets: Assets,
}

impl Workflow {
    /// Hidden and removed fields are not shown; fields the workflow does not mention are.
    pub fn shows(&self, field: &str) -> bool {
        self.visibility.get(field).is_none_or(|v| v == "show")
    }

    pub fn is_mandatory(&self, field: &str) -> bool {
        self.mandatory.get(field).copied().unwrap_or(false)
    }

    pub fn is_readonly(&self, field: &str) -> bool {
        self.readonly.get(field).copied().unwrap_or(false)
    }

    /// The values a select may take, as text, or `None` when the workflow does not restrict it.
    pub fn allowed(&self, field: &str) -> Option<Vec<String>> {
        self.restrict_values
            .get(field)
            .map(|values| values.iter().map(text).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_answers() {
        let flow: Workflow = serde_json::from_str(
            r#"{"restrict_values": {"owner_id": ["", "3", 4]},
                "visibility": {"group_id": "hide", "state_id": "show"},
                "mandatory": {"title": true}, "readonly": {}, "select": {"group_id": "1"}, "fill_in": {},
                "request_id": "x", "rerun_count": 0}"#,
        )
        .unwrap();
        assert_eq!(flow.allowed("owner_id").unwrap(), ["", "3", "4"]);
        assert!(flow.allowed("priority_id").is_none());
        assert!(!flow.shows("group_id"));
        assert!(flow.shows("state_id") && flow.shows("tags"));
        assert!(flow.is_mandatory("title") && !flow.is_readonly("title"));
    }
}
