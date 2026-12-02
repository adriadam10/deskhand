//! HTTP client: authentication with a personal access token, URL building and error mapping.

use reqwest::{Response, StatusCode, header};
use serde::de::DeserializeOwned;
use url::Url;

use crate::error::{Error, Result};
use crate::model::{
    Article, Group, OverviewPage, OverviewSummary, Priority, State, Ticket, User,
    decode_overview_page,
};

/// A connection to one Zammad instance, authenticated with a personal access token.
///
/// Cheap to clone: clones share the connection pool.
#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    /// Always ends in `/api/v1/`, so relative paths join under it.
    api: Url,
}

impl Client {
    /// `base_url` is the address agents open in the browser, such as `https://zammad.example.com`.
    pub fn new(base_url: &str, token: &str) -> Result<Self> {
        let mut base = Url::parse(base_url.trim())
            .map_err(|e| Error::InvalidUrl(format!("{base_url}: {e}")))?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(Error::InvalidUrl(format!(
                "{base_url}: must start with https://"
            )));
        }
        if !base.path().ends_with('/') {
            let path = format!("{}/", base.path());
            base.set_path(&path);
        }
        let api = base
            .join("api/v1/")
            .map_err(|e| Error::InvalidUrl(e.to_string()))?;

        let mut auth = header::HeaderValue::from_str(&format!("Token token={}", token.trim()))
            .map_err(|_| Error::Unauthorized)?;
        auth.set_sensitive(true);
        let mut headers = header::HeaderMap::new();
        headers.insert(header::AUTHORIZATION, auth);
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .user_agent(concat!("deskhand/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { http, api })
    }

    /// The agent the token belongs to. Used to check URL and token when setting up the account.
    pub async fn me(&self) -> Result<User> {
        self.get_json("users/me", &[]).await
    }

    /// The agent's overviews (views) with their ticket counters, in Zammad's order.
    pub async fn overviews(&self) -> Result<Vec<OverviewSummary>> {
        self.get_json("ticket_overviews", &[]).await
    }

    /// One overview's tickets, its columns and the users, organizations and states they reference.
    ///
    /// `view` is the overview's `link` (for example `my_assigned`).
    pub async fn overview(&self, view: &str) -> Result<OverviewPage> {
        let body = self.get_text("ticket_overviews", &[("view", view)]).await?;
        Ok(decode_overview_page(&body)?)
    }

    pub async fn ticket(&self, id: u64) -> Result<Ticket> {
        self.get_json(&format!("tickets/{id}"), &[]).await
    }

    /// The ticket's articles, oldest first, with bodies.
    pub async fn articles(&self, ticket_id: u64) -> Result<Vec<Article>> {
        self.get_json(&format!("ticket_articles/by_ticket/{ticket_id}"), &[])
            .await
    }

    pub async fn user(&self, id: u64) -> Result<User> {
        self.get_json(&format!("users/{id}"), &[]).await
    }

    pub async fn states(&self) -> Result<Vec<State>> {
        self.get_json("ticket_states", &[]).await
    }

    pub async fn priorities(&self) -> Result<Vec<Priority>> {
        self.get_json("ticket_priorities", &[]).await
    }

    pub async fn groups(&self) -> Result<Vec<Group>> {
        self.get_json("groups", &[]).await
    }

    /// Bytes of an attachment, including inline images (`/api/v1/ticket_attachment/T/A/ID` in article HTML).
    pub async fn attachment(&self, ticket_id: u64, article_id: u64, id: u64) -> Result<Vec<u8>> {
        let url = self.url(&format!("ticket_attachment/{ticket_id}/{article_id}/{id}"))?;
        let response = check(self.http.get(url).send().await?).await?;
        Ok(response.bytes().await?.to_vec())
    }

    fn url(&self, path: &str) -> Result<Url> {
        self.api
            .join(path)
            .map_err(|e| Error::InvalidUrl(e.to_string()))
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T> {
        // Decoded from text rather than with `Response::json` so a mismatch says which field failed.
        Ok(serde_json::from_str(&self.get_text(path, query).await?)?)
    }

    async fn get_text(&self, path: &str, query: &[(&str, &str)]) -> Result<String> {
        let response = check(self.http.get(self.url(path)?).query(query).send().await?).await?;
        Ok(response.text().await?)
    }
}

/// Turns non-2xx answers into errors, keeping Zammad's own message (`{"error": "..."}`) when there is one.
async fn check(response: Response) -> Result<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("error_human")
                .or_else(|| v.get("error"))
                .and_then(|m| m.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(200).collect());
    Err(match status {
        StatusCode::UNAUTHORIZED => Error::Unauthorized,
        StatusCode::FORBIDDEN => Error::Forbidden(message),
        _ => Error::Status { status, message },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_url_from_base_with_or_without_path() {
        for (base, expected) in [
            (
                "https://zammad.example.com",
                "https://zammad.example.com/api/v1/users/me",
            ),
            (
                "https://zammad.example.com/",
                "https://zammad.example.com/api/v1/users/me",
            ),
            (
                "https://example.com/helpdesk",
                "https://example.com/helpdesk/api/v1/users/me",
            ),
        ] {
            let client = Client::new(base, "t").unwrap();
            assert_eq!(client.url("users/me").unwrap().as_str(), expected);
        }
    }

    #[test]
    fn rejects_urls_that_are_not_http() {
        assert!(matches!(
            Client::new("zammad.example.com", "t"),
            Err(Error::InvalidUrl(_))
        ));
        assert!(matches!(
            Client::new("ftp://zammad.example.com", "t"),
            Err(Error::InvalidUrl(_))
        ));
    }
}
