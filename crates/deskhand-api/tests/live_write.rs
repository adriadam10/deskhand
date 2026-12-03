//! Calls that change a ticket, against a throwaway Zammad. Skipped unless all three variables are set:
//!
//! ```sh
//! DESKHAND_TEST_URL=http://127.0.0.1:8080 DESKHAND_TEST_TOKEN=... DESKHAND_TEST_WRITE=1 \
//!     cargo test -p deskhand-api --test live_write
//! ```
//!
//! `DESKHAND_TEST_WRITE` is separate from the read-only tests' variables so pointing those at a production
//! instance never runs these. Uses the first ticket of the first overview with tickets and puts back what it changes.

use deskhand_api::model::{ArticleKind, NewArticle, NewAttachment};
use deskhand_api::{Client, Error};
use serde_json::{Map, Value, json};

async fn setup() -> Option<(Client, u64)> {
    std::env::var("DESKHAND_TEST_WRITE").ok()?;
    let url = std::env::var("DESKHAND_TEST_URL").ok()?;
    let token = std::env::var("DESKHAND_TEST_TOKEN").ok()?;
    let client = Client::new(&url, &token).unwrap();
    let overviews = client.overviews().await.unwrap();
    let first = overviews.iter().find(|o| o.count > 0).unwrap();
    let ticket = client.overview(&first.link).await.unwrap().tickets[0].id;
    Some((client, ticket))
}

fn fields(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[tokio::test]
async fn changes_priority_and_title_and_puts_them_back() {
    let Some((client, id)) = setup().await else {
        eprintln!(
            "skipped: DESKHAND_TEST_WRITE, DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN not set"
        );
        return;
    };
    let before = client.ticket(id).await.unwrap();
    let other = if before.priority_id == 3 { 1 } else { 3 };
    let saved = client
        .update_ticket(
            id,
            &fields(json!({"priority_id": other, "title": "deskhand test"})),
        )
        .await
        .unwrap();
    assert_eq!(
        (saved.priority_id, saved.title.as_str()),
        (other, "deskhand test")
    );
    let back = client
        .update_ticket(
            id,
            &fields(json!({"priority_id": before.priority_id, "title": before.title})),
        )
        .await
        .unwrap();
    assert_eq!(back.priority_id, before.priority_id);
}

#[tokio::test]
async fn tags_and_follow_round_trip() {
    let Some((client, id)) = setup().await else {
        return;
    };
    let me = client.me().await.unwrap();
    client.add_tag(id, "deskhand-test").await.unwrap();
    assert!(
        client
            .ticket_detail(id)
            .await
            .unwrap()
            .tags
            .contains(&"deskhand-test".into())
    );
    assert!(
        client
            .search_tags("deskhand-te")
            .await
            .unwrap()
            .contains(&"deskhand-test".into())
    );
    client.remove_tag(id, "deskhand-test").await.unwrap();
    assert!(
        !client
            .ticket_detail(id)
            .await
            .unwrap()
            .tags
            .contains(&"deskhand-test".into())
    );

    let detail = client.ticket_detail(id).await.unwrap();
    if let Some(m) = detail.mention_of(me.id) {
        client.unfollow(m.id).await.unwrap();
    }
    client.follow(id).await.unwrap();
    let mention = client.ticket_detail(id).await.unwrap();
    let mention = mention.mention_of(me.id).expect("following after follow");
    client.unfollow(mention.id).await.unwrap();
    assert!(
        client
            .ticket_detail(id)
            .await
            .unwrap()
            .mention_of(me.id)
            .is_none()
    );
}

#[tokio::test]
async fn a_rejected_change_keeps_zammads_message() {
    let Some((client, id)) = setup().await else {
        return;
    };
    let err = client
        .update_ticket(id, &fields(json!({"state_id": 999_999})))
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::Status { .. } | Error::Forbidden(_)),
        "{err:?}"
    );
}

/// The first email article of the ticket from a customer, to reply to.
async fn customer_email(client: &Client, ticket: u64) -> Option<deskhand_api::model::Article> {
    let articles = client.articles(ticket).await.unwrap();
    articles
        .into_iter()
        .find(|a| a.kind == "email" && a.sender == "Customer")
}

