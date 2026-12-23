//! `RowSource` for lists of chat messages, plus the message context menu.

use crate::app::Action;
use crate::model::channel::ChannelClass;
use crate::model::store::{LogStore, NONE};
use crate::theme;
use crate::ui::chat_rows::{FindHighlight, RowStyle, find_ranges, highlight_job, plain_text};
use crate::ui::chat_view::{RowDecor, RowLayout, RowSource};
use crate::ui::{fonts, style};
use crate::util::time;
use egui::{Color32, RichText, Ui};
use std::collections::{HashMap, HashSet};

pub struct MsgRows<'a> {
    pub rows: &'a [u32],
    pub rs: RowStyle<'a>,
    pub find: Option<FindHighlight>,
    /// Rows that matched the find query (sorted); highlighting is limited to these.
    pub match_rows: Option<&'a [usize]>,
    pub current_match_row: Option<usize>,
    pub highlights: HashMap<u32, Color32>,
    /// Paint highlighted players' rows with their colour.
    pub colour_highlights: bool,
    /// Fade everyone who isn't highlighted.
    pub dim_others: bool,
    /// Opacity of highlight backgrounds.
    pub highlight_alpha: f32,
    /// Highlighted messages use plain black or white text.
    pub override_text: bool,
    pub dimmed_channels: HashSet<u16>,
    pub bookmarks: &'a HashSet<u32>,
    pub day_separators: bool,
}

impl<'a> MsgRows<'a> {
    pub fn new(rows: &'a [u32], rs: RowStyle<'a>, bookmarks: &'a HashSet<u32>) -> Self {
        Self {
            rows,
            rs,
            find: None,
            match_rows: None,
            current_match_row: None,
            highlights: HashMap::new(),
            colour_highlights: true,
            dim_others: false,
            highlight_alpha: 1.0,
            override_text: false,
            dimmed_channels: HashSet::new(),
            bookmarks,
            day_separators: true,
        }
    }

    fn date_of(&self, msg: u32) -> chrono::NaiveDate {
        let m = &self.rs.store.msgs[msg as usize];
        time::display_dt(time::utc_of(m.time, m.tz_off), &self.rs.timefmt.tz).date()
    }
}

impl<'a> RowSource for MsgRows<'a> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id_of(&self, row: usize) -> u64 {
        self.rows[row] as u64
    }

    fn layout(&self, ui: &Ui, row: usize, wrap: f32) -> RowLayout {
        let idx = self.rows[row];
        let m = &self.rs.store.msgs[idx as usize];
        let divider = self.rs.store.class(m) == ChannelClass::System;
        let (mut job, content_start) = self.rs.build(m, if divider { (wrap - 120.0).max(80.0) } else { wrap });
        let is_match = self.match_rows.map(|m| m.binary_search(&row).is_ok()).unwrap_or(true);
        if let (Some(f), true) = (&self.find, is_match) {
            let ranges = find_ranges(&job.text, content_start, f);
            highlight_job(&mut job, &ranges, style::t().find_bg, None);
        }
        let galley = ui.painter().layout_job(job);
        let header = if self.day_separators {
            let d = self.date_of(idx);
            let show = row == 0 || self.date_of(self.rows[row - 1]) != d;
            let col = style::chat_color(theme::style_of(self.rs.palette, theme::K_DAY).color32());
            show.then(|| ui.painter().layout_no_wrap(time::fmt_date_long(&d), fonts::ui_medium(13.5), col))
        } else {
            None
        };
        RowLayout { header, ..RowLayout::new(galley) }.with_divider(divider)
    }

    fn copy_text(&self, row: usize) -> String {
        let m = &self.rs.store.msgs[self.rows[row] as usize];
        plain_text(self.rs.store, self.rs.timefmt, m)
    }

    fn decor(&self, row: usize) -> RowDecor {
        let idx = self.rows[row];
        let m = &self.rs.store.msgs[idx as usize];
        let mut d = RowDecor {
            bookmarked: self.bookmarks.contains(&idx),
            current_match: self.current_match_row == Some(row),
            ..Default::default()
        };
        let hl = (m.sender != NONE).then(|| self.highlights.get(&m.sender)).flatten().copied();
        if let (Some(c), true) = (hl, self.colour_highlights) {
            let (bg, text) = highlight_colours(c, self.highlight_alpha, self.override_text);
            d.bg = Some(bg);
            d.text_override = text;
        }
        if self.dim_others && hl.is_none() && self.rs.store.class(m) != ChannelClass::System {
            d.opacity = 0.28;
        }
        if self.dimmed_channels.contains(&m.channel) {
            d.opacity *= 0.35;
        }
        d
    }
}

/// Background for a highlighted row and, when the background is far from the chat background
/// (or `override_text` is on), a black or white text colour that stays readable on it.
pub fn highlight_colours(c: Color32, alpha: f32, override_text: bool) -> (Color32, Option<Color32>) {
    let th = style::t();
    let alpha = alpha.clamp(0.05, 1.0);
    let blended = style::mix(th.bg_chat, c, alpha);
    let flips = override_text || (style::luminance(blended) - style::luminance(th.bg_chat)).abs() > 0.22;
    let bg = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0) as u8);
    (bg, flips.then(|| theme::contrast_text(blended)))
}

/// What the message context menu may offer in this view.
#[derive(Clone, Copy, Default)]
pub struct MenuCaps {
    /// Tab-specific options (highlight / hide in tab / dim channel / hide channel).
    pub tab: bool,
    /// Offer "Show in context" (search results, modals, bookmarks).
    pub jump: bool,
}

