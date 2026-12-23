//! Reader for the game's `GorgonSettings.txt`.
//!
//! Each line is `type<TAB>key<TAB>n<TAB>value`. Lines are in no particular order.
//! * `ColorPref_<key>` → `RRGGBBAA,Style` (empty colour = game default; Style `Default`,
//!   `Bold`, `Italic`, `BoldItalic`, `Normal`). Keys starting with `>` or `(map dot` are
//!   not chat related.
//! * `UICHAT_TABS` → `\n`-separated (literally backslash-n) tab definitions:
//!   `Name>flags>?>defaultChannel>channel>channel…`.
//!   Flag bits: 1 = show channel names, 2 = show timestamps, 4 = all channels,
//!   8 = hide unread notification. Errors/info are shown when `#error`, `#status` and
//!   `#important` are in the channel list. `UICHAT_TABS_DEMO` is ignored.
//! * `UI_UseUniversalChatTab` → 1 adds the game's universal "Chat" tab.
//! * `ChatFontSize` → chat font size.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorPref {
    /// RGBA, if the player set a colour.
    pub color: Option<[u8; 4]>,
    /// (bold, italic) if the player set a style other than "Default".
    pub style: Option<(bool, bool)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameTab {
    pub name: String,
    pub flags: u32,
    pub unknown: String,
    pub default_channel: String,
    pub channels: Vec<String>,
}

pub mod tab_flags {
    pub const CHANNEL_NAMES: u32 = 1;
    pub const TIMESTAMPS: u32 = 2;
    pub const ALL_CHANNELS: u32 = 4;
    pub const HIDE_UNREAD: u32 = 8;
}

#[derive(Clone, Debug, Default)]
pub struct GorgonSettings {
    pub path: PathBuf,
    pub colors: HashMap<String, ColorPref>,
    pub tabs: Vec<GameTab>,
    pub universal_tab: bool,
    pub chat_font_size: Option<f32>,
}

fn parse_hex_rgba(s: &str) -> Option<[u8; 4]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 8 && s.len() != 6 {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?, if s.len() == 8 { p(6)? } else { 255 }])
}

pub fn parse_style(s: &str) -> Option<(bool, bool)> {
    let l = s.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
    match l.as_str() {
        "" | "default" => None,
        "bold" => Some((true, false)),
        "italic" => Some((false, true)),
        "bolditalic" | "italicbold" => Some((true, true)),
        "normal" | "regular" | "plain" => Some((false, false)),
        _ => None,
    }
}

/// Is this ColorPref key a chat colour (as opposed to map dots, nameplates …)?
pub fn is_chat_color_key(key: &str) -> bool {
    !(key.starts_with('>') || key.starts_with("(map dot") || key == "demo")
}

pub fn parse(text: &str, path: &Path) -> GorgonSettings {
    let mut gs = GorgonSettings { path: path.to_path_buf(), ..Default::default() };
    for line in text.lines() {
        let mut parts = line.splitn(4, '\t');
        let (Some(_ty), Some(key), Some(_n), Some(value)) = (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if let Some(ck) = key.strip_prefix("ColorPref_") {
            if !is_chat_color_key(ck) {
                continue;
            }
            let (c, st) = value.split_once(',').unwrap_or((value, ""));
            let pref = ColorPref { color: parse_hex_rgba(c), style: parse_style(st) };
            gs.colors.insert(ck.to_ascii_lowercase(), pref);
        } else if key == "UICHAT_TABS" {
            gs.tabs = parse_tabs(value);
        } else if key == "UI_UseUniversalChatTab" {
            gs.universal_tab = value.trim() == "1";
        } else if key == "ChatFontSize" {
            gs.chat_font_size = value.trim().parse::<f32>().ok();
        }
    }
    gs
}

pub fn parse_tabs(value: &str) -> Vec<GameTab> {
    let normalised = value.replace("\\n", "\n");
    let mut tabs = Vec::new();
    for seg in normalised.split('\n') {
        let seg = seg.trim_end_matches('\r');
        if seg.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = seg.split('>').collect();
        if fields.is_empty() || fields[0].trim().is_empty() {
            continue;
        }
        let name = fields[0].to_string();
        let flags = fields.get(1).and_then(|f| f.trim().parse::<u32>().ok()).unwrap_or(0);
        let unknown = fields.get(2).map(|s| s.to_string()).unwrap_or_default();
        let default_channel = fields.get(3).map(|s| s.to_string()).unwrap_or_default();
        let mut channels: Vec<String> = Vec::new();
        for c in fields.iter().skip(4) {
            let c = c.trim();
            if !c.is_empty() && !channels.iter().any(|x| x.eq_ignore_ascii_case(c)) {
                channels.push(c.to_string());
            }
        }
        if channels.is_empty() && !default_channel.trim().is_empty() {
            channels.push(default_channel.trim().to_string());
        }
        tabs.push(GameTab { name, flags, unknown, default_channel, channels });
    }
    tabs
}

pub fn load(path: &Path) -> Result<GorgonSettings, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(parse(&text, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample() {
        let t = "s\tColorPref_#error\t0\tFF3333FF,Default\ns\tColorPref_#important\t0\t,Default\ns\tColorPref_vampire\t0\t900000FF,Bold\ns\tColorPref_>interactible\t0\tCBFDFFFF,Default\ns\tColorPref_(map dot - ally IC)\t0\t,Default\ns\tUICHAT_TABS_DEMO\t4\t\\nDemo>0>0>Demo>Demo\ns\tUICHAT_TABS\t9\t\\nGlobal>2>0>#global>#global>#privatemessage\\nTell>1>0>#privatemessage>#privatemessage\\nAll>5>0>#global\\nNearby + Info>0>0>#nearby>#global>#group>#nearby>Help>#privatemessage>#important>#error>#status\ni\tUI_UseUniversalChatTab\t0\t1\ni\tChatFontSize\t0\t15\n";
        let gs = parse(t, Path::new("x"));
        assert_eq!(gs.colors["#error"].color, Some([0xFF, 0x33, 0x33, 0xFF]));
        assert_eq!(gs.colors["#error"].style, None);
        assert_eq!(gs.colors["#important"].color, None);
        assert_eq!(gs.colors["vampire"].style, Some((true, false)));
        assert!(!gs.colors.contains_key(">interactible"));
        assert!(!gs.colors.contains_key("(map dot - ally ic)"));
        assert_eq!(gs.tabs.len(), 4);
        assert_eq!(gs.tabs[0].name, "Global");
        assert_eq!(gs.tabs[0].channels, vec!["#global", "#privatemessage"]);
        assert_eq!(gs.tabs[2].channels, vec!["#global"]);
        assert_eq!(gs.tabs[3].channels.len(), 8);
        assert!(gs.universal_tab);
        assert_eq!(gs.chat_font_size, Some(15.0));
    }
}
