//! Drop rate calculator: how often an item was collected between two messages.

use crate::app::{App, Page, fmt_num};
use crate::model::drops::{self, Block, Cluster, Report, Target, fmt_duration, fmt_rate, fmt_span};
use crate::model::game_data::{Event, GameData, Icon, Source};
use crate::model::items::ItemDb;
use crate::model::store::LogStore;
use crate::ui::{fonts, style};
use crate::util::time::{self, TimeFmt};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};
use std::collections::HashMap;

/// Chart time units, in minutes.
const UNITS: [(u32, &str); 4] = [(1, "Minute"), (10, "10 minutes"), (30, "30 minutes"), (60, "Hour")];
/// More columns than this say nothing: ask for a longer unit instead.
const MAX_COLUMNS: usize = 5000;

type ReportKey = (u32, u32, Target, usize);
/// (item, store generation, [gap, shortest, days], hour)
type BlocksKey = (Target, u64, [u32; 3], i64);

enum IconState {
    Loading,
    Ready(egui::TextureHandle),
    Missing,
    /// Couldn't be downloaded; asked for again after this time.
    RetryAt(f64),
}

pub struct DropsWindow {
    data: GameData,
    db: Option<Box<ItemDb>>,
    /// Why the last download or update check failed.
    problem: Option<String>,
    icons: HashMap<u32, IconState>,
    query: String,
    /// Items matching the query, and the highlighted one.
    hits: Vec<usize>,
    cursor: usize,
    open: bool,
    report: Option<(ReportKey, Report)>,
    /// Farming sessions to list, and how many were too short.
    blocks: Option<(BlocksKey, Vec<Block>, usize)>,
    /// The "larger than" box while it is being edited.
    stack_text: Option<String>,
    /// Developer aid: choose this item once the list has loaded.
    pub demo_item: Option<String>,
    /// Developer aid: scroll the page down this far.
    pub demo_scroll: Option<f32>,
    /// Developer aid: choose this farming session, counted back from the newest.
    pub demo_session: Option<usize>,
}

impl DropsWindow {
    /// Nothing is downloaded until the calculator is first used. Once it has been (`used`, or
    /// there is a cached item list), the list is read and checked for updates at start-up.
    pub fn new(ctx: &egui::Context, source: Source, used: bool) -> Self {
        let mut data = GameData::new(ctx, source);
        if used || data.is_cached() {
            data.start();
        }
        Self {
            data,
            db: None,
            problem: None,
            icons: HashMap::new(),
            query: String::new(),
            hits: Vec::new(),
            cursor: 0,
            open: false,
            report: None,
            blocks: None,
            stack_text: None,
            demo_item: None,
            demo_scroll: None,
            demo_session: None,
        }
    }

    /// Forget results that refer to the loaded logs.
    pub fn reset(&mut self) {
        self.report = None;
        self.blocks = None;
    }

    /// Get the item list if it isn't here yet.
    fn need_items(&mut self) {
        if self.db.is_none() && !self.data.busy {
            self.problem = None;
            self.data.start();
        }
    }

    fn poll(&mut self, ctx: &egui::Context, now: f64) {
        while let Some(e) = self.data.poll() {
            match e {
                Event::Items(db) => {
                    // A new version can bring pictures that were missing before.
                    self.icons.retain(|_, i| !matches!(i, IconState::Missing));
                    self.db = Some(db);
                    self.report = None;
                    self.blocks = None;
                    self.search();
                }
                Event::Done(r) => self.problem = r.err(),
                Event::Icon(id, icon) => {
                    let state = match icon {
                        Icon::Image(img) => {
                            let opts = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
                            IconState::Ready(ctx.load_texture(format!("item-icon-{id}"), img, opts))
                        }
                        Icon::None => IconState::Missing,
                        Icon::Failed => IconState::RetryAt(now + 60.0),
                    };
                    self.icons.insert(id, state);
                }
            }
        }
    }

    pub fn demo_query(&mut self, q: &str) {
        self.need_items();
        self.query = q.to_string();
        self.open = true;
        self.search();
    }

    fn search(&mut self) {
        self.hits = self.db.as_ref().map(|d| d.search(&self.query, 300)).unwrap_or_default();
        self.cursor = 0;
    }

    fn target(&self, item: &str, max_stack: Option<u32>) -> Target {
        let ids = self.db.as_ref().and_then(|d| d.get(item)).map(|e| e.ids.clone()).unwrap_or_default();
        Target { name: item.to_string(), ids, max_stack }
    }

    /// Paint an item's icon, fetching it the first time. Until then the space is a quiet box, and
    /// a "?" stands in for an item that has no picture.
    fn icon(&mut self, ui: &egui::Ui, rect: Rect, icon: Option<u32>) {
        let th = style::t();
        let now = ui.input(|i| i.time);
        if let (Some(id), Some(db)) = (icon, &self.db) {
            let ask = match self.icons.get(&id) {
                None => true,
                Some(IconState::RetryAt(t)) => now >= *t,
                _ => false,
            };
            if ask {
                self.icons.insert(id, IconState::Loading);
                self.data.request_icon(id, &db.version);
            }
        }
        match icon.and_then(|id| self.icons.get(&id)) {
            Some(IconState::Ready(t)) => {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                ui.painter().image(t.id(), rect, uv, Color32::WHITE);
            }
            Some(IconState::Missing | IconState::RetryAt(_)) => {
                ui.painter().rect_filled(rect.shrink(1.0), 4, th.bg_raised);
                let font = fonts::ui_medium(rect.height() * 0.5);
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, "?", font, th.text_faint);
            }
            _ => {
                ui.painter().rect_filled(rect.shrink(1.0), 4, th.bg_raised);
            }
        }
    }
}

impl App {
    /// The chosen item, for right-click menus.
    pub fn drop_item_name(&self) -> Option<String> {
        self.settings.drops.item.clone()
    }

