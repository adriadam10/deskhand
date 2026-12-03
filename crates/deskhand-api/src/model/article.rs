use serde::Deserialize;
use serde_json::{Map, Value};

/// One message in a ticket's thread: an email, a note, a phone call…
#[derive(Clone, Debug, Deserialize)]
pub struct Article {
    pub id: u64,
    pub ticket_id: u64,
    pub from: Option<String>,
    pub to: Option<String>,
    pub cc: Option<String>,
    pub subject: Option<String>,
    /// Where the customer asked replies to go, if not to `from`.
    #[serde(default)]
    pub reply_to: Option<String>,
    /// The email's `Message-ID`: a reply sends it as `in_reply_to` to stay in the same thread.
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub body: String,
    /// `text/html` or `text/plain`.
    pub content_type: String,
    /// Internal notes are only visible to agents.
    #[serde(default)]
    pub internal: bool,
    /// Who wrote it: `Agent`, `Customer` or `System`.
    #[serde(default)]
    pub sender: String,
    /// How it came in: `email`, `note`, `phone`, `web`…
    #[serde(rename = "type", default)]
    pub kind: String,
    pub created_at: String,
    pub created_by_id: u64,
    /// Login of the author (usually their email), as the article list gives it.
    #[serde(default)]
    pub created_by: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

impl Article {
    pub fn is_html(&self) -> bool {
        self.content_type.eq_ignore_ascii_case("text/html")
    }

    /// Attachments to list under the article: without the copies of the original email Zammad keeps
    /// (`original-format`, `content-alternative`), which the web UI hides too.
    pub fn visible_attachments(&self) -> impl Iterator<Item = &Attachment> {
        self.attachments.iter().filter(|a| !a.is_hidden())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Attachment {
    pub id: u64,
    pub filename: String,
    /// Bytes. Zammad sends it as a string.
    #[serde(deserialize_with = "super::number_or_string")]
    pub size: u64,
    #[serde(default)]
    pub preferences: Map<String, Value>,
}

impl Attachment {
    pub fn mime_type(&self) -> Option<&str> {
        self.preferences.get("Mime-Type").and_then(Value::as_str)
    }

    fn is_hidden(&self) -> bool {
        let flag = |key| {
            self.preferences
                .get(key)
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        flag("original-format") || flag("content-alternative")
    }
}
