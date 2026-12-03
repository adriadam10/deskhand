//! Interface tests with Slint's headless testing backend: clicks and drags on the real window component, with the
//! callbacks recorded instead of wired to Zammad. Each test runs on its own thread with its own backend.

use std::cell::RefCell;
use std::rc::Rc;

use i_slint_backend_testing::ElementHandle;
use slint::platform::PointerEventButton;
use slint::{ComponentHandle, LogicalPosition, LogicalSize, ModelRc, SharedString, VecModel};

use crate::{MainWindow, OverviewItem, SideField, TicketRow};

fn window() -> MainWindow {
    i_slint_backend_testing::init_no_event_loop();
    let ui = MainWindow::new().unwrap();
    // English, whatever the desktop's language: the tests find elements by their text.
    slint::select_bundled_translation("en").unwrap();
    ui.window().set_size(LogicalSize::new(1280.0, 800.0));
    ui.show().unwrap();
    ui
}

/// The element whose accessible label (a text's own text) is `label`.
fn labelled(ui: &MainWindow, label: &str) -> ElementHandle {
    ElementHandle::find_by_accessible_label(ui, label)
        .next()
        .unwrap_or_else(|| panic!("no element labelled {label:?}"))
}

fn connected(ui: &MainWindow) {
    ui.set_connected(true);
    ui.set_overviews(ModelRc::from(Rc::new(VecModel::from(vec![
        OverviewItem {
            link: "my_assigned".into(),
            name: "My assigned tickets".into(),
            count: 3,
        },
        OverviewItem {
            link: "all_open".into(),
            name: "Open tickets".into(),
            count: 7,
        },
    ]))));
    ui.set_list_headers(ModelRc::from(Rc::new(VecModel::from(vec![
        SharedString::from("Title"),
    ]))));
    ui.set_list_weights(ModelRc::from(Rc::new(VecModel::from(vec![1.0f32]))));
    ui.set_list_min_widths(ModelRc::from(Rc::new(VecModel::from(vec![40.0f32]))));
    ui.set_list_rows(ModelRc::from(Rc::new(VecModel::from(vec![
        TicketRow {
            id: 11,
            cells: ModelRc::from(Rc::new(VecModel::from(vec![SharedString::from(
                "Printer down",
            )]))),
        },
        TicketRow {
            id: 12,
            cells: ModelRc::from(Rc::new(VecModel::from(vec![SharedString::from(
                "VPN drops",
            )]))),
        },
    ]))));
}

#[test]
fn connect_sends_url_and_token() {
    let ui = window();
    let sent = Rc::new(RefCell::new(None));
    let s = sent.clone();
    ui.on_connect(move |url, token| *s.borrow_mut() = Some((url.to_string(), token.to_string())));

    // Disabled until both fields have text.
    labelled(&ui, "Connect").mock_single_click(PointerEventButton::Left);
    assert_eq!(*sent.borrow(), None);

    ui.set_login_url("http://127.0.0.1:18080".into());
    ui.set_login_token("secret".into());
    labelled(&ui, "Connect").mock_single_click(PointerEventButton::Left);
    assert_eq!(
        *sent.borrow(),
        Some(("http://127.0.0.1:18080".to_owned(), "secret".to_owned()))
    );
}

#[test]
fn clicking_a_view_and_a_ticket_selects_them() {
    let ui = window();
    connected(&ui);
    let views = Rc::new(RefCell::new(Vec::new()));
    let v = views.clone();
    ui.on_view_selected(move |link| v.borrow_mut().push(link.to_string()));
    let tickets = Rc::new(RefCell::new(Vec::new()));
    let t = tickets.clone();
    ui.on_ticket_selected(move |id| t.borrow_mut().push(id));

    labelled(&ui, "Open tickets").mock_single_click(PointerEventButton::Left);
    assert_eq!(*views.borrow(), ["all_open"]);

    labelled(&ui, "VPN drops").mock_single_click(PointerEventButton::Left);
    assert_eq!(*tickets.borrow(), [12]);
    assert_eq!(ui.get_current_ticket(), 12);
}