    fn drop_msg(store: &LogStore, at: &Option<(String, u32)>) -> Option<u32> {
        let (file, line) = at.as_ref()?;
        store.msg_at_line(store.file_index(file)?, *line)
    }

    /// A message as it is kept in the settings.
    fn drop_at(store: &LogStore, msg: u32) -> Option<(String, u32)> {
        let m = &store.msgs[msg as usize];
        Some((store.files[m.file as usize].name.clone(), m.line))
    }

    fn clear_drop_range(&mut self) {
        self.settings.drops.start = None;
        self.settings.drops.end = None;
        self.drops.report = None;
        self.settings_dirty = true;
    }

    /// "Drop Rate Start" / "Drop Rate End" was chosen on a message.
    pub fn set_drop_point(&mut self, store: &LogStore, msg: u32, start: bool, now: f64) {
        let at = Self::drop_at(store, msg);
        let d = &mut self.settings.drops;
        // A start after the current end (or the reverse) begins a new range.
        if start {
            if Self::drop_msg(store, &d.end).is_none_or(|e| e <= msg) {
                d.end = None;
            }
            d.start = at;
        } else {
            if Self::drop_msg(store, &d.start).is_none_or(|s| s >= msg) {
                d.start = None;
            }
            d.end = at;
        }
        self.settings_dirty = true;
        if self.settings.drops.start.is_some() && self.settings.drops.end.is_some() {
            self.player_modal = None;
            self.set_page(Page::Drops);
        } else if start {
            self.toast("Drop rate start set. Now right-click the last message → Drop Rate End", false, now);
        } else {
            self.toast("Drop rate end set. Now right-click an earlier message → Drop Rate Start", false, now);
        }
    }

