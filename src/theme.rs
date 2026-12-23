//! Chat colour schemes ("chat themes"). Each scheme is a JSON file in the `chat-themes` folder
//! beside the program; the built-in schemes are written there on first run. "My game colours" is built from GorgonSettings.txt instead of a file.

use crate::gorgon::GorgonSettings;
use egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatStyle {
    pub color: [u8; 4],
    pub bold: bool,
    pub italic: bool,
}

impl ChatStyle {
    pub const fn new(hex: u32, bold: bool, italic: bool) -> Self {
        Self { color: [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255], bold, italic }
    }
    pub fn color32(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.color[0], self.color[1], self.color[2], self.color[3])
    }
}

pub type Palette = BTreeMap<String, ChatStyle>;

pub const K_TIMESTAMP: &str = "(timestamp)";
pub const K_PLAYER: &str = "(playername)";
pub const K_NPC: &str = "(npcname)";
pub const K_ITEM: &str = "(itemlink)";
pub const K_RECIPE: &str = "(recipelink)";
pub const K_FLAIR: &str = "(flair)";
pub const K_CUSTOM: &str = "(custom)";
/// Optional: one colour for every `[Channel]` tag (otherwise tags use their channel's colour).
pub const K_TAG: &str = "(channeltag)";
/// Date headings between days.
pub const K_DAY: &str = "(daydivider)";
/// JSON syntax in the raw log viewer.
pub const K_JSON_KEY: &str = "(jsonkey)";
pub const K_JSON_STRING: &str = "(jsonstring)";
pub const K_JSON_NUMBER: &str = "(jsonnumber)";
pub const K_JSON_PUNCT: &str = "(jsonpunct)";

/// Where a colour is listed in Settings → Chat colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    General,
    Channels,
    Components,
    Events,
    CombatViewer,
    EventViewer,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::General,
        Section::Channels,
        Section::Components,
        Section::Events,
        Section::CombatViewer,
        Section::EventViewer,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Channels => "Channels",
            Section::Components => "Message components",
            Section::Events => "JSON / Events",
            Section::CombatViewer => "Combat log viewer",
            Section::EventViewer => "Event viewer",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Section::General => "Errors, status lines, alerts, combat, emotes and login / area changes",
            Section::Channels => "The text of each channel, including joined rooms",
            Section::Components => "Parts of every message",
            Section::Events => "[JSON] event lines in the chat, and JSON syntax in the raw log viewer",
            Section::CombatViewer => "Only used on the Combat page",
            Section::EventViewer => "Only used on the Events page",
        }
    }
}

/// One editable colour.
#[derive(Clone, Copy, Debug)]
pub struct KeyInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub section: Section,
}

const fn k(key: &'static str, label: &'static str, section: Section) -> KeyInfo {
    KeyInfo { key, label, section }
}

