//! A localized date button using Rune's keyboard and calendar state.
use super::{
    calendar,
    parts::{Look, btn, face},
};
use crate::{
    App,
    i18n::{self, t},
    ui,
};
use chrono::{Datelike, NaiveDate};
use rune::{El, col, el, row, text};
use rune_kit::{
    DateFieldState, DateValue, Kit, Popover, Weekday,
    headless::{CalendarNavAction, DatePicker},
};

pub(super) fn value(day: NaiveDate) -> DateValue {
    DateValue::new(day.year(), day.month() as u8, day.day() as u8).expect("calendar date")
}

pub(super) fn from_timestamp(at: Option<i64>) -> DateFieldState {
    DateFieldState::new(
        at.and_then(ui::day_of)
            .and_then(|day| DateValue::new(day.year(), day.month() as u8, day.day() as u8)),
    )
}

pub(super) fn naive_date(date: DateValue) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(date.year(), date.month().into(), date.day().into())
}

pub(super) fn selected(field: &DateFieldState) -> Option<NaiveDate> {
    field.value().and_then(naive_date)
}

fn format_date(day: NaiveDate, indonesian: bool, compact: bool) -> String {
    if indonesian {
        let month = calendar::MONTHS_ID[day.month0() as usize];
        let month = if compact { &month[..3] } else { month };
        format!("{} {month} {}", day.day(), day.year())
    } else {
        day.format(if compact { "%b %-d, %Y" } else { "%B %-d, %Y" })
            .to_string()
    }
}

pub(super) fn display(day: NaiveDate) -> String {
    format_date(day, i18n::is_indonesian(), false)
}

pub(super) fn short_month(day: NaiveDate) -> String {
    if i18n::is_indonesian() {
        calendar::MONTHS_ID[day.month0() as usize][..3].to_owned()
    } else {
        day.format("%b").to_string()
    }
}

pub(super) fn short_day(day: NaiveDate) -> String {
    format!("{} {}", day.day(), short_month(day))
}

/// "26 Des", with its year when that is not the current one.
pub(super) fn near_day(day: NaiveDate) -> String {
    let short = short_day(day);
    if day.year() == chrono::Local::now().year() { short } else { format!("{short} {}", day.year()) }
}

