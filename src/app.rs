//! Application state and the main window.

use crate::gorgon::{self, GorgonSettings};
use crate::model::channel::{ChannelClass, KEY_SYSTEM};
use crate::model::game_data::Source;
use crate::model::store::{LoadProgress, LogStore, NONE};
use crate::search;
use crate::settings::{AppSettings, Bookmark, ChatTab, ColorScheme, HighlightMode};
use crate::theme::{self, Palette};
use crate::ui::chat_rows::RowStyle;
use crate::ui::chat_view::{ChatView, ViewOpts, ViewResult};
use crate::ui::find::{FindNav, FindState};
use crate::ui::fonts::{self, ChatFonts};
use crate::ui::msg_rows::{MenuCaps, MenuState, MsgRows, message_menu};
use crate::ui::style;
use crate::ui::windows::{
    combat::CombatWindow, drops::DropsWindow, events::EventsWindow, raw::RawWindow, settings_win::SettingsWindow, tells::TellsWindow,
};
use crate::util::platform;
use crate::util::time::{self, TimeFmt, TzChoice};
use egui::{Color32, Key, RichText};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, RwLock};

#[derive(Clone, Debug)]
pub enum Action {
    SeeAll(String),
    SearchPlayer(String),
    OpenTells(String),
    Highlight(String),
    Unhighlight(String),
    HidePlayer(String),
    PermaHide(String),
    DimChannel(String),
    UndimChannel(String),
    HideChannel(String),
    ToggleBookmark(u32),
    JumpTo(u32),
    ShowInRaw(u32),
    ShowInExplorer(u32),
    CopyText(u32),
    CopyRaw(u32),
    DropStart(u32),
    DropEnd(u32),
    DropClear,
}

/// The pages of the main window (tabs above the search bar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Chat,
    Tells,
    Combat,
    Events,
    Drops,
    Raw,
    Bookmarks,
    Settings,
}

impl Page {
    pub const ALL: [Page; 8] = [
        Page::Chat,
        Page::Tells,
        Page::Combat,
        Page::Events,
        Page::Drops,
        Page::Raw,
        Page::Bookmarks,
        Page::Settings,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            Page::Chat => "💬",
            Page::Tells => "✉",
            Page::Combat => "⚔",
            Page::Events => "📜",
            Page::Drops => "🎲",
            Page::Raw => "📄",
            Page::Bookmarks => "🔖",
            Page::Settings => "⚙",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Chat => "Chat",
            Page::Tells => "Tells",
            Page::Combat => "Combat",
            Page::Events => "Events",
            Page::Drops => "Drop rates",
            Page::Raw => "Raw logs",
            Page::Bookmarks => "Bookmarks",
            Page::Settings => "Settings",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Page::Chat => "Your chat tabs",
            Page::Tells => "Tells inbox: every private conversation",
            Page::Combat => "Combat log viewer",
            Page::Events => "Event viewer ([JSON] lines)",
            Page::Drops => "Drop rate calculator",
            Page::Raw => "Raw chat log files",
            Page::Bookmarks => "Bookmarks (Ctrl+B toggles, Ctrl+↑ / Ctrl+↓ move between them)",
            Page::Settings => "Settings",
        }
    }

    pub fn from_name(s: &str) -> Option<Page> {
        Some(match s {
            "chat" => Page::Chat,
            "tells" => Page::Tells,
            "combat" => Page::Combat,
            "events" => Page::Events,
            "drops" => Page::Drops,
            "raw" => Page::Raw,
            "bookmarks" => Page::Bookmarks,
            "settings" => Page::Settings,
            _ => return None,
        })
    }
}

pub struct Loading {
    pub progress: Arc<LoadProgress>,
    pub rx: Receiver<LogStore>,
    pub dir: PathBuf,
}

#[derive(Default)]
pub struct TabState {
    pub view: Option<ChatView>,
    pub rows: Vec<u32>,
    pub built_gen: u64,
    pub sig: u64,
    pub unread: usize,
    pub find: FindState,
}

pub struct SearchState {
    pub text: String,
    pub sig: u64,
    pub rows: Vec<u32>,
    pub view: ChatView,
    pub find: FindState,
    pub took_ms: f64,
}

pub struct PlayerModal {
    pub name: String,
    pub rows: Vec<u32>,
    pub view: ChatView,
    pub find: FindState,
}

#[derive(Default)]
pub struct PlayerPicker {
    pub open: bool,
    pub input: String,
    pub tags: Vec<String>,
    pub focus: bool,
}

pub struct TabEditor {
    pub index: Option<usize>,
    pub tab: ChatTab,
    pub new_channel: String,
}

pub struct Toast {
    pub text: String,
    pub until: f64,
    pub error: bool,
}

pub struct BackupState {
    pub rx: Receiver<crate::util::backup::BackupMsg>,
    pub progress: (usize, usize),
}

/// Pre-resolved filter for a tab.
pub struct FilterCtx {
    hidden_channels: Vec<bool>,
    tab_channels: Vec<bool>,
    all: bool,
    system_ok: bool,
    perma: HashSet<u32>,
    tab_hidden: HashSet<u32>,
    character: Option<u16>,
}

impl FilterCtx {
    pub fn new(store: &LogStore, settings: &AppSettings, tab: Option<&ChatTab>, apply_universal_hide: bool) -> Self {
        let n = store.channels.len();
        let mut hidden_channels = vec![false; n];
        let mut tab_channels = vec![false; n];
        for i in 0..n {
            let key = store.channels.key(i as u16);
            if apply_universal_hide && settings.universal_hide.contains(key) {
                hidden_channels[i] = true;
            }
            if let Some(t) = tab {
                if t.channels.contains(key) {
                    tab_channels[i] = true;
                }
            }
        }
        let perma = settings.perma_hidden.iter().filter_map(|n| store.name_id_ci(n)).collect();
        let tab_hidden =
            tab.map(|t| t.hidden_players.iter().filter_map(|n| store.name_id_ci(n)).collect()).unwrap_or_default();
        let character = settings.character_filter.as_ref().and_then(|c| {
            store.characters.iter().position(|ch| format!("{}@{}", ch.name, ch.server) == *c).map(|i| i as u16)
        });
        Self {
            hidden_channels,
            tab_channels,
            all: tab.map(|t| t.all_channels).unwrap_or(true),
            system_ok: settings.show_area_dividers,
            perma,
            tab_hidden,
            character,
        }
    }

    #[inline]
    pub fn passes(&self, store: &LogStore, idx: u32) -> bool {
        let m = &store.msgs[idx as usize];
        let ch = m.channel as usize;
        if ch < self.hidden_channels.len() && self.hidden_channels[ch] {
            return false;
        }
        if let Some(c) = self.character {
            if m.character != c {
                return false;
            }
        }
        if m.sender != NONE && (self.perma.contains(&m.sender) || self.tab_hidden.contains(&m.sender)) {
            return false;
        }
        if m.partner != NONE && self.perma.contains(&m.partner) {
            return false;
        }
        let is_system = store.channels.class(m.channel) == ChannelClass::System;
        if is_system {
            return self.system_ok;
        }
        self.all || (ch < self.tab_channels.len() && self.tab_channels[ch])
    }
}

pub struct App {
    pub settings: AppSettings,
    pub settings_dirty: bool,
    pub last_save: f64,
    pub gorgon: Option<GorgonSettings>,
    pub gorgon_error: Option<String>,
    pub game_palette: Palette,
    pub store: Option<Arc<RwLock<LogStore>>>,
    pub loading: Option<Loading>,
    pub chat_fonts: ChatFonts,
    pub fonts_dirty: bool,
    pub font_error: Option<String>,
    pub applied_zoom: f32,

    pub tab_states: HashMap<u64, TabState>,
    pub search_text: String,
    pub search_edit_time: f64,
    pub search: Option<SearchState>,
    pub search_focus: bool,

    pub tells: TellsWindow,
    pub combat: CombatWindow,
    pub events: EventsWindow,
    pub drops: DropsWindow,
    pub raw: RawWindow,
    pub settings_win: SettingsWindow,
    pub page: Page,
    shown_page: Page,
    page_switch_time: f64,
    /// The status bar's "Latest messages" button was clicked.
    pub latest_request: bool,
    /// Rows below the current page's viewport (None = at the bottom / no list).
    pub view_newer: Option<usize>,
    /// Incoming tells since the Tells page was last open.
    pub tells_unread: usize,
    /// The UI theme last applied (name and colours), to notice changes.
    applied_theme: Option<(String, style::Theme)>,
    /// Chat colour schemes from the `chat-themes` folder.
    pub schemes: Vec<theme::ChatScheme>,
    /// The selected scheme was edited and needs writing to its file.
    pub scheme_dirty: bool,
    /// Signatures of the `ui-themes` and `chat-themes` folders, to pick up edits made elsewhere
    /// (e.g. by the theme designer).
    folder_sigs: (u64, u64),
    last_folder_check: f64,
    shot_at: Option<f64>,
    shot_sent: bool,

    pub player_modal: Option<PlayerModal>,
    pub picker: PlayerPicker,
    pub tab_editor: Option<TabEditor>,
    pub setup_open: bool,

    pub hovered_msg: Option<u32>,
    pub top_msg: Option<u32>,
    pub toasts: Vec<Toast>,
    pub fade_in: Arc<HashMap<u64, f64>>,
    pub last_refresh: f64,
    pub bookmark_set: HashSet<u32>,
    pub bookmark_gen: u64,
    pub backup: Option<BackupState>,
    pub system_fonts: Option<Vec<String>>,
    pub actions: Vec<Action>,
    /// Developer aid (PGCHAT_DEMO): UI states applied once the logs are loaded.
    pub demo: Option<String>,
    /// When the visible list last changed (tab switch / search), for the fade-in.
    pub view_switch_time: f64,
    view_key: (u64, bool),
    /// Don't write settings (demo / screenshot runs).
    pub no_save: bool,
}

