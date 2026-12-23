//! UI themes. Each theme is a JSON file in the `ui-themes` folder beside the program; the
//! built-in themes are written there on first run. Colours are looked up through [`t()`], the
//! active theme, so the whole interface (and, for light themes, the chat text) re-colours when the
//! theme changes.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, Margin, RichText, Shadow, Stroke, Visuals};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};

/// One themeable colour: its JSON key, group, label and what it colours.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}

macro_rules! theme_fields {
    ($( $group:literal { $( $field:ident : $label:literal, $help:literal; )* } )*) => {
        /// Every colour the interface uses.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Theme {
            pub dark: bool,
            $($( pub $field: Color32, )*)*
        }

        /// The themeable colours, in the order they are listed in files and in the designer.
        pub const FIELDS: &[Field] = &[
            $($( Field { key: stringify!($field), group: $group, label: $label, help: $help }, )*)*
        ];

        impl Theme {
            /// A theme with every colour set to `c`.
            pub const fn filled(dark: bool, c: Color32) -> Self {
                Self { dark, $($( $field: c, )*)* }
            }
            pub fn get(&self, key: &str) -> Option<Color32> {
                match key {
                    $($( stringify!($field) => Some(self.$field), )*)*
                    _ => None,
                }
            }
            pub fn get_mut(&mut self, key: &str) -> Option<&mut Color32> {
                match key {
                    $($( stringify!($field) => Some(&mut self.$field), )*)*
                    _ => None,
                }
            }
        }
    };
}

theme_fields! {
    "Backgrounds" {
        bg_deep: "Deep background", "Header, status bar, text boxes and the settings menu";
        bg_chat: "Chat background", "The chat log and the other lists";
        bg_panel: "Panels", "Pages, side panels and dialogs";
        bg_bar: "Bars", "The strips above the chat: chat tabs, area and filter chips";
        bg_raised: "Raised", "Toolbars, cards and buttons";
        bg_hover: "Hovered", "Buttons and tabs under the mouse";
        border: "Borders", "Thin outlines and separators";
        border_strong: "Strong borders", "Dialog outlines, slider rails and login / area dividers";
    }
    "Text" {
        heading: "Titles", "Headings, the area name above the chat and names in right-click menus";
        text: "Text", "Normal text";
        text_dim: "Secondary text", "Descriptions, counts and inactive labels";
        text_faint: "Faint text", "Hints in empty boxes and other quiet text";
        link: "Links", "Hyperlinks";
        danger: "Danger", "Errors and destructive actions such as Delete";
        unread: "Unread", "Unread counts and the Live indicator";
        player: "Player names", "Names in the Tells list and the player picker";
    }
    "Accents" {
        accent: "Accent", "Icons, date headings, the scroll thumb while dragged";
        accent_dim: "Muted accent", "Hover outlines, rules under headings and the drop rate columns";
        accent_bright: "Bright accent", "Hovered text, the logo and jump flashes";
        attention: "Attention", "Pop-up notifications, bookmarks, the Latest messages button and the drop rate timeline's points";
        focus: "Focus", "The outline of the text box you are typing in, selected buttons, and the drop rate per minute, chosen farming session and timeline notes";
        check: "Checkmarks", "Checkbox ticks and radio button dots";
        menu_icon: "Menu icons", "Icons in right-click menus";
    }
    "Selection" {
        selection: "Selected items", "Selected list items, buttons and text (may be translucent)";
        row_select: "Selected lines", "Chat lines you have selected (may be translucent)";
        row_hover: "Hovered lines", "The chat line under the mouse (may be translucent)";
        find_bg: "Search matches", "Behind text that matches a search (may be translucent)";
        accent_fill: "Pressed", "Buttons while they are pressed";
        accent_fill_dim: "Open menus", "Open drop-down boxes and the logo plate";
        on_accent_fill: "Text when pressed", "Text on pressed buttons";
    }
    "Buttons" {
        button: "Main buttons", "Save, Apply and other main buttons";
        button_text: "Main button text", "Text on main buttons";
    }
    "Page tabs" {
        page_tab_text: "Page tabs", "Text of the inactive page tabs (Chat, Tells, Combat…)";
        page_tab_active: "Active page tab", "Text and underline of the open page";
        page_tab_active_bg: "Active page tab background", "Behind the open page's tab";
    }
    "Chat tabs" {
        tab_top: "Tab top", "Top of an inactive chat tab (a gradient)";
        tab_bottom: "Tab bottom", "Bottom of an inactive chat tab";
        tab_active_top: "Active tab top", "Top of the active chat tab";
        tab_active_bottom: "Active tab bottom", "Bottom of the active chat tab";
        tab_border: "Tab outline", "Outline of inactive chat tabs";
        tab_active_border: "Active tab outline", "Outline of the active chat tab";
        tab_text: "Tab text", "Names of inactive chat tabs";
        tab_text_active: "Active tab text", "Name of the active chat tab";
        tab_rule: "Line under tabs", "The line below the chat tabs";
    }
    "Lists & bubbles" {
        parchment: "Parchment", "The channel list in the tab editor";
        parchment_text: "Parchment text", "Text on parchment";
        bubble: "Text bubble", "Books, tips and pigeons in the event viewer";
        bubble_text: "Text bubble text", "Text in the bubble";
        chip_neutral: "Chips", "Filter and highlight chips above the chat";
        chip_hidden: "Hidden chips", "Chips for hidden players";
    }
    "Scrollbars" {
        scroll_track: "Scroll track", "Behind the chat's scroll bar";
        scroll_thumb: "Scroll thumb", "The chat's scroll bar handle";
    }
}

