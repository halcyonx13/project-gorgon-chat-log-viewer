//! Persistent application settings (JSON in the user's config folder).
//!
//! The app never writes to `GorgonSettings.txt`; tabs imported from the game are copied here.

use crate::gorgon::{GameTab, GorgonSettings, tab_flags};
use crate::model::channel::{self, INFO_KEYS, normalise_key};
use crate::theme::{self, ChatScheme, Palette};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The chosen chat colour scheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorScheme {
    /// The player's own GorgonSettings.txt colours (falls back to PG defaults).
    #[default]
    Game,
    /// A scheme file in the `chat-themes` folder, by name.
    File(String),
    // Kept in settings by older versions; turned into `File` when the settings are loaded.
    PgDefault,
    Monochrome,
    Focused,
    Custom,
    Saved(String),
}

/// A named custom chat palette (kept in settings.json by older versions).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedScheme {
    pub name: String,
    pub palette: Palette,
}

/// How new live messages arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LiveAnim {
    /// The list glides up smoothly and new lines fade in.
    #[default]
    GlideFade,
    /// The list glides up smoothly.
    Glide,
    /// New lines fade in.
    Fade,
    /// New lines slide in from the left while fading in.
    SlideIn,
    /// New lines light up briefly.
    Glow,
    /// No animation.
    None,
}

