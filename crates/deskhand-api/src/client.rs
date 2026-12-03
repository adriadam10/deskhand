//! HTTP client: authentication with a personal access token, URL building and error mapping.

use reqwest::{Method, Response, StatusCode, header};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use url::Url;

use crate::error::{Error, Result};
use crate::model::{
    Article, Attribute, Group, Instance, NewArticle, OverviewPage, OverviewSummary, Priority,
    SharedDraft, State, Ticket, TicketDetail, User, Workflow, decode_instance,
    decode_overview_page, decode_shared_draft, decode_ticket_detail,
};

/// A connection to one Zammad instance, authenticated with a personal access token.
///
/// Cheap to clone: clones share the connection pool.
#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    /// Always ends in `/api/v1/`, so relative paths join under it.
    api: Url,
    /// Every call that changes something fails with [`Error::ReadOnly`] before leaving: for trying the app
    /// against a production instance.
    read_only: bool,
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
        Ok(Self {
            http,
            api,
            read_only: false,
        })
    }

    /// The same client with changes blocked (or allowed again).
    pub fn read_only(mut self, on: bool) -> Self {
        self.read_only = on;
        self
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

    /// What `GET /signshow` says about the instance, which the web UI loads at start (~180 KB, once per
    /// connection): every ticket attribute with its label (list headers and cells before any ticket is open),
    /// the settings that shape a reply and the signatures, system addresses, text modules and time types.
    pub async fn instance(&self) -> Result<Instance> {
        Ok(decode_instance(&self.get_text("signshow", &[]).await?)?)
    }

    /// Only the ticket attributes of [`Self::instance`].
    pub async fn ticket_attributes(&self) -> Result<Vec<Attribute>> {
        Ok(self.instance().await?.attributes)
    }

    /// The ticket with what its sidebar needs: form attributes, tags, followers, customer and organization.
    pub async fn ticket_detail(&self, id: u64) -> Result<TicketDetail> {
        let body = self
            .get_text(&format!("tickets/{id}"), &[("all", "true")])
            .await?;
        Ok(decode_ticket_detail(&body)?)
    }

    /// What the core workflow allows for the ticket's edit form with these values (`params` holds the form's
    /// current values; the ticket id is added). Read-only: it changes nothing, so it runs in read-only mode too.
    pub async fn workflow(&self, ticket_id: u64, params: &Map<String, Value>) -> Result<Workflow> {
        let mut params = params.clone();
        params.insert("id".into(), ticket_id.into());
        let body = json!({"screen": "edit", "class_name": "Ticket", "params": params});
        let response = self
            .http
            .post(self.url("core_workflows/perform")?)
            .json(&body)
            .send()
            .await?;
        Ok(serde_json::from_str(&check(response).await?.text().await?)?)
    }

    /// Changes only the given attributes (`{"state_id": 4, "pending_time": "…"}`) and returns the ticket as saved.
    pub async fn update_ticket(&self, id: u64, fields: &Map<String, Value>) -> Result<Ticket> {
        let text = self
            .send(
                Method::PUT,
                &format!("tickets/{id}"),
                &Value::Object(fields.clone()),
            )
            .await?;
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn add_tag(&self, ticket_id: u64, tag: &str) -> Result<()> {
        let body = json!({"object": "Ticket", "o_id": ticket_id, "item": tag});
        self.send(Method::POST, "tags/add", &body).await.map(drop)
    }

    pub async fn remove_tag(&self, ticket_id: u64, tag: &str) -> Result<()> {
        let body = json!({"object": "Ticket", "o_id": ticket_id, "item": tag});
        self.send(Method::DELETE, "tags/remove", &body)
            .await
            .map(drop)
    }

    /// Existing tags that contain `term`, for autocompletion.
    pub async fn search_tags(&self, term: &str) -> Result<Vec<String>> {
        #[derive(serde::Deserialize)]
        struct Tag {
            value: String,
        }
        let tags: Vec<Tag> = self.get_json("tag_search", &[("term", term)]).await?;
        Ok(tags.into_iter().map(|t| t.value).collect())
    }

    /// Follows the ticket (the web's "subscribe"). Zammad answers `true`, so the new follow's id comes with the
    /// next [`Client::ticket_detail`].
    pub async fn follow(&self, ticket_id: u64) -> Result<()> {
        let body = json!({"mentionable_type": "Ticket", "mentionable_id": ticket_id});
        self.send(Method::POST, "mentions", &body).await.map(drop)
    }

    pub async fn unfollow(&self, mention_id: u64) -> Result<()> {
        self.send(
            Method::DELETE,
            &format!("mentions/{mention_id}"),
            &Value::Null,
        )
        .await
        .map(drop)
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

    /// Adds an article to a ticket without changing the ticket. Returns it as stored.
    pub async fn create_article(&self, ticket_id: u64, article: &NewArticle) -> Result<Article> {
        let mut article = article.clone();
        article.ticket_id = Some(ticket_id);
        let body = serde_json::to_value(&article)?;
        let text = self.send(Method::POST, "ticket_articles", &body).await?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Changes the ticket (`fields`, such as `state_id` and `pending_time`) and adds the article in one request:
    /// Zammad stores both or neither. With `shared_draft_id`, Zammad deletes that shared draft once sent.
    pub async fn reply_and_update(
        &self,
        ticket_id: u64,
        fields: &Map<String, Value>,
        article: &NewArticle,
        shared_draft_id: Option<u64>,
    ) -> Result<Ticket> {
        let mut article = article.clone();
        article.ticket_id = None;
        let mut article = serde_json::to_value(&article)?;
        if let (Some(id), Some(a)) = (shared_draft_id, article.as_object_mut()) {
            // Inside the article, where `tickets_controller.rb#handle_shared_draft` looks for it.
            a.insert("shared_draft_id".into(), id.into());
        }
        let mut body = fields.clone();
        body.insert("article".into(), article);
        let text = self
            .send(
                Method::PUT,
                &format!("tickets/{ticket_id}"),
                &Value::Object(body),
            )
            .await?;
        Ok(serde_json::from_str(&text)?)
    }

    /// The ticket's shared draft, if a colleague saved one from the web.
    pub async fn shared_draft(&self, ticket_id: u64) -> Result<Option<SharedDraft>> {
        let text = self
            .get_text(&format!("tickets/{ticket_id}/shared_draft"), &[])
            .await?;
        Ok(decode_shared_draft(&text)?)
    }

    pub async fn delete_shared_draft(&self, ticket_id: u64) -> Result<()> {
        self.send(
            Method::DELETE,
            &format!("tickets/{ticket_id}/shared_draft"),
            &Value::Null,
        )
        .await?;
        Ok(())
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

    /// A call that changes something: refused before leaving in read-only mode.
    async fn send(&self, method: Method, path: &str, body: &Value) -> Result<String> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        let mut request = self.http.request(method, self.url(path)?);
        if !body.is_null() {
            request = request.json(body);
        }
        Ok(check(request.send().await?).await?.text().await?)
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

    #[tokio::test]
    async fn read_only_refuses_changes_before_sending() {
        // Port 9 (discard) on loopback: nothing should be sent, so nothing has to listen.
        let client = Client::new("http://127.0.0.1:9", "t")
            .unwrap()
            .read_only(true);
        assert!(matches!(client.add_tag(1, "x").await, Err(Error::ReadOnly)));
        assert!(matches!(
            client.update_ticket(1, &Map::new()).await,
            Err(Error::ReadOnly)
        ));
        assert!(matches!(client.unfollow(1).await, Err(Error::ReadOnly)));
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
