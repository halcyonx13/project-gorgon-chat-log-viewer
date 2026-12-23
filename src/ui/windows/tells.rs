//! Tells inbox: every private conversation, grouped by the other player.

use crate::app::{App, FilterCtx};
use crate::model::channel::ChannelClass;
use crate::model::parser::flags;
use crate::model::store::{LogStore, NONE};
use crate::ui::chat_rows::RowStyle;
use crate::ui::chat_view::ChatView;
use crate::ui::find::{FindNav, FindState};
use crate::ui::msg_rows::{MenuCaps, MenuState, MsgRows, message_menu};
use crate::ui::{fonts, style};
use crate::util::time;
use egui::RichText;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, RwLock};

pub struct Partner {
    pub id: u32,
    pub name: String,
    pub count: usize,
    pub last_utc: i64,
    pub last_msg: u32,
    pub system: bool,
}

#[derive(Default)]
pub struct TellsWindow {
    pub select_name: Option<String>,
    pub sort_alpha: bool,
    pub filter: String,
    pub selected: Option<u32>,
    pub partners: Vec<Partner>,
    partners_sig: u64,
    pub rows: Vec<u32>,
    rows_sig: u64,
    pub view: Option<ChatView>,
    pub find: FindState,
    pub date: jiff::civil::Date,
}

impl TellsWindow {
    pub fn reset(&mut self) {
        let sort_alpha = self.sort_alpha;
        *self = Self::default();
        self.sort_alpha = sort_alpha;
    }
}

