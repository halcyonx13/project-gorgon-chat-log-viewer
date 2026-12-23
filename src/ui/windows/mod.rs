//! The pages shown in the main window besides the chat: Tells, Combat, Events, Drop rates,
//! Raw logs, Bookmarks and Settings.

pub mod bookmarks;
pub mod combat;
pub mod drops;
pub mod events;
pub mod raw;
pub mod settings_win;
pub mod tells;

use crate::app::{App, Page};
use crate::model::store::LogStore;
use std::sync::{Arc, RwLock};

impl App {
    /// Show a non-chat page in `ui`.
    pub fn page_ui(&mut self, ui: &mut egui::Ui, store_arc: &Arc<RwLock<LogStore>>, store: &LogStore) {
        match self.page {
            Page::Chat => {}
            Page::Tells => self.tells_ui(ui, store_arc, store),
            Page::Combat => self.combat_ui(ui, store),
            Page::Events => self.events_ui(ui, store),
            Page::Drops => self.drops_ui(ui, store),
            Page::Raw => self.raw_ui(ui, store),
            Page::Bookmarks => self.bookmarks_ui(ui, store),
            Page::Settings => self.settings_ui(ui, store),
        }
    }
}

/// Convert between jiff dates (date picker) and chrono dates.
pub fn to_jiff(d: chrono::NaiveDate) -> jiff::civil::Date {
    use chrono::Datelike;
    jiff::civil::Date::new(d.year() as i16, d.month() as i8, d.day() as i8).unwrap_or_default()
}

pub fn from_jiff(d: jiff::civil::Date) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::from_ymd_opt(d.year() as i32, d.month() as u32, d.day() as u32)
}

/// First row (in `rows`) whose displayed date is on/after `date`.
pub fn first_row_on_or_after(
    store: &LogStore,
    rows: &[u32],
    date: chrono::NaiveDate,
    tz: &crate::util::time::TzChoice,
) -> usize {
    use crate::util::time;
    rows.partition_point(|&r| {
        let m = &store.msgs[r as usize];
        time::display_dt(time::utc_of(m.time, m.tz_off), tz).date() < date
    })
}

/// "Jump to date" picker. Starts on the newest date in `rows`; returns the row to jump to.
pub fn date_jump_ui(
    ui: &mut egui::Ui,
    date: &mut jiff::civil::Date,
    id: &str,
    store: &LogStore,
    rows: &[u32],
    tz: &crate::util::time::TzChoice,
) -> Option<usize> {
    use crate::util::time;
    use chrono::Datelike;
    let date_of = |r: u32| {
        let m = &store.msgs[r as usize];
        time::display_dt(time::utc_of(m.time, m.tz_off), tz).date()
    };
    let today = chrono::Local::now().date_naive();
    let last = rows.last().map(|&r| date_of(r)).unwrap_or(today);
    let first = rows.first().map(|&r| date_of(r)).unwrap_or(today);
    if *date == jiff::civil::Date::default() {
        *date = to_jiff(last);
    }
    let before = *date;
    ui.add(
        egui_extras::DatePickerButton::new(date)
            .id_salt(id)
            .calendar_week(false)
            .start_end_years(first.year() as i16..=last.year().max(today.year()) as i16),
    )
    .on_hover_text("Jump to the first message on or after this date");
    ui.label(crate::ui::style::subtle("Jump to date"));
    if *date != before {
        let d = from_jiff(*date)?;
        let r = first_row_on_or_after(store, rows, d, tz);
        return (r < rows.len()).then_some(r).or(rows.len().checked_sub(1));
    }
    None
}