/// Every colour a scheme defines, in the order shown in the editor (channel tags are optional).
pub const KEYS: &[KeyInfo] = &[
    k("#error", "Error messages", Section::General),
    k("#status", "Status messages", Section::General),
    k("#important", "Alerts / Info", Section::General),
    k("#combat", "Combat log", Section::General),
    k("#emotes", "Emotes", Section::General),
    k("#actionemotes", "Action emotes", Section::General),
    k("@system", "Login & area changes", Section::General),
    k("#global", "Global", Section::Channels),
    k("#nearby", "Nearby", Section::Channels),
    k("#group", "Party chat", Section::Channels),
    k("#guild", "Guild", Section::Channels),
    k("#privatemessage", "Tell", Section::Channels),
    k("#npc", "NPC chatter", Section::Channels),
    k("#moderator", "Moderator", Section::Channels),
    k("trade", "Trade", Section::Channels),
    k("help", "Help", Section::Channels),
    k(K_CUSTOM, "Other joined rooms", Section::Channels),
    k(K_PLAYER, "Player names", Section::Components),
    k(K_NPC, "NPC names", Section::Components),
    k(K_FLAIR, "System / admin flair", Section::Components),
    k(K_TAG, "Channel tags", Section::Components),
    k(K_TIMESTAMP, "Timestamps", Section::Components),
    k(K_DAY, "New day dividers", Section::Components),
    k(K_ITEM, "Item links", Section::Components),
    k(K_RECIPE, "Recipe links", Section::Components),
    k("@json", "Events (JSON)", Section::Events),
    k(K_JSON_KEY, "JSON keys (raw logs)", Section::Events),
    k(K_JSON_STRING, "JSON text values (raw logs)", Section::Events),
    k(K_JSON_NUMBER, "JSON numbers (raw logs)", Section::Events),
    k(K_JSON_PUNCT, "JSON punctuation (raw logs)", Section::Events),
    k("@cb:time", "Timestamps", Section::CombatViewer),
    k("@cb:self", "You", Section::CombatViewer),
    k("@cb:enemy", "Enemies", Section::CombatViewer),
    k("@cb:ally", "Other players", Section::CombatViewer),
    k("@cb:other", "Pets, summons & NPCs", Section::CombatViewer),
    k("@cb:ability", "Abilities", Section::CombatViewer),
    k("@cb:health", "Health", Section::CombatViewer),
    k("@cb:armor", "Armour", Section::CombatViewer),
    k("@cb:power", "Power", Section::CombatViewer),
    k("@cb:crit", "Critical hits", Section::CombatViewer),
    k("@cb:evaded", "Evaded", Section::CombatViewer),
    k("@cb:fatal", "Fatalities", Section::CombatViewer),
    k("@cb:muted", "Notes and column headings", Section::CombatViewer),
    k("@cb:k:DamageDealt", "Type label: your damage", Section::CombatViewer),
    k("@cb:k:YourMisses", "Type label: your misses", Section::CombatViewer),
    k("@cb:k:YourUtility", "Type label: your heals & utility", Section::CombatViewer),
    k("@cb:k:DamageTaken", "Type label: damage taken", Section::CombatViewer),
    k("@cb:k:AttacksAvoided", "Type label: attacks avoided", Section::CombatViewer),
    k("@cb:k:IndirectDamage", "Type label: indirect damage", Section::CombatViewer),
    k("@cb:k:Recovery", "Type label: recovered", Section::CombatViewer),
    k("@cb:k:SelfBuff", "Type label: self buffs", Section::CombatViewer),
    k("@cb:k:AllySupport", "Type label: ally heals & buffs", Section::CombatViewer),
    k("@cb:k:OtherEffects", "Type label: pets, summons & NPCs", Section::CombatViewer),
    k("@cb:k:Unparsed", "Type label: other", Section::CombatViewer),
    k("@ev:time", "Timestamps", Section::EventViewer),
    k("@ev:tag", "Event type labels", Section::EventViewer),
    k("@ev:item", "Items received", Section::EventViewer),
    k("@ev:xp", "XP and levels", Section::EventViewer),
    k("@ev:favor", "Favour changes", Section::EventViewer),
    k("@ev:recipe", "Recipes used", Section::EventViewer),
    k("@ev:quest", "Quests", Section::EventViewer),
    k("@ev:story", "Books, tips & pigeons", Section::EventViewer),
    k("@ev:other", "Other events", Section::EventViewer),
    k("@ev:text", "Event summary (details panel)", Section::EventViewer),
    k("@ev:field", "Detail field names", Section::EventViewer),
    k("@ev:value", "Detail field values", Section::EventViewer),
];

pub fn key_info(key: &str) -> Option<&'static KeyInfo> {
    KEYS.iter().find(|i| i.key == key)
}

/// The event viewer colour for an event type.
pub fn event_key(event: &str) -> &'static str {
    match event {
        "AddItem" => "@ev:item",
        "DeltaFavor" => "@ev:favor",
        "RecipeUsage" => "@ev:recipe",
        "StartQuest" | "CompleteQuest" => "@ev:quest",
        "Book" | "Tip" | "Pigeon" | "EntityReport" => "@ev:story",
        e if e.ends_with("XP") => "@ev:xp",
        _ => "@ev:other",
    }
}

