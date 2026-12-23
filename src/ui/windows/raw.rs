//! Raw chat log viewer: one file at a time or every file as one continuous feed, with per-part
//! colouring and substring / fuzzy search in one file or all of them.

use crate::app::{Action, App, Page, fmt_num};
use crate::model::channel::{KEY_JSON, tag_to_key};
use crate::model::lines::{LineIndex, LineQuery};
use crate::model::parser::{is_link_line, is_timestamp};
use crate::model::store::{LogFile, LogStore};
use crate::theme::{self, Palette};
use crate::ui::chat_rows::{FindHighlight, find_ranges, highlight_job};
use crate::ui::chat_view::{ChatView, RowDecor, RowLayout, RowSource, ViewOpts};
use crate::ui::msg_rows::drop_menu;
use crate::ui::{fonts, style};
use crate::util::fuzzy::FuzzyPattern;
use crate::util::platform;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Key, RichText, Stroke};

#[derive(Clone, PartialEq)]
struct SearchKey {
    text: String,
    fuzzy: bool,
    sensitivity: u32,
    /// None = every file.
    file: Option<usize>,
}

struct Searched {
    key: SearchKey,
    generation: u64,
    files: usize,
}

/// Lines are addressed by "feed row": their position in all files joined together.
#[derive(Default)]
pub struct RawWindow {
    /// The file on show (in the continuous feed: the one at the top of the view).
    pub selected: Option<usize>,
    pub file_filter: String,
    index: LineIndex,
    /// (file, line) to show.
    pub goto: Option<(usize, usize)>,
    /// Show every file as one continuous feed.
    pub feed: bool,
    /// Hide the file list (continuous feed only).
    pub hide_files: bool,
    pub find_text: String,
    pub find_fuzzy: bool,
    /// Search every file.
    pub search_all: bool,
    edited_at: f64,
    /// Feed rows that match the search.
    matches: Vec<u32>,
    current: Option<usize>,
    searched: Option<Searched>,
    /// The list of matches from every file.
    results: Option<ChatView>,
    /// Scroll that list to the current match.
    results_follow: bool,
    /// That list was clicked last (it gets Ctrl+C).
    results_active: bool,
    /// Feed row to centre and select / to put at the top.
    scroll_to: Option<usize>,
    scroll_top: Option<usize>,
    top_row: usize,
    focus_find: bool,
    view: Option<ChatView>,
    /// Word wrap off.
    pub no_wrap: bool,
}

impl RawWindow {
    pub fn reset(&mut self) {
        *self = Self {
            no_wrap: self.no_wrap,
            feed: self.feed,
            hide_files: self.hide_files,
            search_all: self.search_all,
            find_fuzzy: self.find_fuzzy,
            ..Self::default()
        };
    }
}

fn mono(c: Color32) -> TextFormat {
    TextFormat { font_id: FontId::monospace(13.0), color: style::chat_color(c), ..Default::default() }
}

/// How a raw line is coloured.
struct RawColours<'a> {
    palette: &'a Palette,
    /// "Colourise lines by channel".
    colourise: bool,
}

impl RawColours<'_> {
    fn st(&self, k: &str) -> Color32 {
        theme::style_of(self.palette, k).color32()
    }
    /// `k`'s colour, tinted with the channel's hue when colourising.
    fn tinted(&self, k: &str, channel: Color32) -> Color32 {
        let c = self.st(k);
        if self.colourise { theme::colourise(c, channel) } else { c }
    }
}

/// The channel colour of a timestamped line (for colouring its continuation lines).
fn line_channel_colour(line: &str, rc: &RawColours) -> Option<Color32> {
    let b = line.as_bytes();
    if !is_timestamp(b) || line.len() < 18 {
        return None;
    }
    let rest = &line[18..];
    if rest.starts_with("**") {
        return Some(rc.st("@system"));
    }
    let close = rest.strip_prefix('[').and_then(|r| r.find("] "))?;
    let (key, _) = tag_to_key(&rest[1..close + 1]);
    Some(rc.st(&key))
}