/// A theme with its name, as listed in Settings → Appearance.
#[derive(Clone, Debug)]
pub struct ThemeEntry {
    pub name: String,
    pub description: String,
    pub theme: Theme,
    /// The file it was loaded from (None = built in).
    pub file: Option<PathBuf>,
}

/// The themes shipped with the app, written to `ui-themes` on first run.
pub const BUILTIN: &[(&str, &str)] = &[
    ("Gorgonesque", include_str!("../../assets/ui-themes/Gorgonesque.json")),
    ("Kur Nightfall", include_str!("../../assets/ui-themes/Kur Nightfall.json")),
    ("Lacrimosa", include_str!("../../assets/ui-themes/Lacrimosa.json")),
    ("Ilmari Oasis", include_str!("../../assets/ui-themes/Ilmari Oasis.json")),
    ("Zazzamath", include_str!("../../assets/ui-themes/Zazzamath.json")),
    ("Azurite", include_str!("../../assets/ui-themes/Azurite.json")),
    ("Mono", include_str!("../../assets/ui-themes/Mono.json")),
];

/// Name of the template file (files starting with `_` are not listed in the app).
pub const TEMPLATE_FILE: &str = "_TEMPLATE.json";

static BUILTIN_ENTRIES: LazyLock<Vec<ThemeEntry>> = LazyLock::new(|| {
    BUILTIN
        .iter()
        .map(|(n, json)| parse_theme_with(json, None).unwrap_or_else(|e| panic!("built-in theme {n}: {e}")))
        .collect()
});
static REGISTRY: LazyLock<RwLock<Vec<ThemeEntry>>> = LazyLock::new(|| RwLock::new(BUILTIN_ENTRIES.clone()));
static CURRENT: LazyLock<RwLock<Theme>> = LazyLock::new(|| RwLock::new(BUILTIN_ENTRIES[0].theme));

/// The active theme.
#[inline]
pub fn t() -> Theme {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

/// Make `theme` the active theme without restyling egui (see [`apply`]).
pub fn set_current(theme: Theme) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = theme;
}

/// The built-in themes.
pub fn builtin() -> &'static [ThemeEntry] {
    &BUILTIN_ENTRIES
}