/// Project Gorgon's default chat colours (plus defaults for the app's own colours).
pub fn pg_defaults() -> Palette {
    let mut p = Palette::new();
    let mut put = |k: &str, hex: u32, bold: bool, italic: bool| {
        p.insert(k.to_string(), ChatStyle::new(hex, bold, italic));
    };
    put("#error", 0xF52F2F, true, false);
    put("#status", 0xF5B277, false, true);
    put("#important", 0xF5AC00, false, false);
    put(K_TIMESTAMP, 0xC4C4C4, false, false);
    put(K_PLAYER, 0xC2B600, true, false);
    put(K_NPC, 0xF5F5F5, false, true);
    put(K_ITEM, 0xEE7EF5, false, false);
    put(K_RECIPE, 0xEE7EF5, false, false);
    put(K_FLAIR, 0xF5D37A, true, false);
    put(K_CUSTOM, 0xD9C7F5, false, false);
    put(K_DAY, 0xE0B060, false, false);
    put("#global", 0xB1B1F5, false, false);
    put("#nearby", 0xF5AC00, false, false);
    put("#npc", 0xF5AC00, false, true);
    put("#privatemessage", 0x79E82F, false, false);
    put("#group", 0x00BCF5, false, false);
    put("#guild", 0x72BCF5, false, false);
    put("#moderator", 0xFF8F6B, true, false);
    put("#combat", 0xF5AC00, false, true);
    put("#emotes", 0xF5B277, false, true);
    put("#actionemotes", 0xF5B277, false, true);
    put("trade", 0x01F5F5, false, false);
    put("help", 0xF5F500, false, false);
    put("@json", 0x9FB4C8, false, false);
    put("@system", 0xD4A04C, false, false);
    put(K_JSON_KEY, 0xE6BE6E, false, false);
    put(K_JSON_STRING, 0x96DC8C, false, false);
    put(K_JSON_NUMBER, 0x82BEFF, false, false);
    put(K_JSON_PUNCT, 0x969086, false, false);
    put("@cb:time", 0xC4C4C4, false, false);
    put("@cb:self", 0xC2B600, true, false);
    put("@cb:enemy", 0xF06E5F, true, false);
    put("@cb:ally", 0x79E82F, true, false);
    put("@cb:other", 0xBEA0FF, true, false);
    put("@cb:ability", 0xF5D37A, false, false);
    put("@cb:health", 0xFF6B6B, true, false);
    put("@cb:armor", 0x8EC5FF, true, false);
    put("@cb:power", 0xC08BFF, true, false);
    put("@cb:crit", 0xFFD60A, true, false);
    put("@cb:evaded", 0x96BEE6, true, true);
    put("@cb:fatal", 0xDC2828, true, false);
    put("@cb:muted", 0x969086, false, false);
    put("@cb:k:DamageDealt", 0xFF8C42, true, false);
    put("@cb:k:YourMisses", 0x968C7D, true, false);
    put("@cb:k:YourUtility", 0x78C8A0, true, false);
    put("@cb:k:DamageTaken", 0xEB5050, true, false);
    put("@cb:k:AttacksAvoided", 0x82AAD2, true, false);
    put("@cb:k:IndirectDamage", 0xC86EC8, true, false);
    put("@cb:k:Recovery", 0x6EDC6E, true, false);
    put("@cb:k:SelfBuff", 0xF0D264, true, false);
    put("@cb:k:AllySupport", 0x5ADCC8, true, false);
    put("@cb:k:OtherEffects", 0xBEA0FF, true, false);
    put("@cb:k:Unparsed", 0x8C8C8C, true, false);
    put("@ev:time", 0xC4C4C4, false, false);
    put("@ev:tag", 0x9FB4C8, false, false);
    put("@ev:item", 0xE59CF0, false, false);
    put("@ev:xp", 0xF5D37A, false, false);
    put("@ev:favor", 0x8EE07A, false, false);
    put("@ev:recipe", 0x9AD0F5, false, false);
    put("@ev:quest", 0xFF9F5A, false, false);
    put("@ev:story", 0xE6D3A3, false, false);
    put("@ev:other", 0x9FB4C8, false, false);
    put("@ev:text", 0xE8E0D0, false, false);
    put("@ev:field", 0xD4A04C, false, false);
    put("@ev:value", 0xE8E0D0, false, false);
    p
}

