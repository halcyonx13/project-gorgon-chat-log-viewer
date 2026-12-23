//! Font setup: bundled Fira Sans for the UI and (by default) the chat log, plus optional
//! system / file fonts for the chat log.

use crate::settings::FontChoice;
use egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

static FIRA_REGULAR: &[u8] = include_bytes!("../../assets/fonts/FiraSans-Regular.ttf");
static FIRA_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/FiraSans-Medium.ttf");
static FIRA_BOLD: &[u8] = include_bytes!("../../assets/fonts/FiraSans-Bold.ttf");
static FIRA_ITALIC: &[u8] = include_bytes!("../../assets/fonts/FiraSans-Italic.ttf");
static FIRA_MEDIUM_ITALIC: &[u8] = include_bytes!("../../assets/fonts/FiraSans-MediumItalic.ttf");
static FIRA_BOLD_ITALIC: &[u8] = include_bytes!("../../assets/fonts/FiraSans-BoldItalic.ttf");

pub const CHAT: &str = "chat";
pub const CHAT_BOLD: &str = "chat-bold";
pub const CHAT_ITALIC: &str = "chat-italic";
pub const CHAT_BOLD_ITALIC: &str = "chat-bolditalic";
pub const UI_BOLD: &str = "ui-bold";
pub const UI_MEDIUM: &str = "ui-medium";

/// Which chat faces exist (if a family lacks an italic face we skew the regular one).
#[derive(Clone, Debug)]
pub struct ChatFonts {
    pub size: f32,
    pub has_bold: bool,
    pub has_italic: bool,
}

impl ChatFonts {
    pub fn font(&self, bold: bool, italic: bool) -> FontId {
        let fam = match (bold && self.has_bold, italic && self.has_italic) {
            (true, true) => CHAT_BOLD_ITALIC,
            (true, false) => CHAT_BOLD,
            (false, true) => CHAT_ITALIC,
            (false, false) => CHAT,
        };
        FontId::new(self.size, FontFamily::Name(fam.into()))
    }
    /// Whether italics must be faked with a skew.
    pub fn fake_italic(&self, italic: bool) -> bool {
        italic && !self.has_italic
    }
}

pub fn ui_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(UI_BOLD.into()))
}

pub fn ui_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(UI_MEDIUM.into()))
}

/// Installed font families (sorted, unique).
pub fn system_families() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut v: Vec<String> = db.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup();
    v
}

struct Faces {
    regular: Option<FontData>,
    bold: Option<FontData>,
    italic: Option<FontData>,
    bold_italic: Option<FontData>,
}

fn load_system_faces(family: &str) -> Faces {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let fams = [fontdb::Family::Name(family)];
    let get = |weight: fontdb::Weight, style: fontdb::Style, exact: bool| -> Option<FontData> {
        let q = fontdb::Query { families: &fams, weight, stretch: fontdb::Stretch::Normal, style };
        let id = db.query(&q)?;
        let face = db.face(id)?;
        if exact {
            let weight_ok = (face.weight.0 >= 600) == (weight.0 >= 600);
            let style_ok = (face.style != fontdb::Style::Normal) == (style != fontdb::Style::Normal);
            if !weight_ok || !style_ok {
                return None;
            }
        }
        let index = face.index;
        db.with_face_data(id, |data, _| {
            let mut fd = FontData::from_owned(data.to_vec());
            fd.index = index;
            fd
        })
    };
    Faces {
        regular: get(fontdb::Weight::NORMAL, fontdb::Style::Normal, false),
        bold: get(fontdb::Weight::BOLD, fontdb::Style::Normal, true),
        italic: get(fontdb::Weight::NORMAL, fontdb::Style::Italic, true),
        bold_italic: get(fontdb::Weight::BOLD, fontdb::Style::Italic, true),
    }
}

/// Build font definitions. Returns the definitions and which chat faces are real.
pub fn build(choice: &FontChoice) -> (FontDefinitions, bool, bool, Option<String>) {
    let mut defs = FontDefinitions::default();
    let add = |defs: &mut FontDefinitions, name: &str, data: FontData| {
        defs.font_data.insert(name.to_string(), Arc::new(data));
    };
    add(&mut defs, "fira-regular", FontData::from_static(FIRA_REGULAR));
    add(&mut defs, "fira-medium", FontData::from_static(FIRA_MEDIUM));
    add(&mut defs, "fira-bold", FontData::from_static(FIRA_BOLD));
    add(&mut defs, "fira-italic", FontData::from_static(FIRA_ITALIC));
    add(&mut defs, "fira-medium-italic", FontData::from_static(FIRA_MEDIUM_ITALIC));
    add(&mut defs, "fira-bold-italic", FontData::from_static(FIRA_BOLD_ITALIC));

    // Fallbacks egui ships with (emoji & symbols) stay behind our fonts.
    let fallbacks: Vec<String> = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f != "Ubuntu-Light")
        .collect();
    let with_fallbacks = |first: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = first.iter().map(|s| s.to_string()).collect();
        v.extend(fallbacks.iter().cloned());
        v
    };
    defs.families.insert(FontFamily::Proportional, with_fallbacks(&["fira-regular"]));
    defs.families.insert(FontFamily::Name(UI_BOLD.into()), with_fallbacks(&["fira-bold"]));
    defs.families.insert(FontFamily::Name(UI_MEDIUM.into()), with_fallbacks(&["fira-medium"]));

    let mut error = None;
    let (mut reg, mut bold, mut ital, mut bi) = ("fira-regular", "fira-bold", "fira-italic", "fira-bold-italic");
    let (mut has_bold, mut has_italic) = (true, true);
    match choice {
        FontChoice::Default => {}
        FontChoice::System(fam) => {
            let faces = load_system_faces(fam);
            if let Some(r) = faces.regular {
                add(&mut defs, "chat-user-regular", r);
                reg = "chat-user-regular";
                has_bold = false;
                has_italic = false;
                bold = reg;
                ital = reg;
                bi = reg;
                if let Some(b) = faces.bold {
                    add(&mut defs, "chat-user-bold", b);
                    bold = "chat-user-bold";
                    bi = bold;
                    has_bold = true;
                }
                if let Some(i) = faces.italic {
                    add(&mut defs, "chat-user-italic", i);
                    ital = "chat-user-italic";
                    has_italic = true;
                }
                if let Some(x) = faces.bold_italic {
                    add(&mut defs, "chat-user-bold-italic", x);
                    bi = "chat-user-bold-italic";
                } else if has_italic && !has_bold {
                    bi = ital;
                }
            } else {
                error = Some(format!("Font \"{fam}\" was not found; using Fira Sans."));
            }
        }
        FontChoice::File(path) => match std::fs::read(path) {
            Ok(data) => {
                add(&mut defs, "chat-user-regular", FontData::from_owned(data));
                reg = "chat-user-regular";
                bold = reg;
                ital = reg;
                bi = reg;
                has_bold = false;
                has_italic = false;
            }
            Err(e) => error = Some(format!("Could not read {}: {e}", path.display())),
        },
    }
    defs.families.insert(FontFamily::Name(CHAT.into()), with_fallbacks(&[reg, "fira-regular"]));
    defs.families.insert(FontFamily::Name(CHAT_BOLD.into()), with_fallbacks(&[bold, "fira-bold"]));
    defs.families.insert(FontFamily::Name(CHAT_ITALIC.into()), with_fallbacks(&[ital, "fira-italic"]));
    defs.families.insert(FontFamily::Name(CHAT_BOLD_ITALIC.into()), with_fallbacks(&[bi, "fira-bold-italic"]));
    (defs, has_bold, has_italic, error)
}
