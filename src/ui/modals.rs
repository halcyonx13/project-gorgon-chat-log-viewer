//! Modal dialogs: first-run setup, a player's messages, the player picker and the tab editor.

use crate::app::{App, TabEditor};
use crate::model::channel::{self, ChannelClass, EDITOR_CHANNELS};
use crate::model::store::LogStore;
use crate::search;
use crate::ui::chat_rows::RowStyle;
use crate::ui::chat_view::ViewOpts;
use crate::ui::find::FindNav;
use crate::ui::msg_rows::{MenuCaps, MenuState, MsgRows, message_menu};
use crate::ui::{fonts, style};
use crate::util::platform;
use egui::{Key, RichText, UiBuilder};
use std::collections::BTreeSet;
use std::sync::{Arc, RwLock};

/// Escape pressed (and not needed by an open popup such as a colour picker or drop-down).
fn escape_pressed(ctx: &egui::Context) -> bool {
    !egui::Popup::is_any_open(ctx) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
}

impl App {
    pub fn setup_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let logs = self.chat_logs_dir();
        let resp = egui::Modal::new(egui::Id::unique("setup")).show(&ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("Welcome to Gorgon Chat").font(fonts::ui_bold(22.0)).color(style::t().heading));
            ui.add_space(6.0);
            ui.label("Let's find your Project Gorgon files.");
            ui.add_space(12.0);