/// Fill in any colour `p` doesn't define from the PG defaults, and drop app colours this version
/// no longer uses (for files from older versions). Channel colours are always kept.
pub fn complete(p: &mut Palette) {
    p.retain(|k, _| !(k.starts_with('@') || k.starts_with('(')) || key_info(k).is_some());
    for (k, st) in pg_defaults() {
        p.entry(k).or_insert(st);
    }
}

/// A palette where every colour is `text` (keeping bold / italic).
fn uniform(text: u32) -> Palette {
    let mut p = pg_defaults();
    for st in p.values_mut() {
        *st = ChatStyle::new(text, st.bold, st.italic);
    }
    p
}

/// Greys used by Monochrome and Focused outside the chat text.
fn grey_viewers(p: &mut Palette, names: u32) {
    let mut put = |k: &str, hex: u32, bold: bool, italic: bool| {
        p.insert(k.to_string(), ChatStyle::new(hex, bold, italic));
    };
    put(K_JSON_KEY, 0xADB3BD, false, false);
    put(K_JSON_STRING, 0x9298A2, false, false);
    put(K_JSON_NUMBER, 0xA5ACB7, false, false);
    put(K_JSON_PUNCT, 0x6A707A, false, false);
    put("@cb:time", 0x4E535C, false, false);
    put("@cb:self", names, true, false);
    put("@cb:enemy", 0xADB3BD, true, false);
    put("@cb:ally", 0xADB3BD, true, false);
    put("@cb:other", 0x9AA0AA, true, false);
    put("@cb:ability", 0xA5ACB7, false, false);
    put("@cb:health", 0xC3C8D0, true, false);
    put("@cb:armor", 0x9AA0AA, true, false);
    put("@cb:power", 0x8C929C, true, false);
    put("@cb:crit", 0xD2D6DD, true, false);
    put("@cb:evaded", 0x8C929C, true, true);
    put("@cb:fatal", 0xD2D6DD, true, false);
    put("@cb:muted", 0x6A707A, false, false);
    for (key, hex) in [
        ("DamageDealt", 0xA5ACB7),
        ("YourMisses", 0x6A707A),
        ("YourUtility", 0x8C929C),
        ("DamageTaken", 0xC3C8D0),
        ("AttacksAvoided", 0x767C86),
        ("IndirectDamage", 0x9AA0AA),
        ("Recovery", 0x8C929C),
        ("SelfBuff", 0x767C86),
        ("AllySupport", 0x8C929C),
        ("OtherEffects", 0x767C86),
        ("Unparsed", 0x5E646E),
    ] {
        put(&format!("@cb:k:{key}"), hex, true, false);
    }
    put("@ev:time", 0x4E535C, false, false);
    put("@ev:tag", 0x6A707A, false, false);
    for key in ["@ev:item", "@ev:xp", "@ev:favor", "@ev:recipe", "@ev:quest", "@ev:story", "@ev:other"] {
        put(key, 0x9AA0AA, false, false);
    }
    put("@ev:text", 0xADB3BD, false, false);
    put("@ev:field", 0x767C86, false, false);
    put("@ev:value", 0xADB3BD, false, false);
}

