//! Settings window.

use crate::app::App;
use crate::model::channel::{self, ChannelClass};
use crate::model::store::LogStore;
use crate::settings::{ColorScheme, FontChoice, LiveAnim};
use crate::theme::{self, ChatStyle};
use crate::ui::chat_rows::RowStyle;
use crate::ui::{fonts, style};
use crate::util::{platform, time};
use egui::{Color32, RichText};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Section {
    #[default]
    General,
    Appearance,
    Colours,
    Highlights,
    Filtering,
    Search,
    Files,
}

impl Section {
    const ALL: [Section; 7] = [
        Section::General,
        Section::Appearance,
        Section::Colours,
        Section::Highlights,
        Section::Filtering,
        Section::Search,
        Section::Files,
    ];
    fn label(self) -> &'static str {
        match self {
            Section::General => "⚙  General",
            Section::Appearance => "🖊  Appearance",
            Section::Colours => "🎨  Chat colours",
            Section::Highlights => "✨  Highlights",
            Section::Filtering => "🚫  Filtering",
            Section::Search => "🔎  Search",
            Section::Files => "💾  Files & backup",
        }
    }
}

#[derive(Default)]
pub struct SettingsWindow {
    pub section: Section,
    pub font_filter: String,
    pub tz_filter: String,
    pub new_perma: String,
    /// UI scale while the slider is being dragged (applied on release).
    pub pending_scale: Option<f32>,
    pub new_scheme_name: String,
    /// (old name, edited name) while renaming a saved colour scheme.
    pub renaming: Option<(String, String)>,
}