/// Every loaded theme.
pub fn themes() -> Vec<ThemeEntry> {
    REGISTRY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Find a loaded theme by name (ignoring case, spaces and punctuation, so `KurNightfall` from
/// older settings files still matches); falls back to the first theme.
pub fn find_theme(name: &str) -> ThemeEntry {
    let reg = REGISTRY.read().unwrap_or_else(|e| e.into_inner());
    let n = norm(name);
    reg.iter()
        .find(|e| norm(&e.name) == n)
        .or_else(|| reg.iter().find(|e| !n.is_empty() && norm(&e.name).starts_with(&n)))
        .or_else(|| reg.first())
        .cloned()
        .unwrap_or_else(|| BUILTIN_ENTRIES[0].clone())
}

/// `#RRGGBB`, or `#RRGGBBAA` when translucent.
pub fn hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") }
}

/// Parse `#RGB`, `#RRGGBB` or `#RRGGBBAA`.
pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        3 => {
            let d = |i: usize| u8::from_str_radix(h.get(i..i + 1)?, 16).ok().map(|v| v * 17);
            Some(Color32::from_rgb(d(0)?, d(1)?, d(2)?))
        }
        6 => Some(Color32::from_rgb(p(0)?, p(2)?, p(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(p(0)?, p(2)?, p(4)?, p(6)?)),
        _ => None,
    }
}

/// Read a theme file. Colours it doesn't set come from the built-in theme of the same
/// brightness (Gorgonesque or Ilmari Oasis).
pub fn parse_theme(json: &str) -> Result<ThemeEntry, String> {
    let base = |dark: bool| {
        let i = if dark { 0 } else { 3 };
        BUILTIN_ENTRIES.get(i).map(|e| e.theme).unwrap_or(Theme::filled(dark, Color32::from_rgb(255, 0, 255)))
    };
    parse_theme_with(json, Some(&base))
}

fn parse_theme_with(json: &str, base: Option<&dyn Fn(bool) -> Theme>) -> Result<ThemeEntry, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let name = v.get("name").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let name = name.ok_or("the theme has no \"name\"")?.to_string();
    let description = v.get("description").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let dark = v.get("dark").and_then(|x| x.as_bool()).unwrap_or(true);
    let colours = v.get("colours").or_else(|| v.get("colors")).and_then(|x| x.as_object());
    let colours = colours.ok_or("the theme has no \"colours\"")?;
    let mut theme = match base {
        Some(b) => b(dark),
        None => Theme::filled(dark, Color32::from_rgb(255, 0, 255)),
    };
    theme.dark = dark;
    for f in FIELDS {
        match colours.get(f.key) {
            Some(serde_json::Value::String(s)) => {
                let c = parse_hex(s).ok_or_else(|| format!("\"{}\": \"{s}\" is not a #RRGGBB colour", f.key))?;
                *theme.get_mut(f.key).unwrap() = c;
            }
            Some(_) => return Err(format!("\"{}\" should be a colour like \"#1C1816\"", f.key)),
            None if base.is_none() => return Err(format!("missing colour \"{}\"", f.key)),
            None => {}
        }
    }
    Ok(ThemeEntry { name, description, theme, file: None })
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// A theme as JSON, colours grouped in the designer's order.
pub fn theme_json(name: &str, description: &str, theme: &Theme) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!("  \"name\": {},\n", json_str(name)));
    out.push_str(&format!("  \"description\": {},\n", json_str(description)));
    out.push_str(&format!("  \"dark\": {},\n", theme.dark));
    out.push_str("  \"colours\": {\n");
    for (i, f) in FIELDS.iter().enumerate() {
        let comma = if i + 1 < FIELDS.len() { "," } else { "" };
        out.push_str(&format!("    \"{}\": \"{}\"{comma}\n", f.key, hex(theme.get(f.key).unwrap())));
    }
    out.push_str("  }\n}\n");
    out
}

/// The template file: Gorgonesque's colours plus a description of every key.
pub fn template_json() -> String {
    let th = &BUILTIN_ENTRIES[0].theme;
    let mut out = String::from("{\n");
    out.push_str(
        "  \"_readme\": \"Template for a Gorgon Chat UI theme. Copy this file in the ui-themes folder, give the copy a new file name and \\\"name\\\", then change the colours. Colours are #RRGGBB, or #RRGGBBAA for translucent ones. Any colour you leave out comes from Gorgonesque (dark themes) or Ilmari Oasis (light themes). Files whose names start with _ are not listed in the app, and the _help section is ignored. The Gorgon Theme Designer edits these files with a live preview.\",\n",
    );
    out.push_str("  \"name\": \"My theme\",\n");
    out.push_str("  \"description\": \"What the theme looks like, shown under the theme cards\",\n");
    out.push_str("  \"dark\": true,\n  \"colours\": {\n");
    for (i, f) in FIELDS.iter().enumerate() {
        let comma = if i + 1 < FIELDS.len() { "," } else { "" };
        out.push_str(&format!("    \"{}\": \"{}\"{comma}\n", f.key, hex(th.get(f.key).unwrap())));
    }
    out.push_str("  },\n  \"_help\": {\n");
    for (i, f) in FIELDS.iter().enumerate() {
        let comma = if i + 1 < FIELDS.len() { "," } else { "" };
        out.push_str(&format!(
            "    \"{}\": {}{comma}\n",
            f.key,
            json_str(&format!("{} / {}: {}", f.group, f.label, f.help))
        ));
    }
    out.push_str("  }\n}\n");
    out
}