fn hash_of<T: Hash>(t: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open_file: Option<PathBuf>) -> Self {
        let settings = AppSettings::load();
        let no_save = std::env::var("PGCHAT_SHOT").is_ok()
            || std::env::var("PGCHAT_OPEN").map(|s| !s.is_empty()).unwrap_or(false)
            || std::env::var("PGCHAT_DEMO").map(|s| !s.is_empty()).unwrap_or(false);
        let _ = open_file;
        // Developer aid: PGCHAT_CACHE keeps downloaded game data in another folder.
        let dir = std::env::var_os("PGCHAT_CACHE").map(PathBuf::from).unwrap_or_else(platform::game_data_dir);
        Self::build(&cc.egui_ctx, settings, no_save, Source::official(dir))
    }

    /// The app with the given settings. With `no_save` nothing is written to the user's files.
    pub fn build(ctx: &egui::Context, mut settings: AppSettings, no_save: bool, game_data: Source) -> Self {
        let mut problems = style::load_themes();
        style::apply(ctx, &style::find_theme(&settings.ui_theme).theme);
        // Chat colour schemes live in files; older versions kept them in settings.json.
        let dir = theme::schemes_dir();
        if let Err(e) = theme::seed_dir(&dir) {
            problems.push(e);
        }
        let (mut schemes, p) = theme::read_dir(&dir);
        problems.extend(p);
        let legacy = settings.take_legacy_schemes();
        let migrated = !legacy.is_empty();
        if migrated && !no_save {
            // Keep a copy of the settings as they were before the move.
            let sp = AppSettings::path();
            let backup = sp.with_file_name("settings.before-chat-themes.json");
            if !backup.exists() {
                let _ = std::fs::copy(&sp, &backup);
            }
        }
        for mut l in legacy {
            if schemes.iter().any(|x| theme::norm(&x.name) == theme::norm(&l.name)) {
                continue;
            }
            if !no_save {
                if let Err(e) = theme::save_scheme(&dir, &mut l) {
                    problems.push(e);
                }
            }
            schemes.push(l);
        }
        let drops_used = settings.drops.item.is_some();
        let mut app = Self {
            chat_fonts: ChatFonts { size: settings.chat_font_size, has_bold: true, has_italic: true },
            settings,
            settings_dirty: false,
            last_save: 0.0,
            gorgon: None,
            gorgon_error: None,
            game_palette: theme::pg_defaults(),
            store: None,
            loading: None,
            fonts_dirty: true,
            font_error: None,
            applied_zoom: 0.0,
            tab_states: HashMap::new(),
            search_text: String::new(),
            search_edit_time: 0.0,
            search: None,
            search_focus: false,
            tells: TellsWindow::default(),
            combat: CombatWindow::default(),
            events: EventsWindow::default(),
            drops: DropsWindow::new(ctx, game_data, drops_used),
            raw: RawWindow::default(),
            settings_win: SettingsWindow::default(),
            page: Page::Chat,
            shown_page: Page::Chat,
            page_switch_time: 0.0,
            latest_request: false,
            view_newer: None,
            tells_unread: 0,
            applied_theme: None,
            schemes,
            scheme_dirty: false,
            folder_sigs: (style::folder_signature(&style::themes_dir()), style::folder_signature(&dir)),
            last_folder_check: 0.0,
            shot_at: None,
            shot_sent: false,
            player_modal: None,
            picker: PlayerPicker::default(),
            tab_editor: None,
            setup_open: false,
            hovered_msg: None,
            top_msg: None,
            toasts: Vec::new(),
            fade_in: Arc::new(HashMap::new()),
            last_refresh: 0.0,
            bookmark_set: HashSet::new(),
            bookmark_gen: 0,
            backup: None,
            system_fonts: None,
            actions: Vec::new(),
            view_switch_time: 0.0,
            view_key: (0, false),
            demo: std::env::var("PGCHAT_DEMO").ok().filter(|s| !s.is_empty()),
            no_save,
        };
        if migrated {
            app.settings_dirty = true;
        }
        for p in problems {
            app.toast(format!("Theme files: {p}"), true, 0.0);
        }
        app.load_gorgon_settings();
        if app.gorgon.is_none() && !app.settings.gorgon_settings_skipped {
            app.setup_open = true;
        }
        if app.settings.tabs.is_empty() {
            app.settings.tabs = match &app.gorgon {
                Some(gs) => crate::settings::tabs_from_game(gs),
                None => crate::settings::default_tabs(),
            };
            app.settings.tabs_imported = app.gorgon.is_some();
            app.settings_dirty = true;
        }
        if app.chat_logs_dir().is_none() {
            app.setup_open = true;
        } else {
            app.start_loading(ctx);
        }
        // Developer aid: PGCHAT_OPEN=tells|combat|events|drops|raw|bookmarks|settings opens that page at
        // start-up and PGCHAT_SEARCH pre-fills the global search.
        if let Ok(v) = std::env::var("PGCHAT_OPEN") {
            if let Some(p) = v.split(',').find_map(|w| Page::from_name(w.trim())) {
                app.page = p;
            }
        }
        if let Ok(q) = std::env::var("PGCHAT_SEARCH") {
            app.search_text = q;
        }
        if let Ok(n) = std::env::var("PGCHAT_TELL") {
            if !n.is_empty() {
                app.tells.select_name = Some(n);
            }
        }
        if let Ok(t) = std::env::var("PGCHAT_TAB") {
            if let Some(i) = app.settings.tabs.iter().position(|x| x.name.eq_ignore_ascii_case(&t)) {
                app.settings.active_tab = i;
            }
        }
        app
    }

    // ---- Settings / files -------------------------------------------------------------------------

    pub fn load_gorgon_settings(&mut self) {
        let path =
            self.settings.gorgon_settings_path.clone().filter(|p| p.is_file()).or_else(platform::find_gorgon_settings);
        self.gorgon = None;
        self.gorgon_error = None;
        if let Some(p) = path {
            match gorgon::load(&p) {
                Ok(gs) => {
                    self.game_palette = theme::game_palette(&gs);
                    self.gorgon = Some(gs);
                }
                Err(e) => self.gorgon_error = Some(e),
            }
        } else {
            self.game_palette = theme::pg_defaults();
        }
    }

    pub fn palette(&self) -> &Palette {
        match &self.settings.scheme {
            ColorScheme::File(name) => self
                .scheme_index(name)
                .map(|i| &self.schemes[i].palette)
                .unwrap_or(&self.game_palette),
            _ => &self.game_palette,
        }
    }

    pub fn scheme_index(&self, name: &str) -> Option<usize> {
        let n = theme::norm(name);
        self.schemes.iter().position(|s| theme::norm(&s.name) == n)
    }

    /// Re-read the theme folders when files change there (e.g. saved by the theme designer).
    fn watch_theme_folders(&mut self, ctx: &egui::Context, now: f64) {
        if now - self.last_folder_check < 2.0 {
            return;
        }
        self.last_folder_check = now;
        let sigs = (style::folder_signature(&style::themes_dir()), style::folder_signature(&theme::schemes_dir()));
        if sigs.0 != self.folder_sigs.0 {
            self.folder_sigs.0 = sigs.0;
            for p in style::load_themes() {
                self.toast(format!("Theme files: {p}"), true, now);
            }
            self.applied_theme = None;
            ctx.request_repaint();
        }
        if sigs.1 != self.folder_sigs.1 && !self.scheme_dirty {
            self.folder_sigs.1 = sigs.1;
            self.reload_schemes(now);
        }
    }

    pub fn reload_schemes(&mut self, now: f64) {
        let (schemes, problems) = theme::read_dir(&theme::schemes_dir());
        self.schemes = schemes;
        for p in problems {
            self.toast(format!("Chat colour files: {p}"), true, now);
        }
        self.folder_sigs.1 = style::folder_signature(&theme::schemes_dir());
    }

    pub fn chat_logs_dir(&self) -> Option<PathBuf> {
        if let Some(d) = &self.settings.chat_logs_dir {
            return Some(d.clone());
        }
        platform::find_chat_logs_dir(self.gorgon.as_ref().map(|g| g.path.as_path()))
    }

    pub fn start_loading(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.chat_logs_dir() else { return };
        let progress = Arc::new(LoadProgress::default());
        let (tx, rx) = channel();
        let p2 = progress.clone();
        let d2 = dir.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let store = LogStore::load(&d2, &p2);
            let _ = tx.send(store);
            ctx2.request_repaint();
        });
        self.loading = Some(Loading { progress, rx, dir });
        self.store = None;
        self.tab_states.clear();
        self.search = None;
        self.player_modal = None;
        self.tells.reset();
        self.combat.reset();
        self.events.reset();
        self.drops.reset();
        self.raw.reset();
    }

    pub fn time_fmt(&self) -> TimeFmt {
        TimeFmt {
            hour12: self.settings.hour12,
            seconds: self.settings.show_seconds,
            tz: TzChoice::from_setting(&self.settings.timezone),
        }
    }

    /// List options shared by every message view.
    pub fn view_opts(&self, empty: &str) -> ViewOpts {
        ViewOpts {
            animations: self.settings.animations,
            empty_text: empty.into(),
            bg: style::t().bg_chat,
            fade_in: Some(self.fade_in.clone()),
            live_anim: self.settings.live_anim,
            anim_duration: self.settings.live_anim_duration,
            auto_scroll: self.settings.auto_scroll,
            keyboard: !self.modal_open(),
            ..Default::default()
        }
    }

    /// A dialog is open over the main window.
    pub fn modal_open(&self) -> bool {
        self.player_modal.is_some() || self.picker.open || self.tab_editor.is_some() || self.setup_open
    }

    pub fn set_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.view_switch_time = 0.0;
        }
    }

    /// Confirm a copy from a list.
    pub fn note_copied(&mut self, copied: Option<(usize, bool)>, now: f64) {
        if let Some((n, cut)) = copied {
            let msg = match (n, cut) {
                (1, _) => "Copied 1 line".to_string(),
                (n, false) => format!("Copied {} lines", fmt_num(n)),
                (n, true) => format!("Copied the first {} lines (that's the limit per copy)", fmt_num(n)),
            };
            self.toast(msg, false, now);
        }
    }

    /// Remember the current page's list state (for the status bar) and confirm copies.
    pub fn note_view(&mut self, res: &ViewResult, now: f64) {
        self.view_newer = (!res.at_bottom).then_some(res.newer);
        self.note_copied(res.copied, now);
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool, now: f64) {
        self.toasts.push(Toast { text: text.into(), until: now + if error { 6.0 } else { 3.5 }, error });
    }

    fn active_tab_index(&self) -> usize {
        self.settings.active_tab.min(self.settings.tabs.len().saturating_sub(1))
    }

    pub fn resolve_bookmarks(&mut self, store: &LogStore) {
        let key = hash_of(&(
            store.generation,
            &self.settings.bookmarks.len(),
            self.settings.bookmarks.iter().map(|b| (b.file.as_str(), b.line)).collect::<Vec<_>>(),
        ));
        if key == self.bookmark_gen {
            return;
        }
        self.bookmark_gen = key;
        self.bookmark_set.clear();
        for b in &self.settings.bookmarks {
            if let Some(f) = store.file_index(&b.file) {
                if let Some(i) = store.msg_at_line(f, b.line) {
                    if store.msgs[i as usize].line == b.line {
                        self.bookmark_set.insert(i);
                    }
                }
            }
        }
    }

    pub fn toggle_bookmark(&mut self, store: &LogStore, msg: u32, now: f64) {
        let m = &store.msgs[msg as usize];
        let file = store.files[m.file as usize].name.clone();
        if let Some(pos) = self.settings.bookmarks.iter().position(|b| b.file == file && b.line == m.line) {
            self.settings.bookmarks.remove(pos);
            self.toast("Bookmark removed", false, now);
        } else {
            self.settings.bookmarks.push(Bookmark {
                file,
                line: m.line,
                hash: store.msg_hash(m),
                note: String::new(),
                created: time::now_utc(),
            });
            self.toast("Bookmarked  (Ctrl+↑ / Ctrl+↓ to move between bookmarks)", false, now);
        }
        self.settings_dirty = true;
        self.bookmark_gen = 0;
    }

    /// Build or update the rows of a tab.
    fn ensure_tab_rows(&mut self, store: &LogStore, tab_index: usize) {
        let tab = &self.settings.tabs[tab_index];
        let sig = hash_of(&(
            &tab.channels,
            tab.all_channels,
            tab.bypass_universal_hide,
            &tab.hidden_players,
            &self.settings.universal_hide,
            &self.settings.perma_hidden,
            &self.settings.character_filter,
            self.settings.show_area_dividers,
            store.channels.len(),
        ));
        let id = tab.id;
        let st = self.tab_states.entry(id).or_default();
        if st.view.is_none() {
            st.view = Some(ChatView::new(("tab", id)));
        }
        if st.sig == sig && st.built_gen == store.generation {
            return;
        }
        let fc = FilterCtx::new(store, &self.settings, Some(tab), !tab.bypass_universal_hide);
        let from = store.changed_since(st.built_gen);
        if st.sig == sig && st.built_gen != 0 && from > 0 {
            // Incremental: messages from `from` onwards may be new or changed.
            let cut = st.rows.partition_point(|&r| r < from);
            st.rows.truncate(cut);
            for i in from..store.msgs.len() as u32 {
                if fc.passes(store, i) {
                    st.rows.push(i);
                }
            }
        } else {
            let keep_top = st.view.as_ref().filter(|v| !v.follow).and_then(|v| st.rows.get(v.top_row()).copied());
            st.rows.clear();
            st.rows.reserve(store.msgs.len() / 3);
            for i in 0..store.msgs.len() as u32 {
                if fc.passes(store, i) {
                    st.rows.push(i);
                }
            }
            if let (Some(top), Some(view)) = (keep_top, st.view.as_mut()) {
                let r = st.rows.partition_point(|&x| x < top);
                view.set_top(r.min(st.rows.len().saturating_sub(1)));
            }
        }
        st.sig = sig;
        st.built_gen = store.generation;
    }

    fn run_search(&mut self, store: &LogStore, now: f64) {
        let text = self.search_text.trim().to_string();
        if text.is_empty() {
            self.search = None;
            return;
        }
        let sig = hash_of(&(
            &text,
            store.generation,
            self.settings.search_current_tab_only,
            self.settings.active_tab,
            &self.settings.universal_hide,
            &self.settings.perma_hidden,
            &self.settings.character_filter,
        ));
        if self.search.as_ref().map(|s| s.sig) == Some(sig) {
            return;
        }
        let t0 = std::time::Instant::now();
        let q = search::parse(&text);
        let compiled = search::compile(q, store);
        let mut rows = Vec::new();
        if self.settings.search_current_tab_only {
            let ti = self.active_tab_index();
            self.ensure_tab_rows(store, ti);
            let id = self.settings.tabs[ti].id;
            if let Some(st) = self.tab_states.get(&id) {
                rows = st.rows.iter().copied().filter(|&i| compiled.matches(store, &store.msgs[i as usize])).collect();
            }
        } else {
            let fc = FilterCtx::new(store, &self.settings, None, !compiled.q.targets_channels());
            for i in 0..store.msgs.len() as u32 {
                let m = &store.msgs[i as usize];
                if store.channels.class(m.channel) == ChannelClass::System {
                    continue;
                }
                if fc.passes(store, i) && compiled.matches(store, m) {
                    rows.push(i);
                }
            }
        }
        let took = t0.elapsed().as_secs_f64() * 1000.0;
        match &mut self.search {
            Some(s) if s.text == text => {
                s.rows = rows;
                s.sig = sig;
                s.took_ms = took;
            }
            _ => {
                let mut view = ChatView::new(("search", now.to_bits()));
                view.scroll_to_bottom();
                self.search = Some(SearchState { text, sig, rows, view, find: FindState::default(), took_ms: took });
            }
        }
    }

    pub fn messages_from(&self, store: &LogStore, name: &str) -> Vec<u32> {
        let Some(id) = store.name_id_ci(name) else { return Vec::new() };
        let fc = FilterCtx::new(store, &self.settings, None, false);
        (0..store.msgs.len() as u32)
            .filter(|&i| {
                let m = &store.msgs[i as usize];
                m.sender == id && store.channels.class(m.channel) != ChannelClass::Combat && fc.passes(store, i)
            })
            .collect()
    }

    // ---- Actions -------------------------------------------------------------------------------

    fn process_actions(&mut self, store: &LogStore, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let actions = std::mem::take(&mut self.actions);
        let ti = self.active_tab_index();
        for a in actions {
            match a {
                Action::SeeAll(name) => {
                    let rows = self.messages_from(store, &name);
                    let mut view = ChatView::new(("player-modal", &name));
                    view.scroll_to_bottom();
                    self.player_modal = Some(PlayerModal { name, rows, view, find: FindState::default() });
                }
                Action::SearchPlayer(name) => {
                    let rest = search::strip_from_terms(&self.search_text);
                    let n = if name.contains(' ') { format!("from:\"{name}\"") } else { format!("from:{name}") };
                    self.search_text = format!("{n} {rest}").trim().to_string() + " ";
                    self.search_focus = true;
                    self.search_edit_time = 0.0;
                }
                Action::OpenTells(name) => {
                    self.page = Page::Tells;
                    self.tells.select_name = Some(name);
                }
                Action::Highlight(name) => {
                    let tab = &mut self.settings.tabs[ti];
                    if !tab.highlights.iter().any(|h| h.eq_ignore_ascii_case(&name)) {
                        tab.highlights.push(name);
                        let n = tab.highlights.len();
                        self.settings.highlight_color(n - 1);
                    }
                    self.settings_dirty = true;
                }
                Action::Unhighlight(name) => {
                    self.settings.tabs[ti].highlights.retain(|h| !h.eq_ignore_ascii_case(&name));
                    self.settings_dirty = true;
                }
                Action::HidePlayer(name) => {
                    self.settings.tabs[ti].hidden_players.insert(name.clone());
                    self.toast(format!("{name} hidden in this tab (undo via the chip above the chat)"), false, now);
                    self.settings_dirty = true;
                }
                Action::PermaHide(name) => {
                    self.settings.perma_hidden.insert(name.clone());
                    self.toast(format!("{name} will never be shown (undo in Settings → Filtering)"), false, now);
                    self.settings_dirty = true;
                }
                Action::DimChannel(k) => {
                    self.settings.tabs[ti].dimmed_channels.insert(k);
                    self.settings_dirty = true;
                }
                Action::UndimChannel(k) => {
                    self.settings.tabs[ti].dimmed_channels.remove(&k);
                    self.settings_dirty = true;
                }
                Action::HideChannel(k) => {
                    let name = store.channels.display_name(&k);
                    let tab = &mut self.settings.tabs[ti];
                    if tab.all_channels {
                        // Convert a universal tab into an explicit list without this channel.
                        tab.all_channels = false;
                        tab.channels = (0..store.channels.len())
                            .map(|i| store.channels.key(i as u16).to_string())
                            .filter(|key| key != &k && key != KEY_SYSTEM)
                            .collect();
                    } else {
                        tab.channels.remove(&k);
                    }
                    self.toast(
                        format!("{name} hidden in this tab (re-enable via right-click on the tab → Edit)"),
                        false,
                        now,
                    );
                    self.settings_dirty = true;
                }
                Action::ToggleBookmark(m) => self.toggle_bookmark(store, m, now),
                Action::JumpTo(m) => self.jump_to_message(store, m, now),
                Action::ShowInRaw(m) => {
                    let msg = &store.msgs[m as usize];
                    self.page = Page::Raw;
                    self.raw.goto = Some((msg.file as usize, msg.line as usize));
                }
                Action::ShowInExplorer(m) => {
                    platform::show_in_file_manager(store.file_path(&store.msgs[m as usize]));
                }
                Action::CopyText(m) => {
                    ctx.copy_text(crate::ui::chat_rows::plain_text(store, &self.time_fmt(), &store.msgs[m as usize]));
                    self.toast("Copied", false, now);
                }
                Action::CopyRaw(m) => {
                    ctx.copy_text(store.raw(&store.msgs[m as usize]).to_string());
                    self.toast("Copied raw line", false, now);
                }
                Action::DropStart(m) => self.set_drop_point(store, m, true, now),
                Action::DropEnd(m) => self.set_drop_point(store, m, false, now),
                Action::DropClear => {
                    let d = &mut self.settings.drops;
                    (d.item, d.start, d.end) = (None, None, None);
                    self.settings_dirty = true;
                    self.toast("Drop rate calculator cleared", false, now);
                }
            }
        }
    }

    /// Show a message in the current tab (or a tab that contains it, or the universal tab).
    pub fn jump_to_message(&mut self, store: &LogStore, msg: u32, now: f64) {
        self.page = Page::Chat;
        self.search_text.clear();
        self.search = None;
        let order: Vec<usize> = std::iter::once(self.active_tab_index()).chain(0..self.settings.tabs.len()).collect();
        for ti in order {
            self.ensure_tab_rows(store, ti);
            let id = self.settings.tabs[ti].id;
            let st = self.tab_states.get_mut(&id).unwrap();
            if let Ok(row) = st.rows.binary_search(&msg) {
                self.settings.active_tab = ti;
                st.unread = 0;
                if let Some(v) = st.view.as_mut() {
                    v.jump_to(row, Some(msg as u64), now);
                    v.select_single(msg as u64);
                }
                return;
            }
        }
        // Not visible anywhere (e.g. universally hidden): show it in the raw log instead.
        self.toast("That message is hidden in every tab — showing it in the chat log file instead", false, now);
        let m = &store.msgs[msg as usize];
        self.page = Page::Raw;
        self.raw.goto = Some((m.file as usize, m.line as usize));
    }

    // ---- Live update ---------------------------------------------------------------------------

    fn live_update(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if !self.settings.live_update || now - self.last_refresh < 1.5 {
            if self.settings.live_update {
                ctx.request_repaint_after(std::time::Duration::from_millis(1500));
            }
            return;
        }
        self.last_refresh = now;
        ctx.request_repaint_after(std::time::Duration::from_millis(1500));
        let Some(store_arc) = self.store.clone() else { return };
        let Ok(mut store) = store_arc.try_write() else { return };
        let old_len = store.msgs.len() as u32;
        if !store.refresh() {
            return;
        }
        let new_len = store.msgs.len() as u32;
        drop(store);
        let store = store_arc.read().unwrap();
        // Animation for new rows.
        let keep = self.settings.live_anim_duration as f64 + 1.0;
        let mut fade: HashMap<u64, f64> =
            self.fade_in.iter().filter(|(_, t)| now - **t < keep).map(|(k, v)| (*k, *v)).collect();
        for i in old_len..new_len {
            fade.insert(i as u64, now);
        }
        self.fade_in = Arc::new(fade);
        // New incoming tells while another page is open.
        if self.page != Page::Tells {
            self.tells_unread += (old_len..new_len)
                .filter(|&i| {
                    let m = &store.msgs[i as usize];
                    store.channels.class(m.channel) == ChannelClass::Tell
                        && m.has(crate::model::parser::flags::INCOMING)
                })
                .count();
        }
        // Unread counts for other tabs.
        let active = self.active_tab_index();
        for (ti, tab) in self.settings.tabs.iter().enumerate() {
            if (ti == active && self.page == Page::Chat) || !tab.show_unread {
                continue;
            }
            let fc = FilterCtx::new(&store, &self.settings, Some(tab), !tab.bypass_universal_hide);
            let n = (old_len..new_len)
                .filter(|&i| {
                    store.channels.class(store.msgs[i as usize].channel) != ChannelClass::System && fc.passes(&store, i)
                })
                .count();
            self.tab_states.entry(tab.id).or_default().unread += n;
        }
    }

    // ---- Shortcuts -----------------------------------------------------------------------------

    fn shortcuts(&mut self, ctx: &egui::Context, store: &LogStore) {
        let now = ctx.input(|i| i.time);
        let modal = self.modal_open();
        let chat = self.page == Page::Chat && !modal;
        let (ctrl_shift_f, ctrl_f, esc, ctrl_up, ctrl_down, ctrl_b) = ctx.input_mut(|i| {
            let cmd = egui::Modifiers::COMMAND;
            let cs = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
            let ctrl_shift_f = !modal && i.consume_key(cs, Key::F);
            (
                ctrl_shift_f,
                chat && i.consume_key(cmd, Key::F),
                !modal && i.key_pressed(Key::Escape),
                chat && i.consume_key(cmd, Key::ArrowUp),
                chat && i.consume_key(cmd, Key::ArrowDown),
                !modal && i.consume_key(cmd, Key::B),
            )
        });
        if ctrl_shift_f {
            self.search_focus = true;
        } else if ctrl_f {
            if let Some(s) = self.search.as_mut() {
                s.find.open_and_focus();
            } else {
                let id = self.settings.tabs[self.active_tab_index()].id;
                self.tab_states.entry(id).or_default().find.open_and_focus();
            }
        }
        let text_focus = ctx.memory(|m| m.focused().is_some());
        if esc && !text_focus && !egui::Popup::is_any_open(ctx) {
            if self.page != Page::Chat {
                // Esc closes a page and returns to the chat.
                self.set_page(Page::Chat);
            } else if self.search.is_some() {
                self.search_text.clear();
                self.search = None;
            }
        }
        if ctrl_up || ctrl_down {
            self.goto_bookmark(store, ctrl_down, now);
        }
        if ctrl_b {
            if let Some(m) = self.current_view_selected() {
                self.toggle_bookmark(store, m, now);
            }
        }
        // Ctrl + mouse wheel over the chat: change chat font size.
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 && !ctx.input(|i| i.modifiers.alt) {
            let ns = (self.settings.chat_font_size * zoom).clamp(9.0, 40.0);
            if (ns - self.settings.chat_font_size).abs() > 0.01 {
                self.settings.chat_font_size = ns;
                self.chat_fonts.size = ns;
                self.settings_dirty = true;
            }
        }
    }

    /// The focused message of the current page's list.
    fn current_view_selected(&self) -> Option<u32> {
        let sel = match self.page {
            Page::Chat => {
                if let Some(s) = &self.search {
                    return s.view.selected.map(|x| x as u32);
                }
                let id = self.settings.tabs.get(self.active_tab_index())?.id;
                self.tab_states.get(&id)?.view.as_ref()?.selected
            }
            Page::Tells => self.tells.view.as_ref()?.selected,
            Page::Combat => self.combat.view.as_ref()?.selected,
            Page::Events => self.events.view.as_ref()?.selected,
            _ => None,
        };
        sel.map(|x| x as u32)
    }

    fn goto_bookmark(&mut self, store: &LogStore, forward: bool, now: f64) {
        self.resolve_bookmarks(store);
        if self.bookmark_set.is_empty() {
            self.toast("No bookmarks yet — right-click a message → Bookmark (Ctrl+B)", false, now);
            return;
        }
        if self.search.is_none() {
            let ti = self.active_tab_index();
            self.ensure_tab_rows(store, ti);
        }
        let bms = &self.bookmark_set;
        let (rows, view) = if let Some(s) = self.search.as_mut() {
            (&s.rows, &mut s.view)
        } else {
            let id = self.settings.tabs[self.active_tab_index()].id;
            let st = self.tab_states.get_mut(&id).unwrap();
            let TabState { rows, view, .. } = st;
            (&*rows, view.as_mut().unwrap())
        };
        let cur_msg = view.selected.map(|x| x as u32).or_else(|| rows.get(view.top_row()).copied()).unwrap_or(0);
        let cur = rows.partition_point(|&r| r < cur_msg);
        let found = if forward {
            (cur + 1..rows.len()).find(|&r| bms.contains(&rows[r]))
        } else {
            (0..cur.min(rows.len())).rev().find(|&r| bms.contains(&rows[r]))
        };
        match found {
            Some(r) => {
                let m = rows[r];
                view.jump_to(r, Some(m as u64), now);
                view.select_single(m as u64);
            }
            None => {
                let msg = if forward { "No later bookmark in this view" } else { "No earlier bookmark in this view" };
                self.toast(msg, false, now);
            }
        }
    }

    // ---- Main UI -------------------------------------------------------------------------------

    pub fn apply_fonts(&mut self, ctx: &egui::Context) {
        if self.fonts_dirty {
            let (defs, has_bold, has_italic, err) = fonts::build(&self.settings.chat_font);
            ctx.set_fonts(defs);
            self.chat_fonts.has_bold = has_bold;
            self.chat_fonts.has_italic = has_italic;
            self.font_error = err;
            self.fonts_dirty = false;
        }
        self.chat_fonts.size = self.settings.chat_font_size;
        let z = ctx.zoom_factor();
        if self.applied_zoom == 0.0 {
            ctx.set_zoom_factor(self.settings.ui_scale);
            self.applied_zoom = self.settings.ui_scale;
        } else if (self.settings.ui_scale - self.applied_zoom).abs() > 0.001 {
            ctx.set_zoom_factor(self.settings.ui_scale);
            self.applied_zoom = self.settings.ui_scale;
        } else if (z - self.applied_zoom).abs() > 0.001 {
            // Changed with Ctrl +/-.
            self.settings.ui_scale = z;
            self.applied_zoom = z;
            self.settings_dirty = true;
        }
    }

    pub fn ui_root(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.watch_theme_folders(&ctx, now);
        let wanted = style::find_theme(&self.settings.ui_theme);
        let current = Some((self.settings.ui_theme.clone(), wanted.theme));
        if self.applied_theme != current {
            style::apply(&ctx, &wanted.theme);
            self.applied_theme = current;
        }
        self.apply_fonts(&ctx);

        // Finish loading.
        if let Some(l) = &self.loading {
            if let Ok(store) = l.rx.try_recv() {
                let n = store.msgs.len();
                let files = store.files.len();
                self.store = Some(Arc::new(RwLock::new(store)));
                self.loading = None;
                self.toast(format!("Loaded {} messages from {} files", fmt_num(n), files), false, now);
            }
        }

        if self.setup_open {
            self.setup_ui(ui);
        }

        if self.store.is_none() {
            self.loading_ui(ui);
            self.save_if_due(now);
            return;
        }

        self.live_update(&ctx);
        if let Some(demo) = self.demo.take() {
            let store_arc = self.store.clone().unwrap();
            let store = store_arc.read().unwrap();
            self.apply_demo(&store, &demo, now);
        }
        let store_arc = self.store.clone().unwrap();
        let store = store_arc.read().unwrap();
        self.resolve_bookmarks(&store);
        self.shortcuts(&ctx, &store);
        if self.page == Page::Tells {
            self.tells_unread = 0;
        }
        if self.page != self.shown_page {
            self.shown_page = self.page;
            self.page_switch_time = now;
            if self.page == Page::Chat {
                // Fade the chat back in.
                self.view_key = (u64::MAX, false);
            }
        }

        // Debounced global search.
        if !self.search_text.trim().is_empty() && now - self.search_edit_time > 0.25 {
            self.run_search(&store, now);
        } else if self.search_text.trim().is_empty() && self.search.is_some() {
            self.search = None;
        }
        if !self.search_text.trim().is_empty() && now - self.search_edit_time <= 0.25 {
            ctx.request_repaint_after(std::time::Duration::from_millis(260));
        }

        let newer = self.view_newer.take();
        self.header_ui(ui, &store);
        if self.page == Page::Chat {
            self.tab_bar_ui(ui, &store);
        }
        self.status_bar_ui(ui, &store, newer);
        if self.page == Page::Chat {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_chat)).show(ui, |ui| {
                self.central_ui(ui, &store_arc, &store);
            });
        } else {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_panel)).show(ui, |ui| {
                let k = ((now - self.page_switch_time) / 0.18).clamp(0.0, 1.0) as f32;
                if self.settings.animations && k < 1.0 {
                    ui.set_opacity(0.3 + 0.7 * (1.0 - (1.0 - k) * (1.0 - k)));
                    ui.ctx().request_repaint();
                }
                self.page_ui(ui, &store_arc, &store);
            });
        }

        self.player_modal_ui(&ctx, &store_arc, &store);
        self.picker_ui(&ctx, &store);
        self.tab_editor_ui(&ctx, &store);
        self.toasts_ui(&ctx, now);
        self.process_actions(&store, &ctx);
        drop(store);
        self.dev_screenshot(&ctx, now);
        self.backup_poll(&ctx);
        self.save_if_due(now);
    }

    /// Developer aid: put the UI into particular states for screenshots.
    fn apply_demo(&mut self, store: &LogStore, demo: &str, now: f64) {
        let ti = self.active_tab_index();
        self.ensure_tab_rows(store, ti);
        let id = self.settings.tabs[ti].id;
        let recent: Vec<String> = {
            let rows = &self.tab_states[&id].rows;
            let mut v: Vec<String> = Vec::new();
            for &r in rows.iter().rev().take(60) {
                let m = &store.msgs[r as usize];
                if store.is_player(m.sender) {
                    let n = store.names.name(m.sender).to_string();
                    if !v.contains(&n) {
                        v.push(n);
                    }
                }
            }
            v
        };
        for part in demo.split(';') {
            let (k, v) = part.split_once(':').unwrap_or((part, ""));
            match k {
                "highlight" | "dim" => {
                    let tab = &mut self.settings.tabs[ti];
                    tab.highlights = recent.iter().take(3).cloned().collect();
                    tab.highlight_mode = if k == "dim" { HighlightMode::Dim } else { HighlightMode::Colour };
                }
                "find" => {
                    let st = self.tab_states.get_mut(&id).unwrap();
                    st.find.open = true;
                    st.find.text = v.to_string();
                }
                "fuzzy" => {
                    let st = self.tab_states.get_mut(&id).unwrap();
                    st.find.open = true;
                    st.find.fuzzy = true;
                    st.find.text = v.to_string();
                }
                "setup" => self.setup_open = true,
                "editor" => {
                    self.tab_editor = Some(TabEditor {
                        index: Some(ti),
                        tab: self.settings.tabs[ti].clone(),
                        new_channel: String::new(),
                    })
                }
                "picker" => {
                    self.picker.open = true;
                    self.picker.tags = recent.iter().take(2).cloned().collect();
                    self.picker.input = v.to_string();
                }
                "seeall" => self.actions.push(Action::SeeAll(if v.is_empty() {
                    recent.first().cloned().unwrap_or_default()
                } else {
                    v.to_string()
                })),
                "bookmark" => {
                    let rows = &self.tab_states[&id].rows;
                    let picks: Vec<u32> = rows.iter().rev().skip(3).step_by(7).take(2).copied().collect();
                    for m in picks {
                        if !self.bookmark_set.contains(&m) {
                            self.toggle_bookmark(store, m, now);
                        }
                    }
                }
                "theme" => {
                    let want = theme::norm(v);
                    if let Some(e) = style::themes().into_iter().find(|e| theme::norm(&e.name).starts_with(&want)) {
                        self.settings.ui_theme = e.name;
                    }
                }
                "scheme" => {
                    let want = theme::norm(v);
                    self.settings.scheme = match self.schemes.iter().find(|s| theme::norm(&s.name).starts_with(&want)) {
                        Some(s) => ColorScheme::File(s.name.clone()),
                        None => ColorScheme::Game,
                    }
                }
                "colourise" => self.settings.colourise_by_channel = true,
                "toast" => self.toast(v.to_string(), false, now),
                "cbfocus" => self.combat.demo_focus = true,
                "override" => self.settings.highlight_override_text = true,
                "ids" => self.settings.combat_show_ids = true,
                "combined" => {
                    let tab = &mut self.settings.tabs[ti];
                    tab.highlights = recent.iter().take(3).cloned().collect();
                    tab.highlight_mode = HighlightMode::Combined;
                }
                "alpha" => self.settings.highlight_alpha = v.parse().unwrap_or(1.0),
                "select" => {
                    let st = self.tab_states.get_mut(&id).unwrap();
                    let n = st.rows.len();
                    if n > 12 {
                        let (a, b) = (st.rows[n - 9], st.rows[n - 5]);
                        if let Some(view) = st.view.as_mut() {
                            view.select_range(a as u64, b as u64);
                        }
                    }
                }
                "scrollup" => {
                    let st = self.tab_states.get_mut(&id).unwrap();
                    let n = st.rows.len();
                    if let (true, Some(view)) = (n > 300, st.view.as_mut()) {
                        view.jump_to(n - 300, None, now);
                    }
                }
                "tellctx" => {
                    // As if "Show in context" was chosen on the newest tell (with PGCHAT_TELL).
                    let pid = std::env::var("PGCHAT_TELL").ok().and_then(|n| store.name_id_ci(&n));
                    let found = (0..store.msgs.len()).rev().find(|&i| {
                        let m = &store.msgs[i];
                        store.channels.class(m.channel) == ChannelClass::Tell && (pid.is_none() || Some(m.partner) == pid)
                    });
                    if let Some(i) = found {
                        self.actions.push(Action::JumpTo(i as u32));
                    }
                }
                "nowrap" => self.raw.no_wrap = true,
                "feed" => {
                    self.raw.feed = true;
                    self.raw.hide_files = v == "hide";
                }
                "rawfind" => {
                    self.raw.search_all = true;
                    self.raw.find_text = v.to_string();
                }
                "dropitem" => self.drops.demo_item = Some(v.to_string()),
                "dropquery" => self.drops.demo_query(v),
                "dropsession" => self.drops.demo_session = v.parse().ok(),
                "dropscroll" => self.drops.demo_scroll = v.parse().ok(),
                // `droprange:<file name>,<first line>,<last line>`
                "droprange" => {
                    let mut it = v.split(',');
                    let file = it.next().and_then(|f| store.file_index(f.trim()));
                    let mut line = || it.next()?.trim().parse::<u32>().ok()?.checked_sub(1);
                    if let (Some(f), Some(a), Some(b)) = (file, line(), line()) {
                        self.settings.drops.start = None;
                        self.settings.drops.end = None;
                        self.actions.extend(store.msg_at_line(f, a).map(Action::DropStart));
                        self.actions.extend(store.msg_at_line(f, b).map(Action::DropEnd));
                    }
                }
                "live" => self.settings.live_update = true,
                "evsel" => self.events.select_type = Some(v.to_string()),
                "noauto" => self.settings.auto_scroll = false,
                "page" => {
                    if let Some(p) = Page::from_name(v) {
                        self.page = p;
                    }
                }
                "section" => {
                    use crate::ui::windows::settings_win::Section;
                    self.settings_win.section = match v {
                        "appearance" => Section::Appearance,
                        "colours" => Section::Colours,
                        "highlights" => Section::Highlights,
                        "filtering" => Section::Filtering,
                        "search" => Section::Search,
                        "files" => Section::Files,
                        _ => Section::General,
                    };
                }
                _ => {}
            }
        }
    }

    /// Developer aid: `PGCHAT_SHOT=path.bmp` saves a screenshot of the window a few seconds
    /// after the logs have loaded (`PGCHAT_SHOT_DELAY` seconds, default 2.5) and then exits.
    fn dev_screenshot(&mut self, ctx: &egui::Context, now: f64) {
        let Ok(path) = std::env::var("PGCHAT_SHOT") else { return };
        if self.shot_at.is_none() {
            let delay = std::env::var("PGCHAT_SHOT_DELAY").ok().and_then(|v| v.parse().ok()).unwrap_or(2.5);
            self.shot_at = Some(now + delay);
        }
        match self.shot_at {
            Some(t) if now >= t && !self.shot_sent => {
                self.shot_sent = true;
                let ctx2 = ctx.clone();
                let cb = egui::ScreenshotCallback::new(move |img| {
                    let _ = crate::util::platform::write_bmp(std::path::Path::new(&path), &img);
                    ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx2.request_repaint();
                });
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
            }
            _ => {}
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn save_if_due(&mut self, now: f64) {
        if self.no_save {
            return;
        }
        if self.scheme_dirty && now - self.last_save > 1.0 {
            self.scheme_dirty = false;
            if let ColorScheme::File(name) = self.settings.scheme.clone() {
                if let Some(i) = self.scheme_index(&name) {
                    let dir = theme::schemes_dir();
                    if let Err(e) = theme::save_scheme(&dir, &mut self.schemes[i]) {
                        self.toast(e, true, now);
                    }
                    self.folder_sigs.1 = style::folder_signature(&dir);
                }
            }
            self.last_save = now;
        }
        if self.settings_dirty && now - self.last_save > 1.0 {
            if let Err(e) = self.settings.save() {
                eprintln!("Could not save settings: {e}");
            }
            self.settings_dirty = false;
            self.last_save = now;
        }
    }

    fn loading_ui(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_deep)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.28);
                logo(ui, 64.0);
                ui.add_space(8.0);
                ui.label(RichText::new("Gorgon Chat").font(fonts::ui_bold(30.0)).color(style::t().heading));
                ui.add_space(14.0);
                match &self.loading {
                    Some(l) => {
                        let f = l.progress.fraction();
                        let done = l.progress.done.load(std::sync::atomic::Ordering::Relaxed);
                        let total = l.progress.total.load(std::sync::atomic::Ordering::Relaxed);
                        ui.label(style::subtle(format!("Reading chat logs from {}", l.dir.display())));
                        ui.add_space(8.0);
                        ui.add(
                            egui::ProgressBar::new(f)
                                .desired_width(420.0)
                                .fill(style::t().accent_fill)
                                .text(format!("{done} / {total} files")),
                        );
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                    }
                    None => {
                        ui.label(style::subtle("No chat log folder selected."));
                        if ui.button("Choose chat log folder…").clicked() {
                            self.setup_open = true;
                        }
                    }
                }
            });
        });
    }

    fn header_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let th = style::t();
        egui::Panel::top("header")
            .frame(egui::Frame::new().fill(th.bg_deep).inner_margin(egui::Margin { left: 14, right: 14, top: 8, bottom: 10 }))
            .show(ui, |ui| {
                // Row 1: logo, page tabs and the character filter.
                ui.horizontal(|ui| {
                    logo(ui, 28.0);
                    ui.label(RichText::new("Gorgon Chat").font(fonts::ui_bold(19.0)).color(th.heading));
                    ui.add_space(14.0);
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for p in Page::ALL {
                        let badge = match p {
                            Page::Tells if self.tells_unread > 0 => Some((self.tells_unread, true)),
                            Page::Bookmarks if !self.bookmark_set.is_empty() => Some((self.bookmark_set.len(), false)),
                            _ => None,
                        };
                        if page_tab(ui, p, self.page == p, badge).on_hover_text(p.tip()).clicked() {
                            self.set_page(p);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let current = self.settings.character_filter.clone().unwrap_or_else(|| "All characters".into());
                        egui::ComboBox::from_id_salt("charfilter").selected_text(current).show_ui(ui, |ui| {
                            if ui.selectable_label(self.settings.character_filter.is_none(), "All characters").clicked()
                            {
                                self.settings.character_filter = None;
                                self.settings_dirty = true;
                            }
                            for c in &store.characters {
                                let k = format!("{}@{}", c.name, c.server);
                                if ui
                                    .selectable_label(self.settings.character_filter.as_deref() == Some(&k), &k)
                                    .clicked()
                                {
                                    self.settings.character_filter = Some(k);
                                    self.settings_dirty = true;
                                }
                            }
                        })
                        .response
                        .on_hover_text("Show one of your characters, or all of them");
                    });
                });
                ui.add_space(8.0);
                // Row 2: global search.
                ui.horizontal(|ui| {
                    let hint = "Search all chat…   from:name   has:item   event:additem   in:trade   after:2026-11-01";
                    let w = (ui.available_width() - 96.0).max(200.0);
                    // Padding comes from the style (not `.margin()`), so the box keeps its size
                    // when hovered.
                    let r = ui
                        .scope(|ui| {
                            ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search_text)
                                    .hint_text(RichText::new(hint).color(th.text_faint))
                                    .font(egui::FontId::proportional(17.0))
                                    .desired_width(w)
                                    .id_salt("global-search"),
                            )
                        })
                        .inner;
                    if self.search_focus {
                        r.request_focus();
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                            let end = egui::text::CCursor::new(self.search_text.chars().count());
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                            state.store(ui.ctx(), r.id);
                        }
                        self.search_focus = false;
                        self.page = Page::Chat;
                    }
                    if r.changed() {
                        self.search_edit_time = ui.input(|i| i.time);
                        self.page = Page::Chat;
                    }
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.search_text.clear();
                        self.search = None;
                    }
                    r.on_hover_ui(|ui| search_help(ui));
                    if !self.search_text.is_empty() && ui.button("✖").on_hover_text("Clear search (Esc)").clicked() {
                        self.search_text.clear();
                        self.search = None;
                    }
                    if ui.button(RichText::new("👥").size(16.0)).on_hover_text("Search by player(s)…").clicked() {
                        self.picker.open = true;
                        self.picker.focus = true;
                        self.picker.tags = search::from_terms(&self.search_text);
                    }
                });
            });
    }

    fn tab_bar_ui(&mut self, ui: &mut egui::Ui, _store: &LogStore) {
        egui::Panel::top("tabs")
            .frame(egui::Frame::new().fill(style::t().bg_bar).inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: 6,
                bottom: 0,
            }))
            .show(ui, |ui| {
                let mut clicked = None;
                let mut edit = None;
                let mut menu_action: Option<(usize, &'static str)> = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let active = self.active_tab_index();
                    for (i, tab) in self.settings.tabs.iter().enumerate() {
                        let unread = self.tab_states.get(&tab.id).map(|s| s.unread).unwrap_or(0);
                        let resp = game_tab(
                            ui,
                            &tab.name,
                            i == active && self.search.is_none(),
                            tab.show_unread && unread > 0,
                        );
                        let resp = resp.on_hover_text(if unread > 0 {
                            format!("{unread} unread")
                        } else {
                            "Right-click for options".into()
                        });
                        if resp.clicked() {
                            clicked = Some(i);
                        }
                        if resp.double_clicked() {
                            edit = Some(i);
                        }
                        resp.context_menu(|ui| {
                            ui.label(RichText::new(&tab.name).font(fonts::ui_bold(14.0)).color(style::t().heading));
                            if ui.add(style::menu_item("✏", "Edit tab (channels, options)…")).clicked() {
                                menu_action = Some((i, "edit"));
                                ui.close();
                            }
                            if ui.add(style::menu_item("✚", "Duplicate")).clicked() {
                                menu_action = Some((i, "dup"));
                                ui.close();
                            }
                            if i > 0 && ui.add(style::menu_item("⏴", "Move left")).clicked() {
                                menu_action = Some((i, "left"));
                                ui.close();
                            }
                            if i + 1 < self.settings.tabs.len() && ui.add(style::menu_item("⏵", "Move right")).clicked() {
                                menu_action = Some((i, "right"));
                                ui.close();
                            }
                            if !tab.highlights.is_empty() && ui.add(style::menu_item("✨", "Clear highlights")).clicked() {
                                menu_action = Some((i, "clearhl"));
                                ui.close();
                            }
                            if !tab.hidden_players.is_empty() && ui.add(style::menu_item("👁", "Unhide players")).clicked() {
                                menu_action = Some((i, "unhide"));
                                ui.close();
                            }
                            ui.separator();
                            if self.settings.tabs.len() > 1
                                && ui.add(style::menu_item_coloured("🗑", "Delete tab", style::t().danger)).clicked()
                            {
                                menu_action = Some((i, "delete"));
                                ui.close();
                            }
                        });
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("+").font(fonts::ui_bold(18.0)).color(style::t().accent))
                                .frame(false),
                        )
                        .on_hover_text("New tab")
                        .clicked()
                    {
                        let id = self.settings.new_tab_id();
                        let mut t = ChatTab::new(id, "New Tab", &[crate::model::channel::KEY_GLOBAL]);
                        t.show_timestamps = true;
                        self.tab_editor = Some(TabEditor { index: None, tab: t, new_channel: String::new() });
                    }
                });
                // Rule under the tabs, like the game's gold line.
                let r = ui.min_rect();
                ui.painter().line_segment(
                    [egui::pos2(r.left() - 8.0, r.bottom()), egui::pos2(r.right() + 8.0, r.bottom())],
                    egui::Stroke::new(2.0, style::t().tab_rule),
                );
                if let Some(i) = clicked {
                    self.settings.active_tab = i;
                    self.search_text.clear();
                    self.search = None;
                    if let Some(st) = self.tab_states.get_mut(&self.settings.tabs[i].id) {
                        st.unread = 0;
                    }
                    self.settings_dirty = true;
                }
                if let Some(i) = edit {
                    self.tab_editor = Some(TabEditor {
                        index: Some(i),
                        tab: self.settings.tabs[i].clone(),
                        new_channel: String::new(),
                    });
                }
                if let Some((i, what)) = menu_action {
                    match what {
                        "edit" => {
                            self.tab_editor = Some(TabEditor {
                                index: Some(i),
                                tab: self.settings.tabs[i].clone(),
                                new_channel: String::new(),
                            })
                        }
                        "dup" => {
                            let mut t = self.settings.tabs[i].clone();
                            t.id = self.settings.new_tab_id();
                            t.name = format!("{} (copy)", t.name);
                            self.settings.tabs.insert(i + 1, t);
                        }
                        "left" => {
                            self.settings.tabs.swap(i, i - 1);
                            if self.settings.active_tab == i {
                                self.settings.active_tab = i - 1;
                            }
                        }
                        "right" => {
                            self.settings.tabs.swap(i, i + 1);
                            if self.settings.active_tab == i {
                                self.settings.active_tab = i + 1;
                            }
                        }
                        "clearhl" => self.settings.tabs[i].highlights.clear(),
                        "unhide" => self.settings.tabs[i].hidden_players.clear(),
                        "delete" => {
                            let t = self.settings.tabs.remove(i);
                            self.tab_states.remove(&t.id);
                            if self.settings.active_tab >= self.settings.tabs.len() {
                                self.settings.active_tab = self.settings.tabs.len() - 1;
                            }
                        }
                        _ => {}
                    }
                    self.settings_dirty = true;
                }
            });
    }

    fn status_bar_ui(&mut self, ui: &mut egui::Ui, store: &LogStore, newer: Option<usize>) {
        let th = style::t();
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(th.bg_deep).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(style::subtle(format!(
                        "{} files · {} messages · {} players",
                        store.files.len(),
                        fmt_num(store.msgs.len()),
                        fmt_num(
                            store
                                .name_kind
                                .iter()
                                .filter(|k| **k & crate::model::store::name_kind::PLAYER != 0)
                                .count()
                        )
                    )));
                    if self.page == Page::Chat {
                        let shown = if let Some(s) = &self.search {
                            s.rows.len()
                        } else {
                            self.settings
                                .tabs
                                .get(self.active_tab_index())
                                .and_then(|t| self.tab_states.get(&t.id))
                                .map(|s| s.rows.len())
                                .unwrap_or(0)
                        };
                        ui.label(style::subtle(format!("· showing {}", fmt_num(shown))));
                    }
                    if let Some(e) = &self.font_error {
                        ui.label(RichText::new(e).color(th.danger).size(12.0));
                    }
                    if let (true, Some(n)) = (self.settings.live_update, newer) {
                        ui.add_space(8.0);
                        let text = if n > 0 {
                            format!("⏷ Latest messages ({} newer)", fmt_num(n))
                        } else {
                            "⏷ Latest messages".to_string()
                        };
                        if ui.add(latest_button(&text)).on_hover_text("Scroll to the newest message (End)").clicked() {
                            self.latest_request = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let toggle = |ui: &mut egui::Ui, on: bool, on_txt: &str, off_txt: &str, tip: &str| -> bool {
                            let (txt, col) = if on { (on_txt, th.unread) } else { (off_txt, th.text_faint) };
                            ui.add(egui::Label::new(RichText::new(txt).color(col).size(12.5)).sense(egui::Sense::click()))
                                .on_hover_text(tip)
                                .clicked()
                        };
                        if toggle(ui, self.settings.live_update, "• Live", "• Paused", "Live update: click to toggle") {
                            self.settings.live_update = !self.settings.live_update;
                            self.settings_dirty = true;
                        }
                        if self.settings.live_update {
                            ui.label(style::subtle("·"));
                            if toggle(
                                ui,
                                self.settings.auto_scroll,
                                "⏷ Auto-scroll",
                                "⏷ Auto-scroll off",
                                "Follow new messages while at the bottom of the chat: click to toggle",
                            ) {
                                self.settings.auto_scroll = !self.settings.auto_scroll;
                                self.settings_dirty = true;
                            }
                        }
                        ui.label(style::subtle(format!(
                            "Zoom {:.0}%  ·  Chat {:.0}px",
                            self.settings.ui_scale * 100.0,
                            self.settings.chat_font_size
                        )));
                        if let Some(m) = self.top_msg.and_then(|i| store.msgs.get(i as usize)) {
                            if let Some(c) = store.characters.get(m.character as usize) {
                                ui.label(style::subtle(format!("{} @ {}", c.name, c.server)));
                            }
                        }
                    });
                });
            });
    }

    fn central_ui(&mut self, ui: &mut egui::Ui, store_arc: &Arc<RwLock<LogStore>>, store: &LogStore) {
        let now = ui.input(|i| i.time);
        let latest = std::mem::take(&mut self.latest_request);
        let ti = self.active_tab_index();
        let in_search = self.search.is_some();
        if !in_search {
            self.ensure_tab_rows(store, ti);
        }
        let palette = self.palette().clone();
        let tf = self.time_fmt();
        let fonts_c = self.chat_fonts.clone();
        let tab = self.settings.tabs[ti].clone();
        if self.view_key != (tab.id, in_search) {
            self.view_key = (tab.id, in_search);
            self.view_switch_time = now;
        }

        // ---- Info strip: area + hover time ----
        egui::Frame::new().fill(style::mix(style::t().bg_chat, style::t().bg_bar, 0.6)).inner_margin(egui::Margin::symmetric(12, 4)).show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(20.0);
                    if let Some(m) = self.top_msg.and_then(|i| store.msgs.get(i as usize)) {
                        let area = store.area_name(m).unwrap_or("Unknown area");
                        ui.label(RichText::new(format!("📍 {area}")).color(style::t().heading).font(fonts::ui_medium(13.5)));
                        let dt = time::display_dt(time::utc_of(m.time, m.tz_off), &tf.tz);
                        ui.label(style::subtle(time::fmt_date_long(&dt.date())));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(m) = self.hovered_msg.and_then(|i| store.msgs.get(i as usize)) {
                            let utc = time::utc_of(m.time, m.tz_off);
                            let dt = time::display_dt(utc, &tf.tz);
                            ui.label(style::subtle(time::fmt_full(&dt, &tf)));
                            ui.label(
                                RichText::new(time::relative(utc, time::now_utc()))
                                    .color(style::t().text)
                                    .font(fonts::ui_medium(13.5)),
                            );
                        }
                    });
                });
            },
        );

        // ---- Search header or tab chips ----
        if let Some((n_rows, took)) = self.search.as_ref().map(|s| (s.rows.len(), s.took_ms)) {
            egui::Frame::new().fill(style::t().bg_raised).inner_margin(egui::Margin::symmetric(12, 5)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔎 Search results").color(style::t().heading).font(fonts::ui_bold(14.0)));
                    let scope = if self.settings.search_current_tab_only {
                        format!("in tab \"{}\"", tab.name)
                    } else {
                        "in all chat".into()
                    };
                    ui.label(style::subtle(format!(
                        "{} matches {scope} · {:.0} ms · double-click a result to see it in context",
                        fmt_num(n_rows),
                        took
                    )));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close search").clicked() {
                            self.search_text.clear();
                            self.search = None;
                        }
                    });
                });
            });
        } else {
            self.tab_chips_ui(ui, ti, store);
        }

        let opts = self.view_opts(if in_search { "No matches" } else { "No messages in this tab" });

        // ---- Find bar ----
        let find_label = if in_search { "search results".to_string() } else { format!("\"{}\"", tab.name) };
        let (rows_ptr, find, view): (&Vec<u32>, &mut FindState, &mut ChatView) = if let Some(s) = self.search.as_mut() {
            (&s.rows, &mut s.find, &mut s.view)
        } else {
            let st = self.tab_states.get_mut(&tab.id).unwrap();
            let TabState { rows, find, view, .. } = st;
            (&*rows, find, view.as_mut().unwrap())
        };
        if latest {
            view.scroll_to_bottom();
        }
        let nav = find.bar_ui(ui, &find_label);
        let changed = find.update(store_arc, store, rows_ptr, self.settings.fuzzy_sensitivity, ui.ctx());
        if changed {
            if let Some(r) = find.current_row() {
                view.jump_to(r, None, now);
            }
        }
        match nav {
            FindNav::Goto(r) if r < rows_ptr.len() => view.jump_to(r, Some(rows_ptr[r] as u64), now),
            FindNav::Goto(_) => {}
            FindNav::Close | FindNav::None => {}
        }

        // ---- The chat view ----
        let rs = RowStyle {
            store,
            palette: &palette,
            fonts: &fonts_c,
            timefmt: &tf,
            show_timestamps: if in_search { true } else { tab.show_timestamps },
            show_channels: if in_search { true } else { tab.show_channel_names },
            json_summary: true,
            colourise: self.settings.colourise_by_channel,
            event_viewer: false,
        };
        let mut src = MsgRows::new(rows_ptr, rs, &self.bookmark_set);
        src.find = find.highlight(self.settings.fuzzy_sensitivity).or_else(|| {
            in_search
                .then(|| search::parse(&self.search_text).terms)
                .filter(|t| !t.is_empty())
                .map(crate::ui::chat_rows::FindHighlight::Terms)
        });
        src.current_match_row = find.current_row();
        if find.open && !find.text.trim().is_empty() {
            src.match_rows = Some(&find.matches);
        }
        src.day_separators = self.settings.show_day_separators;
        let mut hl_names = Vec::new();
        if !in_search {
            for (i, name) in tab.highlights.iter().enumerate() {
                if let Some(id) = store.name_id_ci(name) {
                    let c = self.settings.highlight_palette.get(i).copied().unwrap_or([255, 220, 100, 255]);
                    src.highlights.insert(id, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
                    hl_names.push(name.clone());
                }
            }
            src.colour_highlights = tab.highlight_mode.colours();
            src.dim_others = tab.highlight_mode.dims() && !src.highlights.is_empty();
            src.highlight_alpha = self.settings.highlight_alpha;
            src.override_text = self.settings.highlight_override_text;
            src.dimmed_channels = tab.dimmed_channels.iter().filter_map(|k| store.channels.id_of(k)).collect();
        }
        let mut actions = Vec::new();
        let caps = MenuCaps { tab: !in_search, jump: in_search };
        let bookmark_set = &self.bookmark_set;
        let drop_item = self.settings.drops.item.clone();
        let empty = BTreeSet::new();
        let res = {
            let mut menu = |ui: &mut egui::Ui, row: usize| {
                let msg = rows_ptr[row];
                let st = MenuState {
                    highlighted: &tab.highlights,
                    hidden_in_tab: if in_search { &empty } else { &tab.hidden_players },
                    dimmed_channels: &tab.dimmed_channels,
                    bookmarked: bookmark_set.contains(&msg),
                    drop_item: drop_item.as_deref(),
                };
                message_menu(ui, store, msg, caps, &st, &mut actions);
            };
            // Fade the view in after switching tab / entering search.
            if self.settings.animations {
                let k = ((now - self.view_switch_time) / 0.2).clamp(0.0, 1.0) as f32;
                if k < 1.0 {
                    ui.set_opacity(0.25 + 0.75 * (1.0 - (1.0 - k) * (1.0 - k)));
                    ui.ctx().request_repaint();
                }
            }
            view.show(ui, &src, &opts, &mut menu)
        };
        self.hovered_msg = res.hovered_row.map(|r| rows_ptr[r]);
        self.top_msg = res.top_row.map(|r| rows_ptr[r]);
        if let Some(r) = res.double_clicked_row {
            if in_search {
                actions.push(Action::JumpTo(rows_ptr[r]));
            }
        }
        self.actions.extend(actions);
        let _ = hl_names;
        self.note_view(&res, now);
    }

    fn tab_chips_ui(&mut self, ui: &mut egui::Ui, ti: usize, store: &LogStore) {
        let tab = &self.settings.tabs[ti];
        if tab.highlights.is_empty() && tab.hidden_players.is_empty() && tab.dimmed_channels.is_empty() {
            return;
        }
        let th = style::t();
        let mut remove_hl = None;
        let mut remove_hidden = None;
        let mut remove_dim = None;
        let mut clear = false;
        let mut mode = tab.highlight_mode;
        egui::Frame::new().fill(th.bg_bar).inner_margin(egui::Margin::symmetric(12, 5)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if !tab.highlights.is_empty() {
                    ui.label(style::subtle("Highlighting:"));
                    for (i, name) in tab.highlights.iter().enumerate() {
                        let c = self.settings.highlight_palette.get(i).copied().unwrap_or([255, 220, 100, 255]);
                        let c = Color32::from_rgb(c[0], c[1], c[2]);
                        let (fill, fg) =
                            if mode.colours() { (c, theme::contrast_text(c)) } else { (th.bg_hover, th.text) };
                        if style::chip(ui, name, fill, fg).on_hover_text("Click to remove highlight").clicked() {
                            remove_hl = Some(i);
                        }
                    }
                    ui.add_space(6.0);
                    ui.selectable_value(&mut mode, HighlightMode::Colour, "🎨 Colour")
                        .on_hover_text("Give each highlighted player a background colour");
                    ui.selectable_value(&mut mode, HighlightMode::Dim, "◑ Dim others")
                        .on_hover_text("Fade everyone else's messages");
                    ui.selectable_value(&mut mode, HighlightMode::Combined, "◑🎨 Both")
                        .on_hover_text("Fade everyone else and colour the highlighted players");
                    if ui.button("Clear highlights").clicked() {
                        clear = true;
                    }
                    ui.add_space(10.0);
                }
                if !tab.hidden_players.is_empty() {
                    ui.label(style::subtle("Hidden here:"));
                    for name in &tab.hidden_players {
                        if style::chip(ui, name, th.chip_hidden, th.text).on_hover_text("Click to show again").clicked() {
                            remove_hidden = Some(name.clone());
                        }
                    }
                    ui.add_space(10.0);
                }
                if !tab.dimmed_channels.is_empty() {
                    ui.label(style::subtle("Dimmed:"));
                    for k in &tab.dimmed_channels {
                        if style::chip(ui, &store.channels.display_name(k), th.chip_neutral, th.text_dim)
                            .on_hover_text("Click to undim")
                            .clicked()
                        {
                            remove_dim = Some(k.clone());
                        }
                    }
                }
            });
        });
        let tab = &mut self.settings.tabs[ti];
        if mode != tab.highlight_mode {
            tab.highlight_mode = mode;
            self.settings_dirty = true;
        }
        if let Some(i) = remove_hl {
            tab.highlights.remove(i);
            self.settings_dirty = true;
        }
        if clear {
            tab.highlights.clear();
            self.settings_dirty = true;
        }
        if let Some(n) = remove_hidden {
            tab.hidden_players.remove(&n);
            self.settings_dirty = true;
        }
        if let Some(k) = remove_dim {
            tab.dimmed_channels.remove(&k);
            self.settings_dirty = true;
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context, now: f64) {
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        let max_w = (ctx.content_rect().width() - 80.0).clamp(200.0, 560.0);
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -40.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    for t in &self.toasts {
                        let fade = ((t.until - now) / 0.4).clamp(0.0, 1.0) as f32;
                        toast_frame(ui, &t.text, t.error, fade, max_w);
                        ui.add_space(4.0);
                    }
                });
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn backup_poll(&mut self, ctx: &egui::Context) {
        use crate::util::backup::BackupMsg;
        let now = ctx.input(|i| i.time);
        let mut done = None;
        if let Some(b) = &mut self.backup {
            while let Ok(msg) = b.rx.try_recv() {
                match msg {
                    BackupMsg::Progress(a, t) => b.progress = (a, t),
                    BackupMsg::Done(r) => done = Some(r),
                }
            }
        }
        if let Some(r) = done {
            self.backup = None;
            match r {
                Ok(tmp) => {
                    let name = tmp.file_name().and_then(|n| n.to_str()).unwrap_or("PG-ChatLogs.zip").to_string();
                    let dest = rfd::FileDialog::new()
                        .set_title("Save chat log backup")
                        .set_file_name(&name)
                        .add_filter("Zip archive", &["zip"])
                        .save_file();
                    match dest {
                        Some(d) => match std::fs::copy(&tmp, &d) {
                            Ok(_) => {
                                let _ = std::fs::remove_file(&tmp);
                                self.toast(format!("Backup saved to {}", d.display()), false, now);
                            }
                            Err(e) => self.toast(format!("Could not save backup: {e}"), true, now),
                        },
                        None => self.toast(format!("Backup kept at {}", tmp.display()), false, now),
                    }
                }
                Err(e) => self.toast(format!("Backup failed: {e}"), true, now),
            }
        }
    }

    pub fn start_backup(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.chat_logs_dir() else { return };
        let (tx, rx) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || crate::util::backup::create_zip(&dir, tx, c));
        self.backup = Some(BackupState { rx, progress: (0, 0) });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui_root(ui);
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        if self.no_save {
            return;
        }
        let _ = self.settings.save();
    }
}

