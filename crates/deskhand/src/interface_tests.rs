//! Interface tests with Slint's headless testing backend: clicks and drags on the real window component, with the
//! callbacks recorded instead of wired to Zammad. Each test runs on its own thread with its own backend.

use std::cell::RefCell;
use std::rc::Rc;

use i_slint_backend_testing::ElementHandle;
use slint::platform::PointerEventButton;
use slint::{ComponentHandle, LogicalPosition, LogicalSize, ModelRc, SharedString, VecModel};

use crate::{MainWindow, OverviewItem, TicketRow};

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
