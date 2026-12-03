//! Local drafts: what the agent is writing on a ticket, saved a second after they stop typing to
//! `~/.local/share/deskhand/drafts/<account>/<ticket>.json`, so closing the app (or a crash) loses nothing. Pasted
//! images are stored next to it, in `<ticket>-files/`, since they have no file of their own.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Everything the editor holds for a ticket.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Draft {
    /// 0 email, 1 note, 2 call (as the editor's `kind`).
    pub kind: i32,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub text: String,
    pub internal: bool,
    pub incoming: bool,
    pub signature: bool,
    pub time: String,
    pub time_type: i32,
    pub attachments: Vec<PathBuf>,
    /// `Message-ID` of the answered email and the article whose full quote goes under the reply.
    pub in_reply_to: Option<String>,
    pub quote_article: Option<u64>,
    /// The colleague's shared draft this one started from: deleted by Zammad when this is sent.
    pub shared_draft_id: Option<u64>,
}

/// Where one account's drafts live: the URL's host and path, made safe as a directory name.
pub fn dir(base: &Path, account_url: &str) -> PathBuf {
    let name: String = account_url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    base.join("drafts").join(name)
}

/// `~/.local/share/deskhand`.
pub fn base() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("deskhand"))
}

fn file(dir: &Path, ticket: u64) -> PathBuf {
    dir.join(format!("{ticket}.json"))
}

/// Directory for the pasted images of a ticket's draft.
pub fn files_dir(dir: &Path, ticket: u64) -> PathBuf {
    dir.join(format!("{ticket}-files"))
}

pub fn load(dir: &Path, ticket: u64) -> Option<Draft> {
    let text = fs::read_to_string(file(dir, ticket)).ok()?;
    match serde_json::from_str(&text) {
        Ok(draft) => Some(draft),
        Err(e) => {
            eprintln!("deskhand: ignoring the unreadable draft of ticket {ticket}: {e}");
            None
        }
    }
}

/// Written to a temporary file and renamed, so a crash never leaves half a draft.
pub fn save(dir: &Path, ticket: u64, draft: &Draft) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = file(dir, ticket);
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(draft)?)?;
    fs::rename(tmp, path)
}

/// The draft and its pasted images: after sending, or when the agent discards it.
pub fn remove(dir: &Path, ticket: u64) {
    let _ = fs::remove_file(file(dir, ticket));
    let _ = fs::remove_dir_all(files_dir(dir, ticket));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_directory_is_safe() {
        assert_eq!(
            dir(Path::new("/d"), "https://help.example.com/zammad"),
            PathBuf::from("/d/drafts/help.example.com_zammad")
        );
    }

    #[test]
    fn saves_loads_and_removes() {
        let dir = std::env::temp_dir().join(format!("deskhand-drafts-{}", std::process::id()));
        let draft = Draft {
            kind: 1,
            text: "**hola**".into(),
            attachments: vec![PathBuf::from("/x/y.pdf")],
            ..Default::default()
        };
        save(&dir, 7, &draft).unwrap();
        assert_eq!(load(&dir, 7), Some(draft));
        remove(&dir, 7);
        assert_eq!(load(&dir, 7), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