/// The app logo: the Ansuz rune (ᚨ) on a small plaque.
pub fn logo(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let th = style::t();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let r = egui::CornerRadius::same((size * 0.22) as u8);
    ui.painter().rect_filled(rect, r, th.accent_fill_dim);
    ui.painter().rect_stroke(rect, r, egui::Stroke::new(1.0, th.accent_dim), egui::StrokeKind::Inside);
    style::paint_ansuz(ui.painter(), rect.shrink(size * 0.14), th.accent_bright, (size * 0.1).max(1.5));
    resp
}

/// A page tab (icon + caption) in the header.
pub fn page_tab(ui: &mut egui::Ui, page: Page, active: bool, badge: Option<(usize, bool)>) -> egui::Response {
    let th = style::t();
    let icon_font = egui::FontId::proportional(16.0);
    let font = if active { fonts::ui_bold(14.5) } else { fonts::ui_medium(14.5) };
    let col = if active { th.page_tab_active } else { th.page_tab_text };
    let icon = ui.painter().layout_no_wrap(page.icon().to_string(), icon_font, col);
    let text = ui.painter().layout_no_wrap(page.label().to_string(), font, col);
    let badge_g = badge.map(|(n, _)| {
        ui.painter().layout_no_wrap(fmt_num(n), egui::FontId::proportional(11.0), Color32::WHITE)
    });
    let pad = egui::vec2(10.0, 6.0);
    let badge_w = badge_g.as_ref().map(|g| g.size().x + 12.0).unwrap_or(0.0);
    let w = pad.x * 2.0 + icon.size().x + 6.0 + text.size().x + badge_w;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::click());
    let hovered = resp.hovered();
    let r = egui::CornerRadius::same(6);
    if active {
        ui.painter().rect_filled(rect, r, th.page_tab_active_bg);
        let bar = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 6.0, rect.bottom() - 3.0),
            egui::pos2(rect.right() - 6.0, rect.bottom()),
        );
        ui.painter().rect_filled(bar, 2, th.page_tab_active);
    } else if hovered {
        ui.painter().rect_filled(rect, r, th.bg_hover.gamma_multiply(0.7));
    }
    let col = if hovered && !active { th.text } else { col };
    let cy = rect.center().y - 1.0;
    let mut x = rect.left() + pad.x;
    ui.painter().galley(egui::pos2(x, cy - icon.size().y * 0.5), icon.clone(), col);
    x += icon.size().x + 6.0;
    ui.painter().galley(egui::pos2(x, cy - text.size().y * 0.5), text.clone(), col);
    x += text.size().x + 6.0;
    if let (Some(g), Some((_, alert))) = (badge_g, badge) {
        let br = egui::Rect::from_min_size(
            egui::pos2(x, cy - g.size().y * 0.5 - 2.0),
            egui::vec2(g.size().x + 8.0, g.size().y + 4.0),
        );
        let fill = if alert { th.unread.gamma_multiply(0.85) } else { th.border_strong };
        ui.painter().rect_filled(br, egui::CornerRadius::same(255), fill);
        let fg = theme::contrast_text(fill);
        ui.painter().galley(br.min + egui::vec2(4.0, 2.0), g, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A tab drawn in the style of the game's chat tabs.
pub fn game_tab(ui: &mut egui::Ui, name: &str, active: bool, unread: bool) -> egui::Response {
    let th = style::t();
    let font = if active { fonts::ui_bold(15.0) } else { fonts::ui_medium(14.5) };
    let col = if active {
        th.tab_text_active
    } else if unread {
        th.unread
    } else {
        th.tab_text
    };
    let galley = ui.painter().layout_no_wrap(name.to_string(), font, col);
    let size = egui::vec2(galley.size().x + 20.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let (top, bottom) = if active {
        (th.tab_active_top, th.tab_active_bottom)
    } else if hovered {
        (style::mix(th.tab_top, th.tab_active_top, 0.45), style::mix(th.tab_bottom, th.tab_active_bottom, 0.45))
    } else {
        (th.tab_top, th.tab_bottom)
    };
    let r = egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 };
    let painter = ui.painter();
    // A rounded gradient, so nothing shows outside the outline's curved corners.
    style::gradient_rect(painter, rect, r, top, bottom);
    painter.rect_stroke(
        rect,
        r,
        egui::Stroke::new(1.0, if active { th.tab_active_border } else { th.tab_border }),
        egui::StrokeKind::Inside,
    );
    if active {
        painter.line_segment(
            [rect.left_top() + egui::vec2(4.0, 1.5), rect.right_top() + egui::vec2(-4.0, 1.5)],
            egui::Stroke::new(1.0, style::mix(th.tab_active_border, Color32::WHITE, 0.3).gamma_multiply(0.8)),
        );
    }
    let pos = egui::pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5);
    painter.galley(pos, galley, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A pop-up notification. Long text wraps at `max_w`.
pub fn toast_frame(ui: &mut egui::Ui, text: &str, error: bool, fade: f32, max_w: f32) {
    let th = style::t();
    let bg = th.bg_raised;
    let pad = egui::vec2(14.0, 8.0);
    let galley = ui.painter().layout(
        text.to_string(),
        egui::FontId::proportional(14.5),
        th.text.gamma_multiply(fade),
        max_w - pad.x * 2.0,
    );
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (240.0 * fade) as u8))
        .stroke(egui::Stroke::new(1.0, (if error { th.danger } else { th.attention }).gamma_multiply(fade)))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(pad.x as i8, pad.y as i8))
        .show(ui, |ui| {
            ui.set_max_width(galley.size().x);
            ui.add(egui::Label::new(galley).selectable(false));
        });
}

