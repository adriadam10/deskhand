//! Calls that change a ticket, against a throwaway Zammad. Skipped unless all three variables are set:
//!
//! ```sh
//! DESKHAND_TEST_URL=http://127.0.0.1:8080 DESKHAND_TEST_TOKEN=... DESKHAND_TEST_WRITE=1 \
//!     cargo test -p deskhand-api --test live_write
//! ```
//!
//! `DESKHAND_TEST_WRITE` is separate from the read-only tests' variables so pointing those at a production
//! instance never runs these. Uses the first ticket of the first overview with tickets and puts back what it changes.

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