    pub fn drops_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let now = ui.input(|i| i.time);
        self.drops.poll(ui.ctx(), now);
        if self.drops.demo_item.is_some() {
            self.drops.need_items();
            if self.drops.db.is_some() {
                self.settings.drops.item = self.drops.demo_item.take();
            }
        }
        let tf = TimeFmt { seconds: false, ..self.time_fmt() };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(y) = self.drops.demo_scroll {
                    area = area.vertical_scroll_offset(y);
                }
                area.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let first = Self::drop_msg(store, &self.settings.drops.start);
                    let last = Self::drop_msg(store, &self.settings.drops.end);
                    style::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if ui.available_width() > 860.0 && self.settings.drops.item.is_some() {
                            ui.columns(2, |c| {
                                // Plain left-aligned columns: egui's own stretch wrapped text.
                                c[0].vertical(|ui| {
                                    self.drop_item_ui(ui);
                                    ui.separator();
                                    self.drop_range_ui(ui, store, first, last, &tf, now, "on the right");
                                    ui.separator();
                                    self.drop_filter_ui(ui);
                                });
                                c[1].vertical(|ui| self.drop_blocks_ui(ui, store, first, last, &tf));
                            });
                        } else {
                            self.drop_item_ui(ui);
                            ui.separator();
                            self.drop_blocks_ui(ui, store, first, last, &tf);
                            self.drop_range_ui(ui, store, first, last, &tf, now, "above");
                            ui.separator();
                            self.drop_filter_ui(ui);
                        }
                    });
                    let Some(item) = self.settings.drops.item.clone() else { return };
                    let (Some(first), Some(last)) = (first, last) else { return };
                    if first > last {
                        return;
                    }
                    // Recalculated when the item, range or size limit changes, or when the line after the
                    // range (which can complete its last pickup) arrives.
                    let len = store.msgs.len().min(last as usize + 2);
                    let target = self.drops.target(&item, self.settings.drops.stack_limit());
                    let key = (first, last, target, len);
                    if self.drops.report.as_ref().is_none_or(|(k, _)| *k != key) {
                        let r = drops::compute(store, first, last, &key.2);
                        self.drops.report = Some((key, r));
                    }
                    let r = self.drops.report.as_ref().map(|r| r.1.clone()).unwrap_or_default();
                    self.drop_report_ui(ui, &item, &r, &tf, now);
                });
            });
    }

    /// The chosen item and the search box for choosing one.
    fn drop_item_ui(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        style::heading(ui, "Item");
        ui.horizontal_wrapped(|ui| {
            if let Some(name) = self.settings.drops.item.clone() {
                let icon = self.drops.db.as_ref().and_then(|d| d.get(&name)).map(|e| e.icon);
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                self.drops.icon(ui, rect, icon);
                ui.label(RichText::new(&name).font(fonts::ui_bold(18.0)).color(th.text));
                if ui.button("✖ Clear item").clicked() {
                    self.settings.drops.item = None;
                    self.settings_dirty = true;
                }
                ui.add_space(12.0);
            }
            self.drop_search_ui(ui);
        });
        // How the item list is doing.
        match (&self.drops.db, &self.drops.problem) {
            (None, Some(e)) => {
                let e = e.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("The item list couldn't be downloaded. {e}")).color(th.danger));
                    if ui.button("⟳ Try again").clicked() {
                        self.drops.need_items();
                    }
                });
            }
            (None, None) if self.drops.data.busy => {
                let mb = self.drops.data.received() as f64 / 1e6;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(style::subtle(format!("Downloading the item list… {mb:.1} MB")));
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            (Some(d), Some(e)) => {
                ui.label(style::subtle(format!("Couldn't check for a newer item list; using version {}.", d.version)))
                    .on_hover_text(e);
            }
            _ => {}
        }
    }

    fn drop_search_ui(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        let has_item = self.settings.drops.item.is_some();
        let r = ui.add(
            egui::TextEdit::singleline(&mut self.drops.query)
                .hint_text(if has_item { "Change the item…" } else { "Search for an item…" })
                .desired_width(320.0),
        );
        if r.gained_focus() || (r.changed() && self.drops.problem.is_none()) {
            // The first use downloads the item list.
            self.drops.need_items();
        }
        if r.changed() {
            self.drops.open = true;
            self.drops.search();
        } else if r.gained_focus() {
            self.drops.open = true;
        }
        if !self.drops.open || self.drops.query.trim().is_empty() || self.drops.db.is_none() {
            return;
        }
        let n = self.drops.hits.len();
        let (down, up, enter, esc) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        let typing = r.has_focus() || r.lost_focus();
        let mut moved = false;
        if typing && n > 0 && (down || up) {
            let c = self.drops.cursor;
            self.drops.cursor = if down { (c + 1).min(n - 1) } else { c.saturating_sub(1) };
            moved = true;
        }
        let mut pick = (typing && enter && n > 0).then_some(self.drops.cursor);
        const ROW: f32 = 34.0;
        // Tall, but never past the bottom of the window.
        let room = ui.ctx().content_rect().bottom() - r.rect.bottom() - 28.0;
        let height = room.clamp(ROW * 4.0, ROW * 18.0);
        let width = r.rect.width().max(320.0);
        let list = egui::Area::new(egui::Id::unique("drop-item-list"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.rect.left_bottom() + vec2(0.0, 4.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if n == 0 {
                        ui.label(style::subtle("No item has that name"));
                        return;
                    }
                    let mut area = egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height);
                    if moved {
                        // Keep the highlighted row in view.
                        area = area.vertical_scroll_offset((self.drops.cursor as f32 * ROW - height / 2.0).max(0.0));
                    }
                    area.show_rows(ui, ROW, n, |ui, range| {
                        for i in range {
                            let Some((name, icon)) = self
                                .drops
                                .db
                                .as_ref()
                                .and_then(|d| d.items.get(self.drops.hits[i]))
                                .map(|e| (e.name.clone(), e.icon))
                            else {
                                continue;
                            };
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                            if i == self.drops.cursor {
                                ui.painter().rect_filled(rect, 4, th.selection);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(rect, 4, th.bg_hover);
                            }
                            let ir = Rect::from_center_size(
                                pos2(rect.left() + 20.0, rect.center().y),
                                vec2(28.0, 28.0),
                            );
                            self.drops.icon(ui, ir, Some(icon));
                            ui.painter_at(rect).text(
                                pos2(rect.left() + 42.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::proportional(14.5),
                                th.text,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                pick = Some(i);
                            }
                        }
                    });
                });
            })
            .response;
        let clicked_away = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|p| !list.rect.contains(p) && !r.rect.contains(p))
        });
        if let Some(e) = pick.and_then(|i| self.drops.db.as_ref()?.items.get(self.drops.hits[i])) {
            self.settings.drops.item = Some(e.name.clone());
            self.settings_dirty = true;
            self.drops.query.clear();
            self.drops.open = false;
            r.surrender_focus();
        } else if esc || clicked_away {
            self.drops.open = false;
        }
    }

    /// Farming sessions found in the logs, as a list to scroll back through.
    fn drop_blocks_ui(
        &mut self,
        ui: &mut egui::Ui,
        store: &LogStore,
        first: Option<u32>,
        last: Option<u32>,
        tf: &TimeFmt,
    ) {
        let Some(item) = self.settings.drops.item.clone() else { return };
        let th = style::t();
        let now = time::now_utc();
        let gap = self.settings.drops.gap_minutes.max(1);
        let least = self.settings.drops.min_block_minutes;
        let days = self.settings.drops.session_days.max(1);
        let target = self.drops.target(&item, self.settings.drops.stack_limit());
        let key = (target, store.generation, [gap, least, days], now / 3600);
        if self.drops.blocks.as_ref().is_none_or(|(k, ..)| *k != key) {
            let mut b = drops::blocks(store, &key.0, now - days as i64 * 86400, gap as i64 * 60);
            let found = b.len();
            b.retain(|b| b.secs() >= least as i64 * 60);
            let hidden = found - b.len();
            self.drops.blocks = Some((key, b, hidden));
        }
        let hidden = self.drops.blocks.as_ref().map_or(0, |b| b.2);
        let blocks = std::mem::take(&mut self.drops.blocks.as_mut().unwrap().1);
        let chosen = blocks.iter().position(|b| Some(b.first) == first && Some(b.last) == last);
        let mut pick = self.drops.demo_session.and_then(|n| blocks.len().checked_sub(n));
        if pick.is_some() {
            self.drops.demo_session = None;
        }
        let mut cancel = false;
        ui.horizontal(|ui| {
            style::heading(ui, "Auto-detected farming sessions");
            if chosen.is_some() && ui.button("✖ Cancel selection").on_hover_text("Choose your own start and end instead").clicked() {
                cancel = true;
            }
        });
        if hidden > 0 {
            let s = if hidden == 1 { "" } else { "s" };
            ui.label(style::subtle(format!(
                "{} session{s} under {} not shown. Change this in Settings → General.",
                fmt_num(hidden),
                fmt_span(least as i64 * 60)
            )));
        }
        if blocks.is_empty() {
            if hidden == 0 {
                ui.label(style::subtle(format!("None found in the last {days} days.")));
            }
        } else {
            ui.label(style::subtle(format!(
                "The last {days} days, newest at the bottom. Taller is longer. Click one to use it."
            )));
            // Heights follow the lengths, down to the smallest that fits the text.
            const LEAST: f32 = 44.0;
            let longest = blocks.iter().map(|b| b.secs()).max().unwrap_or(0).max(60) as f32 / 60.0;
            let per_minute = (260.0 / longest).min(2.0);
            let list = egui::ScrollArea::vertical()
                .id_salt(("drop-blocks", &item))
                .max_height(320.0)
                .min_scrolled_height(320.0)
                .auto_shrink([false, true])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, b) in blocks.iter().enumerate() {
                        let h = (b.secs() as f32 / 60.0 * per_minute).max(LEAST);
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                        if ui.is_rect_visible(rect) {
                            paint_block(ui, rect, b, chosen == Some(i), resp.hovered(), tf);
                        }
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            pick = Some(i);
                        }
                        // The pause until the next period, or until now.
                        let label = match blocks.get(i + 1) {
                            Some(n) => format!("{} between", fmt_span(n.start - b.end)),
                            None => format!("{} ago", fmt_span(now - b.end)),
                        };
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                        if ui.is_rect_visible(rect) {
                            let g = ui.painter().layout_no_wrap(label, FontId::proportional(12.5), th.text_dim);
                            crate::ui::chat_view::paint_rule_text(ui.painter(), rect, g, th.border_strong, 1.0);
                        }
                    }
                });
            // At either end of the list the wheel stops, instead of moving on to the page.
            let area = list.inner_rect.with_max_x(ui.max_rect().right());
            if list.content_size.y > list.inner_rect.height() && ui.rect_contains_pointer(area) {
                ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
            }
        }
        if let Some(b) = pick.map(|i| &blocks[i]) {
            self.settings.drops.start = Self::drop_at(store, b.first);
            self.settings.drops.end = Self::drop_at(store, b.last);
            self.settings_dirty = true;
        } else if cancel {
            self.clear_drop_range();
        }
        if let Some(b) = self.drops.blocks.as_mut() {
            b.1 = blocks;
        }
        ui.add_space(4.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn drop_range_ui(
        &mut self,
        ui: &mut egui::Ui,
        store: &LogStore,
        first: Option<u32>,
        last: Option<u32>,
        tf: &TimeFmt,
        now: f64,
        list_is: &str,
    ) {
        let th = style::t();
        style::heading(ui, "Time range");
        let d = &self.settings.drops;
        if d.item.is_some() {
            ui.label(style::subtle(format!(
                "You can right-click messages anywhere in the app to set a starting and ending time. Or, use the automatically detected farming sessions {list_is}."
            )));
        } else if d.start.is_none() && d.end.is_none() {
            ui.label(style::subtle(
                "Choose an item first. Then right-click any message, anywhere in the app, and pick Drop Rate Start and Drop Rate End.",
            ));
            return;
        }
        let mut jump = None;
        egui::Grid::new("drop-range").num_columns(3).striped(false).spacing([12.0, 4.0]).show(ui, |ui| {
            for (label, msg, set) in [("Start", first, d.start.is_some()), ("End", last, d.end.is_some())] {
                ui.label(style::subtle(label));
                match msg {
                    Some(i) => {
                        let m = &store.msgs[i as usize];
                        let dt = time::display_dt(time::utc_of(m.time, m.tz_off), &tf.tz);
                        ui.label(RichText::new(time::fmt_full(&dt, tf)).color(th.text));
                        if ui.small_button("↪ Show").clicked() {
                            jump = Some(i);
                        }
                    }
                    None if set => {
                        ui.label(RichText::new("That message is no longer in the chat logs").color(th.danger));
                    }
                    None => {
                        ui.label(style::subtle("Not set"));
                    }
                }
                ui.end_row();
            }
            if let (Some(a), Some(z)) = (first, last) {
                let utc = |i: u32| {
                    let m = &store.msgs[i as usize];
                    time::utc_of(m.time, m.tz_off)
                };
                ui.label(style::subtle("Length"));
                ui.label(RichText::new(fmt_duration((utc(z) - utc(a)).max(0))).color(th.text));
                ui.end_row();
            }
        });
        let set = d.start.is_some() || d.end.is_some();
        if set && ui.horizontal(|ui| ui.button("✖ Clear time range")).inner.clicked() {
            self.clear_drop_range();
        }
        if let Some(m) = jump {
            self.jump_to_message(store, m, now);
        }
    }

    /// The size limit that keeps deliveries and stacks out of the report.
    fn drop_filter_ui(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.settings.drops;
        let before = d.clone();
        ui.horizontal(|ui| {
            style::checkbox(ui, &mut d.ignore_large, "Ignore pickups larger than");
            ui.add_enabled_ui(d.ignore_large, |ui| {
                // An empty box (or 0) counts pickups of any size.
                let text = self.drops.stack_text.get_or_insert_with(|| match d.max_stack {
                    0 => String::new(),
                    n => n.to_string(),
                });
                let r = ui.add(egui::TextEdit::singleline(text).hint_text("any").char_limit(6).desired_width(52.0));
                if r.changed() {
                    text.retain(|c| c.is_ascii_digit());
                    d.max_stack = text.parse().unwrap_or(0);
                }
                if !r.has_focus() {
                    self.drops.stack_text = None;
                }
            });
        });
        ui.label(style::subtle(
            "This setting is available so pigeon deliveries, pickups from the ground, or retrievals from storage are ignored. Delete or change the number if enemies can drop multiple of the same item.",
        ));
        if *d != before {
            self.settings_dirty = true;
        }
    }

    /// The item being reported on: icon and name, centred.
    fn drop_title_ui(&mut self, ui: &mut egui::Ui, item: &str, icon: Option<u32>) {
        const ICON: f32 = 52.0;
        const GAP: f32 = 14.0;
        let th = style::t();
        let avail = ui.available_width();
        let mut job = LayoutJob::simple(item.to_string(), fonts::ui_bold(32.0), th.heading, avail - ICON - GAP);
        job.wrap.max_rows = 1;
        let name = ui.painter().layout_job(job);
        let (row, _) = ui.allocate_exact_size(vec2(avail, ICON), Sense::hover());
        let x = row.center().x - (ICON + GAP + name.size().x) / 2.0;
        self.drops.icon(ui, Rect::from_min_size(pos2(x, row.top()), vec2(ICON, ICON)), icon);
        let at = pos2(x + ICON + GAP, row.center().y - name.size().y / 2.0);
        ui.painter().galley(at, name, th.heading);
    }

    fn drop_report_ui(&mut self, ui: &mut egui::Ui, item: &str, r: &Report, tf: &TimeFmt, now: f64) {
        let th = style::t();
        ui.add_space(6.0);
        let icon = self.drops.db.as_ref().and_then(|d| d.get(item)).map(|e| e.icon);
        self.drop_title_ui(ui, item, icon);
        // The rate per minute is the headline: in the middle, larger and in the focus colour.
        // A rate over a longer time than was measured is marked as an estimate.
        let rate = |unit: i64, name: &str| {
            let v = r.per_minute().map(|v| fmt_rate(v * unit as f64 / 60.0)).unwrap_or_else(|| "–".into());
            if !r.is_estimate(unit) {
                return Figure { value: v, label: format!("Per {name}"), tip: None };
            }
            let tip = format!(
                "Worked out from {}, as if the same pace had gone on for a whole {name}",
                fmt_span(r.secs())
            );
            Figure { value: format!("≈ {v}"), label: format!("Per {name} (estimated)"), tip: Some(tip) }
        };
        let plain = |value: String, label: &str| Figure { value, label: label.into(), tip: None };
        figures(
            ui,
            &[
                plain(fmt_num(r.total as usize), "Collected"),
                plain(fmt_duration(r.secs()), "Total time"),
                rate(60, "minute"),
                rate(3600, "hour"),
                plain(fmt_num(r.enemies.len()), "Enemy types"),
            ],
        );
        let centred = |ui: &mut egui::Ui, job: LayoutJob| ui.vertical_centered(|ui| ui.add(egui::Label::new(job).wrap()));
        if r.ignored.0 > 0 {
            let text = format!(
                "Not counted: {} ({}), larger than the limit above.",
                count_label(r.ignored.0, "pickup"),
                count_label(r.ignored.1.min(u32::MAX as u64) as u32, "item")
            );
            centred(ui, LayoutJob::simple(text, FontId::proportional(13.5), th.text_dim, f32::INFINITY));
        }
        // Where. Lines only break between areas, after the dot.
        ui.add_space(4.0);
        let whole = |s: String| s.replace(' ', "\u{a0}");
        let fought = r.zones.iter().any(|z| z.1 > 0);
        let mut job = LayoutJob::default();
        let fmt = |font: FontId, color: Color32| TextFormat { font_id: font, color, ..Default::default() };
        let small = || fmt(FontId::proportional(16.0), th.text_dim);
        job.append(if fought { "Fought in" } else { "No fighting in this range. Zone:" }, 0.0, small());
        job.append("\u{a0} ", 0.0, small());
        for (i, (z, n)) in r.zones.iter().enumerate() {
            if i > 0 {
                job.append("\u{a0}\u{a0}·\u{a0} ", 0.0, small());
            }
            job.append(&whole(format!("📍 {z}")), 0.0, fmt(fonts::ui_bold(20.0), th.heading));
            if fought && r.zones.len() > 1 {
                let what = if *n == 1 { "enemy" } else { "enemies" };
                job.append(&whole(format!("  {} {what}", fmt_num(*n as usize))), 0.0, small());
            }
        }
        centred(ui, job);
        ui.add_space(6.0);

        style::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                style::heading(ui, "Timeline");
                ui.label(style::subtle(if r.notes.is_empty() {
                    "Bigger points are more items. Tells you send to yourself appear here as notes."
                } else {
                    "Bigger points are more items. Rings are notes you sent to yourself: hover to read them."
                }));
            });
            timeline(ui, r, tf);
        });

        style::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                style::heading(ui, "Collected per");
                let cur = self.settings.drops.bin_minutes;
                for (m, label) in UNITS {
                    let ok = r.bin_count(m as i64 * 60) <= MAX_COLUMNS;
                    let b = ui.add_enabled(ok, egui::Button::new(label).selected(cur == m));
                    if b.on_disabled_hover_text("Too short a unit for this much time").clicked() {
                        self.settings.drops.bin_minutes = m;
                        self.settings_dirty = true;
                    }
                }
            });
            // A long range may need a longer unit than the chosen one.
            let want = self.settings.drops.bin_minutes.max(1) as i64 * 60;
            let bin = std::iter::once(want)
                .chain(UNITS.iter().map(|u| u.0 as i64 * 60).filter(|&b| b > want))
                .find(|&b| r.bin_count(b) <= MAX_COLUMNS);
            match bin {
                Some(b) => columns(ui, r, b, tf),
                None => {
                    ui.label(style::subtle("This range is too long to chart."));
                }
            }
        });

        style::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            style::heading(ui, "Enemies fought");
            if r.enemies.is_empty() {
                ui.label(style::subtle("No enemies in this range."));
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("drop-enemies")
                    .max_height(300.0)
                    .min_scrolled_height(300.0)
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        egui::Grid::new("drop-enemy-grid").num_columns(2).striped(true).spacing([32.0, 4.0]).show(
                            ui,
                            |ui| {
                                for (name, n) in &r.enemies {
                                    ui.label(RichText::new(name).color(th.text));
                                    ui.label(RichText::new(fmt_num(*n as usize)).color(th.text));
                                    ui.end_row();
                                }
                                let bold = |t: String| RichText::new(t).font(fonts::ui_bold(14.5)).color(th.text);
                                ui.label(bold("Total enemies fought".into()));
                                ui.label(bold(fmt_num(r.unique_enemies() as usize)));
                                ui.end_row();
                            },
                        );
                    });
            }
        });

        style::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = r.text(item);
            ui.horizontal(|ui| {
                style::heading(ui, "Text report");
                if ui.button("📋 Copy").clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.toast("Copied the report", false, now);
                }
            });
            ui.add(egui::TextEdit::multiline(&mut text.as_str()).desired_rows(2).desired_width(f32::INFINITY));
        });
    }
}