impl App {
    pub fn settings_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        egui::Panel::left("settings-nav")
            .exact_size(190.0)
            .frame(egui::Frame::new().fill(style::t().bg_deep).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.add_space(4.0);
                for s in Section::ALL {
                    let sel = self.settings_win.section == s;
                    let b = egui::Button::new(RichText::new(s.label()).size(14.5).color(if sel {
                        style::t().page_tab_active
                    } else {
                        style::t().text
                    }))
                    .selected(sel)
                    .min_size(egui::vec2(170.0, 30.0));
                    if ui.add(b).clicked() {
                        self.settings_win.section = s;
                    }
                }
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(18)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // Any change made on this page is saved.
                    let before = serde_json::to_string(&self.settings).unwrap_or_default();
                    match self.settings_win.section {
                        Section::General => self.settings_general(ui),
                        Section::Appearance => self.settings_appearance(ui),
                        Section::Colours => self.settings_colours(ui, store),
                        Section::Highlights => self.settings_highlights(ui),
                        Section::Filtering => self.settings_filtering(ui, store),
                        Section::Search => self.settings_search(ui),
                        Section::Files => self.settings_files(ui),
                    }
                    if serde_json::to_string(&self.settings).unwrap_or_default() != before {
                        self.settings_dirty = true;
                    }
                });
            });
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        style::heading(ui, "Chat logs location");
        let dir = self.chat_logs_dir();
        ui.label(
            RichText::new(dir.as_ref().map(|d| d.display().to_string()).unwrap_or_else(|| "Not found".into()))
                .color(style::t().text),
        );
        if self.settings.chat_logs_dir.is_some() {
            ui.label(style::subtle("Custom folder (another archive)."));
        } else {
            ui.label(style::subtle("The game's default ChatLogs folder."));
        }
        ui.horizontal(|ui| {
            if ui.button("📂 Open another chat log folder…").clicked() {
                if let Some(d) =
                    rfd::FileDialog::new().set_title("Choose a folder containing Chat-YY-MM-DD.log files").pick_folder()
                {
                    self.settings.chat_logs_dir = Some(d);
                    self.settings_dirty = true;
                    self.start_loading(ui.ctx());
                }
            }
            if ui
                .add_enabled(self.settings.chat_logs_dir.is_some(), egui::Button::new("↺ Reset to default location"))
                .clicked()
            {
                self.settings.chat_logs_dir = None;
                self.settings_dirty = true;
                self.start_loading(ui.ctx());
            }
            if ui.button("⟳ Reload").clicked() {
                self.start_loading(ui.ctx());
            }
        });
        ui.add_space(14.0);

        style::heading(ui, "GorgonSettings.txt");
        match &self.gorgon {
            Some(g) => {
                ui.label(RichText::new(g.path.display().to_string()).color(style::t().text));
                ui.label(style::subtle(format!(
                    "{} chat colour preferences · {} chat tabs",
                    g.colors.len(),
                    g.tabs.len()
                )));
            }
            None => {
                ui.label(
                    RichText::new("Not loaded — using Project Gorgon default colours").color(style::t().accent_bright),
                );
                if let Some(e) = &self.gorgon_error {
                    ui.label(RichText::new(e).color(style::t().danger));
                }
            }
        }
        ui.horizontal(|ui| {
            if ui.button("📂 Choose file…").clicked() {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("GorgonSettings", &["txt"])
                    .set_title("Find GorgonSettings.txt")
                    .pick_file()
                {
                    self.settings.gorgon_settings_path = Some(f);
                    self.settings.gorgon_settings_skipped = false;
                    self.load_gorgon_settings();
                    self.settings_dirty = true;
                }
            }
            if ui.button("🔍 Auto-detect").clicked() {
                self.settings.gorgon_settings_path = None;
                self.load_gorgon_settings();
                self.settings_dirty = true;
            }
            if ui
                .add_enabled(self.gorgon.is_some(), egui::Button::new("📥 Re-import chat tabs from game"))
                .on_hover_text("Replaces your tabs with the game's current chat tabs")
                .clicked()
            {
                if let Some(g) = &self.gorgon {
                    let mut tabs = crate::settings::tabs_from_game(g);
                    for t in &mut tabs {
                        t.id = self.settings.new_tab_id();
                    }
                    self.settings.tabs = tabs;
                    self.settings.active_tab = 0;
                    self.tab_states.clear();
                    self.settings_dirty = true;
                }
            }
        });
        ui.add_space(14.0);

        style::heading(ui, "Live updates");
        style::checkbox(ui, &mut self.settings.live_update, "Live update (follow the game as it writes new chat)");
        style::checkbox(
            ui,
            &mut self.settings.auto_scroll,
            "Auto-scroll: keep showing the newest messages while scrolled to the bottom",
        );
        ui.label(style::subtle(
            "When you're scrolled up, or auto-scroll is off, a \"Latest messages\" button appears in the status bar.",
        ));
        ui.add_space(6.0);
        style::checkbox(ui, &mut self.settings.animations, "Animation effects (new messages, smooth jumps, flashes, tab fades)");
        ui.add_enabled_ui(self.settings.animations, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("New messages:");
                for a in LiveAnim::ALL {
                    style::radio_value(ui, &mut self.settings.live_anim, a, a.label());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Speed:");
                ui.add(
                    egui::Slider::new(&mut self.settings.live_anim_duration, 0.15..=2.0)
                        .step_by(0.05)
                        .custom_formatter(|v, _| format!("{v:.2} s")),
                )
                .on_hover_text("How long each animation takes. Lower is faster.");
                if ui.button("↺ Default").clicked() {
                    self.settings.live_anim_duration = 0.45;
                    self.settings.live_anim = LiveAnim::GlideFade;
                }
            });
        });
        ui.add_space(14.0);

        style::heading(ui, "Chat tabs");
        style::checkbox(ui, &mut self.settings.show_area_dividers, "Show login and area changes in tabs");
        style::checkbox(ui, &mut self.settings.show_day_separators, "Show a date heading when the day changes");
        ui.add_space(14.0);

        style::heading(ui, "Drop rate calculator");
        ui.horizontal(|ui| {
            ui.label("Look for farming sessions in the last");
            ui.add(egui::DragValue::new(&mut self.settings.drops.session_days).range(1..=3650).suffix(" days"));
            if ui.button("↺ Default").clicked() {
                self.settings.drops.session_days = crate::settings::DropSettings::default().session_days;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Start a new farming session after");
            ui.add(egui::DragValue::new(&mut self.settings.drops.gap_minutes).range(1..=1440).suffix(" minutes"));
            ui.label("without collecting the item");
            if ui.button("↺ Default").clicked() {
                self.settings.drops.gap_minutes = crate::settings::DropSettings::default().gap_minutes;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Hide farming sessions shorter than");
            ui.add(egui::DragValue::new(&mut self.settings.drops.min_block_minutes).range(0..=1440).suffix(" minutes"));
            if ui.button("↺ Default").clicked() {
                self.settings.drops.min_block_minutes = crate::settings::DropSettings::default().min_block_minutes;
            }
        });
    }

    fn settings_appearance(&mut self, ui: &mut egui::Ui) {
        style::heading(ui, "Theme");
        let current = style::find_theme(&self.settings.ui_theme);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 12.0);
            for e in style::themes() {
                if theme_card(ui, &e, theme::norm(&e.name) == theme::norm(&current.name)).clicked() {
                    self.settings.ui_theme = e.name.clone();
                }
            }
        });
        ui.label(style::subtle(&current.description));
        ui.horizontal(|ui| {
            if ui.button("📂 Open the ui-themes folder").clicked() {
                let d = style::themes_dir();
                let _ = std::fs::create_dir_all(&d);
                platform::show_in_file_manager(&d.join(style::TEMPLATE_FILE));
            }
            let designer = crate::util::platform::beside_exe(if cfg!(windows) {
                "gorgon-theme-designer.exe"
            } else {
                "gorgon-theme-designer"
            });
            if designer.exists() && ui.button("🎨 Open the theme designer").clicked() {
                if let Err(e) = std::process::Command::new(&designer).arg(&current.name).spawn() {
                    let now = ui.input(|i| i.time);
                    self.toast(format!("Couldn't start the theme designer: {e}"), true, now);
                }
            }
        });
        ui.label(style::subtle(
            "Themes are JSON files in the ui-themes folder beside the program; edits there (or saves from the designer) show up here straight away.",
        ));
        if !style::t().dark {
            ui.label(style::subtle(
                "Light themes darken chat colours automatically so every channel stays readable.",
            ));
        }
        ui.add_space(14.0);

        style::heading(ui, "Interface scale");
        ui.horizontal(|ui| {
            let mut v = self.settings_win.pending_scale.unwrap_or(self.settings.ui_scale);
            let r = ui.add(
                egui::Slider::new(&mut v, 0.6..=2.5).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
            );
            if r.dragged() {
                self.settings_win.pending_scale = Some(v);
            } else if r.drag_stopped() || r.changed() || self.settings_win.pending_scale.is_some() {
                // Applied when the mouse button is released (or on click / typing).
                self.settings.ui_scale = v;
                self.settings_win.pending_scale = None;
            }
            if ui.button("Reset").clicked() {
                self.settings.ui_scale = 1.0;
                self.settings_win.pending_scale = None;
            }
        });
        ui.label(style::subtle("Ctrl + / Ctrl − / Ctrl 0 also zoom the whole interface; Ctrl + mouse wheel over the chat changes the chat font size."));
        ui.add_space(14.0);

        style::heading(ui, "Chat log font");
        let current = match &self.settings.chat_font {
            FontChoice::Default => "Fira Sans (default)".to_string(),
            FontChoice::System(f) => f.clone(),
            FontChoice::File(p) => p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        };
        ui.horizontal(|ui| {
            ui.label("Font:");
            ui.label(RichText::new(&current).color(style::t().accent_bright));
        });
        ui.horizontal(|ui| {
            ui.label("Size:");
            ui.add(egui::Slider::new(&mut self.settings.chat_font_size, 9.0..=40.0).step_by(0.5).suffix(" px"));
            if ui.button("↺ Reset font & size").clicked() {
                self.settings.chat_font = FontChoice::Default;
                self.settings.chat_font_size = 16.0;
                self.fonts_dirty = true;
                self.settings_dirty = true;
            }
        });
        ui.horizontal(|ui| {
            if ui.button("📂 Use a font file (.ttf / .otf)…").clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("Fonts", &["ttf", "otf", "ttc"]).pick_file() {
                    self.settings.chat_font = FontChoice::File(f);
                    self.fonts_dirty = true;
                    self.settings_dirty = true;
                }
            }
        });
        ui.add_space(4.0);
        ui.label(style::subtle("Or pick an installed font:"));
        ui.add(
            egui::TextEdit::singleline(&mut self.settings_win.font_filter)
                .hint_text("Filter fonts…")
                .desired_width(300.0),
        );
        if self.system_fonts.is_none() {
            self.system_fonts = Some(fonts::system_families());
        }
        let filter = self.settings_win.font_filter.to_lowercase();
        let list: Vec<String> = self
            .system_fonts
            .as_ref()
            .unwrap()
            .iter()
            .filter(|f| filter.is_empty() || f.to_lowercase().contains(&filter))
            .cloned()
            .collect();
        egui::Frame::new().fill(style::t().bg_deep).corner_radius(6).inner_margin(egui::Margin::same(6)).show(
            ui,
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("fontlist")
                    .max_height(180.0)
                    .auto_shrink([false, true])
                    .show_rows(ui, 22.0, list.len(), |ui, range| {
                        for i in range {
                            let f = &list[i];
                            let sel = matches!(&self.settings.chat_font, FontChoice::System(s) if s == f);
                            if ui.selectable_label(sel, f).clicked() {
                                self.settings.chat_font = FontChoice::System(f.clone());
                                self.fonts_dirty = true;
                                self.settings_dirty = true;
                            }
                        }
                    });
            },
        );
        if let Some(e) = &self.font_error {
            ui.label(RichText::new(e).color(style::t().danger));
        }
        ui.add_space(14.0);

        style::heading(ui, "Timestamps");
        ui.horizontal(|ui| {
            style::radio_value(ui, &mut self.settings.hour12, true, "12-hour (1:16 PM)");
            style::radio_value(ui, &mut self.settings.hour12, false, "24-hour (13:16)");
            style::checkbox(ui, &mut self.settings.show_seconds, "Show seconds");
        });
        ui.add_space(6.0);
        ui.label("Time zone:");
        let cur = self.settings.timezone.clone().unwrap_or_else(|| format!("Local time ({})", time::local_tz_name()));
        ui.label(RichText::new(&cur).color(style::t().accent_bright));
        ui.label(style::subtle(
            "Log timestamps are converted using the timezone offset the game records at each login.",
        ));
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.settings_win.tz_filter)
                    .hint_text("Search time zones (e.g. London, New_York)…")
                    .desired_width(300.0),
            );
            if ui.button("Use local time").clicked() {
                self.settings.timezone = None;
            }
        });
        let tzf = self.settings_win.tz_filter.to_lowercase();
        if !tzf.is_empty() {
            let zones: Vec<&str> = chrono_tz::TZ_VARIANTS
                .iter()
                .map(|z| z.name())
                .filter(|n| n.to_lowercase().contains(&tzf))
                .take(60)
                .collect();
            egui::Frame::new().fill(style::t().bg_deep).corner_radius(6).inner_margin(egui::Margin::same(6)).show(
                ui,
                |ui| {
                    egui::ScrollArea::vertical().id_salt("tzlist").max_height(160.0).show(ui, |ui| {
                        for z in zones {
                            if ui.selectable_label(self.settings.timezone.as_deref() == Some(z), z).clicked() {
                                self.settings.timezone = Some(z.to_string());
                            }
                        }
                    });
                },
            );
        }
    }

    /// The selected scheme's index, if it is a file the user may edit.
    fn editable_scheme(&self) -> Option<usize> {
        match &self.settings.scheme {
            ColorScheme::File(n) => self.scheme_index(n).filter(|&i| !theme::is_builtin_scheme(&self.schemes[i].name)),
            _ => None,
        }
    }

    fn scheme_label(&self) -> String {
        match &self.settings.scheme {
            ColorScheme::File(n) => n.clone(),
            _ => "My game colours".into(),
        }
    }

    fn settings_colours(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let now = ui.input(|i| i.time);
        style::heading(ui, "Colour scheme");
        ui.label(style::subtle(format!(
            "Schemes are JSON files in {} (see _TEMPLATE.json there). The built-in ones can't be changed here: save a copy to edit it.",
            theme::schemes_dir().display()
        )));
        ui.add_space(4.0);
        let mut choose: Option<ColorScheme> = None;
        egui::Grid::new("schemes").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.add_enabled_ui(self.gorgon.is_some(), |ui| {
                if style::radio(ui, self.settings.scheme == ColorScheme::Game, "My game colours (GorgonSettings.txt)")
                    .clicked()
                {
                    choose = Some(ColorScheme::Game);
                }
            });
            ui.label(style::subtle("The colours you chose in game"));
            ui.end_row();
            for s in &self.schemes {
                let sel = matches!(&self.settings.scheme, ColorScheme::File(n) if theme::norm(n) == theme::norm(&s.name));
                let label = if theme::is_builtin_scheme(&s.name) { s.name.clone() } else { format!("★ {}", s.name) };
                if style::radio(ui, sel, label).clicked() {
                    choose = Some(ColorScheme::File(s.name.clone()));
                }
                ui.label(style::subtle(&s.description));
                ui.end_row();
            }
        });
        if let Some(c) = choose {
            self.settings.scheme = c;
            self.settings_win.renaming = None;
        }
        if self.gorgon.is_none() {
            ui.label(style::subtle(
                "Your game colours are unavailable because GorgonSettings.txt wasn't loaded (see General).",
            ));
        }
        ui.horizontal(|ui| {
            if ui.button("📂 Open the chat-themes folder").clicked() {
                let d = theme::schemes_dir();
                let _ = std::fs::create_dir_all(&d);
                platform::show_in_file_manager(&d.join(theme::TEMPLATE_FILE));
            }
            if ui.button("⟳ Reload the files").on_hover_text("Changes made in the folder are picked up automatically too").clicked() {
                self.reload_schemes(now);
            }
        });
        ui.add_space(6.0);

        // Copy / rename / delete.
        let editable = self.editable_scheme();
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.settings_win.new_scheme_name)
                    .hint_text("Name for a copy of these colours…")
                    .desired_width(240.0),
            );
            let name = self.settings_win.new_scheme_name.trim().to_string();
            let taken = self.scheme_index(&name).is_some() || theme::norm(&name).is_empty();
            let r = ui.add_enabled(!taken, egui::Button::new("✚ Save as a new scheme"));
            let r = if taken && !name.is_empty() { r.on_disabled_hover_text("There's already a scheme with that name") } else { r };
            if r.clicked() {
                let mut s = theme::ChatScheme {
                    name: name.clone(),
                    description: format!("Based on {}", self.scheme_label()),
                    palette: self.palette().clone(),
                    file: None,
                };
                theme::complete(&mut s.palette);
                if !self.no_save {
                    if let Err(e) = theme::save_scheme(&theme::schemes_dir(), &mut s) {
                        self.toast(e, true, now);
                    }
                }
                self.schemes.push(s);
                self.settings.scheme = ColorScheme::File(name);
                self.settings_win.new_scheme_name.clear();
            }
            if let Some(i) = editable {
                if ui.button("✏ Rename").clicked() {
                    let n = self.schemes[i].name.clone();
                    self.settings_win.renaming = Some((n.clone(), n));
                }
                if ui
                    .button(RichText::new("🗑 Delete").color(style::t().danger))
                    .on_hover_text("The file is kept in the chat-themes folder as _deleted-….json")
                    .clicked()
                {
                    let s = self.schemes.remove(i);
                    if let (Some(f), false) = (&s.file, self.no_save) {
                        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                        let to = f.with_file_name(format!("_deleted-{}-{stamp}.json", theme::norm(&s.name)));
                        if let Err(e) = std::fs::rename(f, &to) {
                            self.toast(format!("Couldn't remove {}: {e}", f.display()), true, now);
                        }
                    }
                    self.settings.scheme = ColorScheme::File(theme::BUILTIN_SCHEMES[0].into());
                    self.toast(format!("Deleted the \"{}\" colour scheme", s.name), false, now);
                }
            }
        });
        if let Some((old, mut new)) = self.settings_win.renaming.clone() {
            let mut done = false;
            ui.horizontal(|ui| {
                ui.label("New name:");
                let te = ui.add(egui::TextEdit::singleline(&mut new).desired_width(220.0));
                te.request_focus();
                let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("✔ Save name").clicked() || enter {
                    done = true;
                }
                if ui.button("Cancel").clicked() {
                    self.settings_win.renaming = None;
                }
            });
            if self.settings_win.renaming.is_some() {
                self.settings_win.renaming = Some((old.clone(), new.clone()));
            }
            if done {
                let new = new.trim().to_string();
                let clash = self.scheme_index(&new).map(|j| theme::norm(&self.schemes[j].name) != theme::norm(&old));
                if !theme::norm(&new).is_empty() && clash != Some(true) && !theme::is_builtin_scheme(&new) {
                    if let Some(i) = self.scheme_index(&old) {
                        let dir = theme::schemes_dir();
                        let s = &mut self.schemes[i];
                        let old_file = s.file.take();
                        s.name = new.clone();
                        if !self.no_save {
                            match theme::save_scheme(&dir, s) {
                                Ok(()) => {
                                    if let Some(f) = old_file.filter(|f| Some(f) != s.file.as_ref()) {
                                        let _ = std::fs::remove_file(f);
                                    }
                                }
                                Err(e) => self.toast(e, true, now),
                            }
                        }
                        self.settings.scheme = ColorScheme::File(new);
                    }
                }
                self.settings_win.renaming = None;
            }
        }
        ui.add_space(10.0);

        style::checkbox(ui, &mut self.settings.colourise_by_channel, "Colourise lines by channel").on_hover_text(
            "Gives the timestamp, tag, name, text and links of each line its channel's hue, keeping each part's own saturation and brightness",
        );
        ui.add_space(10.0);

        // Preview.
        style::heading(ui, "Preview");
        let tf = self.time_fmt();
        let palette = self.palette().clone();
        let sample: Vec<u32> = sample_messages(store);
        egui::Frame::new().fill(style::t().bg_chat).corner_radius(6).inner_margin(egui::Margin::same(10)).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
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
                for m in sample {
                    let (job, _) = rs.build(&store.msgs[m as usize], ui.available_width());
                    ui.add(egui::Label::new(job).wrap());
                }
            },
        );
        ui.add_space(12.0);

        style::heading(ui, "Colours");
        let editable = self.editable_scheme();
        if editable.is_none() {
            ui.label(style::subtle(
                "These colours can't be changed. Save a copy above (it becomes a file you can edit here or in any text editor).",
            ));
        }
        // Joined rooms seen in the logs.
        let mut rooms: Vec<(String, String)> = Vec::new();
        for i in 0..store.channels.len() {
            let k = store.channels.key(i as u16);
            if store.channels.class(i as u16) == ChannelClass::Chat
                && !k.starts_with('#')
                && theme::key_info(k).is_none()
                && !rooms.iter().any(|(x, _)| x == k)
            {
                rooms.push((k.to_string(), format!("{} (joined room)", store.channels.tag(i as u16))));
            }
        }
        rooms.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        let mut tag_on = palette.contains_key(theme::K_TAG);
        let mut edits: Vec<(String, Option<ChatStyle>)> = Vec::new();
        for section in theme::Section::ALL {
            let id = ui.make_persistent_id(("colour-section", section.label()));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, section == theme::Section::General)
                .show_header(ui, |ui| {
                    ui.label(RichText::new(section.label()).font(fonts::ui_bold(15.0)).color(style::t().heading));
                    ui.label(style::subtle(section.blurb()));
                })
                .body(|ui| {
                    if section == theme::Section::Components {
                        ui.add_enabled_ui(editable.is_some(), |ui| {
                            if style::checkbox(ui, &mut tag_on, "Use one colour for every [Channel] tag")
                                .on_hover_text("Otherwise each tag uses its channel's colour")
                                .changed()
                            {
                                let ts = theme::style_of(&palette, theme::K_TIMESTAMP);
                                edits.push((theme::K_TAG.to_string(), tag_on.then_some(ts)));
                            }
                        });
                    }
                    let mut keys: Vec<(String, String)> = theme::KEYS
                        .iter()
                        .filter(|k| k.section == section && (k.key != theme::K_TAG || tag_on))
                        .map(|k| (k.key.to_string(), k.label.to_string()))
                        .collect();
                    if section == theme::Section::Channels {
                        keys.extend(rooms.iter().cloned());
                    }
                    egui::Grid::new(("colours", section.label())).num_columns(4).striped(true).spacing([14.0, 6.0]).show(
                        ui,
                        |ui| {
                            for (k, label) in keys {
                                let mut st: ChatStyle = theme::style_of(&palette, &k);
                                let rt = RichText::new(&label).color(style::chat_color(st.color32()));
                                let rt = if st.italic { rt.italics() } else { rt };
                                let rt = if st.bold { rt.font(fonts::ui_bold(14.0)) } else { rt };
                                ui.label(rt);
                                let mut changed = false;
                                ui.add_enabled_ui(editable.is_some(), |ui| {
                                    let mut c = st.color32();
                                    if ui.color_edit_button_srgba(&mut c).changed() {
                                        st.color = [c.r(), c.g(), c.b(), 255];
                                        changed = true;
                                    }
                                });
                                ui.add_enabled_ui(editable.is_some(), |ui| {
                                    changed |= style::checkbox(ui, &mut st.bold, "Bold").changed();
                                });
                                ui.add_enabled_ui(editable.is_some(), |ui| {
                                    changed |= style::checkbox(ui, &mut st.italic, "Italic").changed();
                                });
                                ui.end_row();
                                if changed {
                                    edits.push((k.clone(), Some(st)));
                                }
                            }
                        },
                    );
                });
        }
        if let (Some(i), false) = (editable, edits.is_empty()) {
            let p = &mut self.schemes[i].palette;
            for (k, st) in edits {
                match st {
                    Some(st) => {
                        p.insert(k, st);
                    }
                    None => {
                        p.remove(&k);
                    }
                }
            }
            self.scheme_dirty = true;
        }
    }

    fn settings_highlights(&mut self, ui: &mut egui::Ui) {
        style::heading(ui, "Player highlight colours");
        ui.label(style::subtle(
            "Used in order when you highlight players (right-click a message → Highlight). New random colours are added automatically if you highlight more players than there are colours.",
        ));
        ui.add_space(6.0);
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, c) in self.settings.highlight_palette.iter_mut().enumerate() {
                ui.vertical(|ui| {
                    let mut col = Color32::from_rgb(c[0], c[1], c[2]);
                    if ui.color_edit_button_srgba(&mut col).changed() {
                        *c = [col.r(), col.g(), col.b(), 255];
                    }
                    if ui.small_button("✖").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            if self.settings.highlight_palette.len() > 1 {
                self.settings.highlight_palette.remove(i);
            }
        }
        ui.horizontal(|ui| {
            if ui.button("+ Add random colour").clicked() {
                self.settings.highlight_palette.push(theme::random_highlight());
            }
            if ui.button("↺ Reset to the 8 defaults").clicked() {
                self.settings.highlight_palette = theme::default_highlights();
            }
        });
        ui.add_space(14.0);
        style::heading(ui, "Highlight opacity");
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.settings.highlight_alpha, 0.1..=1.0)
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
            );
            if ui.button("↺ 100%").clicked() {
                self.settings.highlight_alpha = 1.0;
            }
        });
        ui.label(style::subtle(
            "Lower values let the chat colours show through. Text switches to black or white when the background gets too light (or dark) to read the normal colours.",
        ));
        style::checkbox(ui, &mut self.settings.highlight_override_text, "Override message colours").on_hover_text(
            "Highlighted messages are written entirely in black or white (whichever reads best on the highlight) instead of their chat colours. Applies to the Colour and Both modes.",
        );
        // Preview rows.
        egui::Frame::new().fill(style::t().bg_chat).corner_radius(6).inner_margin(egui::Margin::same(8)).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                let palette = self.palette().clone();
                let name = theme::style_of(&palette, theme::K_PLAYER).color32();
                let text = theme::style_of(&palette, "#global").color32();
                for (i, c) in self.settings.highlight_palette.iter().take(4).enumerate() {
                    let c = Color32::from_rgb(c[0], c[1], c[2]);
                    let (bg, over) = crate::ui::msg_rows::highlight_colours(
                        c,
                        self.settings.highlight_alpha,
                        self.settings.highlight_override_text,
                    );
                    egui::Frame::new().fill(bg).corner_radius(4).inner_margin(egui::Margin::symmetric(8, 2)).show(
                        ui,
                        |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let nc = over.unwrap_or(style::chat_color(name));
                                let tc = over.unwrap_or(style::chat_color(text));
                                ui.label(RichText::new(format!("Player{}:", i + 1)).font(fonts::ui_bold(14.0)).color(nc));
                                ui.label(RichText::new("selling a stack of fresh mushrooms in Serbule").color(tc));
                            });
                        },
                    );
                }
            },
        );
        ui.add_space(14.0);
        style::heading(ui, "Highlight modes");
        ui.label(style::subtle(
            "Choose per tab in the bar above the chat: 🎨 Colour paints highlighted players' messages, ◑ Dim fades everyone else, and ◑🎨 Both does both.",
        ));
    }

    fn settings_filtering(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        style::heading(ui, "Universal hide");
        ui.label(style::subtle("Always hide these channels / message types in every chat tab and in global search. The Tells, Combat, Event and Raw windows are not affected."));
        ui.add_space(4.0);
        let mut keys: Vec<String> = vec![
            channel::KEY_STATUS,
            channel::KEY_COMBAT,
            channel::KEY_ERROR,
            channel::KEY_NPC,
            channel::KEY_JSON,
            channel::KEY_IMPORTANT,
            channel::KEY_EMOTES,
            channel::KEY_ACTION_EMOTES,
            channel::KEY_GLOBAL,
            channel::KEY_NEARBY,
            channel::KEY_GROUP,
            channel::KEY_GUILD,
            channel::KEY_TELL,
            channel::KEY_MODERATOR,
        ]
        .into_iter()
        .map(String::from)
        .collect();
        for i in 0..store.channels.len() {
            let k = store.channels.key(i as u16).to_string();
            if k != channel::KEY_SYSTEM && !keys.contains(&k) {
                keys.push(k);
            }
        }
        egui::Grid::new("universal-hide").num_columns(2).spacing([28.0, 2.0]).show(ui, |ui| {
            for (i, k) in keys.iter().enumerate() {
                let mut on = self.settings.universal_hide.contains(k);
                if style::checkbox(ui, &mut on, store.channels.display_name(k)).changed() {
                    if on {
                        self.settings.universal_hide.insert(k.clone());
                    } else {
                        self.settings.universal_hide.remove(k);
                    }
                    self.settings_dirty = true;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if ui.button("↺ Restore default (status, combat, errors, NPC chatter, JSON)").clicked() {
            self.settings.universal_hide = crate::settings::AppSettings::default().universal_hide;
            self.settings_dirty = true;
        }
        ui.add_space(14.0);

        style::heading(ui, "Perma-hidden players");
        ui.label(style::subtle("These players' messages are never shown anywhere, including the Tells window."));
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for p in &self.settings.perma_hidden {
                if style::chip(ui, p, style::t().chip_hidden, style::t().text)
                    .on_hover_text("Click to unhide")
                    .clicked()
                {
                    remove = Some(p.clone());
                }
            }
            if self.settings.perma_hidden.is_empty() {
                ui.label(style::subtle("Nobody yet."));
            }
        });
        if let Some(p) = remove {
            self.settings.perma_hidden.remove(&p);
            self.settings_dirty = true;
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.settings_win.new_perma)
                    .hint_text("Player name")
                    .desired_width(200.0),
            );
            if ui.button("Add").clicked() && !self.settings_win.new_perma.trim().is_empty() {
                self.settings.perma_hidden.insert(self.settings_win.new_perma.trim().to_string());
                self.settings_win.new_perma.clear();
                self.settings_dirty = true;
            }
        });
    }

    fn settings_search(&mut self, ui: &mut egui::Ui) {
        style::heading(ui, "Global search");
        style::checkbox(
            ui,
            &mut self.settings.search_current_tab_only,
            "Only search the current chat tab (instead of everything)",
        );
        ui.add_space(14.0);
        style::heading(ui, "Fuzzy search sensitivity");
        ui.horizontal(|ui| {
            ui.label("Loose");
            ui.add(egui::Slider::new(&mut self.settings.fuzzy_sensitivity, 0.0..=1.0).show_value(false));
            ui.label("Strict");
            ui.label(style::subtle(format!("{:.0}%", self.settings.fuzzy_sensitivity * 100.0)));
        });
        ui.label(style::subtle("Stricter settings require matched letters to be closer together."));
        ui.add_space(14.0);
        crate::app::search_help(ui);
    }

    fn settings_files(&mut self, ui: &mut egui::Ui) {
        style::heading(ui, "External chat log editor");
        ui.label(style::subtle("Used by \"Open in external editor\" in the Raw Chat Logs window. Leave empty to use your system's default app for .log files."));
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.settings.external_editor)
                    .hint_text("e.g. C:\\Program Files\\Notepad++\\notepad++.exe")
                    .desired_width(380.0),
            );
            if r.changed() {
                self.settings_dirty = true;
            }
            if ui.button("Browse…").clicked() {
                let mut d = rfd::FileDialog::new().set_title("Choose an editor program");
                if cfg!(windows) {
                    d = d.add_filter("Programs", &["exe", "bat", "cmd"]);
                }
                if let Some(f) = d.pick_file() {
                    self.settings.external_editor = f.display().to_string();
                    self.settings_dirty = true;
                }
            }
        });
        ui.add_space(14.0);
        style::heading(ui, "Backup my chat logs");
        ui.label(style::subtle(
            "Creates a zip of every chat log (named by the current date and time), then asks where to save it.",
        ));
        match &self.backup {
            Some(b) => {
                let (a, t) = b.progress;
                let f = if t > 0 { a as f32 / t as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(f).text(format!("Zipping {a} / {t}")).desired_width(360.0));
            }
            None => {
                if ui.button("💾 Backup now…").clicked() {
                    self.start_backup(ui.ctx());
                }
            }
        }
        ui.add_space(14.0);
        style::heading(ui, "App data");
        let p = crate::settings::AppSettings::path();
        ui.label(style::subtle(format!("Settings are stored in {}", p.display())));
        if ui.button("📂 Show settings file").clicked() {
            platform::show_in_file_manager(&p);
        }
    }
}