/// Monochrome: black and cool grey. Timestamps darkest, then channel tags, player names a
/// medium grey, chat text slightly darker than names and item links slightly lighter than text.
pub fn monochrome() -> Palette {
    let mut p = uniform(0x9298A2);
    grey_viewers(&mut p, 0xADB3BD);
    let mut put = |k: &str, hex: u32, bold: bool, italic: bool| {
        p.insert(k.to_string(), ChatStyle::new(hex, bold, italic));
    };
    put(K_TIMESTAMP, 0x4E535C, false, false);
    put(K_TAG, 0x6A707A, false, false);
    put(K_DAY, 0x767C86, false, false);
    put(K_PLAYER, 0xADB3BD, true, false);
    put(K_NPC, 0xADB3BD, false, true);
    put(K_FLAIR, 0xC3C8D0, true, false);
    put(K_ITEM, 0xA5ACB7, false, false);
    put(K_RECIPE, 0xA5ACB7, false, false);
    put("@system", 0x767C86, false, false);
    p
}

/// Focused: everything black / cool grey except player names (a soft medium red) and chat
/// text (the same red, less saturated and slightly darker).
pub fn focused() -> Palette {
    let mut p = uniform(0xA98682);
    grey_viewers(&mut p, 0xD7726B);
    let mut put = |k: &str, hex: u32, bold: bool, italic: bool| {
        p.insert(k.to_string(), ChatStyle::new(hex, bold, italic));
    };
    put(K_TIMESTAMP, 0x4E535C, false, false);
    put(K_TAG, 0x646A74, false, false);
    put(K_DAY, 0x6A707A, false, false);
    put(K_PLAYER, 0xD7726B, true, false);
    put(K_NPC, 0x9AA0AA, false, true);
    put(K_FLAIR, 0x9AA0AA, true, false);
    put(K_ITEM, 0xA5ACB7, false, false);
    put(K_RECIPE, 0xA5ACB7, false, false);
    put("@cb:enemy", 0xA98682, true, false);
    put("@cb:k:DamageTaken", 0xA98682, true, false);
    for k in ["#error", "#status", "#important", "#combat", "@json", "@system", "#npc"] {
        put(k, 0x8C929C, false, k == "#status" || k == "#npc" || k == "#combat");
    }
    p
}

/// PG defaults overlaid with the player's own `ColorPref_*` settings.
pub fn game_palette(gs: &GorgonSettings) -> Palette {
    let mut p = pg_defaults();
    for (k, pref) in &gs.colors {
        let base = p.get(k).copied().unwrap_or_else(|| p[K_CUSTOM]);
        let mut s = base;
        if let Some(c) = pref.color {
            s.color = c;
        }
        if let Some((b, i)) = pref.style {
            s.bold = b;
            s.italic = i;
        }
        if pref.color.is_some() || pref.style.is_some() || !p.contains_key(k) {
            p.insert(k.clone(), s);
        }
    }
    p
}

/// Look up a style, falling back to the custom-channel default.
pub fn style_of(p: &Palette, key: &str) -> ChatStyle {
    p.get(key).or_else(|| p.get(K_CUSTOM)).copied().unwrap_or(ChatStyle::new(0xDDDDDD, false, false))
}

/// `c` with the hue of `channel`, keeping its own saturation and lightness ("Colourise lines by
/// channel"). Grey channels leave `c` alone.
pub fn colourise(c: Color32, channel: Color32) -> Color32 {
    use crate::ui::style::{from_hsl, to_hsl};
    let (h, s_ch, _) = to_hsl(channel);
    if s_ch < 0.08 {
        return c;
    }
    let (_, s, l) = to_hsl(c);
    from_hsl(h, s, l, c.a())
}

// ---- Scheme files ----------------------------------------------------------------------------------

/// A named chat colour scheme.
#[derive(Clone, Debug)]
pub struct ChatScheme {
    pub name: String,
    pub description: String,
    pub palette: Palette,
    /// The file it was loaded from (None = not saved yet).
    pub file: Option<PathBuf>,
}

/// Schemes shipped with the app; they can't be edited in the app (duplicate them instead).
pub const BUILTIN_SCHEMES: [&str; 5] = ["Project Gorgon defaults", "Monochrome", "Focused", "Moon", "Gentle"];

/// Name of the template file (files starting with `_` are not listed in the app).
pub const TEMPLATE_FILE: &str = "_TEMPLATE.json";