/// A headline number with its caption.
struct Figure {
    value: String,
    label: String,
    tip: Option<String>,
}

/// The headline numbers, centred in a row. The middle one is larger and filled with the focus
/// colour; the others share one width, so that it sits in the centre of the page. The row shrinks
/// to fit a narrow window.
fn figures(ui: &mut egui::Ui, figs: &[Figure]) {
    let th = style::t();
    let middle = figs.len() / 2;
    const GAP: f32 = 14.0;
    let measure = |k: f32| -> Vec<_> {
        let mut m: Vec<_> = figs
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let big = i == middle;
                let (fill, text, dim) = if big {
                    let c = crate::theme::contrast_text(th.focus);
                    (th.focus, c, style::mix(th.focus, c, 0.8))
                } else {
                    (style::mix(th.bg_panel, th.bg_deep, 0.35), th.text, th.text_dim)
                };
                let (vs, ls) = if big { (56.0, 19.0) } else { (36.0, 15.5) };
                let lay = |t: &str, font: FontId, c: Color32| ui.painter().layout_no_wrap(t.to_string(), font, c);
                let value = lay(&f.value, fonts::ui_bold(vs * k), text);
                let label = lay(&f.label, fonts::ui_medium(ls * k), dim);
                let pad = if big { vec2(34.0, 20.0) } else { vec2(24.0, 16.0) } * k;
                let size = vec2(value.size().x.max(label.size().x), value.size().y + label.size().y) + pad * 2.0;
                (size, value, label, fill, pad)
            })
            .collect();
        let side = m.iter().enumerate().filter(|(i, _)| *i != middle).map(|(_, f)| f.0.x).fold(0.0, f32::max);
        for (i, f) in m.iter_mut().enumerate() {
            f.0.x = if i == middle { f.0.x.max(side * 1.15) } else { side };
        }
        m
    };
    let width = |m: &[(egui::Vec2, _, _, _, _)], k: f32| {
        m.iter().map(|f| f.0.x).sum::<f32>() + GAP * k * (figs.len() - 1) as f32
    };
    let avail = ui.available_width();
    let mut k = 1.0;
    let mut m = measure(k);
    let full = width(&m, k);
    if full > avail {
        k = (avail / full * 0.98).max(0.35);
        m = measure(k);
    }
    let height = m.iter().map(|f| f.0.y).fold(0.0, f32::max);
    let (row, _) = ui.allocate_exact_size(vec2(avail, height), Sense::hover());
    let mut x = row.center().x - width(&m, k) / 2.0;
    for (i, ((size, value, label, fill, pad), f)) in m.into_iter().zip(figs).enumerate() {
        let rect = Rect::from_min_size(pos2(x, row.center().y - size.y / 2.0), size);
        x += size.x + GAP * k;
        let p = ui.painter();
        p.rect_filled(rect, 10, fill);
        if i != middle {
            p.rect_stroke(rect, 10, Stroke::new(1.0, th.border), egui::StrokeKind::Inside);
        }
        let at = |g: &egui::Galley, y: f32| pos2(rect.center().x - g.size().x / 2.0, y);
        let y = rect.top() + pad.y;
        let label_y = y + value.size().y;
        p.galley(at(&value, y), value.clone(), th.text);
        p.galley(at(&label, label_y), label.clone(), th.text);
        if let Some(tip) = &f.tip {
            ui.interact(rect, ui.scope_id().with(("drop-figure", i)), Sense::hover()).on_hover_text(tip);
        }
    }
}