/// "26 Des 2026 09:00", with the month in the language of the app.
pub(super) fn stamp(at: chrono::DateTime<chrono::Local>) -> String {
    format!("{} {}", short_day(at.date_naive()), at.format("%Y %H:%M"))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Style {
    Required,
    Optional,
    Compact,
    /// Only the date, as a value beside its name.
    Plain,
}

fn choose(state: &mut DateFieldState, date: Option<DateValue>) {
    state.set_value(date);
    state.close_picker();
}

pub(super) fn field(
    state: &DateFieldState,
    key: impl Into<String>,
    label: &str,
    style: Style,
    access: impl Fn(&mut App) -> &mut DateFieldState + Copy + 'static,
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let key = key.into();
    let today = value(ui::today());
    let compact = matches!(style, Style::Compact | Style::Plain);
    let caption = selected(state).map_or_else(
        || label.to_owned(),
        |day| format_date(day, i18n::is_indonesian(), compact),
    );
    let trigger = btn(
        (!compact).then_some(&ui::CALENDAR),
        &caption,
        if style == Style::Plain {
            Look::Ghost
        } else {
            Look::Outline
        },
        compact,
        k,
    )
    .key(key.clone())
    .label(if state.value().is_some() {
        format!("{label} · {caption}")
    } else {
        label.to_owned()
    })
    .on_press(move |s: &mut App| {
        access(s).open_picker(Some(today));
    });
    let trigger = if style == Style::Plain {
        trigger.px(8.0)
    } else {
        trigger.w_full()
    };
    let Some(picker) = state.picker() else {
        return trigger;
    };
    let kit = k.clone();
    let days = if i18n::is_indonesian() {
        calendar::DAYS_ID
    } else {
        calendar::DAYS_EN
    };
    let grid = DatePicker::new(picker)
        .key(format!("{key}-grid"))
        .label(t("Pick a date"))
        .today(today)
        .first_day_of_week(Weekday::Monday)
        .on_edit_opt(move |s: &mut App| access(s).picker_mut())
        .on_select(move |s: &mut App, day| choose(access(s), Some(day)))
        .on_escape(move |s: &mut App, _| access(s).close_picker())
        .root_container(col().w(264.).gap(4.))
        .header_container(row().w_full().center_y().gap(2.))
        .grid_container(col().gap(3.))
        .weekdays_row(row().gap(2.))
        .render_week_row(|_| row().gap(2.))
        .render_empty_cell(|| el().size(36., 30.))
        .render_nav({
            let c = k.c.clone();
            move |nav| {
                let mark = match nav.action {
                    CalendarNavAction::PrevYear => "«",
                    CalendarNavAction::PrevMonth => "‹",
                    CalendarNavAction::NextMonth => "›",
                    CalendarNavAction::NextYear => "»",
                };
                el().size(26., 28.)
                    .center()
                    .radius(6.)
                    .hover_fill(c.hover)
                    .child(text(mark).font(face(18.0, 500.0)).color(c.text_muted))
            }
        })
        .render_heading({
            let ink = k.c.text_base;
            move |month| {
                let day = naive_date(month.first_day()).unwrap();
                row().grow(1.).center().child(
                    text(format!("{} {}", calendar::month_name(day), month.year))
                        .font(face(13.0, 500.0))
                        .color(ink),
                )
            }
        })
        .render_weekday({
            let ink = k.c.text_muted;
            move |wd| {
                row()
                    .size(36., 22.)
                    .center()
                    .child(text(days[wd.col_index]).font(face(12.0, 500.0)).color(ink))
            }
        })
        .render_day(move |d| {
            let c = &kit.c;
            let mut cell = row()
                .size(36., 30.)
                .center()
                .radius(7.)
                .hover_fill(c.hover)
                .focus_ring(2., 1., c.border_focus);
            let ink = if d.selected {
                cell = cell.fill(c.bg_contrast).hover_fill(c.contrast_hover);
                c.text_contrast
            } else if d.today {
                cell = cell.border(1., c.border_focus);
                c.text_base
            } else if d.day.in_month {
                c.text_base
            } else {
                c.text_faint
            };
            cell.child(
                text(d.day.date.day().to_string())
                    .font(face(12.0, 500.0))
                    .color(ink),
            )
        })
        .build();
    let mut actions = row().w_full().pt(8.).center_y().child(
        btn(Some(&ui::CALENDAR), t("Go to today"), Look::Ghost, true, k)
            .key(format!("{key}-today"))
            .on_press(move |s: &mut App| choose(access(s), Some(today))),
    );
    if style != Style::Required && state.value().is_some() {
        actions = actions.child(el().grow(1.)).child(
            btn(None, t("Clear date"), Look::Ghost, true, k)
                .key(format!("{key}-clear"))
                .on_press(move |s: &mut App| choose(access(s), None)),
        );
    }
    Popover::new(format!("{key}-popup"))
        .trigger(trigger)
        .label(label.to_owned())
        .open(true)
        .width(288.)
        .padding(12.)
        .child(grid)
        .child(actions)
        .on_close(move |s: &mut App| access(s).close_picker())
        .build(k, layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_and_clearing_an_indonesian_date() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let mut field = DateFieldState::empty();
        field.open_picker(Some(value(day)));
        choose(&mut field, Some(value(day)));
        assert!(field.picker().is_none());
        assert_eq!(
            format_date(selected(&field).unwrap(), true, false),
            "13 Desember 2026"
        );
        assert_eq!(format_date(day, true, true), "13 Des 2026");
        assert_eq!(format_date(day, false, false), "December 13, 2026");
        choose(&mut field, None);
        assert_eq!(selected(&field), None);
    }
}