/// Colour one raw line by its parts. `cont` is the colour for a line that continues the previous
/// message.
fn raw_line_job(line: &str, rc: &RawColours, cont: Option<Color32>) -> LayoutJob {
    let mut job = LayoutJob::default();
    let b = line.as_bytes();
    if is_timestamp(b) && line.len() >= 17 {
        let rest = line.get(18..).unwrap_or("");
        let sys = rest.starts_with("**");
        let chan = line_channel_colour(line, rc).unwrap_or_else(|| rc.st(theme::K_CUSTOM));
        let ts = rc.tinted(theme::K_TIMESTAMP, chan);
        job.append(&line[..17], 0.0, mono(ts));
        job.append("  ", 0.0, mono(ts));
        if sys {
            job.append(rest, 0.0, mono(rc.st("@system")));
            return job;
        }
        if rest.starts_with('[') {
            if let Some(close) = rest.find("] ") {
                let tag = &rest[1..close];
                let (key, _) = tag_to_key(tag);
                let cc = rc.st(&key);
                let tag_c = if rc.palette.contains_key(theme::K_TAG) { rc.tinted(theme::K_TAG, cc) } else { cc };
                job.append(&rest[..close + 2], 0.0, mono(tag_c));
                let body = &rest[close + 2..];
                if key == KEY_JSON {
                    json_colour(&mut job, body, rc);
                    return job;
                }
                if let Some(ci) = body.find(": ") {
                    let name = &body[..ci];
                    if ci <= 48 && !name.is_empty() {
                        let nk = if key == "#npc" { theme::K_NPC } else { theme::K_PLAYER };
                        let nc = rc.tinted(nk, cc);
                        job.append(name, 0.0, mono(nc));
                        job.append(": ", 0.0, mono(nc));
                        job.append(&body[ci + 2..], 0.0, mono(cc));
                        return job;
                    }
                }
                job.append(body, 0.0, mono(cc));
                return job;
            }
        }
        job.append(rest, 0.0, mono(chan));
    } else if is_link_line(line) {
        let c = match cont {
            Some(ch) => rc.tinted(theme::K_ITEM, ch),
            None => rc.st(theme::K_ITEM),
        };
        job.append(line, 0.0, mono(c));
    } else {
        job.append(line, 0.0, mono(cont.unwrap_or_else(|| rc.st(theme::K_CUSTOM))));
    }
    job
}

/// Colour JSON with the scheme's JSON key / text / number / punctuation colours.
fn json_colour(job: &mut LayoutJob, s: &str, rc: &RawColours) {
    let key_c = rc.st(theme::K_JSON_KEY);
    let str_c = rc.st(theme::K_JSON_STRING);
    let num_c = rc.st(theme::K_JSON_NUMBER);
    let punct = rc.st(theme::K_JSON_PUNCT);
    let mut chars = s.char_indices().peekable();
    let mut last = 0;
    let mut pending: Vec<(usize, usize, Color32)> = Vec::new();
    while let Some((i, c)) = chars.next() {
        if c == '"' {
            let start = i;
            let mut end = s.len();
            let mut esc = false;
            for (j, d) in chars.by_ref() {
                if esc {
                    esc = false;
                } else if d == '\\' {
                    esc = true;
                } else if d == '"' {
                    end = j + 1;
                    break;
                }
            }
            let is_key = s[end..].trim_start().starts_with(':');
            pending.push((start, end, if is_key { key_c } else { str_c }));
        } else if c.is_ascii_digit() || c == '-' {
            let start = i;
            let mut end = i + 1;
            while let Some(&(j, d)) = chars.peek() {
                if d.is_ascii_digit() || d == '.' {
                    end = j + 1;
                    chars.next();
                } else {
                    break;
                }
            }
            pending.push((start, end, num_c));
        }
    }
    for (s0, e0, c) in pending {
        if s0 > last {
            job.append(&s[last..s0], 0.0, mono(punct));
        }
        job.append(&s[s0..e0], 0.0, mono(c));
        last = e0;
    }
    if last < s.len() {
        job.append(&s[last..], 0.0, mono(punct));
    }
}

impl App {
    /// Show `file` on its own (or scroll the continuous feed to it).
    fn raw_select(&mut self, file: usize) {
        if self.raw.selected != Some(file) {
            self.raw.selected = Some(file);
            if !self.raw.feed {
                self.raw.view = None;
            }
        }
    }

    /// Go to a feed row, opening its file if needed.
    fn raw_goto_row(&mut self, row: usize) {
        let (f, _) = self.raw.index.locate(row);
        self.raw_select(f);
        self.raw.scroll_to = Some(row);
    }