pub struct MenuState<'a> {
    pub highlighted: &'a [String],
    pub hidden_in_tab: &'a std::collections::BTreeSet<String>,
    pub dimmed_channels: &'a std::collections::BTreeSet<String>,
    pub bookmarked: bool,
    /// The drop rate calculator's item, if one is chosen.
    pub drop_item: Option<&'a str>,
}

/// The drop rate entries of a message's menu, for message `msg` (only once an item is chosen).
pub fn drop_menu(ui: &mut Ui, item: Option<&str>, msg: u32) -> Option<Action> {
    let item = item?;
    let mut out = None;
    for (label, tip, action) in [
        ("Drop Rate Start", format!("Count from here: {item}"), Action::DropStart(msg)),
        ("Drop Rate End", format!("Count up to here: {item}"), Action::DropEnd(msg)),
        ("Clear drop rate calculator", format!("Forget {item} and the time range"), Action::DropClear),
    ] {
        if ui.add(style::menu_item("🎲", label)).on_hover_text(tip).clicked() {
            out = Some(action);
        }
    }
    out
}

pub fn message_menu(
    ui: &mut Ui,
    store: &LogStore,
    msg: u32,
    caps: MenuCaps,
    st: &MenuState,
    actions: &mut Vec<Action>,
) {
    ui.set_min_width(240.0);
    let m = &store.msgs[msg as usize];
    let class = store.class(m);
    let key = store.channel_key(m).to_string();
    let channel_name = store.channels.display_name(&key);
    let player = (m.sender != NONE && store.is_player(m.sender))
        .then(|| store.names.name(m.sender).to_string())
        .filter(|_| class != ChannelClass::Npc);
    let player = player.or_else(|| {
        (class == ChannelClass::Tell && m.partner != NONE && store.is_player(m.partner))
            .then(|| store.names.name(m.partner).to_string())
    });

    if let Some(p) = &player {
        ui.label(RichText::new(p).font(fonts::ui_bold(14.0)).color(style::t().heading));
        if ui.add(style::menu_item("👁", format!("See all {p}'s messages"))).clicked() {
            actions.push(Action::SeeAll(p.clone()));
            ui.close();
        }
        if ui.add(style::menu_item("🔎", format!("Search {p}'s messages"))).clicked() {
            actions.push(Action::SearchPlayer(p.clone()));
            ui.close();
        }
        if ui.add(style::menu_item("✉", format!("Open tells with {p}"))).clicked() {
            actions.push(Action::OpenTells(p.clone()));
            ui.close();
        }
        if caps.tab {
            let is_hl = st.highlighted.iter().any(|h| h.eq_ignore_ascii_case(p));
            if is_hl {
                if ui.add(style::menu_item("✨", format!("Remove highlight from {p}"))).clicked() {
                    actions.push(Action::Unhighlight(p.clone()));
                    ui.close();
                }
            } else if ui.add(style::menu_item("✨", format!("Highlight {p}'s messages"))).clicked() {
                actions.push(Action::Highlight(p.clone()));
                ui.close();
            }
            let hidden = st.hidden_in_tab.iter().any(|h| h.eq_ignore_ascii_case(p));
            if !hidden && ui.add(style::menu_item("🚫", format!("Hide {p} in this tab"))).clicked() {
                actions.push(Action::HidePlayer(p.clone()));
                ui.close();
            }
        }
        if ui
            .add(style::menu_item_coloured("⛔", format!("Perma-hide {p} everywhere"), style::t().danger))
            .on_hover_text("Never show this player's messages anywhere. Undo in Settings → Filtering.")
            .clicked()
        {
            actions.push(Action::PermaHide(p.clone()));
            ui.close();
        }
        ui.separator();
    }
    if caps.tab && class != ChannelClass::System {
        let dimmed = st.dimmed_channels.contains(&key);
        if dimmed {
            if ui.add(style::menu_item("◑", format!("Undim {channel_name}"))).clicked() {
                actions.push(Action::UndimChannel(key.clone()));
                ui.close();
            }
        } else if ui.add(style::menu_item("◑", format!("Dim {channel_name}"))).clicked() {
            actions.push(Action::DimChannel(key.clone()));
            ui.close();
        }
        if ui.add(style::menu_item("🙈", format!("Hide {channel_name} in this tab"))).clicked() {
            actions.push(Action::HideChannel(key.clone()));
            ui.close();
        }
        ui.separator();
    }
    let bm = if st.bookmarked { "Remove bookmark" } else { "Bookmark" };
    if ui.add(style::menu_item("🔖", bm).shortcut_text("Ctrl+B")).clicked() {
        actions.push(Action::ToggleBookmark(msg));
        ui.close();
    }
    if let Some(a) = drop_menu(ui, st.drop_item, msg) {
        actions.push(a);
        ui.close();
    }
    if caps.jump && ui.add(style::menu_item("↪", "Show in context")).clicked() {
        actions.push(Action::JumpTo(msg));
        ui.close();
    }
    if ui.add(style::menu_item("📄", "Show in chatlog file")).clicked() {
        actions.push(Action::ShowInRaw(msg));
        ui.close();
    }
    if cfg!(windows) && ui.add(style::menu_item("📂", "Show in Explorer")).clicked() {
        actions.push(Action::ShowInExplorer(msg));
        ui.close();
    }
    ui.separator();
    if ui.add(style::menu_item("📋", "Copy message").shortcut_text("Ctrl+C")).clicked() {
        actions.push(Action::CopyText(msg));
        ui.close();
    }
    if ui.add(style::menu_item("📋", "Copy raw log line")).clicked() {
        actions.push(Action::CopyRaw(msg));
        ui.close();
    }
}
