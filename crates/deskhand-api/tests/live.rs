//! Read-only calls against a running Zammad. Skipped unless both variables are set:
//!
//! ```sh
//! DESKHAND_TEST_URL=http://127.0.0.1:8080 DESKHAND_TEST_TOKEN=... cargo test -p deskhand-api --test live
//! ```
//!
//! Point it at a local Zammad (zammad-docker-compose) with at least one ticket in the first overview.

use deskhand_api::{Client, Error};

fn client() -> Option<Client> {
    let url = std::env::var("DESKHAND_TEST_URL").ok()?;
    let token = std::env::var("DESKHAND_TEST_TOKEN").ok()?;
    Some(Client::new(&url, &token).expect("valid DESKHAND_TEST_URL"))
}

#[tokio::test]
async fn reads_overview_ticket_and_thread() {
    let Some(client) = client() else {
        eprintln!("skipped: DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN not set");
        return;
    };
    let me = client.me().await.unwrap();
    assert!(me.id > 0);

    let overviews = client.overviews().await.unwrap();
    let first = overviews
        .iter()
        .find(|o| o.count > 0)
        .expect("an overview with tickets");
    let page = client.overview(&first.link).await.unwrap();
    assert!(!page.columns.is_empty());
    let ticket = page.tickets.first().expect("tickets in the overview");

    let full = client.ticket(ticket.id).await.unwrap();
    assert_eq!(full.number, ticket.number);
    let articles = client.articles(ticket.id).await.unwrap();
    assert!(!articles.is_empty());

    let attributes = client.ticket_attributes().await.unwrap();
    assert!(attributes.iter().any(|a| a.name == "state_id"));
    let detail = client.ticket_detail(ticket.id).await.unwrap();
    assert_eq!(detail.ticket.id, ticket.id);
    let mut params = serde_json::Map::new();
    params.insert("group_id".into(), detail.ticket.group_id.into());
    params.insert("state_id".into(), detail.ticket.state_id.into());
    let flow = client.workflow(ticket.id, &params).await.unwrap();
    assert!(flow.allowed("state_id").is_some());

    assert!(!client.states().await.unwrap().is_empty());
    assert!(!client.priorities().await.unwrap().is_empty());
    assert!(!client.groups().await.unwrap().is_empty());
}

#[tokio::test]
async fn wrong_token_is_unauthorized() {
    let Ok(url) = std::env::var("DESKHAND_TEST_URL") else {
        eprintln!("skipped: DESKHAND_TEST_URL not set");
        return;
    };
    let client = Client::new(&url, "not-a-token").unwrap();
    assert!(matches!(client.me().await, Err(Error::Unauthorized)));
}