    fn raw_set_feed(&mut self, feed: bool) {
        if self.raw.feed == feed {
            return;
        }
        // Stay at the same place in the log.
        let row = self.raw.top_row;
        let bottom = self.raw.view.as_ref().is_none_or(|v| v.follow);
        self.raw.feed = feed;
        self.raw.view = None;
        if feed && bottom && self.raw.selected == self.raw.index.files().checked_sub(1) {
            return; // the newest messages: the feed opens there anyway
        }
        if row < self.raw.index.len() {
            self.raw.selected = Some(self.raw.index.locate(row).0);
            self.raw.scroll_top = Some(row);
        }
    }

    pub fn raw_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let now = ui.input(|i| i.time);
        if self.raw.index.generation != store.generation {
            self.raw.index.update(store);
        }
        let files = self.raw.index.files();
        if let Some((f, line)) = self.raw.goto.take() {
            if f < files {
                let row = self.raw.index.row_of(f, line);
                self.raw_goto_row(row);
            }
        }
        if files == 0 {
            self.raw.selected = None;
        } else {
            let f = self.raw.selected.unwrap_or(files - 1).min(files - 1);
            self.raw_select(f);
        }
        if !self.modal_open() && ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            self.raw.focus_find = true;
        }
        let palette = self.palette().clone();
        if !(self.raw.feed && self.raw.hide_files) {
            self.raw_files_ui(ui, store, now);
        }

        egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_chat)).show(ui, |ui| {
            let Some(fi) = self.raw.selected else {
                ui.centered_and_justified(|ui| ui.label(style::subtle("No chat log files")));
                return;
            };
            self.raw_toolbar_ui(ui, store, fi, now);
            // The rows on show: everything, or one file.
            let fi = self.raw.selected.unwrap_or(fi);
            let rows = if self.raw.feed { 0..self.raw.index.len() } else { self.raw.index.file_rows(fi) };
            let all = self.raw.search_all || self.raw.feed;
            self.raw_search(ui, store, fi, now);
            let find = (!self.raw.find_text.trim().is_empty()).then(|| {
                if self.raw.find_fuzzy {
                    FindHighlight::Fuzzy(FuzzyPattern::new(&self.raw.find_text, self.settings.fuzzy_sensitivity))
                } else {
                    FindHighlight::Substring(self.raw.find_text.trim().to_string())
                }
            });
            let current = self.raw.current.and_then(|c| self.raw.matches.get(c)).map(|&r| r as usize);
            let index = std::mem::take(&mut self.raw.index);
            let matches = std::mem::take(&mut self.raw.matches);
            let opts = ViewOpts {
                pad_left: 10.0,
                fade_in: None,
                wrap: !self.raw.no_wrap,
                ..self.view_opts("Empty file")
            };
            let keyboard = opts.keyboard;
            let drop_item = self.drop_item_name();
            let mut show_in_chat: Option<usize> = None;
            let mut copy_line: Option<usize> = None;
            let mut show_line: Option<usize> = None;
            let mut drop_action: Option<Action> = None;
            let msg_of = |row: usize| {
                let (f, l) = index.locate(row);
                store.msg_at_line(f as u32, l as u32)
            };
            let mut line_menu = |ui: &mut egui::Ui, row: usize, in_results: bool, show_line: &mut Option<usize>| {
                if in_results && ui.add(style::menu_item("📄", "Show in the log below")).clicked() {
                    *show_line = Some(row);
                    ui.close();
                }
                if ui.add(style::menu_item("↪", "Show in chat")).clicked() {
                    show_in_chat = Some(row);
                    ui.close();
                }
                if let Some(a) = msg_of(row).and_then(|m| drop_menu(ui, drop_item.as_deref(), m)) {
                    drop_action = Some(a);
                    ui.close();
                }
                if ui.add(style::menu_item("📋", "Copy line").shortcut_text("Ctrl+C")).clicked() {
                    copy_line = Some(row);
                    ui.close();
                }
            };
            let digits = 4;

            // Matches from every file, above the log.
            if all && find.is_some() {
                let mut results = self.raw.results.take().unwrap_or_else(|| {
                    let mut v = ChatView::new("raw-results");
                    v.scroll_to_bottom();
                    v
                });
                if let (Some(c), true) = (self.raw.current, self.raw.results_follow) {
                    results.jump_to(c, None, now);
                    results.select_single(matches[c] as u64);
                }
                self.raw.results_follow = false;
                let r = egui::Panel::top("raw-results")
                    .resizable(true)
                    .default_size((ui.available_height() * 0.4).max(120.0))
                    .size_range(80.0..=(ui.available_height() - 80.0).max(81.0))
                    .frame(egui::Frame::new().fill(style::t().bg_chat))
                    .show(ui, |ui| {
                        let src = RawRows {
                            store,
                            index: &index,
                            rows: Rows::Listed(&matches),
                            palette: &palette,
                            colourise: self.settings.colourise_by_channel,
                            find: find.as_ref(),
                            matches: &matches,
                            current: None,
                            digits,
                            file_headers: true,
                        };
                        let opts = ViewOpts {
                            keyboard: keyboard && self.raw.results_active,
                            empty_text: "No line in any chat log matches".into(),
                            ..opts.clone()
                        };
                        results.show(ui, &src, &opts, &mut |ui, i| {
                            line_menu(ui, matches[i] as usize, true, &mut show_line)
                        })
                    })
                    .inner;
                // A strong line between the results and the log.
                let top = ui.available_rect_before_wrap();
                let edge = Stroke::new(3.0, style::t().border_strong);
                ui.painter().line_segment([top.left_top(), top.right_top()], edge);
                ui.add_space(3.0);
                if let Some(i) = r.clicked_row {
                    self.raw.results_active = true;
                    self.raw.current = Some(i);
                    show_line = Some(matches[i] as usize);
                }
                self.note_copied(r.copied, now);
                self.raw.results = Some(results);
            } else {
                self.raw.results_active = false;
            }

            let id = if self.raw.feed { ("raw-feed", 0) } else { ("raw-view", fi) };
            let mut view = self.raw.view.take().unwrap_or_else(|| {
                let mut v = ChatView::new(id);
                if self.raw.feed || fi + 1 == files {
                    v.scroll_to_bottom();
                }
                v
            });
            if std::mem::take(&mut self.latest_request) {
                view.scroll_to_bottom();
            }
            if let Some(r) = self.raw.scroll_top.take().filter(|r| rows.contains(r)) {
                view.set_top(r - rows.start);
            }
            if let Some(r) = self.raw.scroll_to.take().filter(|r| rows.contains(r)) {
                view.jump_to(r - rows.start, Some(r as u64), now);
                view.select_single(r as u64);
            }
            let src = RawRows {
                store,
                index: &index,
                rows: Rows::Range(rows.clone()),
                palette: &palette,
                colourise: self.settings.colourise_by_channel,
                find: find.as_ref(),
                matches: &matches,
                current,
                digits,
                file_headers: self.raw.feed,
            };
            let opts = ViewOpts { keyboard: keyboard && !self.raw.results_active, ..opts };
            let res = view.show(ui, &src, &opts, &mut |ui, i| line_menu(ui, rows.start + i, false, &mut show_line));
            drop(src);
            if res.clicked_row.is_some() {
                self.raw.results_active = false;
            }
            if let Some(i) = res.double_clicked_row {
                show_in_chat = Some(rows.start + i);
            }
            if let Some(i) = res.top_row {
                self.raw.top_row = rows.start + i;
                if self.raw.feed {
                    // The file list follows the feed.
                    self.raw.selected = Some(index.locate(rows.start + i).0);
                }
            }
            self.raw.view = Some(view);

            if let Some(m) = show_in_chat.and_then(msg_of) {
                self.actions.push(Action::JumpTo(m));
            }
            self.actions.extend(drop_action);
            if let Some(r) = copy_line {
                ui.ctx().copy_text(index.line(store, r).to_string());
                self.toast("Copied line", false, now);
            }
            self.raw.index = index;
            self.raw.matches = matches;
            if let Some(r) = show_line {
                self.raw_goto_row(r);
                ui.ctx().request_repaint();
            }
            self.note_view(&res, now);
        });
    }

    /// The list of log files on the left.
    fn raw_files_ui(&mut self, ui: &mut egui::Ui, store: &LogStore, now: f64) {
        let mut open_external: Option<std::path::PathBuf> = None;
        egui::Panel::left("raw-files")
            .resizable(true)
            .default_size(230.0)
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    style::heading(ui, "Chat log files");
                    ui.label(style::subtle(format!("{}", store.files.len())));
                });
                ui.add(
                    egui::TextEdit::singleline(&mut self.raw.file_filter)
                        .hint_text("Filter (e.g. 26-11)")
                        .desired_width(f32::INFINITY),
                );
                ui.label(style::subtle("Right-click a file for more options"));
                let filter = self.raw.file_filter.to_lowercase();
                let list: Vec<usize> = (0..store.files.len())
                    .rev()
                    .filter(|&i| filter.is_empty() || store.files[i].name.to_lowercase().contains(&filter))
                    .collect();
                let mut clicked = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                    ui,
                    38.0,
                    list.len(),
                    |ui, range| {
                        let th = style::t();
                        for li in range {
                            let i = list[li];
                            let f = &store.files[i];
                            let sel = self.raw.selected == Some(i);
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), egui::Sense::click());
                            let fill = if sel {
                                th.accent_fill_dim
                            } else if resp.hovered() {
                                th.bg_raised
                            } else {
                                Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(rect.shrink(1.0), 5, fill);
                            ui.painter().text(
                                rect.min + egui::vec2(10.0, 4.0),
                                egui::Align2::LEFT_TOP,
                                file_title(f),
                                fonts::ui_medium(13.5),
                                if sel { th.accent_bright } else { th.text },
                            );
                            ui.painter().text(
                                rect.min + egui::vec2(10.0, 21.0),
                                egui::Align2::LEFT_TOP,
                                format!("{} · {} KB · {} msgs", f.name, f.size / 1024, fmt_num(f.msg_count as usize)),
                                egui::FontId::proportional(11.0),
                                th.text_faint,
                            );
                            if resp.clicked() {
                                clicked = Some(i);
                            }
                            resp.context_menu(|ui| {
                                let ed = if self.settings.external_editor.trim().is_empty() {
                                    "default app".to_string()
                                } else {
                                    self.settings.external_editor.clone()
                                };
                                if ui.add(style::menu_item("↗", format!("Open in external editor ({ed})"))).clicked() {
                                    open_external = Some(f.path.clone());
                                    ui.close();
                                }
                                if cfg!(windows) && ui.add(style::menu_item("📂", "Show in Explorer")).clicked() {
                                    platform::show_in_file_manager(&f.path);
                                    ui.close();
                                }
                                if ui.add(style::menu_item("📋", "Copy path")).clicked() {
                                    ui.ctx().copy_text(f.path.display().to_string());
                                    ui.close();
                                }
                                if ui.add(style::menu_item("⚙", "Choose external editor…")).clicked() {
                                    self.page = Page::Settings;
                                    self.settings_win.section = crate::ui::windows::settings_win::Section::Files;
                                    ui.close();
                                }
                            });
                        }
                    },
                );
                if let Some(i) = clicked {
                    if self.raw.feed || self.raw.selected != Some(i) {
                        self.raw_select(i);
                        self.raw.scroll_top = Some(self.raw.index.file_rows(i).start);
                    }
                }
            });
        if let Some(p) = open_external {
            self.raw_open_external(&p, now);
        }
    }

    fn raw_open_external(&mut self, path: &std::path::Path, now: f64) {
        let ed = self.settings.external_editor.clone();
        if let Err(e) = platform::open_external(Some(&ed), path) {
            self.toast(e, true, now);
        }
    }

    /// What's on show, how, and the search box.
    fn raw_toolbar_ui(&mut self, ui: &mut egui::Ui, store: &LogStore, fi: usize, now: f64) {
        let file = &store.files[fi];
        let mut feed = self.raw.feed;
        let mut open = false;
        egui::Frame::new().fill(style::t().bg_raised).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut feed, false, "One file").on_hover_text("Show the file chosen on the left");
                ui.selectable_value(&mut feed, true, "All files")
                    .on_hover_text("Show every chat log as one continuous feed, oldest first");
                if feed {
                    let label = if self.raw.hide_files { "⏵ Show file list" } else { "⏴ Hide file list" };
                    if ui.button(label).clicked() {
                        self.raw.hide_files = !self.raw.hide_files;
                    }
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("📄 {}", file.name)).font(fonts::ui_bold(15.0)).color(style::t().heading),
                );
                let n = if self.raw.feed { self.raw.index.len() } else { self.raw.index.file_rows(fi).len() };
                ui.label(style::subtle(if self.raw.feed {
                    format!("{} lines in {} files", fmt_num(n), store.files.len())
                } else {
                    format!("{} lines", fmt_num(n))
                }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("↗ Open externally").on_hover_text(&file.name).clicked() {
                        open = true;
                    }
                    let mut wrap = !self.raw.no_wrap;
                    if style::checkbox(ui, &mut wrap, "Word wrap")
                        .on_hover_text("When off, Shift + mouse wheel scrolls sideways")
                        .changed()
                    {
                        self.raw.no_wrap = !wrap;
                    }
                });
            });
            ui.horizontal(|ui| {
                let all = self.raw.search_all || feed;
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.raw.find_text)
                        .hint_text(if all { "Search all chat logs… (Ctrl+F)" } else { "Find in this file… (Ctrl+F)" })
                        .desired_width(300.0),
                );
                if r.changed() {
                    self.raw.edited_at = now;
                }
                if self.raw.focus_find {
                    r.request_focus();
                    self.raw.focus_find = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let back = ui.input(|i| i.modifiers.shift);
                    self.raw_step(!back);
                    r.request_focus();
                }
                if !self.raw.find_text.is_empty() && ui.button("✖").on_hover_text("Clear the search").clicked() {
                    self.raw.find_text.clear();
                }
                ui.add_enabled_ui(!feed, |ui| {
                    let mut on = all;
                    if style::checkbox(ui, &mut on, "All chat logs")
                        .on_hover_text("Search every chat log file, not just the one on show")
                        .on_disabled_hover_text("The continuous feed always searches every chat log")
                        .changed()
                    {
                        self.raw.search_all = on;
                    }
                });
                style::checkbox(ui, &mut self.raw.find_fuzzy, "Fuzzy");
                if ui.button("⏶").on_hover_text("Previous match (Shift+Enter)").clicked() {
                    self.raw_step(false);
                }
                if ui.button("⏷").on_hover_text("Next match (Enter)").clicked() {
                    self.raw_step(true);
                }
                if !self.raw.find_text.trim().is_empty() && self.raw.searched.is_some() {
                    let n = self.raw.matches.len();
                    ui.label(style::subtle(match (n, self.raw.current) {
                        (0, _) => "no matches".to_string(),
                        (_, Some(c)) => format!("{} / {}", fmt_num(c + 1), fmt_num(n)),
                        (_, None) => format!("{} matching lines", fmt_num(n)),
                    }));
                }
            });
        });
        if open {
            self.raw_open_external(&file.path, now);
        }
        self.raw_set_feed(feed);
    }

    /// Keep `matches` up to date with the search box and the logs.
    fn raw_search(&mut self, ui: &egui::Ui, store: &LogStore, fi: usize, now: f64) {
        let raw = &mut self.raw;
        let text = raw.find_text.trim().to_string();
        if text.is_empty() {
            raw.searched = None;
            raw.matches.clear();
            raw.current = None;
            return;
        }
        let all = raw.search_all || raw.feed;
        let sens = self.settings.fuzzy_sensitivity;
        let key = SearchKey {
            text,
            fuzzy: raw.find_fuzzy,
            sensitivity: (sens * 100.0) as u32,
            file: (!all).then_some(fi),
        };
        let rows = if all { 0..raw.index.len() } else { raw.index.file_rows(fi) };
        let same = raw.searched.as_ref().is_some_and(|s| s.key == key);
        if same && raw.searched.as_ref().is_some_and(|s| s.generation == store.generation) {
            return;
        }
        let q = LineQuery::new(&key.text, key.fuzzy, sens);
        if same {
            // The game wrote more: only the last file seen (and newer ones) can have changed.
            let files = raw.searched.as_ref().map(|s| s.files).unwrap_or(0);
            let from = raw.index.file_rows(files.saturating_sub(1)).start.max(rows.start);
            let keep = raw.matches.partition_point(|&r| (r as usize) < from);
            raw.matches.truncate(keep);
            raw.matches.extend(raw.index.search(store, from..rows.end.max(from), &q));
        } else {
            // Wait for a short pause in typing.
            let wait = raw.edited_at + 0.12 - now;
            if wait > 0.0 {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wait));
                return;
            }
            raw.matches = raw.index.search(store, rows, &q);
            raw.current = None;
            raw.results = None;
            if !all {
                // Within one file go straight to the first match.
                raw.current = (!raw.matches.is_empty()).then_some(0);
                raw.scroll_to = raw.matches.first().map(|&r| r as usize);
            }
        }
        raw.current = raw.current.filter(|&c| c < raw.matches.len());
        raw.searched = Some(Searched { key, generation: store.generation, files: raw.index.files() });
    }

    /// Go to the next / previous match.
    fn raw_step(&mut self, forward: bool) {
        let n = self.raw.matches.len();
        if n == 0 {
            return;
        }
        let c = match (self.raw.current, forward) {
            // Results from every log start at the newest.
            (None, _) => n - 1,
            (Some(c), true) => (c + 1) % n,
            (Some(c), false) => (c + n - 1) % n,
        };
        self.raw.current = Some(c);
        self.raw.results_follow = true;
        self.raw_goto_row(self.raw.matches[c] as usize);
    }
}