/// One farming session: how long, how many, and when.
fn paint_block(ui: &egui::Ui, rect: Rect, b: &Block, chosen: bool, hovered: bool, tf: &TimeFmt) {
    let th = style::t();
    let p = ui.painter_at(rect);
    // The chosen session is filled with the focus colour, with black or white text to suit.
    let (text, dim) = if chosen {
        p.rect_filled(rect, 5, th.focus);
        let c = crate::theme::contrast_text(th.focus);
        (c, style::mix(th.focus, c, 0.8))
    } else {
        let k = if hovered { 0.24 } else { 0.14 };
        p.rect_filled(rect, 5, style::mix(style::mix(th.bg_panel, th.bg_deep, 0.35), th.accent, k));
        p.rect_filled(Rect::from_min_size(rect.min, vec2(4.0, rect.height())), 2, th.accent);
        (th.text, th.text_dim)
    };
    let dt = |utc: i64| time::display_dt(utc, &tf.tz);
    let (a, z) = (dt(b.start), dt(b.end));
    let when = if b.end - b.start < 60 {
        format!("{}, {}", a.format("%a %-d %b"), time::fmt_time(&a, tf))
    } else if a.date() == z.date() {
        format!("{}, {} to {}", a.format("%a %-d %b"), time::fmt_time(&a, tf), time::fmt_time(&z, tf))
    } else {
        let f = "%a %-d %b";
        format!("{}, {} to {}, {}", a.format(f), time::fmt_time(&a, tf), z.format(f), time::fmt_time(&z, tf))
    };
    let length = if b.secs() < 60 { "Under a minute".to_string() } else { fmt_duration(b.secs()) };
    let items = count_label(b.count.min(u32::MAX as u64) as u32, "item");
    let y = rect.center().y;
    let x = rect.left() + 14.0;
    p.text(pos2(x, y - 9.0), Align2::LEFT_CENTER, format!("{length}  ·  {items}"), fonts::ui_bold(14.5), text);
    p.text(pos2(x, y + 10.0), Align2::LEFT_CENTER, when, FontId::proportional(12.5), dim);
}

