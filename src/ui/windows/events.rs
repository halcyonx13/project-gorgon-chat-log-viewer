//! Event viewer: only `[JSON:*]` lines, filterable by type and searchable.

use crate::app::{App, FilterCtx, fmt_num};
use crate::model::json_event;
use crate::model::store::{LogStore, NONE16};
use crate::ui::chat_rows::RowStyle;
use crate::ui::chat_view::ChatView;
use crate::ui::msg_rows::{MenuCaps, MenuState, MsgRows, message_menu};
use crate::ui::{fonts, style};
use crate::util::time;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, RichText};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct EventsWindow {
    pub disabled: BTreeSet<String>,
    pub counts: BTreeMap<String, usize>,
    pub search: String,
    pub rows: Vec<u32>,
    rows_sig: u64,
    pub view: Option<ChatView>,
    pub date: jiff::civil::Date,
    pub raw_mode: bool,
    /// Developer aid: select the newest event of this type.
    pub select_type: Option<String>,
}

impl EventsWindow {
    pub fn reset(&mut self) {
        let disabled = std::mem::take(&mut self.disabled);
        let raw_mode = self.raw_mode;
        *self = Self::default();
        self.disabled = disabled;
        self.raw_mode = raw_mode;
    }
}

impl App {
    fn events_rows(&mut self, store: &LogStore) {
        let sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (store.generation, &self.events.disabled, &self.events.search, &self.settings.character_filter)
                .hash(&mut h);
            h.finish()
        };
        if sig == self.events.rows_sig {
            return;
        }
        self.events.rows_sig = sig;
        let fc = FilterCtx::new(store, &self.settings, None, false);
        let needle = self.events.search.to_ascii_lowercase();
        let mut counts = BTreeMap::new();
        let mut rows = Vec::new();
        for i in 0..store.msgs.len() as u32 {
            let m = &store.msgs[i as usize];
            if m.event == NONE16 || !fc.passes(store, i) {
                continue;
            }
            let ev = store.events.name(m.event as u32).to_string();
            *counts.entry(ev.clone()).or_insert(0usize) += 1;
            if self.events.disabled.contains(&ev) {
                continue;
            }
            if !needle.is_empty() && !store.contains_ci(m, needle.as_bytes()) {
                continue;
            }
            rows.push(i);
        }
        self.events.counts = counts;
        self.events.rows = rows;
        if self.events.view.is_none() {
            let mut v = ChatView::new("events-view");
            v.scroll_to_bottom();
            self.events.view = Some(v);
        }
    }

    pub fn events_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let now = ui.input(|i| i.time);
        self.events_rows(store);
        let tf = self.time_fmt();
        let palette = self.palette().clone();
        let pc = |k: &str| style::chat_color(crate::theme::style_of(&palette, k).color32());

        egui::Panel::left("event-types")
            .resizable(true)
            .default_size(230.0)
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(12)))
            .show(ui, |ui| {
                style::heading(ui, "Event types");
                ui.add_space(4.0);
                if self.events.counts.is_empty() {
                    ui.label(style::subtle(
                        "No [JSON] events in these logs. The game started writing them in November 2026.",
                    ));
                }
                let keys: Vec<(String, usize)> = self.events.counts.iter().map(|(k, v)| (k.clone(), *v)).collect();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (k, n) in keys {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2, pc(crate::theme::event_key(&k)));
                            let mut on = !self.events.disabled.contains(&k);
                            if style::checkbox(ui, &mut on, json_event::split_camel(&k)).changed() {
                                if on {
                                    self.events.disabled.remove(&k);
                                } else {
                                    self.events.disabled.insert(k.clone());
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(style::subtle(fmt_num(n)));
                            });
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("All").clicked() {
                            self.events.disabled.clear();
                        }
                        if ui.small_button("None").clicked() {
                            self.events.disabled = self.events.counts.keys().cloned().collect();
                        }
                    });
                    ui.add_space(8.0);
                    style::checkbox(ui, &mut self.events.raw_mode, "Show raw JSON in list");
                });
            });

        let selected = self.events.view.as_ref().and_then(|v| v.selected).map(|x| x as u32);
        egui::Panel::right("event-detail")
            .resizable(true)
            .default_size(360.0)
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(12)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    match selected.and_then(|i| store.msgs.get(i as usize)) {
                        Some(m) if m.event != NONE16 => {
                            let ev = store.events.name(m.event as u32);
                            style::heading(ui, &json_event::split_camel(ev));
                            let dt = time::display_dt(time::utc_of(m.time, m.tz_off), &tf.tz);
                            ui.label(style::subtle(time::fmt_full(&dt, &tf)));
                            if let Some(a) = store.area_name(m) {
                                ui.label(style::subtle(format!("📍 {a}")));
                            }
                            ui.add_space(6.0);
                            let raw = store.text(m);
                            match json_event::parse(raw) {
                                Some(v) => {
                                    ui.label(RichText::new(json_event::summary(ev, &v)).color(pc("@ev:text")).size(15.0));
                                    ui.add_space(6.0);
                                    egui::Grid::new("ev-fields")
                                        .num_columns(2)
                                        .striped(true)
                                        .spacing([10.0, 4.0])
                                        .show(ui, |ui| {
                                            for (k, val) in json_event::ordered_fields(&v) {
                                                ui.label(RichText::new(k).color(pc("@ev:field")));
                                                ui.add(egui::Label::new(RichText::new(val).color(pc("@ev:value"))).wrap());
                                                ui.end_row();
                                            }
                                        });
                                    if let Some(body) = v.get("Body").and_then(|b| b.as_str()) {
                                        ui.add_space(8.0);
                                        egui::Frame::new()
                                            .fill(style::t().bubble)
                                            .stroke(egui::Stroke::new(1.0, style::t().border))
                                            .corner_radius(6)
                                            .inner_margin(egui::Margin::same(12))
                                            .show(ui, |ui| {
                                                let job = rich_text_job(body, ui.available_width(), style::t().bubble_text);
                                                ui.add(egui::Label::new(job).wrap());
                                            });
                                    }
                                }
                                None => {
                                    ui.label(RichText::new("Could not parse JSON").color(style::t().danger));
                                }
                            }
                            ui.add_space(8.0);
                            ui.collapsing("Raw JSON", |ui| {
                                let mut s = raw.to_string();
                                ui.add(egui::TextEdit::multiline(&mut s).code_editor().desired_width(f32::INFINITY));
                            });
                        }
                        _ => {
                            ui.label(style::subtle("Click an event to see its details."));
                        }
                    }
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_chat)).show(ui, |ui| {
            let mut jump_row = None;
            egui::Frame::new().fill(style::t().bg_raised).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("📜 Events").font(fonts::ui_bold(17.0)).color(style::t().heading));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.events.search)
                            .hint_text("Search events (item, skill, NPC…)")
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(style::subtle(format!("{} events", fmt_num(self.events.rows.len()))));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        jump_row = super::date_jump_ui(
                            ui,
                            &mut self.events.date,
                            "events-date",
                            store,
                            &self.events.rows,
                            &tf.tz,
                        );
                    });
                });
            });
            let rows = std::mem::take(&mut self.events.rows);
            let mut view = self.events.view.take().unwrap_or_else(|| ChatView::new("events-view"));
            if let Some(ty) = self.events.select_type.take() {
                let found = rows.iter().rposition(|&m| {
                    store.event_name(&store.msgs[m as usize]).map(|e| e.eq_ignore_ascii_case(&ty)).unwrap_or(false)
                });
                if let Some(r) = found {
                    view.jump_to(r, None, now);
                    view.select_single(rows[r] as u64);
                }
            }
            if std::mem::take(&mut self.latest_request) {
                view.scroll_to_bottom();
            }
            if let Some(r) = jump_row {
                view.jump_to(r, Some(rows[r] as u64), now);
            }
            {
                let rs = RowStyle {
                    store,
                    palette: &palette,
                    fonts: &self.chat_fonts,
                    timefmt: &tf,
                    show_timestamps: true,
                    show_channels: true,
                    json_summary: !self.events.raw_mode,
                    colourise: self.settings.colourise_by_channel,
                    event_viewer: true,
                };
                let src = MsgRows::new(&rows, rs, &self.bookmark_set);
                let opts = self.view_opts("No events");
                let empty = BTreeSet::new();
                let mut actions = Vec::new();
                let bms = &self.bookmark_set;
                let drop_item = self.drop_item_name();
                let res = view.show(ui, &src, &opts, &mut |ui, row| {
                    let msg = rows[row];
                    let st = MenuState {
                        highlighted: &[],
                        hidden_in_tab: &empty,
                        dimmed_channels: &empty,
                        bookmarked: bms.contains(&msg),
                        drop_item: drop_item.as_deref(),
                    };
                    message_menu(ui, store, msg, MenuCaps { tab: false, jump: true }, &st, &mut actions);
                });
                self.actions.extend(actions);
                self.note_view(&res, now);
            }
            self.events.rows = rows;
            self.events.view = Some(view);
        });
    }
}