fn file_title(f: &LogFile) -> String {
    f.date.map(|d| d.format("%a %-d %b %Y").to_string()).unwrap_or_else(|| f.name.clone())
}

enum Rows<'a> {
    /// Consecutive feed rows.
    Range(std::ops::Range<usize>),
    /// Chosen feed rows, ascending.
    Listed(&'a [u32]),
}

struct RawRows<'a> {
    store: &'a LogStore,
    index: &'a LineIndex,
    rows: Rows<'a>,
    palette: &'a Palette,
    colourise: bool,
    find: Option<&'a FindHighlight>,
    /// Feed rows that match the search.
    matches: &'a [u32],
    current: Option<usize>,
    digits: usize,
    /// Head each file's rows with its date and name.
    file_headers: bool,
}

impl RawRows<'_> {
    fn feed_row(&self, i: usize) -> usize {
        match &self.rows {
            Rows::Range(r) => r.start + i,
            Rows::Listed(l) => l[i] as usize,
        }
    }
}

impl RowSource for RawRows<'_> {
    fn len(&self) -> usize {
        match &self.rows {
            Rows::Range(r) => r.len(),
            Rows::Listed(l) => l.len(),
        }
    }
    fn id_of(&self, i: usize) -> u64 {
        self.feed_row(i) as u64
    }
    fn layout(&self, ui: &egui::Ui, i: usize, wrap: f32) -> RowLayout {
        let row = self.feed_row(i);
        let (file, line) = self.index.locate(row);
        let l = self.index.line(self.store, row);
        let gutter = ui.painter().layout_no_wrap(
            format!("{:>w$}", line + 1, w = self.digits),
            FontId::monospace(12.0),
            style::t().text_faint,
        );
        let indent = gutter.size().x + 14.0;
        let rc = RawColours { palette: self.palette, colourise: self.colourise };
        // Lines without a timestamp continue the message above: find its channel colour.
        let cont = if is_timestamp(l.as_bytes()) {
            None
        } else {
            (row - line.min(200)..row).rev().find_map(|r| line_channel_colour(self.index.line(self.store, r), &rc))
        };
        let mut job = raw_line_job(l, &rc, cont);
        job.wrap.max_width = (wrap - indent).max(60.0);
        if let Some(f) = self.find {
            if self.matches.binary_search(&(row as u32)).is_ok() {
                let ranges = find_ranges(&job.text, 0, f);
                highlight_job(&mut job, &ranges, style::t().find_bg, None);
            }
        }
        let galley = ui.painter().layout_job(job);
        let new_file = self.file_headers && (i == 0 || self.index.locate(self.feed_row(i - 1)).0 != file);
        let header = new_file.then(|| {
            let f = &self.store.files[file];
            let col = style::chat_color(theme::style_of(self.palette, theme::K_DAY).color32());
            ui.painter().layout_no_wrap(format!("{}  ·  {}", file_title(f), f.name), fonts::ui_medium(13.5), col)
        });
        RowLayout { header, indent, gutter: Some(gutter), ..RowLayout::new(galley) }
    }
    fn decor(&self, i: usize) -> RowDecor {
        RowDecor { current_match: self.current == Some(self.feed_row(i)), ..Default::default() }
    }
    fn copy_text(&self, i: usize) -> String {
        self.index.line(self.store, self.feed_row(i)).to_string()
    }
}