/// The `ui-themes` folder beside the program.
pub fn themes_dir() -> PathBuf {
    crate::util::platform::beside_exe("ui-themes")
}

/// A file name for a theme called `name`.
pub fn file_name_for(name: &str) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_alphanumeric() || " -_()'".contains(c) { c } else { '_' }).collect();
    let clean = clean.trim().trim_start_matches('_').to_string();
    format!("{}.json", if clean.is_empty() { "Theme".to_string() } else { clean })
}

/// Write the built-in themes (first run) and the template into `dir`.
pub fn seed_dir(dir: &Path) -> Result<(), String> {
    let fresh = !dir.exists();
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    if fresh {
        for (name, json) in BUILTIN {
            let p = dir.join(format!("{name}.json"));
            std::fs::write(&p, json).map_err(|e| format!("Couldn't write {}: {e}", p.display()))?;
        }
    }
    let tp = dir.join(TEMPLATE_FILE);
    if !tp.exists() {
        std::fs::write(&tp, template_json()).map_err(|e| format!("Couldn't write {}: {e}", tp.display()))?;
    }
    Ok(())
}

/// Read every theme in `dir` (skipping `_` files). Built-in themes come first, then the rest by name.
pub fn read_dir(dir: &Path) -> (Vec<ThemeEntry>, Vec<String>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return (out, problems) };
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
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| parse_theme(&s)) {
            Ok(mut e) => {
                if out.iter().any(|x: &ThemeEntry| norm(&x.name) == norm(&e.name)) {
                    problems.push(format!("{fname}: another theme is already called \"{}\"", e.name));
                    continue;
                }
                e.file = Some(p);
                out.push(e);
            }
            Err(e) => problems.push(format!("{fname}: {e}")),
        }
    }
    let rank = |e: &ThemeEntry| BUILTIN.iter().position(|(n, _)| norm(n) == norm(&e.name)).unwrap_or(usize::MAX);
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    (out, problems)
}

/// (Re)load the themes from the `ui-themes` folder, creating it on first run. Returns problems
/// worth telling the user about.
pub fn load_themes() -> Vec<String> {
    let dir = themes_dir();
    let mut problems = Vec::new();
    if let Err(e) = seed_dir(&dir) {
        problems.push(e);
    }
    let (mut entries, p) = read_dir(&dir);
    problems.extend(p);
    if entries.is_empty() {
        entries = BUILTIN_ENTRIES.clone();
    }
    *REGISTRY.write().unwrap_or_else(|e| e.into_inner()) = entries;
    problems
}

/// A cheap signature of a folder's JSON files (names, sizes and times), to notice edits.
pub fn folder_signature(dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut v: Vec<(String, u64, Option<std::time::SystemTime>)> = rd
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((e.file_name().to_string_lossy().to_string(), m.len(), m.modified().ok()))
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v.hash(&mut h);
    }
    h.finish()
}

// ---- Colour helpers --------------------------------------------------------------------------------

fn lin(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// WCAG relative luminance.
pub fn luminance(c: Color32) -> f32 {
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn to_hsl(c: Color32) -> (f32, f32, f32) {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h, s, l)
}

pub fn from_hsl(h: f32, s: f32, l: f32, a: u8) -> Color32 {
    let f = |p: f32, q: f32, mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let (r, g, b) = if s <= 0.0 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        (f(p, q, h + 1.0 / 3.0), f(p, q, h), f(p, q, h - 1.0 / 3.0))
    };
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(u(r), u(g), u(b), a)
}