pub fn builtin_schemes() -> Vec<ChatScheme> {
    let make = |name: &str, description: &str, palette: Palette| ChatScheme {
        name: name.into(),
        description: description.into(),
        palette,
        file: None,
    };
    let file = |json| parse_scheme(json).expect("built-in chat colour scheme");
    vec![
        make(BUILTIN_SCHEMES[0], "The game's out-of-the-box colours", pg_defaults()),
        make(
            BUILTIN_SCHEMES[1],
            "Black and cool grey only: quiet timestamps and tags, brighter names and links",
            monochrome(),
        ),
        make(BUILTIN_SCHEMES[2], "Grey everywhere except player names and what they say, in a soft red", focused()),
        file(include_str!("../assets/chat-themes/Moon.json")),
        file(include_str!("../assets/chat-themes/Gentle.json")),
    ]
}

pub fn is_builtin_scheme(name: &str) -> bool {
    BUILTIN_SCHEMES.iter().any(|b| norm(b) == norm(name))
}

pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn style_json(st: &ChatStyle) -> String {
    let [r, g, b, _] = st.color;
    format!("{{ \"colour\": \"#{r:02X}{g:02X}{b:02X}\", \"bold\": {}, \"italic\": {} }}", st.bold, st.italic)
}

/// The keys of `p` in editor order: known keys first, then joined rooms alphabetically.
fn ordered_keys(p: &Palette) -> Vec<String> {
    let mut keys: Vec<String> = KEYS.iter().filter(|i| p.contains_key(i.key)).map(|i| i.key.to_string()).collect();
    keys.extend(p.keys().filter(|k| key_info(k).is_none()).cloned());
    keys
}

/// A scheme as JSON.
pub fn scheme_json(s: &ChatScheme) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!("  \"name\": {},\n", json_str(&s.name)));
    out.push_str(&format!("  \"description\": {},\n", json_str(&s.description)));
    out.push_str("  \"colours\": {\n");
    let keys = ordered_keys(&s.palette);
    for (i, k) in keys.iter().enumerate() {
        let comma = if i + 1 < keys.len() { "," } else { "" };
        out.push_str(&format!("    {}: {}{comma}\n", json_str(k), style_json(&s.palette[k])));
    }
    out.push_str("  }\n}\n");
    out
}

/// The template file: PG defaults plus a description of every key.
pub fn template_json() -> String {
    let p = pg_defaults();
    let mut out = String::from("{\n");
    out.push_str(
        "  \"_readme\": \"Template for a Gorgon Chat chat colour scheme. Copy this file in the chat-themes folder, give the copy a new file name and \\\"name\\\", then change the colours (#RRGGBB). Channel keys are the ones GorgonSettings.txt uses (#global, #guild…); joined rooms use their lower-case name (e.g. \\\"trade\\\"). Add \\\"(channeltag)\\\" to give every [Channel] tag one colour. Colours you leave out use the Project Gorgon defaults. Files whose names start with _ are not listed in the app, and the _help section is ignored.\",\n",
    );
    out.push_str("  \"name\": \"My colours\",\n");
    out.push_str("  \"description\": \"What the scheme looks like\",\n");
    out.push_str("  \"colours\": {\n");
    let mut keys = ordered_keys(&p);
    keys.insert(keys.iter().position(|k| k == K_TIMESTAMP).unwrap_or(0), K_TAG.to_string());
    for (i, k) in keys.iter().enumerate() {
        let comma = if i + 1 < keys.len() { "," } else { "" };
        let st = p.get(k).copied().unwrap_or(p[K_TIMESTAMP]);
        out.push_str(&format!("    {}: {}{comma}\n", json_str(k), style_json(&st)));
    }
    out.push_str("  },\n  \"_help\": {\n");
    for (i, info) in KEYS.iter().enumerate() {
        let comma = if i + 1 < KEYS.len() { "," } else { "" };
        let extra = if info.key == K_TAG { " (optional; without it tags use their channel's colour)" } else { "" };
        out.push_str(&format!(
            "    {}: {}{comma}\n",
            json_str(info.key),
            json_str(&format!("{} / {}{extra}", info.section.label(), info.label))
        ));
    }
    out.push_str("  }\n}\n");
    out
}