fn clock(utc: i64, tf: &TimeFmt) -> String {
    time::fmt_time(&time::display_dt(utc, &tf.tz), tf)
}

/// A clock time in the report, with the date when the range covers more than one day.
fn stamp(r: &Report, utc: i64, tf: &TimeFmt) -> String {
    let day = |t: i64| time::display_dt(t, &tf.tz).date();
    if day(r.start) == day(r.end) { clock(utc, tf) } else { format!("{} {}", day(utc).format("%-d %b"), clock(utc, tf)) }
}

/// Largest / smallest radius of a point.
const R_MAX: f32 = 16.0;
const R_MIN: f32 = 3.5;

/// Point area is proportional to the number of items.
fn radius(n: u32, max: u32) -> f32 {
    (R_MAX * (n as f32 / max.max(1) as f32).sqrt()).clamp(R_MIN, R_MAX)
}

/// Merge pickups into points that fit, sized relative to the biggest point.
fn pickup_points(events: &[(f32, u32)]) -> (Vec<Cluster>, u32) {
    let half = |n: u32, max: u32| radius(n, max).max(n.to_string().len() as f32 * 4.0 + 1.0);
    let mut max = events.iter().map(|e| e.1).max().unwrap_or(1);
    let mut out = drops::cluster(events, 4.0, |n| half(n, max));
    for _ in 0..6 {
        let m = out.iter().map(|c| c.weight).max().unwrap_or(1);
        if m == max {
            break;
        }
        max = m;
        out = drops::cluster(events, 4.0, |n| half(n, max));
    }
    (out, max)
}

