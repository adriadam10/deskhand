use std::collections::HashMap;

use serde::Deserialize;

use super::{Organization, Ticket, User};

/// The records an answer references, keyed by id (Zammad's `assets`: `{"User": {"3": {...}}, ...}`). Only the
/// kinds deskhand reads are typed; the rest is skipped.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Assets {
    #[serde(default, rename = "User", deserialize_with = "by_id")]
    pub users: HashMap<u64, User>,
    #[serde(default, rename = "Organization", deserialize_with = "by_id")]
    pub organizations: HashMap<u64, Organization>,
    #[serde(default, rename = "Ticket", deserialize_with = "by_id")]
    pub tickets: HashMap<u64, Ticket>,
    #[serde(default, rename = "Mention", deserialize_with = "by_id")]
    pub mentions: HashMap<u64, Mention>,
}

/// An agent following a ticket (the web's "subscribe"): Zammad notifies them of every change.
#[derive(Clone, Debug, Deserialize)]
pub struct Mention {
    pub id: u64,
    pub user_id: u64,
    pub mentionable_type: String,
    pub mentionable_id: u64,
}

/// Keys come as strings (`"3"`); a key that is not a number is a decoding error, not a silent skip.
pub(crate) fn by_id<'de, D, T>(d: D) -> Result<HashMap<u64, T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    HashMap::<String, T>::deserialize(d)?
        .into_iter()
        .map(|(k, v)| {
            k.parse()
                .map(|id| (id, v))
                .map_err(|_| serde::de::Error::custom(format!("asset id {k:?} is not a number")))
        })
        .collect()
}
