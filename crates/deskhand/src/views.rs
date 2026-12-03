//! The views pane and the ticket list: loading overviews, opening one, and the 30 s refresh of counters and the open
//! view (about 71 ms of server CPU per agent and poll, measured on Zammad 7.3).

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use deskhand_api::model::OverviewPage;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::columns::{self, Catalogs};
use crate::{App, MainWindow, OverviewItem, Texts, TicketRow};

const REFRESH: Duration = Duration::from_secs(30);

thread_local! {
    /// Slint timers are not `Send`, so this one lives on the UI thread rather than in `App`.
    static REFRESH_TIMER: slint::Timer = slint::Timer::default();
}

/// After connecting: catalogs, the overviews, and the last open view (or the first one).
pub fn start(ui: &MainWindow, app: &Arc<App>) {
    let Some(client) = app.client.lock().unwrap().clone() else {
        return;
    };
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let (groups, priorities, states, instance) = tokio::join!(
            client.groups(),
            client.priorities(),
            client.states(),
            client.instance()
        );
        match (groups, priorities, states) {
            (Ok(groups), Ok(priorities), Ok(states)) => {
                *app_c.catalogs.lock().unwrap() = Catalogs {
                    groups: groups.into_iter().map(|g| (g.id, g)).collect(),
                    priorities: priorities.into_iter().map(|p| (p.id, p)).collect(),
                    states: states.into_iter().map(|s| (s.id, s)).collect(),
                    attributes: HashMap::new(),
                    instance: None,
                };
            }
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                eprintln!("deskhand: could not load groups, priorities and states: {e}")
            }
        }
        // Without it, custom columns show their internal name and value and replies go without signature or text
        // modules: worth a log line, not an error.
        match instance {
            Ok(instance) => {
                let mut catalogs = app_c.catalogs.lock().unwrap();
                catalogs.attributes = instance
                    .attributes
                    .iter()
                    .map(|a| (a.name.clone(), a.clone()))
                    .collect();
                catalogs.instance = Some(Arc::new(instance));
            }
            Err(e) => eprintln!("deskhand: could not load the instance settings: {e}"),
        }
        let _ = weak.upgrade_in_event_loop(move |ui| {
            crate::reply::instance_loaded(&ui, &app_c);
            refresh_overviews(&ui, &app_c, true)
        });
    });

    let (weak, app_c) = (ui.as_weak(), app.clone());
    REFRESH_TIMER.with(|timer| {
        timer.start(slint::TimerMode::Repeated, REFRESH, move || {
            if let Some(ui) = weak.upgrade() {
                refresh_overviews(&ui, &app_c, false);
                reload(&ui, &app_c);
                crate::sidebar::refresh(&ui, &app_c);
            }
        })
    });
}

pub fn stop(ui: &MainWindow) {
    REFRESH_TIMER.with(slint::Timer::stop);
    ui.set_overviews(ModelRc::default());
    ui.set_current_view(SharedString::new());
    ui.set_list_headers(ModelRc::default());
    ui.set_list_rows(ModelRc::default());
    ui.set_current_ticket(-1);
}

/// Reloads the overviews and their counters. `open_initial` then opens the saved view, or the first one.
fn refresh_overviews(ui: &MainWindow, app: &Arc<App>, open_initial: bool) {
    let Some(client) = app.client.lock().unwrap().clone() else {
        return;
    };
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = client.overviews().await;
        let _ = weak.upgrade_in_event_loop(move |ui| match result {
            Ok(overviews) => {
                let items: Vec<OverviewItem> = overviews
                    .iter()
                    .map(|o| OverviewItem {
                        link: o.link.clone().into(),
                        name: o.name.clone().into(),
                        count: o.count as i32,
                    })
                    .collect();
                ui.set_overviews(ModelRc::from(Rc::new(VecModel::from(items))));
                ui.set_list_error(SharedString::new());
                if open_initial {
                    let saved = app_c.config.lock().unwrap().window.last_view.clone();
                    let initial = saved
                        .filter(|v| overviews.iter().any(|o| &o.link == v))
                        .or_else(|| overviews.first().map(|o| o.link.clone()));
                    if let Some(view) = initial {
                        open(&ui, &app_c, view, true);
                    }
                }
            }
            Err(e) => ui.set_list_error(
                ui.global::<Texts>()
                    .invoke_views_failed(e.to_string().into()),
            ),
        });
    });
}

/// The open view again (after the refresh interval, or a change saved from the sidebar).
pub fn reload(ui: &MainWindow, app: &Arc<App>) {
    let view = ui.get_current_view().to_string();
    if !view.is_empty() {
        open(ui, app, view, false);
    }
}

/// Opens an overview in the list. `remember` saves it as the view to reopen next time.
pub fn open(ui: &MainWindow, app: &Arc<App>, view: String, remember: bool) {
    let Some(client) = app.client.lock().unwrap().clone() else {
        return;
    };
    ui.set_current_view(view.clone().into());
    if remember {
        app.config.lock().unwrap().window.last_view = Some(view.clone());
        app.save_config();
    }
    let (weak, app_c) = (ui.as_weak(), app.clone());
    app.runtime.spawn(async move {
        let result = client.overview(&view).await;
        let _ = weak.upgrade_in_event_loop(move |ui| {
            // A slower answer for a view the agent already left is dropped.
            if ui.get_current_view() != view.as_str() {
                return;
            }
            match result {
                Ok(page) => show_page(&ui, &page, &app_c.catalogs.lock().unwrap()),
                Err(e) => ui.set_list_error(
                    ui.global::<Texts>()
                        .invoke_view_failed(e.to_string().into()),
                ),
            }
        });
    });
}

fn show_page(ui: &MainWindow, page: &OverviewPage, catalogs: &Catalogs) {
    let headers: Vec<SharedString> = page
        .columns
        .iter()
        .map(|c| {
            let header = ui.global::<Texts>().invoke_column(c.as_str().into());
            // Custom fields: the label the administrator gave them instead of their internal name.
            match catalogs.attributes.get(c) {
                Some(a) if header == c.as_str() => a.display.clone().into(),
                _ => header,
            }
        })
        .collect();
    let weights: Vec<f32> = page.columns.iter().map(|c| columns::weight(c)).collect();
    let rows: Vec<TicketRow> = page
        .tickets
        .iter()
        .map(|t| TicketRow {
            id: t.id as i32,
            cells: ModelRc::from(Rc::new(VecModel::from(
                page.columns
                    .iter()
                    .map(|c| {
                        let value = columns::cell(c, t, page, catalogs);
                        ui.global::<Texts>()
                            .invoke_cell(c.as_str().into(), value.into())
                    })
                    .collect::<Vec<_>>(),
            ))),
        })
        .collect();
    ui.set_list_headers(ModelRc::from(Rc::new(VecModel::from(headers))));
    ui.set_list_weights(ModelRc::from(Rc::new(VecModel::from(weights))));
    let min_widths: Vec<f32> = page.columns.iter().map(|c| columns::min_width(c)).collect();
    ui.set_list_min_widths(ModelRc::from(Rc::new(VecModel::from(min_widths))));
    ui.set_list_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
    ui.set_list_error(SharedString::new());
}