/// Read a scheme file. Colours it doesn't define come from the PG defaults.
pub fn parse_scheme(json: &str) -> Result<ChatScheme, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let name = v.get("name").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let name = name.ok_or("the scheme has no \"name\"")?.to_string();
    let description = v.get("description").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let colours = v.get("colours").or_else(|| v.get("colors")).and_then(|x| x.as_object());
    let colours = colours.ok_or("the scheme has no \"colours\"")?;
    let mut palette = Palette::new();
    for (k, val) in colours {
        let (hex, bold, italic) = match val {
            serde_json::Value::String(s) => (s.as_str(), false, false),
            serde_json::Value::Object(o) => (
                o.get("colour").or_else(|| o.get("color")).and_then(|x| x.as_str()).unwrap_or(""),
                o.get("bold").and_then(|x| x.as_bool()).unwrap_or(false),
                o.get("italic").and_then(|x| x.as_bool()).unwrap_or(false),
            ),
            _ => return Err(format!("\"{k}\" should be a colour like \"#B1B1F5\"")),
        };
        let c = crate::ui::style::parse_hex(hex).ok_or_else(|| format!("\"{k}\": \"{hex}\" is not a #RRGGBB colour"))?;
        palette.insert(k.clone(), ChatStyle { color: [c.r(), c.g(), c.b(), 255], bold, italic });
    }
    complete(&mut palette);
    Ok(ChatScheme { name, description, palette, file: None })
}

/// The `chat-themes` folder beside the program.
pub fn schemes_dir() -> PathBuf {
    crate::util::platform::beside_exe("chat-themes")
}

/// Write the built-in schemes (first run) and the template into `dir`.
pub fn seed_dir(dir: &Path) -> Result<(), String> {
    let fresh = !dir.exists();
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    if fresh {
        for s in builtin_schemes() {
            let p = dir.join(crate::ui::style::file_name_for(&s.name));
            std::fs::write(&p, scheme_json(&s)).map_err(|e| format!("Couldn't write {}: {e}", p.display()))?;
        }
    }
    let tp = dir.join(TEMPLATE_FILE);
    if !tp.exists() {
        std::fs::write(&tp, template_json()).map_err(|e| format!("Couldn't write {}: {e}", tp.display()))?;
    }
    Ok(())
}

/// Read every scheme in `dir` (skipping `_` files): built-in schemes first, then the rest by name.
/// Built-in schemes missing from the folder are still offered.
pub fn read_dir(dir: &Path) -> (Vec<ChatScheme>, Vec<String>) {
    let mut out: Vec<ChatScheme> = Vec::new();
    let mut problems = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false)
                    && !p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with('_')).unwrap_or(true)
            })
            .collect();
        paths.sort();
        for p in paths {
            let fname = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| parse_scheme(&s)) {
                Ok(mut s) => {
                    if out.iter().any(|x| norm(&x.name) == norm(&s.name)) {
                        problems.push(format!("{fname}: another scheme is already called \"{}\"", s.name));
                        continue;
                    }
                    s.file = Some(p);
                    out.push(s);
                }
                Err(e) => problems.push(format!("{fname}: {e}")),
            }
        }
    }
    for b in builtin_schemes() {
        if !out.iter().any(|x| norm(&x.name) == norm(&b.name)) {
            out.push(b);
        }
    }
    let rank = |s: &ChatScheme| BUILTIN_SCHEMES.iter().position(|b| norm(b) == norm(&s.name)).unwrap_or(usize::MAX);
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    (out, problems)
}

/// Write `s` to its file (a new file in `dir` named after the scheme if it has none yet).
pub fn save_scheme(dir: &Path, s: &mut ChatScheme) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let p = s.file.clone().unwrap_or_else(|| dir.join(crate::ui::style::file_name_for(&s.name)));
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, scheme_json(s)).map_err(|e| format!("Couldn't save {}: {e}", p.display()))?;
    std::fs::rename(&tmp, &p).map_err(|e| format!("Couldn't save {}: {e}", p.display()))?;
    s.file = Some(p);
    Ok(())
}