#[tokio::test]
async fn internal_note_and_incoming_call() {
    let Some((client, id)) = setup().await else {
        eprintln!(
            "skipped: DESKHAND_TEST_WRITE, DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN not set"
        );
        return;
    };
    let note = NewArticle::new(
        ArticleKind::Note,
        "<p>deskhand test: internal note</p>".into(),
    );
    let saved = client.create_article(id, &note).await.unwrap();
    assert_eq!(saved.kind, "note");
    assert!(saved.internal);

    let mut call = NewArticle::new(
        ArticleKind::Phone,
        "<p>deskhand test: incoming call</p>".into(),
    );
    call.sender = "Customer";
    let saved = client.create_article(id, &call).await.unwrap();
    assert_eq!(
        (saved.kind.as_str(), saved.sender.as_str()),
        ("phone", "Customer")
    );
    assert!(!saved.internal);
}

#[tokio::test]
async fn email_reply_with_attachment_state_and_time_in_one_request() {
    let Some((client, id)) = setup().await else {
        eprintln!(
            "skipped: DESKHAND_TEST_WRITE, DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN not set"
        );
        return;
    };
    let before = client.ticket(id).await.unwrap();
    let instance = client.instance().await.unwrap();
    let mut reply = NewArticle::new(ArticleKind::Email, "<p>deskhand test: reply</p>".into());
    if let Some(original) = customer_email(&client, id).await {
        reply.to = original.from.clone().unwrap_or_default();
        reply.in_reply_to = original.message_id.clone();
    } else {
        reply.to = "customer@example.com".into();
    }
    reply.cc = "cc@example.com".into();
    reply.subtype = Some("reply");
    reply.attachments = vec![NewAttachment::new("prueba.txt", "text/plain", b"hola\n")];
    if instance.settings.time_accounting {
        reply.time_unit = Some(5.0);
        reply.accounted_time_type_id = instance.settings.time_accounting_type_default;
    }
    // "closed" (4), or "open" (2) if it already was: a change either way ("new" is refused on an existing ticket).
    let state = if before.state_id == 4 { 2 } else { 4 };
    let saved = client
        .reply_and_update(id, &fields(json!({"state_id": state})), &reply, None)
        .await
        .unwrap();
    assert_eq!(saved.state_id, state);

    let last = client.articles(id).await.unwrap().pop().unwrap();
    assert_eq!(last.kind, "email");
    assert_eq!(last.cc.as_deref(), Some("cc@example.com"));
    assert!(
        last.attachments
            .iter()
            .any(|a| a.filename == "prueba.txt" && a.size == 5)
    );

    // Back as it was; a "new" ticket comes back as "open", which Zammad would also do on the first reply.
    let back = if before.state_id == 1 {
        2
    } else {
        before.state_id
    };
    client
        .update_ticket(id, &fields(json!({"state_id": back})))
        .await
        .unwrap();
}

#[tokio::test]
async fn sending_with_a_shared_draft_deletes_it() {
    let Some((client, id)) = setup().await else {
        eprintln!(
            "skipped: DESKHAND_TEST_WRITE, DESKHAND_TEST_URL and DESKHAND_TEST_TOKEN not set"
        );
        return;
    };
    // A shared draft as the web saves it ("Save as draft"), straight through the API.
    // deskhand never creates them, so the test does it by hand.
    let url = std::env::var("DESKHAND_TEST_URL").unwrap();
    let token = std::env::var("DESKHAND_TEST_TOKEN").unwrap();
    reqwest::Client::new()
        .put(format!("{url}/api/v1/tickets/{id}/shared_draft"))
        .header("Authorization", format!("Token token={token}"))
        .json(&json!({"new_article": {"body": "<p>draft</p>", "type": "note", "internal": true}}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let draft = client.shared_draft(id).await.unwrap().expect("draft saved");
    let note = NewArticle::new(ArticleKind::Note, draft.body().to_owned());
    client
        .reply_and_update(id, &Map::new(), &note, Some(draft.id))
        .await
        .unwrap();
    assert!(client.shared_draft(id).await.unwrap().is_none());
}

#[tokio::test]
async fn read_only_refuses_replies() {
    let client = Client::new("http://127.0.0.1:9", "t")
        .unwrap()
        .read_only(true);
    let note = NewArticle::new(ArticleKind::Note, "<p>x</p>".into());
    assert!(matches!(
        client.create_article(1, &note).await,
        Err(Error::ReadOnly)
    ));
    assert!(matches!(
        client.reply_and_update(1, &Map::new(), &note, None).await,
        Err(Error::ReadOnly)
    ));
    assert!(matches!(
        client.delete_shared_draft(1).await,
        Err(Error::ReadOnly)
    ));
}
