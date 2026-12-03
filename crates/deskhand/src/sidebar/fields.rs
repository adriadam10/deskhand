//! Turns the form into what the sidebar draws (one `SideField` per attribute the workflow shows) and the pickers'
//! dates back into Zammad's values.

use std::collections::HashMap;
use std::rc::Rc;

use deskhand_api::model::{Attribute, User, text};
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use serde_json::Value;
use slint::{ModelRc, SharedString, VecModel};

use super::form::Form;
use crate::columns::{Catalogs, local_time};
use crate::{MainWindow, SideField, Texts};
use slint::ComponentHandle;

/// Everything that names the values of relations: catalogs plus the users the ticket and its workflow bring.
pub struct Names<'a> {
    pub catalogs: &'a Catalogs,
    pub users: &'a HashMap<u64, User>,
}

pub fn build(ui: &MainWindow, form: &Form, names: &Names) -> Vec<SideField> {
    let missing = form.missing();
    form.fields
        .iter()
        .filter(|a| form.workflow.shows(&a.name))
        .filter_map(|a| {
            let kind = kind(a)?;
            let mut field = SideField {
                name: a.name.clone().into(),
                label: label(ui, a).into(),
                kind: kind.into(),
                mandatory: form.workflow.is_mandatory(&a.name),
                readonly: form.workflow.is_readonly(&a.name),
                missing: missing.contains(&a.name.as_str()),
                pending: a.name == "pending_time",
                index: -1,
                ..Default::default()
            };
            let value = form.value(&a.name);
            match kind {
                "select" | "multi" => fill_choices(ui, &mut field, a, form, value, names),
                "date" | "datetime" => fill_date(&mut field, kind, value),
                _ => field.text = text(value).into(),
            }
            Some(field)
        })
        .collect()
}

/// The widget for an attribute, or `None` for those the sidebar does not edit (autocompletions of users and
/// organizations, which need a search).
fn kind(a: &Attribute) -> Option<&'static str> {
    if a.relation.as_deref() == Some("User") && a.name != "owner_id" {
        return None;
    }
    Some(match a.tag.as_str() {
        "select" | "tree_select" | "boolean" if a.multiple => "multi",
        "select" | "tree_select" | "boolean" => "select",
        "multiselect" | "multi_tree_select" => "multi",
        "input" => "text",
        "textarea" | "richtext" => "textarea",
        "integer" => "number",
        "date" => "date",
        "datetime" => "datetime",
        _ => return None,
    })
}

/// Zammad's own fields come with English labels (and not always with `translate`: the owner does not), so the ones
/// the interface knows use its own translations; custom fields keep the administrator's label.
pub fn label(ui: &MainWindow, a: &Attribute) -> String {
    let column = a.name.strip_suffix("_id").unwrap_or(&a.name);
    let translated = ui.global::<Texts>().invoke_column(column.into());
    if translated != column {
        return translated.into();
    }
    a.display.clone()
}

fn fill_choices(
    ui: &MainWindow,
    field: &mut SideField,
    a: &Attribute,
    form: &Form,
    value: &Value,
    names: &Names,
) {
    let allowed = form.workflow.allowed(&a.name);
    let mut choices: Vec<(String, String)> = match a.name.as_str() {
        "state_id" | "priority_id" | "group_id" | "owner_id" => {
            let ids = allowed
                .clone()
                .unwrap_or_else(|| catalog_ids(&a.name, names));
            ids.into_iter()
                .map(|id| {
                    let name = relation_name(ui, &a.name, &id, names);
                    (id, name)
                })
                .collect()
        }
        _ => a
            .choices()
            .into_iter()
            .filter(|c| allowed.as_ref().is_none_or(|v| v.contains(&c.value)))
            .map(|c| {
                (
                    c.value,
                    format!("{}{}", "    ".repeat(c.depth as usize), c.label),
                )
            })
            .collect(),
    };
    if a.tag == "boolean" && choices.is_empty() {
        let texts = ui.global::<Texts>();
        choices = vec![
            ("true".into(), texts.invoke_yes().into()),
            ("false".into(), texts.invoke_no().into()),
        ];
    }
    let multi = field.kind == "multi";
    // Single selects get an empty choice when Zammad has one ("" among the allowed values, or a field that may be
    // empty); multiselects are emptied by unticking.
    choices.retain(|(v, _)| !v.is_empty());
    if !multi
        && (allowed
            .as_ref()
            .is_some_and(|v| v.iter().any(String::is_empty))
            || a.nulloption)
    {
        choices.insert(0, (String::new(), "—".into()));
    }
    let current: Vec<String> = match value {
        Value::Array(items) => items.iter().map(text).collect(),
        other => vec![text(other)],
    };
    // A value the list no longer has (an inactive state, a removed option) still shows.
    for v in current.iter().filter(|v| !v.is_empty()) {
        if !choices.iter().any(|(c, _)| c == v) {
            let name = relation_name(ui, &a.name, v, names);
            choices.push((v.clone(), name));
        }
    }
    field.index = choices
        .iter()
        .position(|(v, _)| current.first() == Some(v))
        .map_or(-1, |i| i as i32);
    field.checked = model(choices.iter().map(|(v, _)| current.contains(v)).collect());
    field.values = model(choices.iter().map(|(v, _)| v.into()).collect());
    field.labels = model(choices.into_iter().map(|(_, l)| l.into()).collect());
}