/// Nudge `c`'s lightness away from `bg` until the contrast ratio reaches `min`.
pub fn ensure_contrast(c: Color32, bg: Color32, min: f32) -> Color32 {
    if contrast(c, bg) >= min {
        return c;
    }
    let (h, s, mut l) = to_hsl(c);
    let darken = luminance(bg) > 0.4;
    let mut out = c;
    for _ in 0..40 {
        l = if darken { l - 0.025 } else { l + 0.025 };
        if !(0.0..=1.0).contains(&l) {
            break;
        }
        out = from_hsl(h, s, l, c.a());
        if contrast(out, bg) >= min {
            break;
        }
    }
    out
}

/// Chat colours are chosen for the game's dark chat window. On a light theme they are
/// mirrored (bright → dark, keeping the hue) and then made readable against the chat background.
pub fn chat_color(c: Color32) -> Color32 {
    let th = t();
    if th.dark {
        return c;
    }
    let (h, s, l) = to_hsl(c);
    let mirrored = from_hsl(h, (s * 1.08).min(1.0), 0.16 + (1.0 - l) * 0.5, c.a());
    ensure_contrast(mirrored, th.bg_chat, 4.5)
}

/// Mix `a` towards `b` by `k` (0 = a, 1 = b), ignoring alpha.
pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

// ---- egui visuals -----------------------------------------------------------------------------------

/// Make `th` the active theme and restyle egui.
pub fn apply(ctx: &egui::Context, th: &Theme) {
    set_current(*th);
    let th = *th;
    let mut v = if th.dark { Visuals::dark() } else { Visuals::light() };
    v.dark_mode = th.dark;
    v.panel_fill = th.bg_panel;
    v.window_fill = th.bg_panel;
    v.extreme_bg_color = th.bg_deep;
    v.text_edit_bg_color = Some(if th.dark { th.bg_deep } else { mix(th.bg_chat, Color32::WHITE, 0.4) });
    v.faint_bg_color = mix(th.bg_panel, th.bg_raised, 0.45);
    v.code_bg_color = th.bg_deep;
    v.window_stroke = Stroke::new(1.0, th.border_strong);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    let shadow_a = if th.dark { 160 } else { 60 };
    v.window_shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(shadow_a) };
    v.popup_shadow =
        Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(shadow_a.saturating_sub(20)) };
    v.hyperlink_color = th.link;
    v.selection.bg_fill = th.selection;
    v.selection.stroke = Stroke::new(1.0, th.focus);
    v.override_text_color = None;
    v.warn_fg_color = th.attention;
    v.error_fg_color = th.danger;
    v.striped = true;
    v.weak_text_color = Some(th.text_faint);

    let r = CornerRadius::same(5);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = th.bg_panel;
    w.noninteractive.weak_bg_fill = th.bg_panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, th.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, th.text);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = mix(th.bg_raised, th.border_strong, 0.35);
    w.inactive.weak_bg_fill = th.bg_raised;
    w.inactive.bg_stroke = Stroke::new(1.0, th.border);
    w.inactive.fg_stroke = Stroke::new(1.0, th.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = th.bg_hover;
    w.hovered.weak_bg_fill = th.bg_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, th.accent_dim);
    w.hovered.fg_stroke = Stroke::new(1.0, th.accent_bright);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 1.0;

    w.active.bg_fill = th.accent_fill;
    w.active.weak_bg_fill = th.accent_fill;
    w.active.bg_stroke = Stroke::new(1.0, th.focus);
    w.active.fg_stroke = Stroke::new(1.0, th.on_accent_fill);
    w.active.corner_radius = r;

    w.open.bg_fill = th.accent_fill_dim;
    w.open.weak_bg_fill = th.accent_fill_dim;
    w.open.bg_stroke = Stroke::new(1.0, th.accent);
    w.open.fg_stroke = Stroke::new(1.0, th.accent_bright);
    w.open.corner_radius = r;

    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.set_theme(if th.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.window_margin = Margin::same(12);
        s.spacing.interact_size.y = 24.0;
        s.spacing.scroll.floating = false;
        s.spacing.scroll.bar_width = 10.0;
        // Scroll handles use the widget fill rather than the text colour.
        s.spacing.scroll.foreground_color = false;
        s.animation_time = 0.12;
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(20.0, FontFamily::Name(super::fonts::UI_BOLD.into())));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace));
    });
}

