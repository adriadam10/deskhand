//! deskhand: a fast, native desktop client for Zammad.
//!
//! Slint runs the UI on the main thread; network and keyring calls run on a Tokio runtime and hand their results
//! back with `upgrade_in_event_loop`.

mod account;
mod columns;
mod config;
#[cfg(test)]
mod interface_tests;
mod reply;
mod sidebar;
mod ticket_view;
mod views;

use std::sync::{Arc, Mutex};

use deskhand_api::{Client, model::User};
use slint::ComponentHandle;

use config::{AccountConfig, Config};

slint::include_modules!();

struct App {
    runtime: tokio::runtime::Runtime,
    config: Mutex<Config>,
    client: Mutex<Option<Client>>,
    /// The connected agent (whose follows the sidebar shows).
    me: Mutex<Option<User>>,
    catalogs: Mutex<columns::Catalogs>,
}

impl App {
    fn save_config(&self) {
        if let Err(e) = self.config.lock().unwrap().save() {
            eprintln!("deskhand: could not save the config: {e}");
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::load()?;
    let ui = MainWindow::new()?;
    // Wayland finds the window's icon and name through this id: resources/deskhand.desktop.
    slint::set_xdg_app_id("deskhand")?;
    ui.window().set_size(slint::LogicalSize::new(
        config.window.width,
        config.window.height,
    ));
    ui.set_views_width(config.window.views_width);
    ui.set_list_width(config.window.list_width);
    ui.set_sidebar_width(config.window.sidebar_width);
    ui.set_sidebar_open(config.window.sidebar_open);
    ui.global::<Reply>()
        .set_editor_height(config.window.reply_height.max(180.0));

    let saved = config.account().cloned();
    let app = Arc::new(App {
        runtime: tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?,
        config: Mutex::new(config),
        client: Mutex::new(None),
        me: Mutex::new(None),
        catalogs: Mutex::default(),
    });
    wire_callbacks(&ui, &app);

    if let Some(saved) = saved {
        ui.set_login_url(saved.url.clone().into());
        match account::load_token(&saved.url) {
            Ok(Some(token)) => connect(&ui, &app, saved.url, token, false),
            Ok(None) => {}
            Err(e) => ui.set_login_error(problem_text(&ui, &e)),
        }
    }

    ui.run()?;

    save_window_state(&ui, &app);
    Ok(())
}

fn save_window_state(ui: &MainWindow, app: &App) {
    // A draft typed in the last second is written before the app goes.
    reply::flush(ui);
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    {
        let mut config = app.config.lock().unwrap();
        config.window.width = size.width;
        config.window.height = size.height;
        config.window.views_width = ui.get_views_width();
        config.window.list_width = ui.get_list_width();
        config.window.sidebar_width = ui.get_sidebar_width();
        config.window.sidebar_open = ui.get_sidebar_open();
    }
    app.save_config();
}

fn wire_callbacks(ui: &MainWindow, app: &Arc<App>) {
    let (weak, app_c) = (ui.as_weak(), app.clone());
    ui.on_connect(move |url, token| {
        if let Some(ui) = weak.upgrade() {
            connect(&ui, &app_c, url.into(), token.into(), true);
        }
    });

    ui.on_open_token_page(|url| {
        // The desktop's default browser; failing to open it is not worth more than a log line.
        if let Err(e) = std::process::Command::new("xdg-open")
            .arg(account::token_page(&url))
            .spawn()
        {
            eprintln!("deskhand: could not open the browser: {e}");
        }
    });

    let (weak, app_c) = (ui.as_weak(), app.clone());
    ui.on_disconnect(move || {
        let url = app_c
            .config
            .lock()
            .unwrap()
            .account()
            .map(|a| a.url.clone());
        app_c.client.lock().unwrap().take();
        app_c.config.lock().unwrap().accounts.clear();
        app_c.save_config();
        if let Some(ui) = weak.upgrade() {
            views::stop(&ui);
            ticket_view::clear(&ui);
            sidebar::clear(&ui);
            ui.set_connected(false);
            ui.set_login_token("".into());
            ui.set_login_error("".into());
        }
        if let Some(url) = url {
            let weak = weak.clone();
            app_c.runtime.spawn_blocking(move || {
                if let Err(e) = account::delete_token(&url) {
                    let _ = weak
                        .upgrade_in_event_loop(move |ui| ui.set_login_error(problem_text(&ui, &e)));
                }
            });
        }
    });

    ui.on_quit(|| {
        let _ = slint::quit_event_loop();
    });

    let (weak, app_c) = (ui.as_weak(), app.clone());
    ui.on_panes_resized(move || {
        if let Some(ui) = weak.upgrade() {
            save_window_state(&ui, &app_c);
        }
    });

    let (weak, app_c) = (ui.as_weak(), app.clone());
    ui.on_view_selected(move |link| {
        if let Some(ui) = weak.upgrade() {
            ui.set_current_ticket(-1);
            ticket_view::clear(&ui);
            sidebar::clear(&ui);
            views::open(&ui, &app_c, link.into(), true);
        }
    });

    let (weak, app_c) = (ui.as_weak(), app.clone());
    ui.on_ticket_selected(move |id| {
        if let Some(ui) = weak.upgrade()
            && ticket_view::current() != Some(id as u64)
        {
            ticket_view::open(&ui, &app_c, id as u64);
            sidebar::open(&ui, &app_c, id as u64);
        }
    });
    wire_sidebar(ui, app);
    reply::wire(ui, app);
    let weak = ui.as_weak();
    ui.on_thread_view_changed(move || {
        if let Some(ui) = weak.upgrade() {
            ticket_view::paint_visible(&ui);
        }
    });
    let weak = ui.as_weak();
    ui.on_thread_height_changed(move |_old| {
        if let Some(ui) = weak.upgrade() {
            ticket_view::height_changed(&ui);
        }
    });
    ui.on_thread_pointer(|row, kind, x, y| ticket_view::pointer(row as usize, &kind, x, y));
    let weak = ui.as_weak();
    ui.on_thread_hscroll(move |row, offset| {
        if let Some(ui) = weak.upgrade() {
            ticket_view::hscroll(&ui, row as usize, offset);
        }
    });
    ui.on_thread_select_all(ticket_view::select_all);
    let weak = ui.as_weak();
    ui.on_thread_copy(move || {
        if let (Some(ui), Some(text)) = (weak.upgrade(), ticket_view::selected_text()) {
            ui.invoke_copy_to_clipboard(text.into());
        }
    });
    let weak = ui.as_weak();
    ui.on_thread_width_changed(move || {
        if let Some(ui) = weak.upgrade() {
            ticket_view::width_changed(&ui);
        }
    });
}

/// Checks URL and token in the background. `remember` saves the token and the account once Zammad accepts them
/// (not needed when they were just read from the keyring).
fn connect(ui: &MainWindow, app: &Arc<App>, url: String, token: String, remember: bool) {
    let url = account::normalize_url(&url);
    ui.set_login_busy(true);
    ui.set_login_error("".into());
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let mut result = account::connect(&url, &token).await;
        if remember && let Ok(_) = &result {
            let (u, t) = (url.clone(), token.clone());
            let saved = tokio::task::spawn_blocking(move || account::save_token(&u, &t)).await;
            if let Err(e) = saved.unwrap_or_else(|e| Err(account::Problem::Other(e.to_string()))) {
                result = Err(e);
            }
        }
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.set_login_busy(false);
            match result {
                Ok((client, me)) => {
                    show_connected(&ui, &url, &me);
                    *app_c.client.lock().unwrap() = Some(client);
                    *app_c.me.lock().unwrap() = Some(me.clone());
                    views::start(&ui, &app_c);
                    if remember {
                        let mut config = app_c.config.lock().unwrap();
                        config.accounts = vec![AccountConfig {
                            url,
                            login: me.login.clone(),
                        }];
                        drop(config);
                        app_c.save_config();
                    }
                }
                Err(e) => ui.set_login_error(problem_text(&ui, &e)),
            }
        });
    });
}