#[test]
fn dragging_a_splitter_resizes_the_pane_within_its_limits() {
    let ui = window();
    connected(&ui);
    let resized = Rc::new(RefCell::new(0));
    let r = resized.clone();
    ui.on_panes_resized(move || *r.borrow_mut() += 1);
    let splitter = ElementHandle::find_by_element_type_name(&ui, "Splitter")
        .next()
        .expect("the views splitter");
    let start = ui.get_views_width();
    let centre = splitter.absolute_position().x + splitter.size().width / 2.0;
    let y = splitter.absolute_position().y + 300.0;

    splitter.mock_drag(
        LogicalPosition::new(centre + 60.0, y),
        PointerEventButton::Left,
    );
    assert!(
        (ui.get_views_width() - (start + 60.0)).abs() < 1.0,
        "{}",
        ui.get_views_width()
    );
    assert_eq!(*resized.borrow(), 1);

    // The views pane stops at 140 px.
    let splitter = ElementHandle::find_by_element_type_name(&ui, "Splitter")
        .next()
        .unwrap();
    splitter.mock_drag(LogicalPosition::new(10.0, y), PointerEventButton::Left);
    assert_eq!(ui.get_views_width(), 140.0);
}

/// A ticket open with its sidebar: a pending state waiting for its date, and two tags.
fn with_sidebar(ui: &MainWindow) {
    connected(ui);
    ui.set_current_ticket(12);
    ui.set_thread_heading("#20012".into());
    ui.set_thread_title("VPN drops".into());
    let strings = |items: &[&str]| {
        ModelRc::from(Rc::new(VecModel::from(
            items
                .iter()
                .map(|s| SharedString::from(*s))
                .collect::<Vec<_>>(),
        )))
    };
    let state = SideField {
        name: "state_id".into(),
        label: "State".into(),
        kind: "select".into(),
        labels: strings(&["open", "pending reminder"]),
        values: strings(&["2", "3"]),
        index: 1,
        ..Default::default()
    };
    let pending = SideField {
        name: "pending_time".into(),
        label: "Pending till".into(),
        kind: "datetime".into(),
        mandatory: true,
        missing: true,
        pending: true,
        ..Default::default()
    };
    ui.set_side_fields(ModelRc::from(Rc::new(VecModel::from(vec![state, pending]))));
    ui.set_side_tags(strings(&["vpn", "urgent"]));
    ui.set_side_customer_name("Nicole Braun".into());
    ui.set_side_ready(true);
}

#[test]
fn sidebar_buttons_reach_rust() {
    let ui = window();
    with_sidebar(&ui);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let c = calls.clone();
    ui.on_side_shortcut(move |name, which| c.borrow_mut().push(format!("{name} {which}")));
    let c = calls.clone();
    ui.on_side_follow_toggled(move || c.borrow_mut().push("follow".into()));
    let c = calls.clone();
    ui.on_side_tag_removed(move |tag| c.borrow_mut().push(format!("untag {tag}")));

    labelled(&ui, "Tomorrow 9:00").mock_single_click(PointerEventButton::Left);
    labelled(&ui, "Follow").mock_single_click(PointerEventButton::Left);
    // Everything stays inside the window (a row wider than the sidebar used to push the tags out of it).
    for e in ElementHandle::find_by_accessible_label(&ui, "✕") {
        assert!(e.absolute_position().x + e.size().width <= 1280.0);
    }
    // The first ✕ is the first tag's.
    labelled(&ui, "✕").mock_single_click(PointerEventButton::Left);
    assert_eq!(
        *calls.borrow(),
        ["pending_time tomorrow", "follow", "untag vpn"]
    );
    // The customer card and the field labels show; the mandatory one is marked.
    labelled(&ui, "Nicole Braun");
    labelled(&ui, "Pending till *");
}

