//! Decodes saved answers of a real Zammad (see `fixtures/README.md`), so model changes are checked in CI without
//! a server.

use deskhand_api::model::{
    Article, Attachment, Group, OverviewPage, OverviewSummary, Priority, State, Ticket, User,
    Workflow, decode_overview_page, decode_ticket_detail,
};

fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn user_me() {
    let me: User = fixture("users_me.json");
    assert_eq!(me.login, "admin@example.com");
    assert!(!me.display_name().is_empty());
}

#[test]
fn overviews_with_counters() {
    let overviews: Vec<OverviewSummary> = fixture("ticket_overviews.json");
    let first = &overviews[0];
    assert_eq!(first.link, "my_assigned");
    assert!(first.count > 0);
}

#[test]
fn overview_page_keeps_order_columns_and_assets() {
    let path = format!(
        "{}/tests/fixtures/overview_my_assigned.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let page: OverviewPage = decode_overview_page(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(page.overview.view, "my_assigned");
    assert_eq!(page.tickets.len(), 3);
    assert!(page.count >= 3);
    assert_eq!(page.columns, ["title", "customer", "group", "created_at"]);
    assert_eq!(page.order.by, "created_at");
    for ticket in &page.tickets {
        assert!(
            page.users.contains_key(&ticket.customer_id),
            "customer of ticket {}",
            ticket.id
        );
        assert!(
            page.states.contains_key(&ticket.state_id),
            "state of ticket {}",
            ticket.id
        );
    }
}

#[test]
fn ticket_keeps_unknown_attributes() {
    let ticket: Ticket = fixture("ticket.json");
    assert_eq!(ticket.id, 3);
    assert!(ticket.extra.contains_key("create_article_type_id"));
}

#[test]
fn articles_with_type_and_sender() {
    let articles: Vec<Article> = fixture("articles.json");
    let first = &articles[0];
    assert!(first.is_html());
    assert_eq!(first.kind, "email");
    assert_eq!(first.sender, "Customer");
    assert!(first.body.contains("<table>"));
}

#[test]
fn catalogs() {
    let states: Vec<State> = fixture("ticket_states.json");
    let priorities: Vec<Priority> = fixture("ticket_priorities.json");
    let groups: Vec<Group> = fixture("groups.json");
    assert!(states.iter().any(|s| s.name == "open"));
    assert_eq!(priorities.len(), 3);
    assert!(!groups.is_empty());
}

#[test]
fn attachment_size_as_string_and_hidden_copies() {
    let attachments: Vec<Attachment> = serde_json::from_str(
        r#"[
            {"id": 1, "filename": "message.html", "size": "71729",
             "preferences": {"content-alternative": true, "original-format": true, "Mime-Type": "text/html"}},
            {"id": 2, "filename": "invoice.pdf", "size": 1024, "preferences": {"Mime-Type": "application/pdf"}}
        ]"#,
    )
    .unwrap();
    assert_eq!(attachments[0].size, 71_729);
    assert_eq!(attachments[1].mime_type(), Some("application/pdf"));

    let mut article: Article = fixture::<Vec<Article>>("articles.json").remove(0);
    article.attachments = attachments;
    let visible: Vec<_> = article
        .visible_attachments()
        .map(|a| a.filename.as_str())
        .collect();
    assert_eq!(visible, ["invoice.pdf"]);
}

#[test]
fn ticket_detail_with_custom_fields_tags_and_customer() {
    let path = format!(
        "{}/tests/fixtures/ticket_all.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let detail = decode_ticket_detail(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(detail.ticket.id, 3);
    let product = detail
        .attributes
        .iter()
        .find(|a| a.name == "producto")
        .expect("custom field in the form");
    assert_eq!(product.display, "Producto");
    assert_eq!(product.choices().len(), 3);
    let area = detail.attributes.iter().find(|a| a.name == "area").unwrap();
    assert!(area.choices().iter().any(|c| c.depth == 1));
    assert!(detail.customer().is_some());
    assert_eq!(detail.mentions.len(), 1);
    assert!(detail.mention_of(detail.mentions[0].user_id).is_some());
}

#[test]
fn core_workflow_restricts_owners_and_shows_pending_time() {
    let flow: Workflow = fixture("core_workflow.json");
    let owners = flow.allowed("owner_id").unwrap();
    assert!(owners.len() > 1);
    for id in owners.iter().filter(|o| !o.is_empty()) {
        assert!(flow.assets.users.contains_key(&id.parse::<u64>().unwrap()));
    }
    assert!(flow.shows("pending_time"));
}

fn fixture_text(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn instance_settings_and_reply_catalogs() {
    let instance = deskhand_api::model::decode_instance(&fixture_text("signshow.json")).unwrap();
    assert!(!instance.attributes.is_empty());
    let s = &instance.settings;
    assert!(!s.email_subject && !s.full_quote && s.note_internal);
    assert!(s.time_accounting && s.time_accounting_types);
    assert_eq!(s.time_accounting_unit, "minute");
    assert_eq!(s.time_accounting_type_default, Some(1));
    let signature = instance
        .group_signature(1)
        .expect("group 1 has a signature");
    assert!(signature.body.contains("#{user.firstname}"));
    assert!(instance.is_system_address(" Support@Example.com"));
    assert!(!instance.is_system_address("nicole.braun@zammad.org"));
    let keywords: Vec<_> = instance
        .text_modules_for(1)
        .filter_map(|m| m.keywords.as_deref())
        .collect();
    assert_eq!(keywords, ["hola", "gracias"]);
    assert_eq!(instance.time_types.len(), 2);
}

#[test]
fn shared_draft_with_author() {
    let draft = deskhand_api::model::decode_shared_draft(&fixture_text("shared_draft.json"))
        .unwrap()
        .expect("the ticket has a draft");
    assert_eq!(draft.id, 1);
    assert_eq!(draft.body(), "<p>Borrador de prueba</p>");
    assert_eq!(draft.author.unwrap().login, "admin@example.com");
    let none =
        deskhand_api::model::decode_shared_draft(r#"{"shared_draft_id":null,"assets":null}"#);
    assert!(none.unwrap().is_none());
}