/// Render Unity rich text (`<b>`, `<i>`, `<color=#..>`, `<size=..>`, `<h1>`, `<indent=..>`) for
/// the event viewer's text bubble. Plain text is `base` (the theme's bubble text colour); colours
/// set in the text are kept readable on the bubble.
pub fn rich_text_job(src: &str, width: f32, base: Color32) -> LayoutJob {
    let text = src.replace("\\n", "\n");
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut bold = 0i32;
    let mut italic = 0i32;
    let mut colors: Vec<Color32> = Vec::new();
    let mut sizes: Vec<f32> = Vec::new();
    let mut rest = text.as_str();
    let fmt = |bold: i32, italic: i32, colors: &Vec<Color32>, sizes: &Vec<f32>| -> TextFormat {
        let size = sizes.last().copied().unwrap_or(14.5);
        let family = match (bold > 0, italic > 0) {
            (true, true) => fonts::CHAT_BOLD_ITALIC,
            (true, false) => fonts::CHAT_BOLD,
            (false, true) => fonts::CHAT_ITALIC,
            _ => fonts::CHAT,
        };
        TextFormat {
            font_id: egui::FontId::new(size, egui::FontFamily::Name(family.into())),
            color: colors.last().copied().unwrap_or(base),
            ..Default::default()
        }
    };
    while !rest.is_empty() {
        match rest.find('<') {
            Some(0) => {
                let Some(end) = rest.find('>') else {
                    job.append(rest, 0.0, fmt(bold, italic, &colors, &sizes));
                    break;
                };
                let tag = rest[1..end].trim().to_ascii_lowercase();
                rest = &rest[end + 1..];
                match tag.as_str() {
                    "b" => bold += 1,
                    "/b" => bold -= 1,
                    "i" => italic += 1,
                    "/i" => italic -= 1,
                    "h1" => {
                        bold += 1;
                        sizes.push(20.0);
                    }
                    "h2" => {
                        bold += 1;
                        sizes.push(17.0);
                    }
                    "/h1" | "/h2" => {
                        bold -= 1;
                        sizes.pop();
                        job.append("\n", 0.0, fmt(bold, italic, &colors, &sizes));
                    }
                    "/color" => {
                        colors.pop();
                    }
                    "/size" => {
                        sizes.pop();
                    }
                    t if t.starts_with("color=") => {
                        let v = t.trim_start_matches("color=").trim_matches(['"', '\'']);
                        colors.push(parse_color(v).unwrap_or(base));
                    }
                    t if t.starts_with("size=") => {
                        let v = t.trim_start_matches("size=").trim_end_matches('%');
                        sizes.push(v.parse::<f32>().map(|s| s.clamp(9.0, 30.0)).unwrap_or(14.5));
                    }
                    t if t.starts_with("indent=") => {
                        job.append("    ", 0.0, fmt(bold, italic, &colors, &sizes));
                    }
                    _ => {}
                }
            }
            Some(i) => {
                job.append(&rest[..i], 0.0, fmt(bold, italic, &colors, &sizes));
                rest = &rest[i..];
            }
            None => {
                job.append(rest, 0.0, fmt(bold, italic, &colors, &sizes));
                break;
            }
        }
    }
    job
}

fn parse_color(v: &str) -> Option<Color32> {
    let v = v.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(v.get(i..i + 2)?, 16).ok();
    let c = match v.len() {
        6 | 8 => Color32::from_rgb(p(0)?, p(2)?, p(4)?),
        _ => match v {
            "red" => Color32::from_rgb(200, 50, 50),
            "green" => Color32::from_rgb(60, 150, 60),
            "blue" => Color32::from_rgb(70, 110, 210),
            "yellow" => Color32::from_rgb(220, 190, 40),
            "orange" => Color32::from_rgb(230, 140, 30),
            "white" => Color32::WHITE,
            "black" => Color32::BLACK,
            _ => return None,
        },
    };
    Some(style::ensure_contrast(c, style::t().bubble, 4.5))
}