fn wire_sidebar(ui: &MainWindow, app: &Arc<App>) {
    macro_rules! on {
        ($setter:ident, |$ui:ident, $app:ident $(, $arg:ident)*| $body:expr) => {{
            let (weak, app_c) = (ui.as_weak(), app.clone());
            ui.$setter(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    let $app = &app_c;
                    $body
                }
            });
        }};
    }
    on!(on_side_field_changed, |ui, app, name, value| {
        sidebar::field_changed(&ui, app, &name, &value)
    });
    on!(on_side_field_toggled, |ui, app, name, value, on| {
        sidebar::field_toggled(&ui, app, &name, &value, on)
    });
    on!(on_side_date_picked, |ui, app, name, date, time| {
        sidebar::date_picked(&ui, app, &name, &date, &time)
    });
    on!(on_side_shortcut, |ui, app, name, which| {
        sidebar::shortcut(&ui, app, &name, &which)
    });
    on!(on_side_follow_toggled, |ui, app| sidebar::follow_toggled(
        &ui, app
    ));
    on!(on_side_tag_typed, |ui, app, text| sidebar::tag_typed(
        &ui, app, &text
    ));
    on!(on_side_tag_added, |ui, app, tag| sidebar::tag_added(
        &ui, app, &tag
    ));
    on!(on_side_tag_removed, |ui, app, tag| sidebar::tag_removed(
        &ui, app, &tag
    ));
    on!(on_title_edited, |ui, app, title| sidebar::title_edited(
        &ui, app, &title
    ));
}

/// An account problem in the interface's language.
fn problem_text(ui: &MainWindow, problem: &account::Problem) -> slint::SharedString {
    ui.global::<Texts>()
        .invoke_account_problem(problem.kind().into(), problem.detail().into())
}

fn show_connected(ui: &MainWindow, url: &str, me: &User) {
    ui.set_agent_name(me.display_name().into());
    ui.set_agent_initials(initials(me).into());
    ui.set_account_url(url.into());
    ui.set_login_token("".into());
    ui.set_connected(true);
}

fn initials(user: &User) -> String {
    let first = |s: &str| {
        s.trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
    };
    let both = first(&user.firstname) + &first(&user.lastname);
    if both.is_empty() {
        first(&user.display_name())
    } else {
        both
    }
}