/// The eight default player-highlight colours.
pub fn default_highlights() -> Vec<[u8; 4]> {
    [0xFFD166, 0x06D6A0, 0x4CC9F0, 0xF72585, 0xFF8C42, 0xB5E48C, 0xC77DFF, 0xFF5D5D]
        .iter()
        .map(|&h: &u32| [(h >> 16) as u8, (h >> 8) as u8, h as u8, 255])
        .collect()
}

/// A random bright highlight colour.
pub fn random_highlight() -> [u8; 4] {
    use rand::Rng;
    let mut r = rand::rng();
    let h: f32 = r.random_range(0.0..1.0);
    let c = egui::ecolor::Hsva::new(h, 0.65, 1.0, 1.0);
    let c: Color32 = c.into();
    [c.r(), c.g(), c.b(), 255]
}

/// Black or white, whichever contrasts better with `bg`.
pub fn contrast_text(bg: Color32) -> Color32 {
    let lin = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let l = 0.2126 * lin(bg.r()) + 0.7152 * lin(bg.g()) + 0.0722 * lin(bg.b());
    if l > 0.32 { Color32::from_rgb(12, 12, 12) } else { Color32::WHITE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_default_and_schemes_round_trip() {
        let d = pg_defaults();
        for info in KEYS {
            assert!(info.key == K_TAG || d.contains_key(info.key), "no default for {}", info.key);
        }
        assert_eq!(builtin_schemes().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), BUILTIN_SCHEMES);
        for s in builtin_schemes() {
            let back = parse_scheme(&scheme_json(&s)).unwrap();
            assert_eq!(back.name, s.name);
            assert_eq!(back.palette, s.palette, "{}", s.name);
        }
        let t = parse_scheme(&template_json()).unwrap();
        assert!(t.palette.contains_key(K_TAG));
        // Older files are completed with defaults; unknown channels are kept.
        let s = parse_scheme(r##"{"name":"Old","colours":{"#global":"#010203","vampire":{"colour":"#ABCDEF","bold":true}}}"##)
            .unwrap();
        assert_eq!(s.palette["#global"].color, [1, 2, 3, 255]);
        assert!(s.palette["vampire"].bold);
        assert_eq!(s.palette["@cb:enemy"], d["@cb:enemy"]);
        // Colours later versions dropped are removed (the bubble's text is now a UI theme colour).
        let s = parse_scheme(r##"{"name":"Old","colours":{"@ev:book":"#010203","@json:AddItem":"#010203","trade":"#010203"}}"##)
            .unwrap();
        assert!(!s.palette.contains_key("@ev:book") && !s.palette.contains_key("@json:AddItem"));
        assert_eq!(s.palette["trade"].color, [1, 2, 3, 255]);
    }

    #[test]
    fn events_share_colours_by_kind() {
        assert_eq!(event_key("EarnedXP"), "@ev:xp");
        assert_eq!(event_key("SomeGuildXP"), "@ev:xp");
        assert_eq!(event_key("AddItem"), "@ev:item");
    }

    #[test]
    fn colourise_keeps_saturation_and_lightness() {
        use crate::ui::style::to_hsl;
        let name = Color32::from_rgb(0xC2, 0xB6, 0x00);
        let blue = Color32::from_rgb(0x72, 0xBC, 0xF5);
        let c = colourise(name, blue);
        let (h0, s0, l0) = to_hsl(name);
        let (h1, s1, l1) = to_hsl(c);
        let (hb, _, _) = to_hsl(blue);
        assert!((h1 - hb).abs() < 0.01 && (h1 - h0).abs() > 0.1);
        assert!((s1 - s0).abs() < 0.02 && (l1 - l0).abs() < 0.02);
        // Grey channels change nothing.
        assert_eq!(colourise(name, Color32::from_rgb(150, 150, 150)), name);
    }
}
