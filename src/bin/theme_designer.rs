//! Gorgon Theme Designer: create, load and edit Gorgon Chat UI themes (the JSON files in the
//! `ui-themes` folder) with a live preview built from the viewer's own widgets.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use egui::{Color32, RichText, vec2};
use gorgon_chat::app::{self, Page};
use gorgon_chat::model::store::{LoadProgress, LogStore, NONE};
use gorgon_chat::settings::FontChoice;
use gorgon_chat::theme::{self as chat_theme, ChatScheme};
use gorgon_chat::ui::chat_rows::{FindHighlight, RowStyle};
use gorgon_chat::ui::chat_view::{ChatView, ViewOpts};
use gorgon_chat::ui::fonts::{self, ChatFonts};
use gorgon_chat::ui::msg_rows::{MenuCaps, MenuState, MsgRows, message_menu};
use gorgon_chat::ui::style::{self, FIELDS, Theme, ThemeEntry};
use gorgon_chat::util::time::TimeFmt;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// An invented chat log for the preview (every channel, a date change, links and events).
const SAMPLE_LOG: &str = "26-11-25 23:58:02\t**************************************** Logged In As Aldra. Server Dreva. Timezone Offset 13:00:00.\r
26-11-25 23:58:02\t******************** Entering Area: Serbule\r
26-11-25 23:58:40\t[Global] Brannoc: anyone know where the mage college is in Statehelm?\r
26-11-25 23:59:12\t[Help] Quillon: north-east corner, past the fountain and up the stairs\r
26-11-26 00:01:05\t[Trade] Velka: WTS amulet, 25k or best offer\r
[Item: Amulet of the Rising Sun]\r
26-11-26 00:01:30\t[Nearby] Merrit: lovely evening for fishing\r
26-11-26 00:02:02\t[Guild] Sorrel: raid at 8 tonight, bring potions\r
26-11-26 00:02:15\t[Party] Velka: ready when you are\r
26-11-26 00:02:31\t[Tell] Brannoc->You: thanks for the help earlier!\r
26-11-26 00:02:44\t[Tell] You->Brannoc: any time\r
26-11-26 00:03:01\t[NPC Chatter] Marna: Fresh mushrooms, gathered this morning!\r
26-11-26 00:03:20\t[Emotes] Merrit waves at Velka.\r
26-11-26 00:03:41\t[Status] You earned 120 XP in Fishing.\r
26-11-26 00:03:41\t[JSON:EarnedXP] {\"Skill\":\"Fishing\", \"XP\": 120, \"OldLevel\": 41, \"NewLevel\": 42}\r
26-11-26 00:04:02\t[Error] You need an empty bottle first.\r
26-11-26 00:04:30\t[Combat] Aldra: Fire Bolt 7 on Wild Boar #48213! Dmg: 412 health, 120 armor\r
26-11-26 00:05:12\t******************** Entering Area: Serbule Hills\r
26-11-26 00:05:40\t[Global] Velka: selling a stack of fresh mushrooms, whisper me\r
26-11-26 00:06:02\t[Global] Quillon: is the Povus event on tonight?\r
26-11-26 00:06:31\t[Guild] Sorrel: who has the recipe for Mushroom Soup?\r
[Recipe: Mushroom Soup]\r
26-11-26 00:07:05\t[Global] Brannoc: ty all, found the college\r
26-11-26 00:07:44\t[Trade] Merrit: WTB mushrooms x50\r
26-11-26 00:08:20\t[Help] Velka: hold Shift to sprint\r
";

/// Something waiting for "discard unsaved changes?".
#[derive(Clone)]
enum Pending {
    Open(usize),
    OpenFile(PathBuf),
    New,
    Quit,
}

type Snapshot = (String, String, Theme);

struct Designer {
    themes: Vec<ThemeEntry>,
    name: String,
    description: String,
    theme: Theme,
    file: Option<PathBuf>,
    /// What was last loaded or saved, to show unsaved changes.
    saved: Snapshot,
    hex: HashMap<&'static str, String>,
    filter: String,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// State before the edit in progress (committed to `undo` once editing pauses).
    editing_from: Option<(Snapshot, f64)>,
    pending: Option<Pending>,
    save_as: Option<String>,
    status: Option<(String, bool, f64)>,
    applied: Option<Theme>,
    quitting: bool,
    store: Option<LogStore>,
    view: ChatView,
    chat_fonts: ChatFonts,
    schemes: Vec<ChatScheme>,
    scheme: usize,
    bookmarks: HashSet<u32>,
    // Preview control states.
    page: Page,
    chat_tab: usize,
    check_a: bool,
    check_b: bool,
    radio: u8,
    slider: f32,
    combo: usize,
    text: String,
    selectable: usize,
    folder_sig: u64,
    last_check: f64,
}

impl Designer {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (defs, has_bold, has_italic, _) = fonts::build(&FontChoice::Default);
        cc.egui_ctx.set_fonts(defs);
        let problems = style::load_themes();
        let themes = style::themes();
        let wanted = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
        let entry = if wanted.is_empty() { themes[0].clone() } else { style::find_theme(&wanted) };
        let (schemes, _) = chat_theme::read_dir(&chat_theme::schemes_dir());
        let mut d = Self {
            themes,
            name: entry.name.clone(),
            description: entry.description.clone(),
            theme: entry.theme,
            file: entry.file.clone(),
            saved: (entry.name.clone(), entry.description.clone(), entry.theme),
            hex: HashMap::new(),
            filter: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editing_from: None,
            pending: None,
            save_as: None,
            status: None,
            applied: None,
            quitting: false,
            store: None,
            view: ChatView::new("designer-chat"),
            chat_fonts: ChatFonts { size: 16.0, has_bold, has_italic },
            schemes,
            scheme: 0,
            bookmarks: HashSet::new(),
            page: Page::Chat,
            chat_tab: 0,
            check_a: true,
            check_b: false,
            radio: 0,
            slider: 0.45,
            combo: 0,
            text: String::new(),
            selectable: 1,
            folder_sig: style::folder_signature(&style::themes_dir()),
            last_check: 0.0,
        };
        if !problems.is_empty() {
            d.say(problems.join("\n"), true, 0.0);
        }
        d.load_sample();
        d
    }

    /// Load the sample chat log through the viewer's own parser.
    fn load_sample(&mut self) {
        let dir = std::env::temp_dir().join("gorgon-theme-designer-sample");
        let _ = std::fs::create_dir_all(&dir);
        if std::fs::write(dir.join("Chat-26-11-26.log"), SAMPLE_LOG).is_err() {
            return;
        }
        let store = LogStore::load(&dir, &LoadProgress::default());
        let n = store.msgs.len() as u32;
        // Bookmark one message and select two, so those looks can be judged too.
        if n > 6 {
            self.bookmarks.insert(n - 5);
            self.view.select_single(n as u64 - 3);
        }
        self.view.scroll_to_bottom();
        self.store = Some(store);
    }

    fn say(&mut self, text: impl Into<String>, error: bool, now: f64) {
        self.status = Some((text.into(), error, now + if error { 8.0 } else { 3.5 }));
    }

    fn snapshot(&self) -> Snapshot {
        (self.name.clone(), self.description.clone(), self.theme)
    }

    fn dirty(&self) -> bool {
        self.snapshot() != self.saved
    }

    fn set_entry(&mut self, e: ThemeEntry) {
        self.name = e.name.clone();
        self.description = e.description.clone();
        self.theme = e.theme;
        self.file = e.file.clone();
        self.saved = self.snapshot();
        self.hex.clear();
        self.undo.clear();
        self.redo.clear();
        self.editing_from = None;
    }

    /// Note that an edit happened (for undo).
    fn touched(&mut self, before: Snapshot, now: f64) {
        match &mut self.editing_from {
            Some((_, t)) => *t = now,
            None => self.editing_from = Some((before, now)),
        }
        self.redo.clear();
        self.hex.clear();
    }

    fn commit_undo(&mut self, now: f64, force: bool) {
        if let Some((before, t)) = &self.editing_from {
            if force || now - *t > 0.6 {
                if *before != self.snapshot() {
                    self.undo.push(before.clone());
                    if self.undo.len() > 200 {
                        self.undo.remove(0);
                    }
                }
                self.editing_from = None;
            }
        }
    }

    fn undo(&mut self, now: f64) {
        self.commit_undo(now, true);
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            (self.name, self.description, self.theme) = s;
            self.hex.clear();
        }
    }

    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            (self.name, self.description, self.theme) = s;
            self.hex.clear();
        }
    }

    fn reload_list(&mut self) {
        let problems = style::load_themes();
        self.themes = style::themes();
        self.folder_sig = style::folder_signature(&style::themes_dir());
        if !problems.is_empty() {
            self.say(problems.join("\n"), true, 0.0);
        }
    }

    fn write_to(&mut self, path: PathBuf, now: f64) {
        let json = style::theme_json(self.name.trim(), self.description.trim(), &self.theme);
        match std::fs::write(&path, json) {
            Ok(()) => {
                self.name = self.name.trim().to_string();
                self.description = self.description.trim().to_string();
                self.file = Some(path.clone());
                self.saved = self.snapshot();
                self.reload_list();
                self.say(format!("Saved {}", path.display()), false, now);
            }
            Err(e) => self.say(format!("Couldn't save {}: {e}", path.display()), true, now),
        }
    }

    fn save(&mut self, now: f64) {
        if self.name.trim().is_empty() {
            self.say("Give the theme a name first", true, now);
            return;
        }
        // A different theme already uses this name?
        let clash = self.themes.iter().any(|e| {
            e.name.eq_ignore_ascii_case(self.name.trim()) && e.file.is_some() && e.file != self.file
        });
        match (&self.file, clash) {
            (_, true) => self.say(format!("Another theme is already called \"{}\"", self.name.trim()), true, now),
            (Some(f), false) => self.write_to(f.clone(), now),
            (None, false) => self.save_as = Some(self.name.trim().to_string()),
        }
    }

    fn do_pending(&mut self, p: Pending, ctx: &egui::Context, now: f64) {
        match p {
            Pending::Open(i) => {
                if let Some(e) = self.themes.get(i).cloned() {
                    self.set_entry(e);
                }
            }
            Pending::OpenFile(path) => {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| style::parse_theme(&s)) {
                    Ok(mut e) => {
                        e.file = Some(path);
                        self.set_entry(e);
                    }
                    Err(e) => self.say(format!("Couldn't open {}: {e}", path.display()), true, now),
                }
            }
            Pending::New => {
                let mut n = 1;
                let mut name = "My theme".to_string();
                while self.themes.iter().any(|e| e.name.eq_ignore_ascii_case(&name)) {
                    n += 1;
                    name = format!("My theme {n}");
                }
                let base = self.snapshot();
                self.file = None;
                self.name = name;
                self.description = format!("Based on {}", base.0);
                self.saved = (String::new(), String::new(), self.theme);
                self.hex.clear();
                self.undo.clear();
                self.redo.clear();
            }
            Pending::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Run `p` now, or after asking about unsaved changes.
    fn request(&mut self, p: Pending, ctx: &egui::Context, now: f64) {
        if self.dirty() {
            self.pending = Some(p);
        } else {
            self.do_pending(p, ctx, now);
        }
    }

    // ---- Top bar ---------------------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui, now: f64) {
        let th = style::t();
        let ctx = ui.ctx().clone();
        egui::Panel::top("designer-top")
            .frame(egui::Frame::new().fill(th.bg_deep).inner_margin(egui::Margin::symmetric(14, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    app::logo(ui, 26.0);
                    ui.label(RichText::new("Gorgon Theme Designer").font(fonts::ui_bold(18.0)).color(th.heading));
                    ui.add_space(12.0);
                    let label = if self.dirty() { format!("● {}", self.name) } else { self.name.clone() };
                    let mut open: Option<usize> = None;
                    egui::ComboBox::from_id_salt("theme-pick").selected_text(label).width(220.0).show_ui(ui, |ui| {
                        for (i, e) in self.themes.iter().enumerate() {
                            let cur = e.file.is_some() && e.file == self.file;
                            let t = if e.theme.dark { e.name.clone() } else { format!("{}  (light)", e.name) };
                            if ui.selectable_label(cur, t).clicked() {
                                open = Some(i);
                            }
                        }
                    });
                    if let Some(i) = open {
                        self.request(Pending::Open(i), &ctx, now);
                    }
                    if ui.button("✚ New").on_hover_text("Start a new theme from these colours").clicked() {
                        self.request(Pending::New, &ctx, now);
                    }
                    if ui.button("📂 Open…").on_hover_text("Open a theme file from anywhere").clicked() {
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("Theme", &["json"])
                            .set_directory(style::themes_dir())
                            .pick_file()
                        {
                            self.request(Pending::OpenFile(f), &ctx, now);
                        }
                    }
                    let save = ui.add_enabled(self.dirty() || self.file.is_none(), egui::Button::new("💾 Save"));
                    if save.on_hover_text("Ctrl+S").clicked() {
                        self.save(now);
                    }
                    if ui.button("Save as…").clicked() {
                        self.save_as = Some(self.name.trim().to_string());
                    }
                    if ui.add_enabled(self.dirty() && self.file.is_some(), egui::Button::new("↺ Revert")).clicked() {
                        let s = self.saved.clone();
                        self.touched(self.snapshot(), now);
                        (self.name, self.description, self.theme) = s;
                        self.commit_undo(now, true);
                    }
                    ui.add_space(6.0);
                    if ui.add_enabled(!self.undo.is_empty() || self.editing_from.is_some(), egui::Button::new("⟲"))
                        .on_hover_text("Undo (Ctrl+Z)")
                        .clicked()
                    {
                        self.undo(now);
                    }
                    if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("⟳")).on_hover_text("Redo (Ctrl+Y)").clicked() {
                        self.redo();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("📂 Themes folder").clicked() {
                            gorgon_chat::util::platform::show_in_file_manager(&style::themes_dir().join(style::TEMPLATE_FILE));
                        }
                        if let Some(f) = &self.file {
                            ui.label(style::subtle(f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                        } else {
                            ui.label(style::subtle("not saved yet"));
                        }
                    });
                });
            });
    }

    // ---- Colour list -------------------------------------------------------------------------------

    fn colour_list(&mut self, ui: &mut egui::Ui, now: f64) {
        let th = style::t();
        egui::Panel::left("designer-colours")
            .resizable(true)
            .default_size(430.0)
            .frame(egui::Frame::new().fill(th.bg_panel).inner_margin(egui::Margin::same(12)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    style::heading(ui, "Theme");
                    let before = self.snapshot();
                    egui::Grid::new("meta").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
                        ui.end_row();
                        ui.label("Description");
                        ui.add(egui::TextEdit::multiline(&mut self.description).desired_rows(2).desired_width(f32::INFINITY));
                        ui.end_row();
                        ui.label("Brightness");
                        ui.horizontal(|ui| {
                            style::radio_value(ui, &mut self.theme.dark, true, "Dark");
                            style::radio_value(ui, &mut self.theme.dark, false, "Light")
                                .on_hover_text("Light themes darken chat colours automatically so they stay readable");
                        });
                        ui.end_row();
                    });
                    if self.snapshot() != before {
                        self.touched(before, now);
                    }
                    ui.add_space(8.0);
                    self.readability(ui);
                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Find a colour (e.g. tab, menu, scroll)…")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(4.0);
                    let f = self.filter.to_lowercase();
                    let mut group = "";
                    for field in FIELDS {
                        let hay = format!("{} {} {} {}", field.key, field.group, field.label, field.help).to_lowercase();
                        if !f.is_empty() && !hay.contains(&f) {
                            continue;
                        }
                        if field.group != group {
                            group = field.group;
                            ui.add_space(8.0);
                            ui.label(RichText::new(group).font(fonts::ui_bold(15.5)).color(th.heading));
                            ui.separator();
                        }
                        self.colour_row(ui, field, now);
                    }
                });
            });
    }

    fn colour_row(&mut self, ui: &mut egui::Ui, field: &style::Field, now: f64) {
        let th = style::t();
        let before = self.snapshot();
        let mut c = self.theme.get(field.key).unwrap_or(Color32::MAGENTA);
        ui.horizontal(|ui| {
            let r = egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::OnlyBlend);
            if r.changed() {
                *self.theme.get_mut(field.key).unwrap() = c;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(field.label).font(fonts::ui_medium(14.0)).color(th.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let buf = self.hex.entry(field.key).or_insert_with(|| style::hex(c));
                        let te = ui.add(egui::TextEdit::singleline(buf).font(egui::TextStyle::Monospace).desired_width(92.0));
                        if te.lost_focus() {
                            match style::parse_hex(buf) {
                                Some(nc) => {
                                    *self.theme.get_mut(field.key).unwrap() = nc;
                                    *buf = style::hex(nc);
                                }
                                None => *buf = style::hex(c),
                            }
                        } else if !te.has_focus() {
                            *buf = style::hex(self.theme.get(field.key).unwrap());
                        }
                    });
                });
                ui.label(style::subtle(field.help));
            });
        });
        ui.add_space(4.0);
        if self.snapshot() != before {
            let keep = self.hex.get(field.key).cloned();
            self.touched(before, now);
            if let Some(k) = keep {
                self.hex.insert(field.key, k);
            }
        }
    }

    /// Contrast of the pairs that carry text.
    fn readability(&self, ui: &mut egui::Ui) {
        let th = &self.theme;
        let pairs = [
            ("Text on panels", th.text, th.bg_panel, 7.0),
            ("Secondary text", th.text_dim, th.bg_panel, 3.5),
            ("Titles", th.heading, th.bg_panel, 4.5),
            ("Main buttons", th.button_text, th.button, 4.5),
            ("Pressed buttons", th.on_accent_fill, th.accent_fill, 4.5),
            ("Active chat tab", th.tab_text_active, th.tab_active_bottom, 4.5),
            ("Chat tabs", th.tab_text, th.tab_bottom, 3.0),
            ("Text bubble", th.bubble_text, th.bubble, 7.0),
            ("Parchment", th.parchment_text, th.parchment, 7.0),
            ("Attention on header", th.attention, th.bg_deep, 3.0),
        ];
        egui::CollapsingHeader::new(RichText::new("Readability").font(fonts::ui_bold(15.5)).color(style::t().heading))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(style::subtle("Contrast ratios of text on its background (4.5 or more reads comfortably)."));
                egui::Grid::new("contrast").num_columns(3).spacing([12.0, 3.0]).show(ui, |ui| {
                    for (label, fg, bg, min) in pairs {
                        let flat = |c: Color32, under: Color32| {
                            let a = c.a() as f32 / 255.0;
                            if a >= 1.0 { c } else { style::mix(under, Color32::from_rgb(c.r(), c.g(), c.b()), a) }
                        };
                        let bgc = flat(bg, th.bg_panel);
                        let ratio = style::contrast(flat(fg, bgc), bgc);
                        ui.label(label);
                        egui::Frame::new().fill(bgc).corner_radius(3).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
                            ui.label(RichText::new("Aa").color(fg).strong());
                        });
                        let ok = ratio >= min;
                        let col = if ok { style::t().unread } else { style::t().danger };
                        ui.label(RichText::new(format!("{ratio:.1} {}", if ok { "✔" } else { "⚠" })).color(col));
                        ui.end_row();
                    }
                });
            });
    }

    // ---- Preview ------------------------------------------------------------------------------------

    fn preview(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(style::mix(th.bg_deep, Color32::BLACK, 0.25)).inner_margin(egui::Margin::same(16))).show(ui, |ui| {
            let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if std::env::var("GORGON_DESIGNER_SCROLL").is_ok() {
                area = area.vertical_scroll_offset(820.0);
            }
            area.show(ui, |ui| {
                section_title(ui, "Main window", "Page tabs, search, chat tabs, the chat log (right-click a line for its menu) and the status bar");
                self.main_window(ui);
                ui.add_space(18.0);
                section_title(ui, "Controls", "Buttons, checkboxes, radio buttons, sliders, drop-downs and text boxes");
                self.controls(ui);
                ui.add_space(18.0);
                section_title(ui, "Menus & notifications", "Right-click menus, pop-up notifications and tooltips");
                self.menus(ui);
                ui.add_space(18.0);
                section_title(ui, "Lists, pages & bubbles", "Settings menu, the Tells list, the tab editor's parchment and the event viewer's text bubble");
                self.lists(ui);
                ui.add_space(24.0);
            });
        });
    }

    fn window_frame() -> egui::Frame {
        let th = style::t();
        egui::Frame::new()
            .fill(th.bg_panel)
            .stroke(egui::Stroke::new(1.0, th.border_strong))
            .corner_radius(8)
            .inner_margin(egui::Margin::ZERO)
    }

    fn main_window(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        Self::window_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            // Header.
            egui::Frame::new().fill(th.bg_deep).inner_margin(egui::Margin { left: 14, right: 14, top: 8, bottom: 10 }).corner_radius(egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    app::logo(ui, 28.0);
                    ui.label(RichText::new("Gorgon Chat").font(fonts::ui_bold(19.0)).color(th.heading));
                    ui.add_space(14.0);
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for p in Page::ALL {
                        let badge = match p {
                            Page::Tells => Some((2, true)),
                            Page::Bookmarks => Some((self.bookmarks.len(), false)),
                            _ => None,
                        };
                        if app::page_tab(ui, p, self.page == p, badge).on_hover_text(p.tip()).clicked() {
                            self.page = p;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let names = ["All characters", "Aldra@Dreva"];
                        egui::ComboBox::from_id_salt("pv-char").selected_text(names[self.combo]).show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() {
                                ui.selectable_value(&mut self.combo, i, *n);
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    let hint = "Search all chat…   from:name   has:item   in:trade";
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = vec2(12.0, 7.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.text)
                                .hint_text(RichText::new(hint).color(th.text_faint))
                                .font(egui::FontId::proportional(17.0))
                                .desired_width((ui.available_width() - 60.0).max(120.0)),
                        )
                        .on_hover_text("Click to see the focus outline");
                    });
                    let _ = ui.button(RichText::new("👥").size(16.0));
                });
            });
            // Chat tabs.
            egui::Frame::new().fill(th.bg_bar).inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 0 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, (name, unread)) in
                        [("Chat", false), ("Global", false), ("Guild", true), ("Trade", false), ("Combat", false)].iter().enumerate()
                    {
                        if app::game_tab(ui, name, self.chat_tab == i, *unread && self.chat_tab != i).clicked() {
                            self.chat_tab = i;
                        }
                    }
                    let _ = ui.add(egui::Button::new(RichText::new("+").font(fonts::ui_bold(18.0)).color(th.accent)).frame(false));
                });
                let r = ui.min_rect();
                ui.painter().line_segment(
                    [egui::pos2(r.left() - 8.0, r.bottom()), egui::pos2(r.right() + 8.0, r.bottom())],
                    egui::Stroke::new(2.0, th.tab_rule),
                );
            });
            // Chips.
            egui::Frame::new().fill(th.bg_bar).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(style::subtle("Highlights:"));
                    let hl = Color32::from_rgb(0xFF, 0xD1, 0x66);
                    style::chip(ui, "Velka", hl.gamma_multiply(0.85), chat_theme::contrast_text(hl));
                    ui.label(style::subtle("Hidden:"));
                    style::chip(ui, "Merrit", th.chip_hidden, th.text);
                    style::chip(ui, "Trade", th.chip_neutral, th.text);
                });
            });
            // Area strip.
            egui::Frame::new().fill(style::mix(th.bg_chat, th.bg_bar, 0.6)).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("📍 Serbule Hills").color(th.heading).font(fonts::ui_medium(13.5)));
                    ui.label(style::subtle("Thursday, 26 November 2026"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(style::subtle("Thu 26 Nov 2026, 12:05:40 AM"));
                        ui.label(RichText::new("2 hours ago").color(th.text).font(fonts::ui_medium(13.5)));
                    });
                });
            });
            // The chat itself.
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), egui::Sense::hover());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            self.chat(&mut child);
            // Status bar.
            egui::Frame::new().fill(th.bg_deep).inner_margin(egui::Margin::symmetric(12, 4)).corner_radius(egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(style::subtle("1 file · 24 messages · 6 players · showing 24"));
                    ui.add_space(8.0);
                    let _ = ui.add(app::latest_button("⏷ Latest messages (12 newer)"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("• Live").color(th.unread).size(12.5));
                        ui.label(style::subtle("·"));
                        ui.label(RichText::new("⏷ Auto-scroll").color(th.unread).size(12.5));
                        ui.label(style::subtle("Zoom 100%  ·  Chat 16px"));
                    });
                });
            });
        });
    }

    fn chat(&mut self, ui: &mut egui::Ui) {
        let Some(store) = &self.store else {
            ui.label(style::subtle("The sample chat couldn't be loaded."));
            return;
        };
        let palette = match self.scheme {
            0 => chat_theme::pg_defaults(),
            i => self.schemes.get(i - 1).map(|s| s.palette.clone()).unwrap_or_else(chat_theme::pg_defaults),
        };
        let tf = TimeFmt::default();
        let rows: Vec<u32> = (0..store.msgs.len() as u32).collect();
        let rs = RowStyle {
            store,
            palette: &palette,
            fonts: &self.chat_fonts,
            timefmt: &tf,
            show_timestamps: true,
            show_channels: true,
            json_summary: true,
            colourise: false,
            event_viewer: false,
        };
        let mut src = MsgRows::new(&rows, rs, &self.bookmarks);
        src.find = Some(FindHighlight::Substring("mushroom".into()));
        if let Some(v) = store.names.get("Velka") {
            src.highlights.insert(v, Color32::from_rgb(0xFF, 0xD1, 0x66));
        }
        src.highlight_alpha = 0.55;
        src.current_match_row = rows.iter().rposition(|&m| store.contains_ci(&store.msgs[m as usize], b"mushroom"));
        let opts = ViewOpts { animations: false, empty_text: "No messages".into(), ..Default::default() };
        let empty = BTreeSet::new();
        let mut actions = Vec::new();
        let bms = &self.bookmarks;
        self.view.show(ui, &src, &opts, &mut |ui, row| {
            let msg = rows[row];
            let st = MenuState {
                highlighted: &[],
                hidden_in_tab: &empty,
                dimmed_channels: &empty,
                bookmarked: bms.contains(&msg),
                drop_item: None,
            };
            message_menu(ui, store, msg, MenuCaps { tab: true, jump: true }, &st, &mut actions);
        });
        let _ = NONE;
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        Self::window_frame().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                let _ = ui.button("Button");
                let _ = ui.button("📂 With an icon");
                let _ = ui.add(style::primary_button("SAVE"));
                let _ = ui.add(egui::Button::new("Selected").selected(true));
                let _ = ui.small_button("Small");
                ui.add_enabled(false, egui::Button::new("Disabled"));
                let _ = ui.button(RichText::new("🗑 Delete").color(th.danger));
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 8.0);
                style::checkbox(ui, &mut self.check_a, "A ticked checkbox");
                style::checkbox(ui, &mut self.check_b, "An empty one");
                style::radio_value(ui, &mut self.radio, 0, "12-hour");
                style::radio_value(ui, &mut self.radio, 1, "24-hour");
                ui.add_enabled_ui(false, |ui| {
                    let mut v = true;
                    style::checkbox(ui, &mut v, "Disabled");
                });
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 8.0);
                ui.label("Speed:");
                ui.add(egui::Slider::new(&mut self.slider, 0.15..=2.0).custom_formatter(|v, _| format!("{v:.2} s")));
                let items = ["Glide up + fade in", "Fade in", "Slide in", "None"];
                egui::ComboBox::from_id_salt("pv-combo").selected_text(items[self.combo.min(3)]).show_ui(ui, |ui| {
                    for (i, it) in items.iter().enumerate() {
                        ui.selectable_value(&mut self.combo, i, *it);
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.text).hint_text("Hint text in an empty box").desired_width(220.0));
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 8.0);
                ui.add(egui::ProgressBar::new(0.62).text("Zipping 101 / 161").desired_width(260.0));
                ui.hyperlink_to("A link", "https://projectgorgon.com");
                ui.label(RichText::new("Danger text").color(th.danger));
                ui.label(style::subtle("Secondary text"));
                ui.label(RichText::new("Faint text").color(th.text_faint));
                ui.label(RichText::new("Unread 3").color(th.unread));
            });
            ui.add_space(10.0);
            egui::CollapsingHeader::new("A collapsing section").default_open(true).show(ui, |ui| {
                style::card_frame().show(ui, |ui| {
                    style::heading(ui, "A card with a heading");
                    ui.label("Cards group settings. The heading uses the Titles colour.");
                });
            });
        });
    }

    fn menus(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        Self::window_frame().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                // A right-click menu, drawn as egui draws menus.
                ui.vertical(|ui| {
                    egui::Frame::menu(ui.style()).show(ui, |ui| {
                        egui::containers::menu::menu_style(ui.style_mut());
                        ui.set_width(260.0);
                        ui.label(RichText::new("Velka").font(fonts::ui_bold(14.0)).color(th.heading));
                        let _ = ui.add(style::menu_item("👁", "See all Velka's messages"));
                        let _ = ui.add(style::menu_item("✉", "Open tells with Velka"));
                        let _ = ui.add(style::menu_item("✨", "Highlight Velka's messages"));
                        let _ = ui.add(style::menu_item_coloured("⛔", "Perma-hide Velka everywhere", th.danger));
                        ui.separator();
                        let _ = ui.add(style::menu_item("🔖", "Bookmark").shortcut_text("Ctrl+B"));
                        let _ = ui.add(style::menu_item("📋", "Copy message").shortcut_text("Ctrl+C"));
                    });
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let w = ui.available_width().min(520.0);
                    app::toast_frame(ui, "Bookmarked  (Ctrl+↑ / Ctrl+↓ to move between bookmarks)", false, 1.0, w);
                    app::toast_frame(
                        ui,
                        "A long notification wraps onto more lines instead of squeezing into a narrow column, so every word stays readable.",
                        false,
                        1.0,
                        w.min(420.0),
                    );
                    app::toast_frame(ui, "Couldn't save the settings: the disk is full", true, 1.0, w);
                    ui.label(RichText::new("Hover here for a tooltip").color(th.text)).on_hover_text("Tooltips use the panel colours");
                });
            });
        });
    }

    fn lists(&mut self, ui: &mut egui::Ui) {
        let th = style::t();
        Self::window_frame().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(20.0, 16.0);
                // Settings menu.
                ui.vertical(|ui| {
                    egui::Frame::new().fill(th.bg_deep).corner_radius(6).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (i, s) in ["⚙  General", "🖊  Appearance", "🎨  Chat colours", "✨  Highlights"].iter().enumerate() {
                            let sel = self.selectable == i;
                            let b = egui::Button::new(RichText::new(*s).size(14.5).color(if sel { th.page_tab_active } else { th.text }))
                                .selected(sel)
                                .min_size(vec2(170.0, 30.0));
                            if ui.add(b).clicked() {
                                self.selectable = i;
                            }
                        }
                    });
                });
                // Tells list.
                ui.vertical(|ui| {
                    egui::Frame::new().fill(th.bg_panel).stroke(egui::Stroke::new(1.0, th.border)).corner_radius(6).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_width(200.0);
                        style::heading(ui, "Conversations");
                        for (i, n) in ["Brannoc", "Velka", "Quillon"].iter().enumerate() {
                            ui.horizontal(|ui| {
                                let _ = ui.selectable_label(i == 0, RichText::new(*n).color(th.player).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(style::subtle(format!("{}", 12 - i * 4)));
                                });
                            });
                        }
                    });
                });
                // Parchment list (tab editor).
                ui.vertical(|ui| {
                    egui::Frame::new().fill(th.parchment).corner_radius(6).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_width(200.0);
                        for (k, on) in [("Global", true), ("Guild", true), ("Trade", false), ("Help", false)] {
                            let mut v = on;
                            ui.checkbox(&mut v, RichText::new(k).color(th.parchment_text).size(15.5));
                        }
                    });
                });
                // Event viewer bubble.
                ui.vertical(|ui| {
                    egui::Frame::new().fill(th.bubble).stroke(egui::Stroke::new(1.0, th.border)).corner_radius(6).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                        ui.set_width(260.0);
                        let job = gorgon_chat::ui::windows::events::rich_text_job(
                            "<b>Marna in Serbule:</b>\\n  Fresh Mushrooms x12\\n  <color=#d08030>Rare</color> Spores x2\\n\\n<i>Gathered this morning.</i>",
                            250.0,
                            th.bubble_text,
                        );
                        ui.add(egui::Label::new(job).wrap());
                    });
                });
            });
        });
    }
}