/// A handful of representative messages for the colour preview.
fn sample_messages(store: &LogStore) -> Vec<u32> {
    let wanted = [
        channel::KEY_GLOBAL,
        channel::KEY_TELL,
        "trade",
        "help",
        channel::KEY_GUILD,
        channel::KEY_GROUP,
        channel::KEY_NEARBY,
        channel::KEY_NPC,
        channel::KEY_EMOTES,
        channel::KEY_STATUS,
        channel::KEY_ERROR,
        channel::KEY_COMBAT,
    ];
    let mut out = Vec::new();
    for key in wanted {
        let Some(id) = store.channels.id_of(key) else { continue };
        let found = store
            .msgs
            .iter()
            .enumerate()
            .rev()
            .take(400_000)
            .find(|(_, m)| m.channel == id && m.text.1 - m.text.0 < 90 && m.text.1 > m.text.0)
            .map(|(i, _)| i as u32);
        if let Some(i) = found {
            out.push(i);
        }
    }
    // An item link example.
    if let Some((i, _)) = store
        .msgs
        .iter()
        .enumerate()
        .rev()
        .take(400_000)
        .find(|(_, m)| m.links.1 > m.links.0 && m.text.1 - m.text.0 < 60)
    {
        out.push(i as u32);
    }
    out.sort_unstable();
    out
}