impl LiveAnim {
    pub const ALL: [LiveAnim; 6] =
        [LiveAnim::GlideFade, LiveAnim::Glide, LiveAnim::Fade, LiveAnim::SlideIn, LiveAnim::Glow, LiveAnim::None];
    pub fn label(self) -> &'static str {
        match self {
            LiveAnim::GlideFade => "Glide up + fade in",
            LiveAnim::Glide => "Glide up",
            LiveAnim::Fade => "Fade in",
            LiveAnim::SlideIn => "Slide in from the left",
            LiveAnim::Glow => "Glow",
            LiveAnim::None => "None",
        }
    }
    pub fn glides(self) -> bool {
        matches!(self, LiveAnim::GlideFade | LiveAnim::Glide)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum FontChoice {
    /// Bundled Fira Sans.
    #[default]
    Default,
    /// An installed font family.
    System(String),
    /// A font file.
    File(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HighlightMode {
    #[default]
    Colour,
    Dim,
    /// Dim everyone else and colour the highlighted players.
    Combined,
}

impl HighlightMode {
    pub fn colours(self) -> bool {
        matches!(self, HighlightMode::Colour | HighlightMode::Combined)
    }
    pub fn dims(self) -> bool {
        matches!(self, HighlightMode::Dim | HighlightMode::Combined)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatTab {
    pub id: u64,
    pub name: String,
    /// Normalised channel keys.
    pub channels: BTreeSet<String>,
    pub all_channels: bool,
    pub show_channel_names: bool,
    pub show_timestamps: bool,
    pub show_unread: bool,
    /// Preserved from the game definition.
    pub default_channel: String,
    pub hidden_players: BTreeSet<String>,
    pub dimmed_channels: BTreeSet<String>,
    pub highlights: Vec<String>,
    pub highlight_mode: HighlightMode,
    /// Show channels here even if they are universally hidden (e.g. a combat tab).
    pub bypass_universal_hide: bool,
}

impl Default for ChatTab {
    fn default() -> Self {
        Self {
            id: 0,
            name: "New Tab".into(),
            channels: BTreeSet::new(),
            all_channels: false,
            show_channel_names: true,
            show_timestamps: true,
            show_unread: true,
            default_channel: String::new(),
            hidden_players: BTreeSet::new(),
            dimmed_channels: BTreeSet::new(),
            highlights: Vec::new(),
            highlight_mode: HighlightMode::Colour,
            bypass_universal_hide: false,
        }
    }
}

impl ChatTab {
    pub fn new(id: u64, name: &str, channels: &[&str]) -> Self {
        Self { id, name: name.into(), channels: channels.iter().map(|c| c.to_string()).collect(), ..Default::default() }
    }

    pub fn shows_info(&self) -> bool {
        self.all_channels || INFO_KEYS.iter().any(|k| self.channels.contains(*k))
    }

    pub fn set_shows_info(&mut self, on: bool) {
        for k in INFO_KEYS {
            if on {
                self.channels.insert(k.to_string());
            } else {
                self.channels.remove(*k);
            }
        }
    }

    pub fn from_game(id: u64, g: &GameTab) -> Self {
        Self {
            id,
            name: g.name.clone(),
            channels: g.channels.iter().map(|c| normalise_key(c)).collect(),
            all_channels: g.flags & tab_flags::ALL_CHANNELS != 0,
            show_channel_names: g.flags & tab_flags::CHANNEL_NAMES != 0,
            show_timestamps: g.flags & tab_flags::TIMESTAMPS != 0,
            show_unread: g.flags & tab_flags::HIDE_UNREAD == 0,
            default_channel: g.default_channel.clone(),
            ..Default::default()
        }
    }

    /// The game's universal "Chat" tab.
    pub fn universal(id: u64) -> Self {
        Self { id, name: "Chat".into(), all_channels: true, ..Default::default() }
    }
}

/// Tabs used when GorgonSettings.txt is unavailable.
pub fn default_tabs() -> Vec<ChatTab> {
    use channel::*;
    vec![
        ChatTab::universal(1),
        ChatTab::new(2, "Global", &[KEY_GLOBAL, KEY_TELL]),
        ChatTab::new(3, "Nearby", &[KEY_NEARBY, KEY_GROUP, KEY_TELL, KEY_EMOTES]),
        ChatTab::new(4, "Party", &[KEY_GROUP, KEY_TELL]),
        ChatTab::new(5, "Guild", &[KEY_GUILD, KEY_TELL]),
        ChatTab::new(6, "Tell", &[KEY_TELL]),
        ChatTab::new(7, "Trade", &["trade"]),
        ChatTab::new(8, "Help", &["help"]),
    ]
}

pub fn tabs_from_game(gs: &GorgonSettings) -> Vec<ChatTab> {
    let mut tabs = Vec::new();
    let mut id = 1;
    if gs.universal_tab || gs.tabs.is_empty() {
        tabs.push(ChatTab::universal(id));
        id += 1;
    }
    for g in &gs.tabs {
        tabs.push(ChatTab::from_game(id, g));
        id += 1;
    }
    if tabs.len() <= 1 && gs.tabs.is_empty() {
        return default_tabs();
    }
    tabs
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub file: String,
    pub line: u32,
    pub hash: u64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub created: i64,
}

/// The drop rate calculator's item and time range. Messages are kept as (file name, line), like
/// bookmarks, so the range survives a restart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DropSettings {
    pub item: Option<String>,
    pub start: Option<(String, u32)>,
    pub end: Option<(String, u32)>,
    /// Column width of the chart, in minutes.
    pub bin_minutes: u32,
    /// Leave out pickups of more than `max_stack` at once.
    pub ignore_large: bool,
    /// 0 = pickups of any size count.
    pub max_stack: u32,
    /// How many days back farming sessions are looked for.
    pub session_days: u32,
    /// Minutes without a pickup that end a farming session.
    pub gap_minutes: u32,
    /// Farming sessions shorter than this many minutes aren't listed.
    pub min_block_minutes: u32,
}

impl Default for DropSettings {
    fn default() -> Self {
        Self {
            item: None,
            start: None,
            end: None,
            bin_minutes: 10,
            ignore_large: true,
            max_stack: 1,
            session_days: 90,
            gap_minutes: 30,
            min_block_minutes: 5,
        }
    }
}

impl DropSettings {
    /// The largest pickup that counts (None = any).
    pub fn stack_limit(&self) -> Option<u32> {
        (self.ignore_large && self.max_stack > 0).then_some(self.max_stack)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub gorgon_settings_path: Option<PathBuf>,
    /// The user chose "use defaults" when the settings file couldn't be found.
    pub gorgon_settings_skipped: bool,
    /// Custom chat log folder (None = the game's default location).
    pub chat_logs_dir: Option<PathBuf>,
    pub live_update: bool,
    pub animations: bool,
    pub live_anim: LiveAnim,
    /// Seconds a live-update animation takes.
    pub live_anim_duration: f32,
    /// Keep following new messages when the chat is scrolled to the bottom.
    pub auto_scroll: bool,
    /// Name of the UI theme (a file in the `ui-themes` folder).
    pub ui_theme: String,
    pub scheme: ColorScheme,
    /// Give every part of a line its channel's hue.
    pub colourise_by_channel: bool,
    /// Older versions kept colour schemes here; they are moved to `chat-themes` files on load.
    #[serde(skip_serializing_if = "Palette::is_empty")]
    pub custom_palette: Palette,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saved_schemes: Vec<SavedScheme>,
    pub highlight_palette: Vec<[u8; 4]>,
    /// Opacity of player highlight backgrounds (0–1).
    pub highlight_alpha: f32,
    /// Highlighted messages use plain black or white text instead of their chat colours.
    pub highlight_override_text: bool,
    /// Show enemies' `#ID` in the combat log.
    pub combat_show_ids: bool,
    /// 0 (very loose) … 1 (strict).
    pub fuzzy_sensitivity: f32,
    pub ui_scale: f32,
    pub chat_font: FontChoice,
    pub chat_font_size: f32,
    pub hour12: bool,
    pub show_seconds: bool,
    /// IANA timezone name; None = system local time.
    pub timezone: Option<String>,
    pub universal_hide: BTreeSet<String>,
    pub perma_hidden: BTreeSet<String>,
    pub external_editor: String,
    pub search_current_tab_only: bool,
    pub tabs: Vec<ChatTab>,
    pub tabs_imported: bool,
    pub active_tab: usize,
    pub bookmarks: Vec<Bookmark>,
    pub drops: DropSettings,
    /// Restrict everything to one character (`Name@Server`), None = all characters.
    pub character_filter: Option<String>,
    pub show_area_dividers: bool,
    pub show_day_separators: bool,
    pub next_tab_id: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        use channel::*;
        Self {
            gorgon_settings_path: None,
            gorgon_settings_skipped: false,
            chat_logs_dir: None,
            live_update: true,
            animations: true,
            live_anim: LiveAnim::GlideFade,
            live_anim_duration: 0.45,
            auto_scroll: true,
            ui_theme: "Gorgonesque".into(),
            scheme: ColorScheme::Game,
            colourise_by_channel: false,
            custom_palette: Palette::new(),
            saved_schemes: Vec::new(),
            highlight_palette: theme::default_highlights(),
            highlight_alpha: 1.0,
            highlight_override_text: false,
            combat_show_ids: false,
            fuzzy_sensitivity: 0.5,
            ui_scale: 1.0,
            chat_font: FontChoice::Default,
            chat_font_size: 16.0,
            hour12: true,
            show_seconds: false,
            timezone: None,
            universal_hide: [KEY_STATUS, KEY_COMBAT, KEY_ERROR, KEY_NPC, KEY_JSON]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            perma_hidden: BTreeSet::new(),
            external_editor: String::new(),
            search_current_tab_only: false,
            tabs: Vec::new(),
            tabs_imported: false,
            active_tab: 0,
            bookmarks: Vec::new(),
            drops: DropSettings::default(),
            character_filter: None,
            show_area_dividers: true,
            show_day_separators: true,
            next_tab_id: 100,
        }
    }
}

impl AppSettings {
    pub fn path() -> PathBuf {
        crate::util::platform::config_dir().join("settings.json")
    }

    pub fn load() -> Self {
        let p = Self::path();
        match std::fs::read_to_string(&p) {
            Ok(s) => match serde_json::from_str(&s) {
                Ok(v) => v,
                Err(e) => {
                    // Keep the unreadable file instead of overwriting it with defaults.
                    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                    let _ = std::fs::rename(&p, p.with_file_name(format!("settings.unreadable-{stamp}.json")));
                    eprintln!("Could not read settings ({e}); starting with defaults");
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
    }

    pub fn new_tab_id(&mut self) -> u64 {
        self.next_tab_id += 1;
        self.next_tab_id
    }

    /// Take the colour schemes older versions kept in settings.json, to be saved as
    /// `chat-themes` files, and point `scheme` at the right file.
    pub fn take_legacy_schemes(&mut self) -> Vec<ChatScheme> {
        let mut out: Vec<ChatScheme> = Vec::new();
        for s in std::mem::take(&mut self.saved_schemes) {
            let mut palette = s.palette;
            palette.retain(|k, _| !k.starts_with("@json:"));
            theme::complete(&mut palette);
            out.push(ChatScheme {
                name: s.name,
                description: "Saved in an earlier version of Gorgon Chat".into(),
                palette,
                file: None,
            });
        }
        let mut custom = std::mem::take(&mut self.custom_palette);
        custom.retain(|k, _| !k.starts_with("@json:"));
        let defaults = theme::pg_defaults();
        let edited = custom.iter().any(|(k, v)| defaults.get(k) != Some(v));
        let mut custom_name = None;
        if !custom.is_empty() && (edited || self.scheme == ColorScheme::Custom) {
            let mut name = "Custom".to_string();
            let mut n = 2;
            while out.iter().any(|s| theme::norm(&s.name) == theme::norm(&name)) || theme::is_builtin_scheme(&name) {
                name = format!("Custom {n}");
                n += 1;
            }
            theme::complete(&mut custom);
            out.push(ChatScheme {
                name: name.clone(),
                description: "Your custom colours from an earlier version of Gorgon Chat".into(),
                palette: custom,
                file: None,
            });
            custom_name = Some(name);
        }
        self.scheme = match std::mem::take(&mut self.scheme) {
            ColorScheme::PgDefault => ColorScheme::File(theme::BUILTIN_SCHEMES[0].into()),
            ColorScheme::Monochrome => ColorScheme::File(theme::BUILTIN_SCHEMES[1].into()),
            ColorScheme::Focused => ColorScheme::File(theme::BUILTIN_SCHEMES[2].into()),
            ColorScheme::Custom => custom_name.map(ColorScheme::File).unwrap_or(ColorScheme::Game),
            ColorScheme::Saved(n) => ColorScheme::File(n),
            other => other,
        };
        out
    }

    /// Colour for highlight slot `i`, growing the palette with random colours if needed.
    pub fn highlight_color(&mut self, i: usize) -> [u8; 4] {
        while self.highlight_palette.len() <= i {
            self.highlight_palette.push(theme::random_highlight());
        }
        self.highlight_palette[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_settings_from_the_previous_version() {
        // A settings file written before themes, saved schemes and live-update options existed.
        let old = r##"{"scheme":"Game","live_update":true,"animations":true,"ui_scale":1.0,
            "tabs":[{"id":1,"name":"Chat","channels":[],"all_channels":true,"highlight_mode":"Dim"},
                    {"id":2,"name":"Combat","channels":["#combat"],"highlight_mode":"Colour"}],
            "custom_palette":{"#global":{"color":[177,177,245,255],"bold":false,"italic":false}}}"##;
        let s: AppSettings = serde_json::from_str(old).expect("old settings parse");
        assert_eq!(s.tabs.len(), 2);
        assert_eq!(s.tabs[0].highlight_mode, HighlightMode::Dim);
        assert!(!s.tabs[1].bypass_universal_hide);
        assert!(s.auto_scroll);
        assert_eq!(s.live_anim, LiveAnim::GlideFade);
        assert_eq!(s.ui_theme, "Gorgonesque");
        assert!(s.saved_schemes.is_empty());
        // And the new scheme variants round-trip.
        let mut s2 = s.clone();
        s2.scheme = ColorScheme::File("Night shift".into());
        let back: AppSettings = serde_json::from_str(&serde_json::to_string(&s2).unwrap()).unwrap();
        assert_eq!(back.scheme, ColorScheme::File("Night shift".into()));
    }

    #[test]
    fn moves_old_colour_schemes_out_of_settings() {
        // The previous version: enum theme names, schemes and custom colours inside settings.json.
        let old = r##"{"scheme":{"Saved":"Gentle"},"ui_theme":"KurNightfall","show_relative_on_hover":false,
            "saved_schemes":[{"name":"Gentle","palette":{"#global":{"color":[1,2,3,255],"bold":false,"italic":false},
                "@json:AddItem":{"color":[9,9,9,255],"bold":false,"italic":false}}}],
            "custom_palette":{"#guild":{"color":[4,5,6,255],"bold":true,"italic":false}}}"##;
        let mut s: AppSettings = serde_json::from_str(old).expect("old settings parse");
        assert_eq!(s.ui_theme, "KurNightfall");
        let moved = s.take_legacy_schemes();
        assert_eq!(moved.len(), 2);
        assert_eq!(moved[0].name, "Gentle");
        assert_eq!(moved[0].palette["#global"].color, [1, 2, 3, 255]);
        assert!(!moved[0].palette.contains_key("@json:AddItem"));
        assert!(moved[0].palette.contains_key("@cb:enemy"), "completed with new keys");
        assert_eq!(moved[1].name, "Custom");
        assert!(moved[1].palette["#guild"].bold);
        assert_eq!(s.scheme, ColorScheme::File("Gentle".into()));
        assert!(s.saved_schemes.is_empty() && s.custom_palette.is_empty());
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("saved_schemes") && !json.contains("custom_palette"));
        // Built-in scheme choices map to their files.
        let mut s: AppSettings = serde_json::from_str(r#"{"scheme":"Monochrome"}"#).unwrap();
        assert!(s.take_legacy_schemes().is_empty());
        assert_eq!(s.scheme, ColorScheme::File("Monochrome".into()));
    }
}
