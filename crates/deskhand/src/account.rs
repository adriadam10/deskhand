//! The account: checking URL and token against Zammad, and keeping the token in the system keyring.

use deskhand_api::{Client, Error, model::User};

/// Keyring entries are "deskhand" + the Zammad URL, so several instances could coexist later.
const KEYRING_SERVICE: &str = "deskhand";

/// Strips spaces and trailing slashes, and adds `https://` when the agent typed only the host.
pub fn normalize_url(input: &str) -> String {
    let url = input.trim().trim_end_matches('/');
    if url.contains("://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    }
}

/// The page of Zammad's web UI where agents create personal access tokens.
pub fn token_page(url: &str) -> String {
    format!("{}/#profile/token_access", normalize_url(url))
}

/// Checks URL and token: who the token belongs to, and that it can read overviews (`ticket.agent`).
pub async fn connect(url: &str, token: &str) -> Result<(Client, User), String> {
    let client = Client::new(&normalize_url(url), token).map_err(|e| e.to_string())?;
    let me = client.me().await.map_err(explain)?;
    client.overviews().await.map_err(|e| match e {
        Error::Forbidden(_) => "The token needs the ticket.agent permission.".to_owned(),
        other => explain(other),
    })?;
    Ok((client, me))
}

fn explain(error: Error) -> String {
    match error {
        Error::Unauthorized => {
            "Zammad rejected the token: check it, or create a new one.".to_owned()
        }
        Error::Http(e) if e.is_connect() || e.is_timeout() => {
            format!("Could not reach Zammad at that address ({e}).")
        }
        other => other.to_string(),
    }
}

/// The keyring's own wording (for example "no Secret Service running") is kept: it says what to fix.
pub fn load_token(url: &str) -> Result<Option<String>, String> {
    match entry(url)?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!(
            "Could not read the token from the system keyring: {e}"
        )),
    }
}

pub fn save_token(url: &str, token: &str) -> Result<(), String> {
    entry(url)?
        .set_password(token.trim())
        .map_err(|e| format!("Could not save the token in the system keyring: {e}"))
}

pub fn delete_token(url: &str) -> Result<(), String> {
    match entry(url)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!(
            "Could not remove the token from the system keyring: {e}"
        )),
    }
}

fn entry(url: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, &normalize_url(url))
        .map_err(|e| format!("The system keyring is not available: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a local Zammad; skipped unless DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN are set.
    #[tokio::test]
    async fn connect_accepts_a_good_token_and_explains_a_bad_one() {
        let (Ok(url), Ok(token)) = (
            std::env::var("DESKHAND_TEST_URL"),
            std::env::var("DESKHAND_TEST_TOKEN"),
        ) else {
            eprintln!("skipped: DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN not set");
            return;
        };
        let (_, me) = connect(&url, &token).await.unwrap();
        assert!(me.id > 0);
        let error = connect(&url, "wrong").await.unwrap_err();
        assert!(error.contains("rejected the token"), "{error}");
        let error = connect("http://127.0.0.1:9", &token).await.unwrap_err();
        assert!(error.contains("Could not reach"), "{error}");
    }

    /// Writes to the desktop's real keyring, so only on request: cargo test -p deskhand -- --ignored
    #[test]
    #[ignore]
    fn token_round_trip_in_the_keyring() {
        let url = "https://deskhand-test.invalid";
        save_token(url, "secret").unwrap();
        assert_eq!(load_token(url).unwrap().as_deref(), Some("secret"));
        delete_token(url).unwrap();
        assert_eq!(load_token(url).unwrap(), None);
    }

    #[test]
    fn urls_are_normalized() {
        assert_eq!(
            normalize_url(" zammad.example.com/ "),
            "https://zammad.example.com"
        );
        assert_eq!(
            normalize_url("http://127.0.0.1:8080/"),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            token_page("zammad.example.com"),
            "https://zammad.example.com/#profile/token_access"
        );
    }
}