/// A small preview card for a UI theme.
pub fn theme_card(ui: &mut egui::Ui, entry: &style::ThemeEntry, selected: bool) -> egui::Response {
    use egui::{CornerRadius, Rect, Stroke, pos2, vec2};
    let th = &entry.theme;
    let size = vec2(176.0, 118.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    let r8 = CornerRadius::same(8);
    p.rect_filled(rect, r8, th.bg_panel);
    // Header strip with the rune and a search box.
    let header = Rect::from_min_size(rect.min, vec2(size.x, 24.0));
    p.rect_filled(header, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, th.bg_deep);
    style::paint_ansuz(p, Rect::from_min_size(header.min + vec2(8.0, 4.0), vec2(12.0, 16.0)), th.accent, 2.0);
    p.rect_filled(
        Rect::from_min_size(header.min + vec2(28.0, 6.0), vec2(size.x - 40.0, 12.0)),
        CornerRadius::same(3),
        if th.dark { th.bg_chat } else { style::mix(th.bg_chat, Color32::WHITE, 0.4) },
    );
    // Tabs.
    let tabs_y = header.bottom() + 4.0;
    for (i, w) in [34.0, 28.0, 30.0].iter().enumerate() {
        let x = rect.left() + 8.0 + [0.0, 38.0, 70.0][i];
        let tr = Rect::from_min_size(pos2(x, tabs_y), vec2(*w, 12.0));
        let (top, txt, edge) = if i == 0 {
            (th.tab_active_top, th.tab_text_active, th.tab_active_border)
        } else {
            (th.tab_top, th.tab_text, th.tab_border)
        };
        p.rect_filled(tr, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, top);
        p.rect_stroke(tr, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(tr.min + vec2(5.0, 5.0), vec2(w - 10.0, 2.5)), 1, txt);
    }
    // Chat area with a few lines.
    let chat = Rect::from_min_max(pos2(rect.left() + 6.0, tabs_y + 12.0), pos2(rect.right() - 6.0, rect.bottom() - 26.0));
    p.rect_filled(chat, CornerRadius::same(3), th.bg_chat);
    p.line_segment([pos2(chat.left(), chat.top()), pos2(chat.right(), chat.top())], Stroke::new(1.5, th.tab_rule));
    let line = |y: f32, parts: &[(f32, Color32)]| {
        let mut x = chat.left() + 6.0;
        for (w, c) in parts {
            p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(*w, 3.0)), 1, *c);
            x += w + 4.0;
        }
    };
    let y0 = chat.top() + 7.0;
    line(y0, &[(14.0, th.text_faint), (22.0, th.player), (60.0, th.text)]);
    line(y0 + 9.0, &[(14.0, th.text_faint), (18.0, th.player), (44.0, th.text), (20.0, th.link)]);
    let sel_row = Rect::from_min_size(pos2(chat.left() + 2.0, y0 + 15.0), vec2(chat.width() - 4.0, 9.0));
    p.rect_filled(sel_row, 2, th.row_select);
    line(y0 + 18.0, &[(14.0, th.text_faint), (26.0, th.player), (52.0, th.text)]);
    // Name.
    p.text(
        pos2(rect.left() + 10.0, rect.bottom() - 13.0),
        egui::Align2::LEFT_CENTER,
        &entry.name,
        fonts::ui_bold(13.5),
        th.heading,
    );
    if !th.dark {
        p.text(pos2(rect.right() - 10.0, rect.bottom() - 13.0), egui::Align2::RIGHT_CENTER, "light", egui::FontId::proportional(11.0), th.text_dim);
    }
    let cur = style::t();
    let stroke = if selected {
        Stroke::new(2.5, cur.focus)
    } else if resp.hovered() {
        Stroke::new(1.5, cur.accent_dim)
    } else {
        Stroke::new(1.0, th.border_strong)
    };
    p.rect_stroke(rect, r8, stroke, egui::StrokeKind::Inside);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&entry.description)
}