/// The whole range as a line, with pickups as points on it and notes as rings above.
fn timeline(ui: &mut egui::Ui, r: &Report, tf: &TimeFmt) {
    let th = style::t();
    let notes_h = if r.notes.is_empty() { 0.0 } else { 30.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), notes_h + 86.0), Sense::hover());
    let p = ui.painter_at(rect);
    let (x0, x1) = (rect.left() + R_MAX + 8.0, rect.right() - R_MAX - 8.0);
    let y = rect.top() + notes_h + 18.0 + R_MAX + 4.0;
    let secs = r.secs().max(1) as f32;
    let x_of = |utc: i64| x0 + (x1 - x0) * ((utc - r.start) as f32 / secs).clamp(0.0, 1.0);

    p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(2.0, th.border_strong));
    // Clock times, only as many as fit.
    let label_y = y + R_MAX + 6.0;
    let steps = (((x1 - x0) / 130.0) as i64).clamp(1, 8);
    // Short ranges need seconds to tell the labels apart.
    let axis = TimeFmt { seconds: r.secs() < steps * 60, ..tf.clone() };
    for i in 0..=steps {
        let t = r.start + r.secs() * i / steps;
        let x = x0 + (x1 - x0) * i as f32 / steps as f32;
        p.line_segment([pos2(x, y - 4.0), pos2(x, y + 4.0)], Stroke::new(1.0, th.border_strong));
        let align = match i {
            0 => Align2::LEFT_TOP,
            i if i == steps => Align2::RIGHT_TOP,
            _ => Align2::CENTER_TOP,
        };
        let edge = if i == 0 { -R_MAX } else if i == steps { R_MAX } else { 0.0 };
        p.text(pos2(x + edge, label_y), align, stamp(r, t, &axis), FontId::proportional(12.0), th.text_dim);
    }

    let events: Vec<(f32, u32)> = r.pickups.iter().map(|e| (x_of(e.utc), e.count)).collect();
    let (points, max) = pickup_points(&events);
    let bg = style::mix(th.bg_panel, th.bg_deep, 0.35);
    for (i, c) in points.iter().enumerate() {
        let rad = radius(c.weight, max);
        let at = pos2(c.x, y);
        let hit = Rect::from_center_size(at, vec2(rad.max(8.0) * 2.0, rad.max(8.0) * 2.0));
        let resp = ui.interact(hit, ui.scope_id().with(("drop-point", i)), Sense::hover());
        // A thin ring of background separates the point from the line.
        p.circle_filled(at, rad + 2.0, bg);
        let col = if resp.hovered() { style::mix(th.attention, th.text, 0.35) } else { th.attention };
        p.circle_filled(at, rad, col);
        p.text(
            pos2(c.x, y - rad - 3.0),
            Align2::CENTER_BOTTOM,
            fmt_num(c.weight as usize),
            fonts::ui_medium(12.5),
            th.text,
        );
        // Shown at once, without the usual tooltip delay.
        let show = |ui: &mut egui::Ui| {
            let e = &r.pickups[c.range.clone()];
            ui.label(RichText::new(count_label(c.weight, "item")).font(fonts::ui_bold(14.0)).color(th.text));
            let secs = TimeFmt { seconds: true, ..tf.clone() };
            let (a, b) = (stamp(r, e[0].utc, &secs), stamp(r, e[e.len() - 1].utc, &secs));
            ui.label(style::subtle(if a == b { a } else { format!("{a} to {b}") }));
            if e.len() as u32 != c.weight {
                ui.label(style::subtle(format!("in {}", count_label(e.len() as u32, "pickup"))));
            }
        };
        if resp.hovered() {
            resp.show_tooltip_ui(show);
        }
    }

    // Notes: rings, so they differ from the points in shape as well as colour.
    let ring = th.focus;
    let ny = rect.top() + 14.0;
    const NOTE_R: f32 = 10.0;
    let events: Vec<(f32, u32)> = r.notes.iter().map(|n| (x_of(n.utc), 1)).collect();
    for (i, c) in drops::cluster(&events, 5.0, |_| NOTE_R).iter().enumerate() {
        let at = pos2(c.x, ny);
        let hit = Rect::from_center_size(at, vec2(26.0, 26.0));
        let resp = ui.interact(hit, ui.scope_id().with(("drop-note", i)), Sense::hover());
        p.circle_stroke(at, NOTE_R, Stroke::new(if resp.hovered() { 3.0 } else { 2.0 }, ring));
        if c.weight > 1 {
            p.text(at, Align2::CENTER_CENTER, c.weight.to_string(), fonts::ui_medium(11.5), th.text);
        }
        // Shown at once, without the usual tooltip delay.
        let show = |ui: &mut egui::Ui| {
            ui.set_max_width(420.0);
            for n in &r.notes[c.range.clone()] {
                ui.label(style::subtle(stamp(r, n.utc, tf)));
                ui.label(RichText::new(&n.text).color(th.text));
            }
        };
        if resp.hovered() {
            resp.show_tooltip_ui(show);
        }
    }
}

