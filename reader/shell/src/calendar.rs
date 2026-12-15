//! Month buttons never navigate or fetch note bodies. Dated links still resolve
//! to the right server-rendered page when scripts are unavailable.
#[path = "../../../src/notes.rs"]
mod notes;

use super::{Document, Element, HtmlElement, JsCast, JsValue, Result, required};
use chrono::{Datelike, NaiveDate};
use notes::{
    CalendarIndex, calendar_url, day_label, day_link, days_in, month_label, month_start,
    offset_month,
};

const ID: &str = "shorts-calendar-drawer";

pub(super) fn close(document: &Document) {
    if let Some(panel) = document.get_element_by_id(ID)
        && panel.matches(":popover-open").unwrap_or(false)
    {
        let _ = panel.unchecked_ref::<HtmlElement>().hide_popover();
    }
}

fn date(panel: &Element, name: &str) -> Result<NaiveDate> {
    required(panel.get_attribute(name))?
        .parse()
        .map_err(|_| JsValue::UNDEFINED)
}

pub(super) fn step(link: &Element) -> Result<()> {
    let panel = required(link.closest(".calendar-panel")?)?;
    let delta = required(link.get_attribute("data-month-step"))?
        .parse()
        .map_err(|_| JsValue::UNDEFINED)?;
    let month = required(offset_month(date(&panel, "data-calendar-month")?, delta))?;
    show(&panel, month)
}

pub(super) fn reveal(document: &Document, day: &str) {
    if let Some(panel) = document.get_element_by_id(ID)
        && let Ok(day) = day.parse()
    {
        let _ = show(&panel, month_start(day));
    }
}

fn show(panel: &Element, month: NaiveDate) -> Result<()> {
    let today = date(panel, "data-calendar-today")?;
    let range = date(panel, "data-calendar-first")?..=month_start(today);
    if !range.contains(&month) || date(panel, "data-calendar-month")? == month {
        return Ok(());
    }
    let query = required(panel.get_attribute("data-calendar-query"))?;
    let base = required(panel.get_attribute("data-calendar-base"))?;
    let raw = required(panel.get_attribute("data-calendar-index"))?;
    let month_key = format!("{:04}-{:02}-", month.year(), month.month());
    let dates: CalendarIndex = raw
        .split_ascii_whitespace()
        .filter(|entry| entry.starts_with(&month_key))
        .filter_map(|entry| {
            let (day, values) = entry.split_once(':')?;
            let (count, page) = values.split_once(':')?;
            Some((day.parse().ok()?, (count.parse().ok()?, page.parse().ok()?)))
        })
        .collect();

    let doc = required(panel.owner_document())?;
    let find = |selector: &str| required(panel.query_selector(selector)?);
    let prior = find(".calendar-days")?;
    let grid = prior.clone_node_with_deep(false)?;
    for _ in 0..month.weekday().num_days_from_monday() {
        let spacer = doc.create_element("span")?;
        spacer.set_attribute("aria-hidden", "true")?;
        grid.append_child(&spacer)?;
    }
    for day in days_in(month) {
        let cell = if let Some(&(count, page)) = dates.get(&day).filter(|_| day <= today) {
            let cell = doc.create_element("a")?;
            cell.set_class_name("tap-link calendar-day");
            cell.set_attribute("href", &day_link(&base, day, page))?;
            cell.set_attribute("aria-label", &day_label(day, count))?;
            cell.set_attribute("data-level", &count.min(4).to_string())?;
            cell
        } else {
            let cell = doc.create_element("span")?;
            cell.set_class_name("calendar-day");
            cell
        };
        cell.set_text_content(Some(&day.day().to_string()));
        cell.set_attribute("data-calendar-date", &day.to_string())?;
        if day == today {
            cell.set_attribute("aria-current", "date")?;
        }
        grid.append_child(&cell)?;
    }
    for delta in [-1, 1] {
        let control = find(&format!("[data-month-step='{delta}']"))?;
        if let Some(to) = offset_month(month, delta).filter(|m| range.contains(m)) {
            control.set_attribute("href", &(calendar_url(to, false) + &query))?;
            control.set_attribute("aria-disabled", "false")?;
        } else {
            control.remove_attribute("href")?;
            control.set_attribute("aria-disabled", "true")?;
        }
    }
    panel.set_attribute("data-calendar-month", &month.to_string())?;
    find(".calendar-month")?.set_text_content(Some(&month_label(month)));
    prior.replace_with_with_node_1(&grid)
}