/// Run `add` with checkmarks / radio dots in the theme's checkmark colour.
fn with_check_colour<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let th = t();
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            v.fg_stroke.color = th.check;
        }
        add(ui)
    })
    .inner
}

/// A checkbox whose tick uses the theme's checkmark colour.
pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, text: impl Into<String>) -> egui::Response {
    let text = RichText::new(text).color(t().text);
    with_check_colour(ui, |ui| ui.checkbox(checked, text))
}

/// A radio button whose dot uses the theme's checkmark colour.
pub fn radio(ui: &mut egui::Ui, selected: bool, text: impl Into<String>) -> egui::Response {
    let text = RichText::new(text).color(t().text);
    with_check_colour(ui, |ui| ui.radio(selected, text))
}

/// [`radio`] that sets `current` to `value` when clicked.
pub fn radio_value<V: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut V,
    value: V,
    text: impl Into<String>,
) -> egui::Response {
    let text = RichText::new(text).color(t().text);
    with_check_colour(ui, |ui| ui.radio_value(current, value, text))
}

/// A right-click menu entry: the icon in the menu-icon colour, then the text.
pub fn menu_item(icon: &str, text: impl Into<String>) -> egui::Button<'static> {
    menu_item_coloured(icon, text, t().text)
}

/// [`menu_item`] with the text in `colour` (e.g. red for destructive entries).
pub fn menu_item_coloured(icon: &str, text: impl Into<String>, colour: Color32) -> egui::Button<'static> {
    let th = t();
    let font = egui::FontId::proportional(14.5);
    let mut job = LayoutJob::default();
    job.append(icon, 0.0, TextFormat { font_id: font.clone(), color: th.menu_icon, ..Default::default() });
    job.append(&format!("  {}", text.into()), 0.0, TextFormat { font_id: font, color: colour, ..Default::default() });
    egui::Button::new(job)
}

/// Fill a rounded rectangle with a vertical gradient (the corners stay transparent).
pub fn gradient_rect(painter: &egui::Painter, rect: egui::Rect, r: CornerRadius, top: Color32, bottom: Color32) {
    let mut path: Vec<egui::Pos2> = Vec::new();
    let corner = |path: &mut Vec<egui::Pos2>, c: egui::Pos2, rad: f32, a0: f32| {
        if rad <= 0.0 {
            path.push(c);
            return;
        }
        let steps = 6;
        for i in 0..=steps {
            let a = a0 + std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            path.push(egui::pos2(c.x + rad * a.cos(), c.y + rad * a.sin()));
        }
    };
    use std::f32::consts::PI;
    let (nw, ne, se, sw) = (r.nw as f32, r.ne as f32, r.se as f32, r.sw as f32);
    // Clockwise from the top-left corner (screen y points down).
    corner(&mut path, egui::pos2(rect.left() + nw, rect.top() + nw), nw, PI);
    corner(&mut path, egui::pos2(rect.right() - ne, rect.top() + ne), ne, PI * 1.5);
    corner(&mut path, egui::pos2(rect.right() - se, rect.bottom() - se), se, 0.0);
    corner(&mut path, egui::pos2(rect.left() + sw, rect.bottom() - sw), sw, PI * 0.5);
    let h = rect.height().max(1.0);
    let col = |p: egui::Pos2| {
        let k = ((p.y - rect.top()) / h).clamp(0.0, 1.0);
        Color32::from_rgba_premultiplied(
            (top.r() as f32 + (bottom.r() as f32 - top.r() as f32) * k) as u8,
            (top.g() as f32 + (bottom.g() as f32 - top.g() as f32) * k) as u8,
            (top.b() as f32 + (bottom.b() as f32 - top.b() as f32) * k) as u8,
            (top.a() as f32 + (bottom.a() as f32 - top.a() as f32) * k) as u8,
        )
    };
    // The shape is convex, so a fan from the centre covers it.
    let mut mesh = egui::Mesh::default();
    let c = rect.center();
    mesh.colored_vertex(c, col(c));
    for p in &path {
        mesh.colored_vertex(*p, col(*p));
    }
    let n = path.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub fn card_frame() -> egui::Frame {
    let th = t();
    egui::Frame::new()
        .fill(mix(th.bg_panel, th.bg_deep, 0.35))
        .stroke(Stroke::new(1.0, th.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
}

/// A primary (game-style red) button.
pub fn primary_button(text: &str) -> egui::Button<'static> {
    let th = t();
    egui::Button::new(egui::RichText::new(text).font(super::fonts::ui_bold(14.5)).color(th.button_text))
        .fill(th.button)
        .stroke(Stroke::new(1.0, mix(th.button, Color32::WHITE, 0.25)))
}

/// Small pill-shaped chip (used for highlights, filters, tags).
pub fn chip(ui: &mut egui::Ui, text: &str, fill: Color32, fg: Color32) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let pad = egui::vec2(9.0, 3.0);
    let close_w = 14.0;
    let size = egui::vec2(galley.size().x + pad.x * 2.0 + close_w, galley.size().y + pad.y * 2.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered { fill.gamma_multiply(1.15) } else { fill };
    ui.painter().rect_filled(rect, CornerRadius::same(255), fill);
    if hovered {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(255),
            Stroke::new(1.0, t().accent_bright),
            egui::StrokeKind::Inside,
        );
    }
    let text_pos = rect.min + pad;
    ui.painter().galley(text_pos, galley, fg);
    let cx = rect.right() - pad.x - close_w * 0.5 + 2.0;
    let cy = rect.center().y;
    let s = 3.5;
    let st = Stroke::new(1.4, fg.gamma_multiply(if hovered { 1.0 } else { 0.7 }));
    ui.painter().line_segment([egui::pos2(cx - s, cy - s), egui::pos2(cx + s, cy + s)], st);
    ui.painter().line_segment([egui::pos2(cx - s, cy + s), egui::pos2(cx + s, cy - s)], st);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Section heading.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(super::fonts::ui_bold(16.0)).color(t().heading));
}