fn section_title(ui: &mut egui::Ui, title: &str, sub: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(fonts::ui_bold(17.0)).color(style::t().heading));
        ui.label(style::subtle(sub));
    });
    ui.add_space(6.0);
}

impl eframe::App for Designer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if self.applied != Some(self.theme) {
            style::apply(&ctx, &self.theme);
            self.applied = Some(self.theme);
        }
        self.commit_undo(now, false);
        if self.editing_from.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        // Pick up themes saved or edited elsewhere.
        if now - self.last_check > 2.0 {
            self.last_check = now;
            let sig = style::folder_signature(&style::themes_dir());
            if sig != self.folder_sig {
                self.reload_list();
            }
        }
        // Keyboard shortcuts.
        let (save, undo, redo) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::S),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                    || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z),
            )
        });
        if save {
            self.save(now);
        }
        if undo {
            self.undo(now);
        }
        if redo {
            self.redo();
        }
        // Closing with unsaved changes asks first.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }
        let title = format!("{}{} — Gorgon Theme Designer", if self.dirty() { "● " } else { "" }, self.name);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));

        self.top_bar(ui, now);
        // Status line.
        let th = style::t();
        egui::Panel::bottom("designer-status")
            .frame(egui::Frame::new().fill(th.bg_deep).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    match &self.status {
                        Some((t, err, until)) if *until > now => {
                            ui.label(RichText::new(t).color(if *err { th.danger } else { th.unread }).size(12.5));
                            ctx.request_repaint_after(std::time::Duration::from_millis(500));
                        }
                        _ => {
                            ui.label(style::subtle(format!(
                                "Themes folder: {}   ·   The viewer picks up saved changes straight away.",
                                style::themes_dir().display()
                            )));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut names = vec!["Project Gorgon defaults".to_string()];
                        names.extend(self.schemes.iter().skip(1).map(|s| s.name.clone()));
                        egui::ComboBox::from_id_salt("pv-scheme")
                            .selected_text(names.get(self.scheme).cloned().unwrap_or_default())
                            .show_ui(ui, |ui| {
                                for (i, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut self.scheme, i, n);
                                }
                            });
                        ui.label(style::subtle("Chat colours in the preview:"));
                    });
                });
            });
        self.colour_list(ui, now);
        self.preview(ui);

        // Save as.
        if let Some(mut name) = self.save_as.clone() {
            let mut close = false;
            let mut go = false;
            egui::Modal::new(egui::Id::unique("save-as")).show(&ctx, |ui| {
                ui.set_width(380.0);
                style::heading(ui, "Save as a new theme");
                ui.label(style::subtle(format!("Saved in {}", style::themes_dir().display())));
                let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text("Theme name").desired_width(f32::INFINITY));
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    go = true;
                }
                let file = style::themes_dir().join(style::file_name_for(&name));
                let exists = file.exists() && Some(&file) != self.file.as_ref();
                if exists {
                    ui.label(RichText::new(format!("{} already exists and will be replaced", file.display())).color(th.danger));
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!name.trim().is_empty(), style::primary_button("SAVE")).clicked() {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Choose a location…").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Theme", &["json"])
                                .set_directory(style::themes_dir())
                                .set_file_name(style::file_name_for(&name))
                                .save_file()
                            {
                                self.name = name.trim().to_string();
                                self.write_to(p, now);
                                close = true;
                            }
                        }
                    });
                });
            });
            if go && !name.trim().is_empty() {
                self.name = name.trim().to_string();
                let dir = style::themes_dir();
                let _ = std::fs::create_dir_all(&dir);
                self.write_to(dir.join(style::file_name_for(&name)), now);
                close = true;
            }
            self.save_as = if close { None } else { Some(name) };
        }

        // Unsaved changes.
        if let Some(p) = self.pending.clone() {
            let mut choice = None;
            egui::Modal::new(egui::Id::unique("unsaved")).show(&ctx, |ui| {
                ui.set_width(360.0);
                style::heading(ui, "Unsaved changes");
                ui.label(format!("\"{}\" has changes that aren't saved.", self.name));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(style::primary_button("SAVE")).clicked() {
                        choice = Some(0);
                    }
                    if ui.button("Discard changes").clicked() {
                        choice = Some(1);
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        choice = Some(2);
                    }
                });
            });
            match choice {
                Some(0) => {
                    self.save(now);
                    if !self.dirty() {
                        self.pending = None;
                        self.do_pending(p, &ctx, now);
                    } else {
                        self.pending = None;
                    }
                }
                Some(1) => {
                    self.pending = None;
                    self.saved = self.snapshot();
                    self.do_pending(p, &ctx, now);
                }
                Some(2) => self.pending = None,
                _ => {}
            }
        }
        // Developer aid: GORGON_DESIGNER_SHOT=out.bmp saves a screenshot and exits.
        dev_screenshot(&ctx, now);
    }
}

fn dev_screenshot(ctx: &egui::Context, now: f64) {
    static SENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Ok(path) = std::env::var("GORGON_DESIGNER_SHOT") else { return };
    if now >= 2.5 && !SENT.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let ctx2 = ctx.clone();
        let cb = egui::ScreenshotCallback::new(move |img| {
            let _ = gorgon_chat::util::platform::write_bmp(std::path::Path::new(&path), &img);
            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx2.request_repaint();
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

fn main() -> eframe::Result {
    let shot = std::env::var("GORGON_DESIGNER_SHOT").is_ok();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gorgon Theme Designer")
            .with_inner_size([1500.0, 960.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(gorgon_chat::ui::icon::app_icon()),
        persist_window: !shot,
        ..Default::default()
    };
    eframe::run_native("gorgon-theme-designer", options, Box::new(|cc| Ok(Box::new(Designer::new(cc)))))
}
