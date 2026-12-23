# JSON colour themes for egui applications

A guide to giving an [egui](https://github.com/emilk/egui) application user-editable colour themes:
JSON files that a user can copy, edit and share, loaded at start-up, and switchable at run time.

It's written to be followed by a coding assistant (human or LLM) adding themes to an egui app.
Each section states a rule or design decision, then gives the code. Code is Rust for **egui / eframe
0.37**. Field and method names in egui change between releases, so check every egui name used here
against the version in the project's `Cargo.lock` before relying on it (see
[Version notes](#version-notes)).

## Contents

1. [How the pieces fit](#1-how-the-pieces-fit)
2. [Choosing the colour roles](#2-choosing-the-colour-roles)
3. [The file format](#3-the-file-format)
4. [The theme type in Rust](#4-the-theme-type-in-rust)
5. [Reading and writing files](#5-reading-and-writing-files)
6. [Where files live and how they're found](#6-where-files-live-and-how-theyre-found)
7. [Applying a theme to egui](#7-applying-a-theme-to-egui)
8. [How egui's widgets use the colours](#8-how-eguis-widgets-use-the-colours)
9. [Custom-drawn elements](#9-custom-drawn-elements)
10. [Colours derived from others](#10-colours-derived-from-others)
11. [Dark and light themes](#11-dark-and-light-themes)
12. [Readability and contrast](#12-readability-and-contrast)
13. [Pitfalls](#15-pitfalls)

---

## 1. How the pieces fit

A theme reaches the screen by two routes, and an implementation needs both.

| Route | What it covers | How it gets the colours |
|---|---|---|
| **egui's style** | Everything egui draws itself: buttons, checkboxes, radio buttons, sliders, text boxes, drop-downs, menus, tooltips, dialogs, grids, scroll bars, progress bars, panel and window backgrounds. | The theme is copied into `egui::Visuals` once, when it's applied. |
| **The current theme** | Everything the app paints or colours itself: custom tabs, headers, badges, chips, list rows, selection highlights, coloured `RichText`, frames with explicit fills. | Code reads the active theme through an accessor (here `t()`) each time it draws. |

The flow:

```
theme files ──read & validate──▶ list of themes ──pick by name──▶ apply(ctx, &theme)
                                                                     │
                                         ┌───────────────────────────┴───────────────┐
                                         ▼                                           ▼
                              store as "current theme"                 translate into egui::Visuals
                              (read by t() in custom drawing)          (used by egui's own widgets)
```

Rules:

- **Never hard-code a colour** in UI code. Use `t().<role>`, or a value derived from roles
  (section 10). The only exceptions are pure black/white chosen for contrast and shadows.
- **Read `t()` while drawing**, not once at start-up, so a theme change shows on the next frame.
- **Keep the theme `Copy`.** It's a few dozen `Color32`s; copying it out of a lock is cheaper and
  simpler than handing out references.

## 2. Choosing the colour roles

A theme is a flat set of named colours ("roles"). Name roles by **what they're for**, not what they look
like (`accent`, not `orange`), so every theme can give them different colours.

### 2.1 A core set that fits most apps

Start with these; they cover egui's own widgets and the usual custom elements.

| Group | Key | Purpose |
|---|---|---|
| Backgrounds | `bg_deep` | The darkest (dark themes) or most recessed background: title bars, status bars, text boxes, scroll-bar tracks. |
| | `bg_content` | The main content area (documents, lists, canvases). |
| | `bg_panel` | Side panels, pages, dialogs, menus, tooltips. |
| | `bg_bar` | Toolbars and strips between header and content. |
| | `bg_raised` | Buttons, cards and other raised surfaces. |
| | `bg_hover` | Controls under the mouse. |
| | `border` | Thin outlines and separators. |
| | `border_strong` | Dialog and menu outlines, slider rails, dividers that must stand out. |
| Text | `heading` | Titles and section headings. |
| | `text` | Normal text. |
| | `text_dim` | Secondary text: descriptions, counts, captions. |
| | `text_faint` | Hints in empty text boxes, placeholders, disabled-looking text. |
| | `link` | Hyperlinks. |
| | `danger` | Errors and destructive actions. |
| | `success` | Positive states: "online", "saved", new-item counts. |
| Accents | `accent` | The theme's main accent: icons, active indicators. |
| | `accent_dim` | A quieter accent: hover outlines, decorative rules. |
| | `accent_bright` | A stronger accent: hovered text and icons, flashes, emphasis. |
| | `attention` | Things that need noticing: notifications, badges, "new" markers. |
| | `focus` | Keyboard focus and selected controls: the outline of the text box being typed in, text of selected items. |
| | `check` | Checkbox ticks and radio dots. |
| | `menu_icon` | Icons at the start of menu entries. |
| Selection | `selection` | Behind selected items and selected text. Usually translucent. |
| | `row_select` | Behind selected rows in custom lists. Usually translucent. |
| | `row_hover` | Behind the row under the mouse. Usually translucent and faint. |
| | `find_bg` | Behind search matches. Usually translucent. |
| | `accent_fill` | Controls while pressed. |
| | `accent_fill_dim` | Open drop-downs and selected list entries in custom lists. |
| | `on_accent_fill` | Text on `accent_fill`. |
| Buttons | `button` | Primary ("call to action") buttons. |
| | `button_text` | Text on primary buttons. |
| Scroll bars | `scroll_track`, `scroll_thumb` | Custom scroll bars, if the app draws its own. |

### 2.2 Component groups

Add a group when a custom component needs colours the core set can't express, for example a tab strip:

| Key | Purpose |
|---|---|
| `tab_top`, `tab_bottom` | Gradient of an inactive tab. |
| `tab_active_top`, `tab_active_bottom` | Gradient of the active tab. |
| `tab_border`, `tab_active_border` | Outlines. |
| `tab_text`, `tab_text_active` | Labels. |
| `tab_rule` | The line under the strip. |

Guidelines:

- **Prefer reusing a core role** over adding a new one. Each role is one more thing every theme author
  must set.
- **Add a role when two elements need to look different in some theme**, even if they share a colour in
  the first theme. For example, "the active tab outline" and "notifications" may both be orange in one
  theme but should be separate roles if another theme wants only one of them orange.
- **Pair every background role that carries text with a text role** (`button` / `button_text`,
  `accent_fill` / `on_accent_fill`), so readability can be checked pair by pair.

## 3. The file format

One theme per file, UTF-8 JSON.

```json
{
  "name": "Midnight",
  "description": "Dark navy with amber highlights",
  "dark": true,
  "colours": {
    "bg_deep": "#070B14",
    "bg_content": "#0A1120",
    "bg_panel": "#101A2C",
    "text": "#D6DFED",
    "accent": "#4FA3FF",
    "selection": "#FF8A2A4D"
  }
}
```

### 3.1 Top-level keys

| Key | Required | Type | Meaning |
|---|---|---|---|
| `name` | yes | string, not blank | Display name and the theme's identity. Must be unique (section 6.3). |
| `description` | no | string | One line for theme pickers and tooltips. Default empty. |
| `dark` | no | bool | `true` (default) for a dark theme, `false` for a light one. Changes behaviour, not only colours (section 11). |
| `colours` | yes | object | Role key → colour string. Accept `colors` as an alias. |

Ignore any other top-level key. That lets files carry notes such as `_readme` and `_help`.

### 3.2 Colour strings

| Form | Example | Meaning |
|---|---|---|
| `#RRGGBB` | `#1C1816` | Opaque. |
| `#RRGGBBAA` | `#F0A03061` | `AA` is opacity, `00` transparent to `FF` opaque. **Unmultiplied** (the RGB is the colour itself, not pre-scaled by alpha). |
| `#RGB` | `#F80` | Short form of `#FF8800`. |

Accept upper or lower case, surrounding spaces and a missing `#`. When writing, emit `#RRGGBB` for
opaque colours and `#RRGGBBAA` only when alpha < 255, in upper case.

Translucency is meaningful for roles painted *over* other content (`selection`, `row_select`,
`row_hover`, `find_bg`). Document that, but allow alpha everywhere.

### 3.3 Partial files and unknown keys

- **Missing roles are filled in from a base theme.** Pick the base by the file's `dark` flag: one
  built-in dark theme and one built-in light theme. A user's theme then only needs the colours it changes,
  and files from older versions keep working after new roles are added.
- **Always fill in from the copies compiled into the program**, never from files on disk, so editing one
  theme file can't silently change others.
- **Unknown colour keys are ignored**, so files from newer versions still load. (Consequence: a misspelt
  key has no effect. A tool that edits themes can warn about unknown keys.)
- **Built-in themes must be complete.** Parse them in strict mode (missing role = error) so a new role
  can't be forgotten (section 14).

### 3.4 When a file is rejected

Reject the whole file, with a message naming the file and the problem, when:

- it isn't valid JSON;
- `name` is missing or blank;
- `colours` is missing or not an object;
- a known role's value isn't a string or isn't a valid colour.

Show these messages to the user (a notification or log panel); don't fail silently and don't crash.

## 4. The theme type in Rust

Generate the struct, the role list and key lookup from **one** declaration, so adding a role is a
one-line change and the file format and tests can never disagree.

```rust
use egui::Color32;

/// One theme role: its JSON key, group, label and what it colours.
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

        /// All roles, in file / display order.
        pub const FIELDS: &[Field] = &[
            $($( Field { key: stringify!($field), group: $group, label: $label, help: $help }, )*)*
        ];

        impl Theme {
            /// Every role set to `c` (useful as a placeholder base).
            pub const fn filled(dark: bool, c: Color32) -> Self {
                Self { dark, $($( $field: c, )*)* }
            }
            pub fn get(&self, key: &str) -> Option<Color32> {
                match key { $($( stringify!($field) => Some(self.$field), )*)* _ => None }
            }
            pub fn get_mut(&mut self, key: &str) -> Option<&mut Color32> {
                match key { $($( stringify!($field) => Some(&mut self.$field), )*)* _ => None }
            }
        }
    };
}

theme_fields! {
    "Backgrounds" {
        bg_deep: "Deep background", "Title and status bars, text boxes, scroll-bar tracks";
        bg_content: "Content", "The main content area";
        bg_panel: "Panels", "Side panels, dialogs, menus and tooltips";
        // …
    }
    "Text" {
        text: "Text", "Normal text";
        // …
    }
    // …
}

/// A loaded theme with its metadata.
#[derive(Clone, Debug)]
pub struct ThemeEntry {
    pub name: String,
    pub description: String,
    pub theme: Theme,
    /// The file it came from (None = compiled in).
    pub file: Option<std::path::PathBuf>,
}
```

Why not `#[derive(Deserialize)]` on `Theme`? Serde would need a default for every field to allow
partial files, `Color32` would need a custom hex format, and the error messages would be less helpful.
Parsing through `serde_json::Value` (section 5) keeps the rules in one readable function.

### 4.1 The current theme

```rust
use std::sync::{LazyLock, RwLock};

static CURRENT: LazyLock<RwLock<Theme>> = LazyLock::new(|| RwLock::new(builtin()[0].theme));

/// The active theme. Call this while drawing.
#[inline]
pub fn t() -> Theme {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

pub fn set_current(theme: Theme) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = theme;
}
```

A global is acceptable because there is one theme per process and egui is single-threaded per context.
If the app has several egui contexts with different themes, store the theme in the context's data
instead (`ctx.data_mut(|d| d.insert_temp(id, theme))`).

## 5. Reading and writing files

```rust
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

/// Parse a theme. With `base`, missing roles come from `base(dark)`; without it they're an error
/// (use that for built-in themes).
pub fn parse_theme_with(json: &str, base: Option<&dyn Fn(bool) -> Theme>) -> Result<ThemeEntry, String> {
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

/// User files: missing roles come from the compiled-in dark or light base theme.
pub fn parse_theme(json: &str) -> Result<ThemeEntry, String> {
    let base = |dark: bool| builtin()[if dark { DARK_BASE } else { LIGHT_BASE }].theme;
    parse_theme_with(json, Some(&base))
}

/// Write a theme with roles in `FIELDS` order (stable, diff-friendly output).
pub fn theme_json(name: &str, description: &str, theme: &Theme) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    let mut out = format!(
        "{{\n  \"name\": {},\n  \"description\": {},\n  \"dark\": {},\n  \"colours\": {{\n",
        q(name), q(description), theme.dark
    );
    for (i, f) in FIELDS.iter().enumerate() {
        let comma = if i + 1 < FIELDS.len() { "," } else { "" };
        out.push_str(&format!("    \"{}\": \"{}\"{comma}\n", f.key, hex(theme.get(f.key).unwrap())));
    }
    out.push_str("  }\n}\n");
    out
}
```

Notes:

- The magenta placeholder in strict mode makes a forgotten role obvious if strict parsing is ever skipped.
- Write files atomically when the app saves them: write `name.json.tmp`, then rename over `name.json`.

## 6. Where files live and how they're found

### 6.1 Built-in themes

Keep each built-in theme as a JSON file in the source tree and compile it in:

```rust
pub const BUILTIN: &[(&str, &str)] = &[
    ("Dark", include_str!("../assets/themes/Dark.json")),
    ("Light", include_str!("../assets/themes/Light.json")),
];
pub const DARK_BASE: usize = 0;
pub const LIGHT_BASE: usize = 1;

static BUILTIN_ENTRIES: LazyLock<Vec<ThemeEntry>> = LazyLock::new(|| {
    BUILTIN.iter()
        .map(|(n, json)| parse_theme_with(json, None).unwrap_or_else(|e| panic!("built-in theme {n}: {e}")))
        .collect()
});
pub fn builtin() -> &'static [ThemeEntry] { &BUILTIN_ENTRIES }
```

The same JSON then serves as the shipped default, the fill-in base and the starting point users copy.

### 6.2 The themes folder

Choose one location and document it:

| Location | When |
|---|---|
| A folder beside the executable (`std::env::current_exe()?.parent()`) | Portable apps; users find the files easily. Fails if the install directory is read-only (for example `Program Files`); fall back to the next row. |
| The platform config directory (`directories::ProjectDirs::config_dir()`) | Installed apps. |

Rules for the folder:

- **Seed on first run only:** if the folder doesn't exist, create it and write the built-in themes into
  it. Don't rewrite them on later runs, or user edits to built-in files would be lost.
- **List only `*.json` files whose names don't start with `_`.** Templates, backups and "deleted" files
  use the `_` prefix to hide.
- **If no valid theme loads** (empty or unreadable folder), use the compiled-in built-ins so the app
  always has a theme.
- **Collect problems, don't stop:** one bad file shouldn't prevent the others from loading.

```rust
pub fn read_dir(dir: &Path) -> (Vec<ThemeEntry>, Vec<String>) {
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    let Ok(rd) = std::fs::read_dir(dir) else { return (out, problems) };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| {
        p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))
            && !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('_'))
    }).collect();
    paths.sort();
    for p in paths {
        let fname = p.file_name().unwrap().to_string_lossy().to_string();
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| parse_theme(&s)) {
            Ok(mut e) if !out.iter().any(|x: &ThemeEntry| norm(&x.name) == norm(&e.name)) => {
                e.file = Some(p);
                out.push(e);
            }
            Ok(e) => problems.push(format!("{fname}: another theme is already called \"{}\"", e.name)),
            Err(e) => problems.push(format!("{fname}: {e}")),
        }
    }
    (out, problems)
}
```

### 6.3 Names, identity and order

- **A theme's identity is its `name`, not its file name.** Users rename files; the name in the file is
  what they see.
- **Compare names loosely:** lower-case and keep only letters and digits, so `Night Sky`, `night-sky`
  and `NightSky` are one theme. Skip later duplicates with a problem message.
- **Store the chosen theme by name** in the app's settings. To resolve it: exact (loose) match, then the
  first theme whose loose name starts with the stored one, then the first theme. This survives renames
  of punctuation and old settings written with different spellings.
- **Order:** built-in themes first in their fixed order, then the rest alphabetically by name.
- **Making file names from theme names:** replace characters other than letters, digits, space and
  `-_()'` with `_`, strip a leading `_` (or the file would be hidden) and add `.json`.

```rust
pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
```

## 7. Applying a theme to egui

`apply` makes the theme current and rebuilds egui's `Visuals`. Call it at start-up (in the eframe
creation callback, before the first frame) and whenever the theme changes.

```rust
use egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Visuals};

pub fn apply(ctx: &egui::Context, th: &Theme) {
    set_current(*th);
    let th = *th;
    // Start from egui's own dark or light style for anything not set below.
    let mut v = if th.dark { Visuals::dark() } else { Visuals::light() };
    v.dark_mode = th.dark;

    v.panel_fill = th.bg_panel;
    v.window_fill = th.bg_panel;
    v.extreme_bg_color = th.bg_deep;
    v.text_edit_bg_color = Some(if th.dark { th.bg_deep } else { mix(th.bg_content, Color32::WHITE, 0.4) });
    v.faint_bg_color = mix(th.bg_panel, th.bg_raised, 0.45);
    v.code_bg_color = th.bg_deep;
    v.window_stroke = Stroke::new(1.0, th.border_strong);
    v.hyperlink_color = th.link;
    v.selection.bg_fill = th.selection;
    v.selection.stroke = Stroke::new(1.0, th.focus);
    v.warn_fg_color = th.attention;
    v.error_fg_color = th.danger;
    v.weak_text_color = Some(th.text_faint);
    v.override_text_color = None;

    let shadow_alpha = if th.dark { 160 } else { 60 };
    v.window_shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(shadow_alpha) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(shadow_alpha - 20) };

    let w = &mut v.widgets;
    // Labels, separators, frames.
    w.noninteractive.bg_fill = th.bg_panel;
    w.noninteractive.weak_bg_fill = th.bg_panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, th.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, th.text);
    // Idle controls.
    w.inactive.bg_fill = mix(th.bg_raised, th.border_strong, 0.35);
    w.inactive.weak_bg_fill = th.bg_raised;
    w.inactive.bg_stroke = Stroke::new(1.0, th.border);
    w.inactive.fg_stroke = Stroke::new(1.0, th.text);
    // Under the mouse.
    w.hovered.bg_fill = th.bg_hover;
    w.hovered.weak_bg_fill = th.bg_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, th.accent_dim);
    w.hovered.fg_stroke = Stroke::new(1.0, th.accent_bright);
    // Being pressed / focused.
    w.active.bg_fill = th.accent_fill;
    w.active.weak_bg_fill = th.accent_fill;
    w.active.bg_stroke = Stroke::new(1.0, th.focus);
    w.active.fg_stroke = Stroke::new(1.0, th.on_accent_fill);
    // Open drop-downs.
    w.open.bg_fill = th.accent_fill_dim;
    w.open.weak_bg_fill = th.accent_fill_dim;
    w.open.bg_stroke = Stroke::new(1.0, th.accent);
    w.open.fg_stroke = Stroke::new(1.0, th.accent_bright);

    // egui keeps separate visuals for its dark and light modes; set both so the system
    // dark/light setting can't swap in egui's defaults.
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.set_theme(if th.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });

    ctx.global_style_mut(|s| {
        // Scroll-bar handles use the widget fill rather than the text colour.
        s.spacing.scroll.foreground_color = false;
    });
}
```

Keep sizes, spacing, corner radii and fonts **out of the theme** unless the app genuinely needs
themeable geometry. Set them once in `apply` or at start-up, identical for every theme. Mixing geometry
into colour themes makes layouts change unpredictably between themes.

## 8. How egui's widgets use the colours

These are the facts a theme mapping depends on. They hold for egui 0.37; verify them for other versions
by reading `egui/src/theme/default_style.rs`, `egui/src/widgets/` and `egui/src/containers/`.

### 8.1 Widget states

egui styles every interactive widget by its state, using `visuals.widgets.<state>`:

| State | When | Used by |
|---|---|---|
| `noninteractive` | Not clickable | Labels, separators (`bg_stroke`), frames, grid lines |
| `inactive` | Idle, clickable | Buttons, checkboxes, sliders, text boxes, drop-downs |
| `hovered` | Under the pointer | Same widgets; `expansion` grows the widget by that many points |
| `active` | Being pressed or dragged; a text box with keyboard focus | Same widgets |
| `open` | A drop-down (`ComboBox`) whose list is showing | Drop-downs |

Each state has: `bg_fill`, `weak_bg_fill`, `bg_stroke` (outline), `fg_stroke` (text, icons, ticks),
`corner_radius`, `expansion`.

### 8.2 Which field each widget reads

| Widget / part | Colour source |
|---|---|
| Button background | `weak_bg_fill` of its state |
| Button outline | `bg_stroke` of its state |
| Button and label text | `fg_stroke.color` of its state, unless the text has its own colour (`RichText::color`) |
| Selected button / `selectable_label` | Background `selection.bg_fill`; text `selection.stroke.color` |
| Checkbox box, radio circle | `bg_fill` and `bg_stroke` of its state |
| Checkbox tick, radio dot | `fg_stroke` of its state |
| Slider rail | `widgets.inactive.bg_fill` in every state; a trailing fill (if enabled) uses `selection.bg_fill` |
| Slider handle | State's `bg_fill`, outlined with its `fg_stroke` |
| Text box background | `text_edit_bg_color` (falls back to `extreme_bg_color` when `None`) |
| Text box outline | `bg_stroke` of its state; **`selection.stroke` while focused** |
| Hint text in an empty text box | `weak_text_color` |
| Selected text | Background `selection.bg_fill`; text `selection.stroke.color` |
| Text cursor | `text_cursor` settings |
| Drop-down button | Like a button; `open` state while its list shows |
| Menus, drop-down lists, tooltips, `Modal` dialogs | `Frame::menu` / `Frame::popup`: fill `window_fill`, outline `window_stroke`, `popup_shadow` |
| Windows | `Frame::window`: `window_fill`, `window_stroke`, `window_shadow` |
| `CentralPanel`, side and top panels (default frame) | `panel_fill` |
| `Frame::canvas` | `extreme_bg_color` |
| Striped `Grid` rows | `faint_bg_color` (only when `visuals.striped` or the grid's `.striped(true)`) |
| Scroll-bar track | `extreme_bg_color` (faded when idle) |
| Scroll-bar handle | state's `bg_fill` when `spacing.scroll.foreground_color == false`, else its `fg_stroke` colour |
| Progress bar | Track `extreme_bg_color`; fill `selection.bg_fill` unless `.fill(…)` is given |
| Hyperlinks | `hyperlink_color` |
| `CollapsingHeader` arrow and text | `fg_stroke` of its state |
| `ui.separator()` | `widgets.noninteractive.bg_stroke` |
| Error / warning text from egui itself | `error_fg_color` / `warn_fg_color` |

Consequences for the mapping in section 7:

- **`selection.stroke` is three things at once:** the focused text-box outline, the text of selected
  items and the colour of selected text. Give it the `focus` role and make sure it's readable on
  `selection`.
- **`fg_stroke` colours ticks as well as text.** To give ticks their own colour (`check`), override it in
  a scope (section 9.2).
- **`bg_fill` and `weak_bg_fill` differ:** buttons use the weak one, boxes and rails the strong one. Give
  them different values so checkboxes stay visible on panels.

## 9. Custom-drawn elements

### 9.1 Reading the theme while painting

```rust
fn status_bar(ui: &mut egui::Ui) {
    let th = t();
    egui::Frame::new()
        .fill(th.bg_deep)
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Connected").color(th.success));
            ui.label(egui::RichText::new("3 items").color(th.text_dim));
        });
}
```

Give **every** explicit `Frame::fill`, `RichText::color`, `painter.rect_filled` and `Stroke` a theme role.
A search for `Color32::from_rgb`, `from_gray`, `WHITE` and `BLACK` in UI code finds the ones that were
missed.

### 9.2 Overriding egui's colours for one widget

Change the visuals inside a scope; they revert when the scope ends:

```rust
/// A checkbox whose tick uses the theme's `check` colour in every state.
pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, text: impl Into<String>) -> egui::Response {
    let th = t();
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            s.fg_stroke.color = th.check; // also used for the label …
        }
        // … so give the label an explicit colour.
        ui.checkbox(checked, egui::RichText::new(text).color(th.text))
    })
    .inner
}
```

Wrap such helpers once and use them everywhere instead of `ui.checkbox`, `ui.radio` and
`ui.radio_value`.

### 9.3 Several colours in one label

A `LayoutJob` colours parts of a label separately, for example a menu entry with an icon in `menu_icon`:

```rust
pub fn menu_item(icon: &str, text: &str) -> egui::Button<'static> {
    use egui::text::{LayoutJob, TextFormat};
    let th = t();
    let font = egui::FontId::proportional(14.5);
    let mut job = LayoutJob::default();
    job.append(icon, 0.0, TextFormat { font_id: font.clone(), color: th.menu_icon, ..Default::default() });
    job.append(&format!("  {text}"), 0.0, TextFormat { font_id: font, color: th.text, ..Default::default() });
    egui::Button::new(job)
}
```

### 9.4 Gradients with rounded corners

`painter.rect_filled` respects corner radii but a gradient mesh built from four corner vertices doesn't:
painting a rounded fill and then a rectangular gradient mesh on top leaves the gradient visible outside
the rounded outline. Build the gradient mesh from the rounded outline instead (a fan of triangles from the
centre to points around each corner arc, each vertex coloured by its height).

### 9.5 Previews of other themes

Theme pickers often draw small previews of themes other than the active one. Pass the `Theme` being
previewed into the drawing code instead of calling `t()`.

## 10. Colours derived from others

Some colours are better computed than stored: they stay consistent with the theme and don't add roles.
Use one blend helper:

```rust
/// `a` moved towards `b` by `k` (0 = a, 1 = b). Alpha is dropped.
pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
```

Typical derivations:

| Where | Formula |
|---|---|
| Checkbox boxes, slider rails, idle scroll handles | `mix(bg_raised, border_strong, 0.35)` |
| Striped grid rows | `mix(bg_panel, bg_raised, 0.45)` |
| Cards | fill `mix(bg_panel, bg_deep, 0.35)`, outline `border` |
| Light-theme text boxes | `mix(bg_content, WHITE, 0.4)` |
| Primary button outline | `mix(button, WHITE, 0.25)` |
| A strip between a bar and the content | `mix(bg_content, bg_bar, 0.6)` |
| An attention-coloured button | text and outline `attention`, fill `mix(bg_deep, attention, 0.16)` |
| Hovered tab | each colour `mix(inactive, active, 0.45)` |
| Hover tints | `color.gamma_multiply(0.7)` (fainter) or `gamma_multiply(1.15)` (stronger) |
| Fading text in and out | `color.gamma_multiply(opacity)` |
| Text on a user-chosen colour | pure black or white, whichever contrasts more (section 12) |

Document the derivations next to the role list so theme authors know, for example, that `border_strong`
also affects checkbox boxes.

## 11. Dark and light themes

The `dark` flag should change behaviour as well as being metadata:

- **Base visuals:** start from `Visuals::dark()` or `Visuals::light()`, so anything the mapping doesn't set
  matches.
- **egui's theme preference:** call `ctx.set_theme(ThemePreference::Dark | Light)` so egui's own
  dark/light choices (for example its colour picker) agree.
- **Text boxes:** a light theme usually wants text boxes lighter than the content, not darker.
- **Shadows:** lighter on light themes.
- **Fill-in base:** missing roles come from the built-in theme of the same brightness (section 3.3).
- **Content colours from elsewhere:** if the app shows colours that weren't designed for the theme (from a
  document, a syntax-highlighting scheme, user data designed for a dark background), adapt them on light
  themes. Mirror the lightness while keeping the hue, then push until readable:

```rust
pub fn adapt_for_light(c: Color32, bg: Color32) -> Color32 {
    let (h, s, l) = to_hsl(c);
    let mirrored = from_hsl(h, (s * 1.08).min(1.0), 0.16 + (1.0 - l) * 0.5, c.a());
    ensure_contrast(mirrored, bg, 4.5)
}
```

(`to_hsl` / `from_hsl` are the standard RGB↔HSL conversions.)

## 12. Readability and contrast

Use the WCAG definitions:

```rust
fn lin(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
/// Relative luminance, 0 (black) … 1 (white).
pub fn luminance(c: Color32) -> f32 {
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}
/// Contrast ratio, 1 … 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Move `c`'s lightness away from `bg` until the contrast reaches `min`.
pub fn ensure_contrast(c: Color32, bg: Color32, min: f32) -> Color32 {
    if contrast(c, bg) >= min { return c; }
    let (h, s, mut l) = to_hsl(c);
    let darken = luminance(bg) > 0.4;
    let mut out = c;
    for _ in 0..40 {
        l += if darken { -0.025 } else { 0.025 };
        if !(0.0..=1.0).contains(&l) { break; }
        out = from_hsl(h, s, l, c.a());
        if contrast(out, bg) >= min { break; }
    }
    out
}

/// Black or white, whichever reads better on `bg`.
pub fn contrast_text(bg: Color32) -> Color32 {
    if luminance(bg) > 0.32 { Color32::from_rgb(12, 12, 12) } else { Color32::WHITE }
}
```

Recommended minimums for each text/background pair:

| Text | Background | At least |
|---|---|---|
| `text` | `bg_panel` | 7:1 |
| `text_dim` | `bg_panel` | 3.5:1 |
| `heading` | `bg_panel` | 4.5:1 |
| `button_text` | `button` | 4.5:1 |
| `on_accent_fill` | `accent_fill` | 4.5:1 |
| `focus` | `selection` blended over `bg_panel` | 4.5:1 |
| any component text | its component background | 4.5:1 |

When a colour is translucent, blend it over the background it will sit on before measuring
(`mix(under, opaque_version, alpha)`).

Enforce these in tests for the built-in themes. For user themes, warn (for example in a theme editor)
rather than reject: users may deliberately choose low contrast.

## 13. Pitfalls

- **Hard-coded colours** survive unnoticed until someone tries a light theme. Grep for them (section 9.1).
- **Only setting one of egui's two visuals.** egui keeps dark and light visuals; if only the current one
  is set, a system theme change switches to egui's defaults. Set both (section 7).
- **`RichText::color` beats the theme's selected-item colour.** A selected button whose text has an
  explicit colour won't show `selection.stroke`. Choose the explicit colour from the selection state
  yourself if needed.
- **Hover expansion and layout jitter.** Hovered widgets grow by `expansion`. A `TextEdit` given a custom
  `.margin()` can change height by a pixel or two on hover, nudging everything below it. Adjust
  `spacing.button_padding` in a scope instead of calling `.margin()`, or set `hovered.expansion` to 0.
- **Scroll handles drawn in the text colour.** egui's default can paint scroll-bar handles with the text
  colour, which looks wrong in many themes. Set `spacing.scroll.foreground_color = false`.
- **Premultiplied vs unmultiplied alpha.** File colours are unmultiplied; build them with
  `Color32::from_rgba_unmultiplied` and write them back with `to_srgba_unmultiplied`, or translucent
  colours drift each time a theme is saved.
- **Rewriting built-in files on every start** destroys user edits. Seed only when the folder is new.
- **Rejecting a whole theme set because of one bad file.** Skip the bad file and report it.
- **Filling missing roles from files on disk.** A user's edit to the base file then changes every theme
  that relies on fill-in. Use the compiled-in copies.
- **Per-theme geometry.** Keep spacing, sizes and fonts the same across themes unless that's an explicit
  feature.
- **Encoding.** Read and write theme files as UTF-8 without a byte-order mark; editors and scripts on
  Windows sometimes add one or re-encode the file, which `serde_json` rejects or misreads.