pub fn subtle(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text.into()).color(t().text_dim).size(12.5)
}

/// Draw the Ansuz rune (ᚨ) inside `rect`: a stave with two parallel branches sloping down to
/// the right from its top.
pub fn paint_ansuz(painter: &egui::Painter, rect: egui::Rect, color: Color32, stroke_w: f32) {
    for (a, b) in ansuz_segments() {
        let p = |q: (f32, f32)| egui::pos2(rect.left() + q.0 * rect.width(), rect.top() + q.1 * rect.height());
        painter.line_segment([p(a), p(b)], Stroke::new(stroke_w, color));
        painter.circle_filled(p(a), stroke_w * 0.5, color);
        painter.circle_filled(p(b), stroke_w * 0.5, color);
    }
}

/// The rune's strokes in a unit square.
pub fn ansuz_segments() -> [((f32, f32), (f32, f32)); 3] {
    [((0.34, 0.12), (0.34, 0.9)), ((0.34, 0.12), (0.7, 0.4)), ((0.34, 0.36), (0.7, 0.64))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_theme_files_are_complete_and_round_trip() {
        assert_eq!(builtin().len(), BUILTIN.len());
        for e in builtin() {
            // parse_theme_with(None) would have failed on a missing key; check the JSON writer too.
            let back = parse_theme(&theme_json(&e.name, &e.description, &e.theme)).unwrap();
            assert_eq!(back.name, e.name);
            assert_eq!(back.description, e.description);
            for f in FIELDS {
                let (a, b) = (e.theme.get(f.key).unwrap(), back.theme.get(f.key).unwrap());
                assert_eq!(hex(a), hex(b), "{} {}", e.name, f.key);
            }
        }
        let tpl = parse_theme(&template_json()).unwrap();
        assert_eq!(tpl.name, "My theme");
        assert_eq!(tpl.theme, builtin()[0].theme);
    }

    #[test]
    fn partial_theme_files_fill_in_from_a_builtin() {
        let e = parse_theme(r##"{"name": "Mine", "dark": false, "colours": {"accent": "#ff0000"}}"##).unwrap();
        assert_eq!(e.theme.accent, Color32::from_rgb(255, 0, 0));
        assert_eq!(e.theme.bg_chat, builtin()[3].theme.bg_chat);
        assert!(parse_theme(r##"{"name": "Bad", "colours": {"accent": "red"}}"##).is_err());
        assert!(parse_theme(r##"{"colours": {}}"##).is_err());
        assert_eq!(parse_hex("#0A0B0C80"), Some(Color32::from_rgba_unmultiplied(10, 11, 12, 128)));
        assert_eq!(file_name_for("Kur / Nightfall?"), "Kur _ Nightfall_.json");
    }

    #[test]
    fn themes_are_readable() {
        for e in builtin() {
            let th = &e.theme;
            assert!(contrast(th.text, th.bg_panel) >= 7.0, "{} text", e.name);
            assert!(contrast(th.text_dim, th.bg_panel) >= 3.0, "{} text_dim", e.name);
            assert!(contrast(th.heading, th.bg_panel) >= 3.0, "{} heading", e.name);
            assert!(contrast(th.bubble_text, th.bubble) >= 3.0, "{} bubble", e.name);
            assert!(contrast(th.parchment_text, th.parchment) >= 3.0, "{} parchment", e.name);
            assert!(contrast(th.button_text, th.button) >= 3.0, "{} button", e.name);
            assert!(contrast(th.tab_text_active, th.tab_active_bottom) >= 3.0, "{} active tab", e.name);
        }
    }

    #[test]
    fn light_themes_keep_chat_colours_readable() {
        let palettes = [crate::theme::pg_defaults(), crate::theme::monochrome(), crate::theme::focused()];
        for e in builtin() {
            set_current(e.theme);
            for p in &palettes {
                for (k, st) in p {
                    let c = chat_color(st.color32());
                    if !e.theme.dark {
                        assert!(contrast(c, e.theme.bg_chat) >= 4.4, "{} {k}: {:?}", e.name, c);
                    } else {
                        assert_eq!(c, st.color32());
                    }
                }
            }
        }
        set_current(builtin()[0].theme);
    }

    #[test]
    fn ensure_contrast_moves_away_from_background() {
        let bg = Color32::from_rgb(250, 245, 230);
        let c = ensure_contrast(Color32::from_rgb(245, 172, 0), bg, 4.5);
        assert!(contrast(c, bg) >= 4.5);
        let dark = Color32::from_rgb(20, 20, 20);
        let c = ensure_contrast(Color32::from_rgb(60, 40, 30), dark, 4.5);
        assert!(contrast(c, dark) >= 4.5);
    }

    #[test]
    fn monochrome_and_focused_follow_the_brief() {
        use crate::theme::{K_ITEM, K_PLAYER, K_TAG, K_TIMESTAMP, focused, monochrome, style_of};
        let lum = |p: &crate::theme::Palette, k: &str| luminance(style_of(p, k).color32());
        let m = monochrome();
        // Darkest timestamps, then tags, names brightest of the three; text a little darker than
        // names; links a little lighter than text.
        assert!(lum(&m, K_TIMESTAMP) < lum(&m, K_TAG));
        assert!(lum(&m, K_TAG) < lum(&m, "#global"));
        assert!(lum(&m, "#global") < lum(&m, K_PLAYER));
        assert!(lum(&m, K_ITEM) > lum(&m, "#global"));
        let f = focused();
        let (h1, s1, l1) = to_hsl(style_of(&f, K_PLAYER).color32());
        let (h2, s2, l2) = to_hsl(style_of(&f, "#global").color32());
        assert!((h1 - h2).abs() < 0.03, "same hue");
        assert!(s2 < s1 && l2 < l1, "text less saturated and darker than names");
    }

    #[test]
    fn kur_nightfall_is_navy_with_orange_for_active_things() {
        let kur = &builtin()[1].theme;
        let (h, s, _) = to_hsl(kur.bg_chat);
        assert!((0.55..0.7).contains(&h) && s > 0.3, "navy chat background");
        let (h, _, _) = to_hsl(kur.heading);
        assert!((0.53..0.63).contains(&h), "blue titles");
        for c in [kur.tab_active_border, kur.page_tab_active, kur.focus] {
            let (h, s, _) = to_hsl(c);
            assert!((0.05..0.1).contains(&h) && s > 0.8, "orange {c:?}");
        }
        let (h, _, _) = to_hsl(kur.tab_border);
        assert!((0.55..0.65).contains(&h), "inactive tabs outlined in blue");
    }
}