            style::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("GorgonSettings.txt (your chat colours and tabs)").font(fonts::ui_bold(14.0)));
                match &self.gorgon {
                    Some(g) => {
                        ui.label(RichText::new(format!("✔ {}", g.path.display())).color(style::t().unread));
                    }
                    None => {
                        ui.label(RichText::new("✖ Not found in the usual places.").color(style::t().accent_bright));
                        ui.label(style::subtle(
                            "Windows: %USERPROFILE%\\AppData\\LocalLow\\Elder Game\\Project Gorgon\nLinux: ~/.config/unity3d/Elder Game/Project Gorgon (or the Steam/Proton prefix)\nmacOS: ~/Library/Application Support/Elder Game/Project Gorgon",
                        ));
                        ui.horizontal(|ui| {
                            if ui.button("📂 Find GorgonSettings.txt…").clicked() {
                                if let Some(f) = rfd::FileDialog::new().add_filter("GorgonSettings", &["txt"]).pick_file() {
                                    self.settings.gorgon_settings_path = Some(f);
                                    self.load_gorgon_settings();
                                    if let Some(g) = &self.gorgon {
                                        self.settings.tabs = crate::settings::tabs_from_game(g);
                                        self.settings.tabs_imported = true;
                                        self.tab_states.clear();
                                    }
                                    self.settings_dirty = true;
                                }
                            }
                            if ui.button("Skip — use default colours").clicked() {
                                self.settings.gorgon_settings_skipped = true;
                                self.settings_dirty = true;
                            }
                        });
                        if self.settings.gorgon_settings_skipped {
                            ui.label(style::subtle("Using Project Gorgon's default colours and tabs."));
                        }
                    }
                }
            });
            ui.add_space(8.0);
            style::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Chat logs folder").font(fonts::ui_bold(14.0)));
                match &logs {
                    Some(d) => {
                        ui.label(RichText::new(format!("✔ {}", d.display())).color(style::t().unread));
                    }
                    None => {
                        ui.label(RichText::new("✖ No ChatLogs folder found.").color(style::t().accent_bright));
                        ui.label(style::subtle("Turn on chat logging in game (Settings → GUI → Save chat logs) or choose a folder."));
                    }
                }
                if ui.button("📂 Choose chat log folder…").clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.settings.chat_logs_dir = Some(d);
                        self.settings_dirty = true;
                    }
                }
            });
            ui.add_space(12.0);
            let ready = self.chat_logs_dir().is_some() && (self.gorgon.is_some() || self.settings.gorgon_settings_skipped);
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, egui::Button::new(RichText::new("Continue").font(fonts::ui_bold(15.0))).min_size(egui::vec2(120.0, 32.0))).clicked() {
                    self.setup_open = false;
                    if self.store.is_none() && self.loading.is_none() {
                        self.start_loading(ui.ctx());
                    }
                }
                if !ready {
                    ui.label(style::subtle("Choose (or skip) the settings file and pick a chat log folder to continue."));
                }
            });
        });
        let _ = resp;
        let _ = platform::gorgon_dirs;
    }

    pub fn player_modal_ui(&mut self, ctx: &egui::Context, store_arc: &Arc<RwLock<LogStore>>, store: &LogStore) {
        let Some(mut pm) = self.player_modal.take() else { return };
        let now = ctx.input(|i| i.time);
        let screen = ctx.content_rect();
        let size = egui::vec2((screen.width() * 0.82).min(1400.0), (screen.height() * 0.8).max(300.0));
        let tf = self.time_fmt();
        let palette = self.palette().clone();
        let mut close = false;
        let mut actions = Vec::new();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            pm.find.open_and_focus();
        }
        if escape_pressed(ctx) {
            // Esc closes the find bar first, then the dialog.
            if pm.find.open {
                pm.find.open = false;
            } else {
                close = true;
            }
        }
        let mut copied = None;
        let resp = egui::Modal::new(egui::Id::unique("player-modal")).show(ctx, |ui| {
            ui.set_width(size.x);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("👁 {}'s messages", pm.name)).font(fonts::ui_bold(20.0)).color(style::t().heading),
                );
                ui.label(style::subtle(format!("{} messages across all channels", pm.rows.len())));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("✖ Close").on_hover_text("Esc").clicked() {
                        close = true;
                    }
                    if ui.button("🔎 Find (Ctrl+F)").clicked() {
                        pm.find.open_and_focus();
                    }
                });
            });
            let nav = pm.find.bar_ui(ui, &format!("{}'s messages", pm.name));
            if pm.find.update(store_arc, store, &pm.rows, self.settings.fuzzy_sensitivity, ui.ctx()) {
                if let Some(r) = pm.find.current_row() {
                    pm.view.jump_to(r, None, now);
                }
            }
            if let FindNav::Goto(r) = nav
                && r < pm.rows.len()
            {
                pm.view.jump_to(r, Some(pm.rows[r] as u64), now);
            }
            let h = size.y - 60.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(size.x, h), egui::Sense::hover());
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
            let rs = RowStyle {
                store,
                palette: &palette,
                fonts: &self.chat_fonts,
                timefmt: &tf,
                show_timestamps: true,
                show_channels: true,
                json_summary: true,
                colourise: self.settings.colourise_by_channel,
                event_viewer: false,
            };
            let mut src = MsgRows::new(&pm.rows, rs, &self.bookmark_set);
            src.find = pm.find.highlight(self.settings.fuzzy_sensitivity);
            src.current_match_row = pm.find.current_row();
            if pm.find.open && !pm.find.text.trim().is_empty() {
                src.match_rows = Some(&pm.find.matches);
            }
            let opts = ViewOpts { fade_in: None, keyboard: true, ..self.view_opts("No messages") };
            let empty = BTreeSet::new();
            let bms = &self.bookmark_set;
            let drop_item = self.drop_item_name();
            let rows = &pm.rows;
            let res = pm.view.show(&mut child, &src, &opts, &mut |ui, row| {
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
            if let Some(r) = res.double_clicked_row {
                actions.push(crate::app::Action::JumpTo(rows[r]));
            }
            if let Some(r) = res.hovered_row {
                self.hovered_msg = Some(rows[r]);
            }
            copied = res.copied;
        });
        if resp.should_close() && !pm.find.open {
            close = true;
        }
        self.note_copied(copied, now);
        // Jumping closes the modal so the user sees the message in context.
        if actions.iter().any(|a| matches!(a, crate::app::Action::JumpTo(_) | crate::app::Action::SeeAll(_))) {
            close = true;
        }
        self.actions.extend(actions);
        if !close {
            self.player_modal = Some(pm);
        }
    }

    pub fn picker_ui(&mut self, ctx: &egui::Context, store: &LogStore) {
        if !self.picker.open {
            return;
        }
        let mut close = escape_pressed(ctx);
        let mut apply = false;
        let resp = egui::Modal::new(egui::Id::unique("player-picker")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new("👥 Search by player(s)").font(fonts::ui_bold(20.0)).color(style::t().heading));
            ui.label(style::subtle(
                "Show only messages from these players. Type a name and press Enter; click a name to remove it.",
            ));
            ui.add_space(8.0);
            // Tags
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (i, t) in self.picker.tags.iter().enumerate() {
                    if style::chip(ui, t, style::t().accent_fill, style::t().on_accent_fill).on_hover_text("Click to remove").clicked() {
                        remove = Some(i);
                    }
                }
                if self.picker.tags.is_empty() {
                    ui.label(style::subtle("No players added yet."));
                }
            });
            if let Some(i) = remove {
                self.picker.tags.remove(i);
            }
            ui.add_space(6.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.picker.input)
                    .hint_text("Add player…")
                    .desired_width(f32::INFINITY)
                    .font(egui::FontId::proportional(16.0)),
            );
            if self.picker.focus {
                r.request_focus();
                self.picker.focus = false;
            }
            // Suggestions
            let q = self.picker.input.trim().to_lowercase();
            let mut suggestions: Vec<String> = Vec::new();
            if !q.is_empty() {
                let mut prefix = Vec::new();
                let mut contains = Vec::new();
                for id in store.players_by_activity() {
                    let n = &store.names_lower[id as usize];
                    let name = store.names.name(id);
                    if self.picker.tags.iter().any(|t| t.eq_ignore_ascii_case(name)) {
                        continue;
                    }
                    if n.starts_with(&q) {
                        prefix.push(name.to_string());
                    } else if n.contains(&q) {
                        contains.push(name.to_string());
                    }
                    if prefix.len() >= 8 {
                        break;
                    }
                }
                suggestions.extend(prefix);
                suggestions.extend(contains);
                suggestions.truncate(8);
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if enter {
                let pick = suggestions.first().cloned().unwrap_or_else(|| self.picker.input.trim().to_string());
                if !pick.is_empty() {
                    self.picker.tags.push(pick);
                    self.picker.input.clear();
                } else if !self.picker.tags.is_empty() {
                    apply = true;
                }
                r.request_focus();
            }
            if !suggestions.is_empty() {
                egui::Frame::new().fill(style::t().bg_deep).corner_radius(6).inner_margin(egui::Margin::same(4)).show(
                    ui,
                    |ui| {
                        ui.set_width(ui.available_width());
                        for s in &suggestions {
                            let id = store.names.get(s).unwrap_or(0);
                            let count = store.name_count.get(id as usize).copied().unwrap_or(0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(s).color(style::t().player))
                                        .right_text(style::subtle(format!("{count} msgs")))
                                        .frame(false)
                                        .min_size(egui::vec2(ui.available_width(), 24.0)),
                                )
                                .clicked()
                            {
                                self.picker.tags.push(s.clone());
                                self.picker.input.clear();
                                self.picker.focus = true;
                            }
                        }
                    },
                );
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.picker.tags.is_empty(),
                        egui::Button::new(RichText::new("🔎 Show their messages").font(fonts::ui_bold(14.5))),
                    )
                    .clicked()
                {
                    apply = true;
                }
                if ui.button("Clear").clicked() {
                    self.picker.tags.clear();
                }
                if ui.button("Cancel").on_hover_text("Esc").clicked() {
                    close = true;
                }
            });
        });
        if resp.should_close() {
            close = true;
        }
        if apply {
            let rest = search::strip_from_terms(&self.search_text);
            let froms: Vec<String> = self
                .picker
                .tags
                .iter()
                .map(|t| if t.contains(' ') { format!("from:\"{t}\"") } else { format!("from:{t}") })
                .collect();
            self.search_text = format!("{} {}", froms.join(" "), rest).trim().to_string();
            self.search_edit_time = 0.0;
            close = true;
        }
        if close {
            self.picker.open = false;
        }
    }

    pub fn tab_editor_ui(&mut self, ctx: &egui::Context, store: &LogStore) {
        let Some(mut ed) = self.tab_editor.take() else { return };
        let mut close = escape_pressed(ctx);
        let mut save = false;
        let mut delete = false;
        let resp = egui::Modal::new(egui::Id::unique("tab-editor")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Chat Tab Editor").font(fonts::ui_bold(20.0)).color(style::t().heading));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Name:").color(style::t().heading));
                ui.add(egui::TextEdit::singleline(&mut ed.tab.name).desired_width(f32::INFINITY));
            });
            let mut info = ed.tab.shows_info();
            if style::checkbox(ui, &mut info, "Show Errors and Informational Messages").changed() {
                ed.tab.set_shows_info(info);
            }
            style::checkbox(ui, &mut ed.tab.show_channel_names, "Show Channel Names");
            style::checkbox(ui, &mut ed.tab.show_timestamps, "Show Timestamps");
            style::checkbox(ui, &mut ed.tab.show_unread, "Show Unread Notification");
            style::checkbox(ui, &mut ed.tab.all_channels, "Show All Channels (like the universal Chat tab)");
            style::checkbox(ui, &mut ed.tab.bypass_universal_hide, "Bypass universal hide in this tab").on_hover_text(
                "Show this tab's channels even if they're hidden everywhere in Settings → Filtering — e.g. a Combat tab.",
            );
            ui.add_space(6.0);

            // Channel list on parchment, like the game.
            let mut keys: Vec<String> = EDITOR_CHANNELS.iter().map(|s| s.to_string()).collect();
            let mut custom: Vec<String> = Vec::new();
            for i in 0..store.channels.len() {
                let k = store.channels.key(i as u16);
                if store.channels.class(i as u16) == ChannelClass::Chat && !k.starts_with('#') {
                    custom.push(k.to_string());
                }
            }
            for k in &ed.tab.channels {
                if !k.starts_with('#') && !k.starts_with('@') && !custom.contains(k) {
                    custom.push(k.clone());
                }
            }
            custom.sort_by_key(|k| store.channels.display_name(k).to_lowercase());
            keys.extend(custom);
            keys.push(channel::KEY_JSON.to_string());
            egui::Frame::new().fill(style::t().parchment).corner_radius(4).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_enabled_ui(!ed.tab.all_channels, |ui| {
                    egui::ScrollArea::vertical().max_height(330.0).auto_shrink([false, true]).show(ui, |ui| {
                        for k in &keys {
                            let mut on = ed.tab.channels.contains(k);
                            let label = RichText::new(store.channels.display_name(k)).color(style::t().parchment_text).size(15.5);
                            let universally_hidden =
                                !ed.tab.bypass_universal_hide && self.settings.universal_hide.contains(k);
                            let r = ui.checkbox(&mut on, label);
                            let r = if universally_hidden { r.on_hover_text("Universally hidden in Settings → Filtering, so it won't show here unless you tick \"Bypass universal hide in this tab\" or un-hide it there.") } else { r };
                            if r.changed() {
                                if on {
                                    ed.tab.channels.insert(k.clone());
                                } else {
                                    ed.tab.channels.remove(k);
                                }
                            }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut ed.new_channel).hint_text("Add Channel...").desired_width(260.0));
                    let add = ui.button(RichText::new("+").font(fonts::ui_bold(16.0)).color(style::t().accent_bright)).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                    if add && !ed.new_channel.trim().is_empty() {
                        ed.tab.channels.insert(channel::normalise_key(&ed.new_channel));
                        ed.new_channel.clear();
                    }
                });
            });
            if !ed.tab.hidden_players.is_empty() {
                ui.add_space(6.0);
                ui.label(style::subtle("Players hidden in this tab (click to unhide):"));
                let mut rm = None;
                ui.horizontal_wrapped(|ui| {
                    for p in &ed.tab.hidden_players {
                        if style::chip(ui, p, style::t().chip_hidden, style::t().text).clicked() {
                            rm = Some(p.clone());
                        }
                    }
                });
                if let Some(p) = rm {
                    ed.tab.hidden_players.remove(&p);
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ed.index.is_some() && self.settings.tabs.len() > 1 && ui.button(RichText::new("🗑 Delete").color(style::t().danger)).clicked() {
                    delete = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(style::primary_button("SAVE").min_size(egui::vec2(90.0, 30.0))).clicked() {
                        save = true;
                    }
                    if ui.add(style::primary_button("CANCEL").min_size(egui::vec2(90.0, 30.0))).on_hover_text("Esc").clicked() {
                        close = true;
                    }
                });
            });
        });
        if resp.should_close() {
            close = true;
        }
        if save {
            if ed.tab.name.trim().is_empty() {
                ed.tab.name = "Tab".into();
            }
            match ed.index {
                Some(i) if i < self.settings.tabs.len() => self.settings.tabs[i] = ed.tab.clone(),
                _ => {
                    self.settings.tabs.push(ed.tab.clone());
                    self.settings.active_tab = self.settings.tabs.len() - 1;
                }
            }
            self.settings_dirty = true;
            close = true;
        }
        if delete {
            if let Some(i) = ed.index {
                let t = self.settings.tabs.remove(i);
                self.tab_states.remove(&t.id);
                self.settings.active_tab = self.settings.active_tab.min(self.settings.tabs.len() - 1);
                self.settings_dirty = true;
            }
            close = true;
        }
        if !close {
            self.tab_editor = Some(TabEditor { ..ed });
        }
    }
}