fn count_label(n: u32, what: &str) -> String {
    format!("{} {what}{}", fmt_num(n as usize), if n == 1 { "" } else { "s" })
}

/// Round step so that `max` needs at most four gridlines.
fn grid_step(max: u32) -> u32 {
    let mut base = 1u32;
    loop {
        for m in [1, 2, 5] {
            if max.div_ceil(base * m) <= 4 {
                return base * m;
            }
        }
        base = base.saturating_mul(10);
    }
}

/// Column chart of items per `bin` seconds.
fn columns(ui: &mut egui::Ui, r: &Report, bin: i64, tf: &TimeFmt) {
    let th = style::t();
    let bins = r.bins(bin);
    let max = bins.iter().copied().max().unwrap_or(0).max(1);
    let step = grid_step(max);
    let top = max.div_ceil(step) * step;
    const PLOT_H: f32 = 180.0;
    const HEAD: f32 = 18.0;
    const AXIS: f32 = 40.0;
    let font = FontId::proportional(12.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (axis, _) = ui.allocate_exact_size(vec2(AXIS, HEAD + PLOT_H + 22.0), Sense::hover());
        let base = axis.top() + HEAD + PLOT_H;
        let y_of = |v: u32| base - PLOT_H * v as f32 / top as f32;
        for v in (0..=top).step_by(step as usize) {
            let at = pos2(axis.right() - 6.0, y_of(v));
            ui.painter().text(at, Align2::RIGHT_CENTER, fmt_num(v as usize), font.clone(), th.text_dim);
        }
        let avail = ui.available_width();
        let w = (avail / bins.len() as f32).clamp(6.0, 64.0);
        egui::ScrollArea::horizontal().id_salt("drop-columns").auto_shrink([false, true]).show(ui, |ui| {
            let size = vec2((w * bins.len() as f32).max(avail), HEAD + PLOT_H + 22.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
            let clip = ui.clip_rect();
            let p = ui.painter_at(rect.intersect(clip));
            for v in (0..=top).step_by(step as usize) {
                let line = if v == 0 { th.border_strong } else { th.border };
                p.line_segment([pos2(rect.left(), y_of(v)), pos2(rect.right(), y_of(v))], Stroke::new(1.0, line));
            }
            let at = resp.hover_pos().map(|q| ((q.x - rect.left()) / w) as usize).filter(|&i| i < bins.len());
            let lo = ((clip.left() - rect.left()) / w).max(0.0) as usize;
            let hi = (((clip.right() - rect.left()) / w).max(0.0) as usize + 1).min(bins.len());
            let every = (if stamp(r, r.start, tf).len() > 9 { 112.0 } else { 74.0 } / w).ceil().max(1.0) as usize;
            for i in lo..hi {
                let x = rect.left() + w * i as f32;
                if at == Some(i) {
                    let band = Rect::from_min_max(pos2(x, y_of(top)), pos2(x + w, base));
                    p.rect_filled(band, 0, th.row_hover);
                }
                if bins[i] > 0 {
                    let col = Rect::from_min_max(pos2(x + 1.0, y_of(bins[i])), pos2(x + w - 1.0, base));
                    let round = (w * 0.3).min(4.0) as u8;
                    let round = CornerRadius { nw: round, ne: round, sw: 0, se: 0 };
                    p.rect_filled(col, round, if at == Some(i) { style::mix(th.accent_dim, th.text, 0.35) } else { th.accent_dim });
                    // Values on the columns when there's room for them.
                    if w >= 8.0 + 7.0 * bins[i].to_string().len() as f32 && bins.len() <= 30 {
                        p.text(
                            pos2(col.center().x, col.top() - 2.0),
                            Align2::CENTER_BOTTOM,
                            fmt_num(bins[i] as usize),
                            font.clone(),
                            th.text,
                        );
                    }
                }
                if i % every == 0 {
                    p.line_segment([pos2(x, base), pos2(x, base + 4.0)], Stroke::new(1.0, th.border_strong));
                    p.text(
                        pos2(x + 2.0, base + 5.0),
                        Align2::LEFT_TOP,
                        stamp(r, r.start + bin * i as i64, tf),
                        font.clone(),
                        th.text_dim,
                    );
                }
            }
            if let Some(i) = at {
                resp.on_hover_ui_at_pointer(|ui| {
                    let a = r.start + bin * i as i64;
                    ui.label(RichText::new(count_label(bins[i], "item")).font(fonts::ui_bold(14.0)).color(th.text));
                    ui.label(style::subtle(format!("{} to {}", stamp(r, a, tf), stamp(r, (a + bin).min(r.end), tf))));
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_steps_are_round() {
        assert_eq!([1, 4, 5, 9, 40, 41, 300].map(grid_step), [1, 1, 2, 5, 10, 20, 100]);
    }

    #[test]
    fn points_fit_at_their_final_size() {
        let events: Vec<(f32, u32)> = (0..400).map(|i| (i as f32 * 1.7, 1 + (i % 7 == 0) as u32 * 20)).collect();
        let (c, max) = pickup_points(&events);
        for w in c.windows(2) {
            assert!(w[1].x - w[0].x >= radius(w[0].weight, max) + radius(w[1].weight, max));
        }
        assert_eq!(c.iter().map(|c| c.weight).sum::<u32>(), events.iter().map(|e| e.1).sum::<u32>());
    }
}
