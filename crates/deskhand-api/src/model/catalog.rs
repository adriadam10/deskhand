use serde::Deserialize;

/// A ticket state (new, open, pending reminder…). `state_type_id` groups them (open, pending, closed…).
#[derive(Clone, Debug, Deserialize)]
pub struct State {
    pub id: u64,
    pub name: String,
    pub state_type_id: u64,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Priority {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Group {
    pub id: u64,
    pub name: String,
    /// Used to add the group's signature to email replies (the API does not add it).
    pub signature_id: Option<u64>,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Organization {
    pub id: u64,
    pub name: String,
}