impl App {
    fn rebuild_partners(&mut self, store: &LogStore) {
        let sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (store.generation, &self.settings.perma_hidden, &self.settings.character_filter).hash(&mut h);
            h.finish()
        };
        if sig == self.tells.partners_sig {
            return;
        }
        self.tells.partners_sig = sig;
        let fc = FilterCtx::new(store, &self.settings, None, false);
        let mut map: HashMap<u32, Partner> = HashMap::new();
        for (i, m) in store.msgs.iter().enumerate() {
            if store.channels.class(m.channel) != ChannelClass::Tell || m.partner == NONE {
                continue;
            }
            if !fc.passes(store, i as u32) {
                continue;
            }
            let utc = time::utc_of(m.time, m.tz_off);
            let e = map.entry(m.partner).or_insert_with(|| Partner {
                id: m.partner,
                name: store.names.name(m.partner).to_string(),
                count: 0,
                last_utc: utc,
                last_msg: i as u32,
                system: m.has(flags::SYSTEM) && !m.has(flags::PIGEON),
            });
            e.count += 1;
            e.last_utc = utc;
            e.last_msg = i as u32;
        }
        self.tells.partners = map.into_values().collect();
        self.tells.rows_sig = 0;
    }

    fn rebuild_conversation(&mut self, store: &LogStore) {
        let Some(p) = self.tells.selected else {
            self.tells.rows.clear();
            return;
        };
        let sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (p, store.generation, &self.settings.character_filter).hash(&mut h);
            h.finish()
        };
        if sig == self.tells.rows_sig {
            return;
        }
        let first_build = self.tells.rows_sig == 0 || self.tells.rows.is_empty();
        self.tells.rows_sig = sig;
        let fc = FilterCtx::new(store, &self.settings, None, false);
        self.tells.rows = (0..store.msgs.len() as u32)
            .filter(|&i| {
                let m = &store.msgs[i as usize];
                m.partner == p && store.channels.class(m.channel) == ChannelClass::Tell && fc.passes(store, i)
            })
            .collect();
        if first_build {
            let mut v = ChatView::new(("tells", p));
            v.scroll_to_bottom();
            self.tells.view = Some(v);
        }
    }

    pub fn tells_ui(&mut self, ui: &mut egui::Ui, store_arc: &Arc<RwLock<LogStore>>, store: &LogStore) {
        let now = ui.input(|i| i.time);
        self.rebuild_partners(store);
        if let Some(name) = self.tells.select_name.take() {
            if let Some(p) = self.tells.partners.iter().find(|p| p.name.eq_ignore_ascii_case(&name)) {
                self.tells.selected = Some(p.id);
                self.tells.rows_sig = 0;
                self.tells.rows.clear();
            } else {
                self.toast(format!("No tells with {name}"), false, now);
            }
        }
        if self.tells.sort_alpha {
            self.tells.partners.sort_by_key(|p| p.name.to_lowercase());
        } else {
            self.tells.partners.sort_by(|a, b| b.last_utc.cmp(&a.last_utc));
        }
        let ctx = ui.ctx().clone();
        let mut ctrl_f = false;
        if !self.modal_open() {
            ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::COMMAND, egui::Key::F) {
                    ctrl_f = true;
                }
            });
        }
        if ctrl_f {
            self.tells.find.open_and_focus();
        }

        egui::Panel::left("tell-partners")
            .resizable(true)
            .default_size(270.0)
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    style::heading(ui, "Conversations");
                    ui.label(style::subtle(format!("{}", self.tells.partners.len())));
                });
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tells.sort_alpha, false, "🕑 Recent");
                    ui.selectable_value(&mut self.tells.sort_alpha, true, "🔤 A–Z");
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.tells.filter)
                        .hint_text("Filter players…")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(4.0);
                let filter = self.tells.filter.to_lowercase();
                let list: Vec<usize> = (0..self.tells.partners.len())
                    .filter(|&i| filter.is_empty() || self.tells.partners[i].name.to_lowercase().contains(&filter))
                    .collect();
                let row_h = 46.0;
                let nowu = time::now_utc();
                let mut clicked = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                    ui,
                    row_h,
                    list.len(),
                    |ui, range| {
                        for li in range {
                            let p = &self.tells.partners[list[li]];
                            let selected = self.tells.selected == Some(p.id);
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::click());
                            let fill = if selected {
                                style::t().accent_fill_dim
                            } else if resp.hovered() {
                                style::t().bg_raised
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(rect.shrink(1.0), 5, fill);
                            if selected {
                                ui.painter().rect_stroke(
                                    rect.shrink(1.0),
                                    5,
                                    egui::Stroke::new(1.0, style::t().accent_dim),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let name_col = if p.system { style::t().accent } else { style::t().player };
                            ui.painter().text(
                                rect.min + egui::vec2(10.0, 6.0),
                                egui::Align2::LEFT_TOP,
                                &p.name,
                                fonts::ui_bold(14.5),
                                name_col,
                            );
                            ui.painter().text(
                                egui::pos2(rect.right() - 8.0, rect.top() + 7.0),
                                egui::Align2::RIGHT_TOP,
                                time::relative(p.last_utc, nowu),
                                egui::FontId::proportional(11.5),
                                style::t().text_faint,
                            );
                            let m = &store.msgs[p.last_msg as usize];
                            let mut snippet: String = store.text(m).replace(['\r', '\n'], " ");
                            if m.has(flags::OUTGOING) {
                                snippet = format!("You: {snippet}");
                            }
                            let snippet: String = snippet.chars().take(80).collect();
                            let clip =
                                egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - 40.0, rect.bottom()));
                            let galley =
                                ui.painter().layout_no_wrap(snippet, egui::FontId::proportional(12.0), style::t().text_dim);
                            let fade_w = 24.0;
                            ui.painter().with_clip_rect(clip).galley(
                                rect.min + egui::vec2(10.0, 26.0),
                                galley.clone(),
                                style::t().text_dim,
                            );
                            if rect.min.x + 10.0 + galley.size().x > clip.right() {
                                // Soft fade at the clip edge.
                                let bg = if selected {
                                    style::t().accent_fill_dim
                                } else if resp.hovered() {
                                    style::t().bg_raised
                                } else {
                                    style::t().bg_panel
                                };
                                let mut mesh = egui::Mesh::default();
                                let r2 = egui::Rect::from_min_max(
                                    egui::pos2(clip.right() - fade_w, rect.top() + 24.0),
                                    egui::pos2(clip.right(), rect.bottom() - 2.0),
                                );
                                mesh.colored_vertex(r2.left_top(), bg.gamma_multiply(0.0));
                                mesh.colored_vertex(r2.right_top(), bg);
                                mesh.colored_vertex(r2.left_bottom(), bg.gamma_multiply(0.0));
                                mesh.colored_vertex(r2.right_bottom(), bg);
                                mesh.add_triangle(0, 1, 2);
                                mesh.add_triangle(1, 2, 3);
                                ui.painter().add(egui::Shape::mesh(mesh));
                            }
                            ui.painter().text(
                                egui::pos2(rect.right() - 8.0, rect.top() + 26.0),
                                egui::Align2::RIGHT_TOP,
                                format!("{}", p.count),
                                egui::FontId::proportional(11.5),
                                style::t().accent_dim,
                            );
                            if resp.clicked() {
                                clicked = Some(p.id);
                            }
                        }
                    },
                );
                if let Some(id) = clicked {
                    if self.tells.selected != Some(id) {
                        self.tells.date = jiff::civil::Date::default();
                        self.tells.selected = Some(id);
                        self.tells.rows_sig = 0;
                        self.tells.rows.clear();
                    }
                }
            });

        self.rebuild_conversation(store);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_chat)).show(ui, |ui| {
            let Some(p) = self.tells.selected else {
                ui.centered_and_justified(|ui| ui.label(style::subtle("Choose a conversation on the left")));
                return;
            };
            let name = store.names.name(p).to_string();
            let tf = self.time_fmt();
            let mut jump_row = None;
            egui::Frame::new().fill(style::t().bg_raised).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("✉ {name}")).font(fonts::ui_bold(17.0)).color(style::t().heading));
                    ui.label(style::subtle(format!("{} messages", self.tells.rows.len())));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("🔎 Search these tells").clicked() {
                            self.tells.find.open_and_focus();
                        }
                        jump_row = super::date_jump_ui(
                            ui,
                            &mut self.tells.date,
                            "tells-date",
                            store,
                            &self.tells.rows,
                            &tf.tz,
                        );
                    });
                });
            });
            if self.tells.view.is_none() {
                let mut v = ChatView::new(("tells", p));
                v.scroll_to_bottom();
                self.tells.view = Some(v);
            }
            let latest = std::mem::take(&mut self.latest_request);
            let palette = self.palette().clone();
            let opts = self.view_opts("No tells");
            let rows = &self.tells.rows;
            let view = self.tells.view.as_mut().unwrap();
            if latest {
                view.scroll_to_bottom();
            }
            if let Some(r) = jump_row {
                view.jump_to(r, Some(rows[r] as u64), now);
            }
            let nav = self.tells.find.bar_ui(ui, "these tells");
            if self.tells.find.update(store_arc, store, rows, self.settings.fuzzy_sensitivity, ui.ctx()) {
                if let Some(r) = self.tells.find.current_row() {
                    view.jump_to(r, None, now);
                }
            }
            if let FindNav::Goto(r) = nav
                && r < rows.len()
            {
                view.jump_to(r, Some(rows[r] as u64), now);
            }
            let rs = RowStyle {
                store,
                palette: &palette,
                fonts: &self.chat_fonts,
                timefmt: &tf,
                show_timestamps: true,
                show_channels: false,
                json_summary: true,
                colourise: self.settings.colourise_by_channel,
                event_viewer: false,
            };
            let mut src = MsgRows::new(rows, rs, &self.bookmark_set);
            src.find = self.tells.find.highlight(self.settings.fuzzy_sensitivity);
            src.current_match_row = self.tells.find.current_row();
            if self.tells.find.open && !self.tells.find.text.trim().is_empty() {
                src.match_rows = Some(&self.tells.find.matches);
            }
            let empty = BTreeSet::new();
            let mut actions = Vec::new();
            let bms = &self.bookmark_set;
            let drop_item = self.settings.drops.item.clone();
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
        });
    }
}