#[test]
fn sidebar_folds_and_its_splitter_grows_it_leftwards() {
    let ui = window();
    with_sidebar(&ui);
    let splitters =
        || ElementHandle::find_by_element_type_name(&ui, "Splitter").collect::<Vec<_>>();
    assert_eq!(splitters().len(), 3);
    let side = splitters().pop().unwrap();
    let start = ui.get_sidebar_width();
    let centre = side.absolute_position().x + side.size().width / 2.0;
    let y = side.absolute_position().y + 300.0;
    side.mock_drag(
        LogicalPosition::new(centre - 50.0, y),
        PointerEventButton::Left,
    );
    assert!(
        (ui.get_sidebar_width() - (start + 50.0)).abs() < 1.0,
        "{}",
        ui.get_sidebar_width()
    );

    labelled(&ui, "⟩").mock_single_click(PointerEventButton::Left);
    assert!(!ui.get_sidebar_open());
    assert_eq!(splitters().len(), 2);
}

fn press(ui: &MainWindow, text: &str) {
    use slint::platform::WindowEvent;
    let text = SharedString::from(text);
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
}

#[test]
fn reply_buttons_send_menu_and_keys_reach_rust() {
    use crate::Reply;
    let ui = window();
    with_sidebar(&ui);
    let reply = ui.global::<Reply>();
    reply.set_available(true);
    reply.set_can_email(true);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let c = calls.clone();
    reply.on_start(move |kind, all| c.borrow_mut().push(format!("start {kind} {all}")));
    let c = calls.clone();
    reply.on_send(move |how| c.borrow_mut().push(format!("send {how}")));
    let c = calls.clone();
    reply.on_suggestion_chosen(move |i| c.borrow_mut().push(format!("module {i}")));
    let c = calls.clone();
    reply.on_fold(move || c.borrow_mut().push("fold".into()));

    // Folded: Reply all only when there is more than one address to answer.
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Reply all")
            .next()
            .is_none()
    );
    labelled(&ui, "Note").mock_single_click(PointerEventButton::Left);
    reply.set_kind(1);
    reply.set_open(true);

    // Open: everything inside the window, Send and the state menu.
    let send = labelled(&ui, "Send");
    assert!(send.absolute_position().x + send.size().width <= 1280.0);
    send.mock_single_click(PointerEventButton::Left);
    labelled(&ui, "Send and change state").mock_single_click(PointerEventButton::Left);
    labelled(&ui, "Send and close").mock_single_click(PointerEventButton::Left);

    // `::` suggestions: arrows move, Enter picks; Esc folds.
    let input =
        ElementHandle::find_by_accessible_label(&ui, "Write in Markdown; :: inserts a text module")
            .find(|e| e.accessible_value().is_some())
            .expect("the markdown input");
    input.mock_single_click(PointerEventButton::Left);
    reply.set_suggestions(ModelRc::from(Rc::new(VecModel::from(vec![
        SharedString::from("Greeting · hi"),
        SharedString::from("Thanks"),
    ]))));
    press(&ui, "\u{F701}"); // down arrow
    press(&ui, "\n");
    reply.set_suggestions(ModelRc::default());
    press(&ui, "\u{1b}");
    assert_eq!(
        *calls.borrow(),
        [
            "start 1 false",
            "send send",
            "send close",
            "module 1",
            "fold"
        ]
    );
}

#[test]
fn opening_the_editor_on_a_quote_types_after_it() {
    use crate::Reply;
    let ui = window();
    with_sidebar(&ui);
    let reply = ui.global::<Reply>();
    reply.set_available(true);
    // As `editor::start` does with a selection: the text first, then the editor opens.
    reply.set_text("> quoted\n\n".into());
    reply.set_open(true);
    press(&ui, "x");
    assert_eq!(reply.get_text(), "> quoted\n\nx");
}
