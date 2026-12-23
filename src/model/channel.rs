//! Channel identities.
//!
//! Every log line tag (`[Global]`, `[Party]`, `[NPC Chatter]` …) maps to a *channel key*.
//! Built-in game channels use the same `#key` that `GorgonSettings.txt` uses for colour
//! preferences and chat tab definitions (`#global`, `#group`, `#npc` …). Custom chat rooms
//! (Trade, Help, vampire …) use their lower-cased name, which also matches the game's
//! `ColorPref_trade` style keys. Two app-only keys exist: `@json` for `[JSON:*]` event lines
//! and `@system` for the `****` login / logout / area lines.

use serde::{Deserialize, Serialize};

pub const KEY_GLOBAL: &str = "#global";
pub const KEY_NEARBY: &str = "#nearby";
pub const KEY_GROUP: &str = "#group";
pub const KEY_GUILD: &str = "#guild";
pub const KEY_TELL: &str = "#privatemessage";
pub const KEY_EMOTES: &str = "#emotes";
pub const KEY_ACTION_EMOTES: &str = "#actionemotes";
pub const KEY_NPC: &str = "#npc";
pub const KEY_COMBAT: &str = "#combat";
pub const KEY_STATUS: &str = "#status";
pub const KEY_ERROR: &str = "#error";
pub const KEY_IMPORTANT: &str = "#important";
pub const KEY_MODERATOR: &str = "#moderator";
pub const KEY_JSON: &str = "@json";
pub const KEY_SYSTEM: &str = "@system";

/// What sort of content a channel carries. Drives parsing and rendering.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum ChannelClass {
    /// Player chat: `Name: message` (Global, Nearby, Party, Guild, Trade, Help, custom rooms).
    Chat,
    /// Private messages: `A->B: message`.
    Tell,
    /// `[Emotes] Name waves at X.`
    Emote,
    /// `[Action Emotes] Name compassionately buries …`
    ActionEmote,
    /// `[NPC Chatter] Npc Name: message`
    Npc,
    Combat,
    Status,
    Error,
    /// `[Info]` lines, which the game files under `#important` ("Alerts").
    Important,
    Json,
    System,
}

impl ChannelClass {
    /// Classes whose sender is a player character.
    pub fn has_player_sender(self) -> bool {
        matches!(self, ChannelClass::Chat | ChannelClass::Tell | ChannelClass::Emote | ChannelClass::ActionEmote)
    }
}

/// Map a log line tag (text between `[` and `]`) to (channel key, class).
pub fn tag_to_key(tag: &str) -> (String, ChannelClass) {
    use ChannelClass::*;
    let (k, c) = match tag {
        "Global" => (KEY_GLOBAL, Chat),
        "Nearby" => (KEY_NEARBY, Chat),
        "Party" => (KEY_GROUP, Chat),
        "Guild" => (KEY_GUILD, Chat),
        "Tell" => (KEY_TELL, Tell),
        "Emotes" => (KEY_EMOTES, Emote),
        "Action Emotes" => (KEY_ACTION_EMOTES, ActionEmote),
        "NPC Chatter" => (KEY_NPC, Npc),
        "Combat" => (KEY_COMBAT, Combat),
        "Status" => (KEY_STATUS, Status),
        "Error" => (KEY_ERROR, Error),
        "Info" | "Alert" | "Important" => (KEY_IMPORTANT, Important),
        "Moderator" => (KEY_MODERATOR, Chat),
        _ if tag.starts_with("JSON:") => (KEY_JSON, Json),
        _ => return (tag.to_ascii_lowercase(), Chat),
    };
    (k.to_string(), c)
}

/// Normalise a channel key as written in `GorgonSettings.txt` UICHAT_TABS (e.g. `Trade`,
/// `#global`) to the internal key.
pub fn normalise_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

/// Human readable channel name, as shown in the game's chat tab editor.
pub fn default_display_name(key: &str) -> String {
    match key {
        KEY_GLOBAL => "Global".into(),
        KEY_NEARBY => "Nearby".into(),
        KEY_GROUP => "Party".into(),
        KEY_GUILD => "Guild".into(),
        KEY_TELL => "Tell".into(),
        KEY_EMOTES => "Emotes".into(),
        KEY_ACTION_EMOTES => "Action Emotes".into(),
        KEY_NPC => "NPC Chatter".into(),
        KEY_COMBAT => "Combat".into(),
        KEY_STATUS => "Status".into(),
        KEY_ERROR => "Error".into(),
        KEY_IMPORTANT => "Info".into(),
        KEY_MODERATOR => "Moderator".into(),
        KEY_JSON => "Events (JSON)".into(),
        KEY_SYSTEM => "Login & Area changes".into(),
        "trade" => "Trade".into(),
        "help" => "Help".into(),
        other => other.to_string(),
    }
}

/// Short tag shown in chat lines (`[Global]`).
pub fn default_tag(key: &str) -> String {
    match key {
        KEY_IMPORTANT => "Info".into(),
        KEY_JSON => "JSON".into(),
        KEY_SYSTEM => "".into(),
        other => default_display_name(other),
    }
}

/// The channels that the game's chat tab editor always lists (before custom rooms).
pub const EDITOR_CHANNELS: &[&str] = &[
    KEY_ACTION_EMOTES,
    KEY_COMBAT,
    KEY_EMOTES,
    KEY_GLOBAL,
    KEY_GROUP,
    KEY_GUILD,
    KEY_MODERATOR,
    KEY_NEARBY,
    KEY_NPC,
    KEY_TELL,
];

/// Keys toggled together by "Show Errors and Informational Messages".
pub const INFO_KEYS: &[&str] = &[KEY_ERROR, KEY_STATUS, KEY_IMPORTANT];

/// Registry of every channel seen in the logs or referenced by tabs.
#[derive(Default, Clone)]
pub struct ChannelRegistry {
    pub keys: Vec<String>,
    pub classes: Vec<ChannelClass>,
    /// Tag text as seen in the log (first occurrence), used for display.
    pub tags: Vec<String>,
    map: std::collections::HashMap<String, u16>,
}

impl ChannelRegistry {
    pub fn get_or_insert(&mut self, key: &str, class: ChannelClass, tag: &str) -> u16 {
        if let Some(&id) = self.map.get(key) {
            return id;
        }
        let id = self.keys.len() as u16;
        self.keys.push(key.to_string());
        self.classes.push(class);
        let tag = if tag.is_empty() || class == ChannelClass::Json { default_tag(key) } else { tag.to_string() };
        self.tags.push(tag);
        self.map.insert(key.to_string(), id);
        id
    }

    pub fn id_of(&self, key: &str) -> Option<u16> {
        self.map.get(key).copied()
    }

    pub fn key(&self, id: u16) -> &str {
        &self.keys[id as usize]
    }

    pub fn class(&self, id: u16) -> ChannelClass {
        self.classes[id as usize]
    }

    pub fn tag(&self, id: u16) -> &str {
        &self.tags[id as usize]
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Display name for a key, preferring the tag seen in logs for custom rooms.
    pub fn display_name(&self, key: &str) -> String {
        if let Some(id) = self.id_of(key) {
            let class = self.class(id);
            if class == ChannelClass::Chat && !key.starts_with('#') {
                return self.tag(id).to_string();
            }
        }
        default_display_name(key)
    }
}
