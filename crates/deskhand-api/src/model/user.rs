use serde::Deserialize;

/// An agent or customer.
#[derive(Clone, Debug, Deserialize)]
pub struct User {
    pub id: u64,
    #[serde(default)]
    pub login: String,
    #[serde(default)]
    pub firstname: String,
    #[serde(default)]
    pub lastname: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub mobile: String,
    pub organization_id: Option<u64>,
    #[serde(default)]
    pub active: bool,
}

impl User {
    /// "First Last", falling back to the email and then the login, as the web UI does.
    pub fn display_name(&self) -> String {
        let name = format!("{} {}", self.firstname.trim(), self.lastname.trim());
        let name = name.trim();
        if !name.is_empty() {
            name.to_owned()
        } else if !self.email.is_empty() {
            self.email.clone()
        } else {
            self.login.clone()
        }
    }
}
