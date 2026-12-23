//! Bookmarks list.

use crate::app::App;
use crate::model::store::LogStore;
use crate::ui::chat_rows::RowStyle;
use crate::ui::msg_rows::{MenuCaps, MenuState, message_menu};
use crate::ui::{fonts, style};
use crate::util::time;
use egui::RichText;

impl App {
    pub fn bookmarks_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let now = ui.input(|i| i.time);
        let tf = self.time_fmt();
        let palette = self.palette().clone();
        let drop_item = self.drop_item_name();
        let empty = std::collections::BTreeSet::new();
        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(14)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    style::heading(ui, "🔖 Bookmarks");
                    ui.label(style::subtle(format!(
                        "{} saved · Ctrl+B toggles · Ctrl+↑ / Ctrl+↓ moves between them in the chat",
                        self.settings.bookmarks.len()
                    )));
                });
                ui.add_space(6.0);
                if self.settings.bookmarks.is_empty() {
                    ui.label(style::subtle("Right-click any chat line and choose Bookmark."));
                    return;
                }
                // Resolve and sort chronologically.
                let mut items: Vec<(usize, Option<u32>)> = self
                    .settings
                    .bookmarks
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        let m = store
                            .file_index(&b.file)
                            .and_then(|f| store.msg_at_line(f, b.line))
                            .filter(|&m| store.msgs[m as usize].line == b.line);
                        (i, m)
                    })
                    .collect();
                items.sort_by_key(|(i, m)| (m.map(|x| x as i64).unwrap_or(-1), *i));
                let mut remove = None;
                let mut jump = None;
                let mut dirty = false;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for (bi, m) in items.iter().rev() {
                        style::card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            match m {
                                Some(mi) => {
                                    let msg = &store.msgs[*mi as usize];
                                    let utc = time::utc_of(msg.time, msg.tz_off);
                                    let dt = time::display_dt(utc, &tf.tz);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(time::fmt_full(&dt, &tf))
                                                .color(style::t().heading)
                                                .font(fonts::ui_medium(13.0)),
                                        );
                                        ui.label(style::subtle(time::relative(utc, time::now_utc())));
                                        if let Some(a) = store.area_name(msg) {
                                            ui.label(style::subtle(format!("📍 {a}")));
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.button("🗑").on_hover_text("Remove bookmark").clicked() {
                                                remove = Some(*bi);
                                            }
                                            if ui.button("↪ Show").clicked() {
                                                jump = Some(*mi);
                                            }
                                        });
                                    });
                                    let rs = RowStyle {
                                        store,
                                        palette: &palette,
                                        fonts: &self.chat_fonts,
                                        timefmt: &tf,
                                        show_timestamps: false,
                                        show_channels: true,
                                        json_summary: true,
                                        colourise: self.settings.colourise_by_channel,
                                        event_viewer: false,
                                    };
                                    let (job, _) = rs.build(msg, ui.available_width());
                                    let r = egui::Frame::new()
                                        .fill(style::t().bg_chat)
                                        .corner_radius(4)
                                        .inner_margin(egui::Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(egui::Label::new(job).wrap().selectable(false));
                                        });
                                    let r = ui.interact(r.response.rect, ui.scope_id().with(("bm", *mi)), egui::Sense::click());
                                    r.context_menu(|ui| {
                                        let st = MenuState {
                                            highlighted: &[],
                                            hidden_in_tab: &empty,
                                            dimmed_channels: &empty,
                                            bookmarked: true,
                                            drop_item: drop_item.as_deref(),
                                        };
                                        let caps = MenuCaps { tab: false, jump: true };
                                        message_menu(ui, store, *mi, caps, &st, &mut actions);
                                    });
                                }
                                None => {
                                    let b = &self.settings.bookmarks[*bi];
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("Missing: {} line {}", b.file, b.line + 1))
                                                .color(style::t().danger),
                                        );
                                        if ui.button("🗑").clicked() {
                                            remove = Some(*bi);
                                        }
                                    });
                                }
                            }
                            let b = &mut self.settings.bookmarks[*bi];
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut b.note)
                                    .hint_text("Add a note…")
                                    .desired_width(f32::INFINITY),
                            );
                            if r.changed() {
                                dirty = true;
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
                self.actions.append(&mut actions);
                if dirty {
                    self.settings_dirty = true;
                }
                if let Some(i) = remove {
                    self.settings.bookmarks.remove(i);
                    self.settings_dirty = true;
                    self.bookmark_gen = 0;
                }
                if let Some(m) = jump {
                    self.jump_to_message(store, m, now);
                }
            });
    }
}