fn catalog_ids(name: &str, names: &Names) -> Vec<String> {
    let c = names.catalogs;
    let mut ids: Vec<u64> = match name {
        "state_id" => c
            .states
            .values()
            .filter(|s| s.active)
            .map(|s| s.id)
            .collect(),
        "priority_id" => c
            .priorities
            .values()
            .filter(|p| p.active)
            .map(|p| p.id)
            .collect(),
        "group_id" => c
            .groups
            .values()
            .filter(|g| g.active)
            .map(|g| g.id)
            .collect(),
        _ => Vec::new(),
    };
    ids.sort_unstable();
    ids.into_iter().map(|id| id.to_string()).collect()
}

/// The name of a relation's value: states and priorities translated as in the list, users by their full name.
fn relation_name(ui: &MainWindow, field: &str, id: &str, names: &Names) -> String {
    let Ok(n) = id.parse::<u64>() else {
        return id.to_owned();
    };
    let c = names.catalogs;
    let texts = ui.global::<Texts>();
    match field {
        "state_id" => c.states.get(&n).map(|s| {
            texts
                .invoke_cell("state".into(), s.name.clone().into())
                .into()
        }),
        "priority_id" => c.priorities.get(&n).map(|p| {
            texts
                .invoke_cell("priority".into(), p.name.clone().into())
                .into()
        }),
        "group_id" => c.groups.get(&n).map(|g| g.name.clone()),
        "owner_id" => names.users.get(&n).map(User::display_name),
        _ => None,
    }
    .unwrap_or_else(|| id.to_owned())
}

fn fill_date(field: &mut SideField, kind: &str, value: &Value) {
    let raw = text(value);
    field.text = raw.clone().into();
    let now = jiff::Timestamp::now().to_zoned_datetime(TimeZone::system());
    let (date, time) = if kind == "date" {
        let date = raw.parse::<Date>().ok();
        field.shown = date
            .map(|d| d.strftime("%d/%m/%Y").to_string())
            .unwrap_or_default()
            .into();
        (date.unwrap_or(now.date()), now.time())
    } else {
        field.shown = if raw.is_empty() {
            String::new()
        } else {
            local_time(&raw)
        }
        .into();
        let local = raw
            .parse::<jiff::Timestamp>()
            .map(|t| t.to_zoned_datetime(TimeZone::system()))
            .unwrap_or(now);
        (local.date(), local.time())
    };
    field.date = crate::Date {
        year: date.year().into(),
        month: date.month().into(),
        day: date.day().into(),
    };
    field.time = crate::Time {
        hour: time.hour().into(),
        minute: time.minute().into(),
        second: 0,
    };
}

/// A picked date (and time, for datetime fields) as Zammad's value: `2026-12-24` or UTC `2026-12-24T08:00:00Z`.
pub fn picked(kind: &str, date: &crate::Date, time: &crate::Time) -> Option<String> {
    let day = Date::new(
        i16::try_from(date.year).ok()?,
        i8::try_from(date.month).ok()?,
        i8::try_from(date.day).ok()?,
    )
    .ok()?;
    if kind == "date" {
        return Some(day.to_string());
    }
    let at = day.at(
        i8::try_from(time.hour).ok()?,
        i8::try_from(time.minute).ok()?,
        0,
        0,
    );
    utc(at)
}

/// A pending date shortcut, from now in the desktop's time zone: "tomorrow" and "monday" (the next one) at 9:00,
/// "week" the same time seven days on.
pub fn shortcut(which: &str, now: &jiff::ZonedDateTime) -> Option<String> {
    let today = now.date();
    let mut day = today.tomorrow().ok()?;
    match which {
        "tomorrow" => {}
        "monday" => {
            while day.weekday() != Weekday::Monday {
                day = day.tomorrow().ok()?;
            }
        }
        "week" => {
            day = today;
            for _ in 0..7 {
                day = day.tomorrow().ok()?;
            }
            return utc(day.at(now.hour(), now.minute(), 0, 0));
        }
        _ => return None,
    }
    utc(day.at(9, 0, 0, 0))
}

fn utc(local: jiff::civil::DateTime) -> Option<String> {
    let zoned = local.to_zoned_datetime(TimeZone::system()).ok()?;
    Some(zoned.timestamp().to_string())
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

pub fn strings(items: Vec<String>) -> ModelRc<SharedString> {
    model(items.into_iter().map(Into::into).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_land_on_the_right_day() {
        // Wednesday 03/12/2026 14:20 in UTC (the test fixes the zone so it does not depend on the desktop's).
        let now = "2026-12-03T14:20:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .to_zoned_datetime(TimeZone::system());
        let tomorrow = shortcut("tomorrow", &now).unwrap();
        let monday = shortcut("monday", &now).unwrap();
        let week = shortcut("week", &now).unwrap();
        let local = |s: &str| {
            s.parse::<jiff::Timestamp>()
                .unwrap()
                .to_zoned_datetime(TimeZone::system())
        };
        assert_eq!(local(&tomorrow).date(), now.date().tomorrow().unwrap());
        assert_eq!(local(&tomorrow).hour(), 9);
        assert_eq!(local(&monday).weekday(), Weekday::Monday);
        assert!(local(&monday).date() > now.date());
        assert_eq!(local(&week).hour(), now.hour());
        assert!(shortcut("never", &now).is_none());
    }

    #[test]
    fn picked_dates_become_zammad_values() {
        let date = crate::Date {
            year: 2026,
            month: 12,
            day: 24,
        };
        let time = crate::Time {
            hour: 9,
            minute: 30,
            second: 0,
        };
        assert_eq!(picked("date", &date, &time).unwrap(), "2026-12-24");
        let at = picked("datetime", &date, &time).unwrap();
        assert!(at.ends_with('Z'));
        let local = at
            .parse::<jiff::Timestamp>()
            .unwrap()
            .to_zoned_datetime(TimeZone::system());
        assert_eq!((local.hour(), local.minute()), (9, 30));
    }
}