/// The status bar's "Latest messages" button.
pub fn latest_button(text: &str) -> egui::Button<'static> {
    let th = style::t();
    egui::Button::new(RichText::new(text).color(th.attention).size(12.5))
        .fill(style::mix(th.bg_deep, th.attention, 0.16))
        .stroke(egui::Stroke::new(1.0, th.attention))
        .min_size(egui::vec2(0.0, 20.0))
}

pub fn fmt_num(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn search_help(ui: &mut egui::Ui) {
    ui.set_max_width(420.0);
    ui.label(RichText::new("Search syntax").font(fonts::ui_bold(14.0)).color(style::t().heading));
    let rows = [
        ("word \"exact phrase\"", "All words must appear"),
        ("-word", "Exclude messages containing word"),
        ("from:name", "Messages sent by a player (repeat for OR; name* for prefix)"),
        ("to:name", "Tells to / from a player"),
        ("has:item  has:recipe  has:link", "Messages with shared item / recipe links"),
        ("item:\"name\"", "Shared link name contains"),
        ("event:additem  event:*", "[JSON] event lines by type"),
        ("in:trade  in:global  in:tell", "Restrict to channels"),
        ("area:serbule  char:name", "By area / your character"),
        ("after:2026-11-01  before:…  on:…", "By date"),
    ];
    egui::Grid::new("searchhelp").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        for (a, b) in rows {
            ui.label(RichText::new(a).monospace().color(style::t().accent_bright));
            ui.label(b);
            ui.end_row();
        }
    });
    ui.label(style::subtle("Ctrl+Shift+F focuses this box · Ctrl+F finds within the current tab"));
}
