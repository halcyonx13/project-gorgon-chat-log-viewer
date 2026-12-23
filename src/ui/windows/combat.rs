//! Combat log viewer: categorised, colour-coded combat events in aligned columns, with filters,
//! totals and "dim everything except this enemy / ability".

use crate::app::{App, FilterCtx, fmt_num};
use crate::model::channel::ChannelClass;
use crate::model::combat::{self, CombatEvent, CombatKind};
use crate::model::store::LogStore;
use crate::theme::{self, Palette};
use crate::ui::chat_rows::RowStyle;
use crate::ui::chat_view::{ChatView, RowDecor, RowLayout, RowSource};
use crate::ui::fonts::ChatFonts;
use crate::ui::msg_rows::{MenuCaps, MenuState, message_menu};
use crate::ui::{fonts, style};
use crate::util::time::{self, TimeFmt};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, RichText};
use std::collections::{BTreeSet, HashMap, HashSet};

/// An enemy (or other party): name and `#ID`.
pub type Party = (String, Option<u64>);

pub struct CombatWindow {
    parsed_gen: u64,
    pub msgs: Vec<u32>,
    pub events: Vec<CombatEvent>,
    pub enabled: BTreeSet<CombatKind>,
    pub show_status: bool,
    pub search: String,
    pub rows: Vec<u32>,
    rows_sig: u64,
    pub view: Option<ChatView>,
    pub counts: HashMap<CombatKind, usize>,
    pub totals: Totals,
    pub date: jiff::civil::Date,
    /// Dim every line that doesn't involve this enemy.
    pub focus_enemy: Option<Party>,
    /// Dim every line that doesn't use this ability.
    pub focus_ability: Option<String>,
    cols: Option<(u64, Cols)>,
    /// Developer aid: focus the enemy of the latest hit.
    pub demo_focus: bool,
}

#[derive(Default, Clone)]
pub struct Totals {
    pub dealt: i64,
    pub taken: i64,
    pub indirect: i64,
    pub recovered: i64,
    pub kills: usize,
    pub crits: usize,
    pub crits_taken: usize,
    pub biggest_hit: i64,
    pub biggest_taken: i64,
    /// The messages with the biggest hits (to jump to them).
    pub biggest_hit_msg: Option<u32>,
    pub biggest_taken_msg: Option<u32>,
    pub evades: usize,
    pub attacks: usize,
}

impl Default for CombatWindow {
    fn default() -> Self {
        Self {
            parsed_gen: 0,
            msgs: Vec::new(),
            events: Vec::new(),
            enabled: CombatKind::ALL.iter().copied().collect(),
            show_status: false,
            search: String::new(),
            rows: Vec::new(),
            rows_sig: 0,
            view: None,
            counts: HashMap::new(),
            totals: Totals::default(),
            date: jiff::civil::Date::default(),
            focus_enemy: None,
            focus_ability: None,
            cols: None,
            demo_focus: false,
        }
    }
}

impl CombatWindow {
    pub fn reset(&mut self) {
        let enabled = self.enabled.clone();
        let show_status = self.show_status;
        *self = Self::default();
        self.enabled = enabled;
        self.show_status = show_status;
    }

    fn event_for(&self, msg: u32) -> Option<&CombatEvent> {
        self.msgs.binary_search(&msg).ok().map(|i| &self.events[i])
    }

    /// Whether a line is dimmed by the enemy / ability focus.
    fn dimmed(&self, msg: u32) -> bool {
        if self.focus_enemy.is_none() && self.focus_ability.is_none() {
            return false;
        }
        let Some(ev) = self.event_for(msg) else { return true };
        if let Some((name, id)) = &self.focus_enemy {
            match other_party(ev) {
                Some((n, i)) if n == name && i == *id => {}
                _ => return true,
            }
        }
        if let Some(a) = &self.focus_ability {
            if &ev.ability != a {
                return true;
            }
        }
        false
    }
}

/// The other party of an event: who you hit, who hit you, who you helped or who helped you.
/// None for events that only involve you.
pub fn other_party(ev: &CombatEvent) -> Option<(&str, Option<u64>)> {
    match ev.kind {
        CombatKind::IndirectDamage | CombatKind::Recovery | CombatKind::SelfBuff | CombatKind::Unparsed => None,
        CombatKind::DamageDealt | CombatKind::YourMisses | CombatKind::YourUtility => {
            Some((ev.target.as_str(), ev.target_id))
        }
        _ => Some((ev.actor.as_str(), ev.actor_id)),
    }
}

fn kind_key(k: CombatKind) -> String {
    format!("@cb:k:{k:?}")
}

pub fn kind_color(p: &Palette, k: CombatKind) -> Color32 {
    style::chat_color(theme::style_of(p, &kind_key(k)).color32())
}

/// `name #123` when IDs are shown.
fn with_id(name: &str, id: Option<u64>, show_ids: bool) -> String {
    match (id, show_ids) {
        (Some(i), true) => format!("{name} #{i}"),
        _ => name.to_string(),
    }
}

/// Column widths (points).
#[derive(Clone, Copy, Default, Debug)]
struct Cols {
    time: f32,
    kind: f32,
    actor: f32,
    ability: f32,
    target: f32,
    health: f32,
    armor: f32,
    power: f32,
}

const GAP: f32 = 16.0;
const HEADINGS: [&str; 9] = ["Time", "Type", "Source", "Ability", "Target", "Health", "Armour", "Power", ""];

impl Cols {
    /// Left edge of each column (time, type, source, ability, target, health, armour, power, notes).
    fn starts(&self) -> [f32; 9] {
        let w = [self.time, self.kind, self.actor, self.ability, self.target, self.health, self.armor, self.power];
        let mut out = [0.0; 9];
        let mut x = 0.0;
        for i in 0..8 {
            out[i] = x;
            x += w[i] + GAP;
        }
        out[8] = x;
        out
    }
    fn widths(&self) -> [f32; 8] {
        [self.time, self.kind, self.actor, self.ability, self.target, self.health, self.armor, self.power]
    }
}

/// Builds one row: text placed at column positions using each section's leading space.
struct Line<'a> {
    ui: &'a egui::Ui,
    job: LayoutJob,
    x: f32,
}

impl<'a> Line<'a> {
    fn width(&self, text: &str, f: &TextFormat) -> f32 {
        self.ui.painter().layout_no_wrap(text.to_string(), f.font_id.clone(), Color32::WHITE).size().x
    }
    /// `text` cut with "…" to fit `max` points.
    fn fit(&self, text: &str, f: &TextFormat, max: f32) -> (String, f32) {
        let w = self.width(text, f);
        if w <= max || text.chars().count() < 4 {
            return (text.to_string(), w);
        }
        let mut n = ((text.chars().count() as f32) * max / w) as usize;
        loop {
            let t: String = text.chars().take(n.max(1)).collect::<String>().trim_end().to_string() + "…";
            let tw = self.width(&t, f);
            if tw <= max || n <= 1 {
                return (t, tw);
            }
            n -= 1;
        }
    }
    fn put(&mut self, at: f32, text: &str, f: TextFormat, w: f32) {
        let lead = if self.job.text.is_empty() { at.max(0.0) } else { (at - self.x).max(6.0) };
        self.job.append(text, lead, f);
        self.x += lead + w;
    }
    /// Left-aligned in a column `max` wide.
    fn cell(&mut self, at: f32, max: f32, text: &str, f: TextFormat) {
        let (t, w) = self.fit(text, &f, max);
        self.put(at, &t, f, w);
    }
    /// Right-aligned against `right`.
    fn cell_right(&mut self, right: f32, text: &str, f: TextFormat) {
        let w = self.width(text, &f);
        self.put(right - w, text, f, w);
    }
    fn append(&mut self, text: &str, f: TextFormat) {
        let w = self.width(text, &f);
        self.job.append(text, 0.0, f);
        self.x += w;
    }
}

struct CombatRows<'a> {
    rows: &'a [u32],
    win: &'a CombatWindow,
    rs: RowStyle<'a>,
    fonts: &'a ChatFonts,
    tf: &'a TimeFmt,
    cols: Cols,
    show_ids: bool,
    bookmarks: &'a HashSet<u32>,
}

impl<'a> CombatRows<'a> {
    fn style(&self, k: &str) -> theme::ChatStyle {
        theme::style_of(self.rs.palette, k)
    }
    fn f(&self, k: &str) -> TextFormat {
        let st = self.style(k);
        TextFormat {
            font_id: self.fonts.font(st.bold, st.italic),
            color: style::chat_color(st.color32()),
            italics: self.fonts.fake_italic(st.italic),
            ..Default::default()
        }
    }

    fn who_key(&self, name: &str, id: Option<u64>, self_name: &str, kind: CombatKind, is_target: bool) -> &'static str {
        if id.is_none() && name == self_name {
            "@cb:self"
        } else if matches!(kind, CombatKind::AllySupport) || (is_target && kind == CombatKind::YourUtility) {
            "@cb:ally"
        } else if matches!(kind, CombatKind::OtherEffects) {
            "@cb:other"
        } else {
            "@cb:enemy"
        }
    }

    fn build(&self, ui: &egui::Ui, msg: u32, ev: &CombatEvent) -> LayoutJob {
        let store = self.rs.store;
        let m = &store.msgs[msg as usize];
        let self_name = store.character_name(m).unwrap_or("");
        let c = self.cols;
        let x = c.starts();
        let mut line = Line { ui, job: LayoutJob::default(), x: 0.0 };
        line.job.wrap.max_width = f32::INFINITY;
        let dt = time::display_dt(time::utc_of(m.time, m.tz_off), &self.tf.tz);
        let t = time::fmt_time(&dt, &TimeFmt { seconds: true, ..self.tf.clone() });
        line.cell(x[0], c.time, &t, self.f("@cb:time"));
        // Type label as a coloured chip.
        let kc = kind_color(self.rs.palette, ev.kind);
        let mut chip = self.f("@cb:muted");
        chip.font_id = self.fonts.font(true, false);
        chip.font_id.size *= 0.78;
        chip.italics = false;
        chip.color = theme::contrast_text(kc);
        chip.background = kc;
        chip.valign = egui::Align::Center;
        line.cell(x[1], c.kind, &format!(" {} ", ev.kind.short()), chip);
        let num = |line: &mut Line, col: usize, v: i64, sign: &str, key: &str| {
            if v != 0 {
                line.cell_right(x[col] + c.widths()[col], &format!("{sign}{}", fmt_num(v.unsigned_abs() as usize)), self.f(key));
            }
        };
        match ev.kind {
            CombatKind::IndirectDamage | CombatKind::Recovery => {
                line.cell(x[2], c.actor, &ev.actor, self.f("@cb:self"));
                let what = if ev.kind == CombatKind::Recovery { "recovered" } else { "suffered" };
                let mut fm = self.f("@cb:muted");
                fm.italics = self.fonts.fake_italic(true);
                fm.font_id = self.fonts.font(false, true);
                line.cell(x[3], c.ability, what, fm);
                let sign = if ev.kind == CombatKind::Recovery { "+" } else { "−" };
                num(&mut line, 5, ev.amounts.health, sign, "@cb:health");
                num(&mut line, 6, ev.amounts.armor, sign, "@cb:armor");
                num(&mut line, 7, ev.amounts.power, sign, "@cb:power");
            }
            CombatKind::Unparsed => {
                line.cell(x[2], f32::INFINITY, store.text(m), self.f("@cb:muted"));
            }
            _ => {
                let ak = self.who_key(&ev.actor, ev.actor_id, self_name, ev.kind, false);
                line.cell(x[2], c.actor, &with_id(&ev.actor, ev.actor_id, self.show_ids), self.f(ak));
                let ab = if ev.ability.is_empty() { "(attack)" } else { ev.ability.as_str() };
                line.cell(x[3], c.ability, ab, self.f("@cb:ability"));
                let tk = self.who_key(&ev.target, ev.target_id, self_name, ev.kind, true);
                line.cell(x[4], c.target, &with_id(&ev.target, ev.target_id, self.show_ids), self.f(tk));
                num(&mut line, 5, ev.amounts.health, "", "@cb:health");
                num(&mut line, 6, ev.amounts.armor, "", "@cb:armor");
                num(&mut line, 7, ev.amounts.power, "", "@cb:power");
            }
        }
        // Notes: other amounts, no damage, crit, evaded, fatality.
        let mut notes: Vec<(String, &str)> = Vec::new();
        for (k, v) in &ev.amounts.other {
            notes.push((format!("{} {k}", fmt_num(*v as usize)), "@cb:muted"));
        }
        if ev.no_damage {
            notes.push(("no damage".into(), "@cb:muted"));
        }
        if ev.crit {
            notes.push(("CRIT!".into(), "@cb:crit"));
        }
        if ev.evaded {
            notes.push(("EVADED".into(), "@cb:evaded"));
        }
        if ev.fatal {
            notes.push(("☠ FATALITY".into(), "@cb:fatal"));
        }
        for (i, (text, key)) in notes.iter().enumerate() {
            if i == 0 {
                let f = self.f(key);
                let w = line.width(text, &f);
                line.put(x[8], text, f, w);
            } else {
                line.append("   ", self.f("@cb:muted"));
                line.append(text, self.f(key));
            }
        }
        line.job
    }
}

impl<'a> RowSource for CombatRows<'a> {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn id_of(&self, row: usize) -> u64 {
        self.rows[row] as u64
    }
    fn layout(&self, ui: &egui::Ui, row: usize, wrap: f32) -> RowLayout {
        let msg = self.rows[row];
        let job = match self.win.event_for(msg) {
            Some(ev) => self.build(ui, msg, ev),
            None => {
                let m = &self.rs.store.msgs[msg as usize];
                self.rs.build(m, wrap.min(4000.0)).0
            }
        };
        let galley = ui.painter().layout_job(job);
        RowLayout::new(galley)
    }
    fn copy_text(&self, row: usize) -> String {
        let m = &self.rs.store.msgs[self.rows[row] as usize];
        crate::ui::chat_rows::plain_text(self.rs.store, self.tf, m)
    }
    fn decor(&self, row: usize) -> RowDecor {
        let msg = self.rows[row];
        let mut d = RowDecor { bookmarked: self.bookmarks.contains(&msg), ..Default::default() };
        if self.win.dimmed(msg) {
            d.opacity = 0.25;
        }
        d
    }
}

impl App {
    fn combat_parse(&mut self, store: &LogStore) {
        if self.combat.parsed_gen == store.generation {
            return;
        }
        let from = store.changed_since(self.combat.parsed_gen);
        let cut = self.combat.msgs.partition_point(|&m| m < from);
        self.combat.msgs.truncate(cut);
        self.combat.events.truncate(cut);
        for i in from..store.msgs.len() as u32 {
            let m = &store.msgs[i as usize];
            if store.channels.class(m.channel) != ChannelClass::Combat {
                continue;
            }
            let self_name = store.character_name(m).unwrap_or("");
            let ev = combat::parse(store.text(m), self_name, |n| {
                store.names.get(n).map(|id| store.is_player(id)).unwrap_or(false)
            });
            self.combat.msgs.push(i);
            self.combat.events.push(ev);
        }
        self.combat.parsed_gen = store.generation;
        self.combat.rows_sig = 0;
        self.combat.cols = None;
    }

    fn combat_rows(&mut self, store: &LogStore) {
        let sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (
                store.generation,
                &self.combat.enabled,
                self.combat.show_status,
                &self.combat.search,
                &self.settings.character_filter,
            )
                .hash(&mut h);
            h.finish()
        };
        if sig == self.combat.rows_sig {
            return;
        }
        let first = self.combat.rows_sig == 0 && self.combat.view.is_none();
        self.combat.rows_sig = sig;
        let fc = FilterCtx::new(store, &self.settings, None, false);
        let needle = self.combat.search.to_ascii_lowercase();
        let mut counts: HashMap<CombatKind, usize> = HashMap::new();
        let mut totals = Totals::default();
        let mut rows = Vec::new();
        let status_id = store.channels.id_of(crate::model::channel::KEY_STATUS);
        let mut ci = 0usize;
        for i in 0..store.msgs.len() as u32 {
            let m = &store.msgs[i as usize];
            let is_combat = ci < self.combat.msgs.len() && self.combat.msgs[ci] == i;
            if is_combat {
                let ev = &self.combat.events[ci];
                ci += 1;
                if !fc.passes(store, i) {
                    continue;
                }
                *counts.entry(ev.kind).or_default() += 1;
                if !self.combat.enabled.contains(&ev.kind) {
                    continue;
                }
                if !needle.is_empty() && !store.contains_ci(m, needle.as_bytes()) {
                    continue;
                }
                let hit = ev.amounts.health + ev.amounts.armor;
                match ev.kind {
                    CombatKind::DamageDealt => {
                        totals.dealt += hit;
                        if hit > totals.biggest_hit {
                            totals.biggest_hit = hit;
                            totals.biggest_hit_msg = Some(i);
                        }
                        totals.attacks += 1;
                        if ev.crit {
                            totals.crits += 1;
                        }
                        if ev.fatal {
                            totals.kills += 1;
                        }
                    }
                    CombatKind::YourMisses => totals.attacks += 1,
                    CombatKind::DamageTaken => {
                        totals.taken += hit;
                        if hit > totals.biggest_taken {
                            totals.biggest_taken = hit;
                            totals.biggest_taken_msg = Some(i);
                        }
                        if ev.crit {
                            totals.crits_taken += 1;
                        }
                    }
                    CombatKind::AttacksAvoided => totals.evades += 1,
                    CombatKind::IndirectDamage => totals.indirect += ev.amounts.total(),
                    CombatKind::Recovery => totals.recovered += ev.amounts.health,
                    _ => {}
                }
                rows.push(i);
            } else if self.combat.show_status && Some(m.channel) == status_id && fc.passes(store, i) {
                if needle.is_empty() || store.contains_ci(m, needle.as_bytes()) {
                    rows.push(i);
                }
            }
        }
        self.combat.rows = rows;
        self.combat.counts = counts;
        self.combat.totals = totals;
        if first || self.combat.view.is_none() {
            let mut v = ChatView::new("combat-view");
            v.scroll_to_bottom();
            self.combat.view = Some(v);
        }
    }

    /// Column widths from the longest names, abilities and numbers in the log.
    fn combat_cols(&mut self, ui: &egui::Ui, palette: &Palette) -> Cols {
        let sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (
                self.combat.parsed_gen,
                self.settings.combat_show_ids,
                self.chat_fonts.size.to_bits(),
                self.settings.hour12,
                format!("{:?}", self.settings.chat_font),
            )
                .hash(&mut h);
            for k in ["@cb:self", "@cb:enemy", "@cb:ability", "@cb:health"] {
                let st = theme::style_of(palette, k);
                (st.bold, st.italic).hash(&mut h);
            }
            h.finish()
        };
        if let Some((s, c)) = self.combat.cols {
            if s == sig {
                return c;
            }
        }
        let show_ids = self.settings.combat_show_ids;
        let fonts = &self.chat_fonts;
        let font_of = |k: &str| {
            let st = theme::style_of(palette, k);
            fonts.font(st.bold, st.italic)
        };
        let measure = |t: &str, f: egui::FontId| ui.painter().layout_no_wrap(t.to_string(), f, Color32::WHITE).size().x;
        // The few longest strings (by characters) per column, measured properly.
        let longest = |pick: &dyn Fn(&CombatEvent) -> Option<String>, font: egui::FontId, cap: f32| -> f32 {
            let mut top: Vec<String> = Vec::new();
            for ev in &self.combat.events {
                if let Some(s) = pick(ev) {
                    let n = s.chars().count();
                    if top.len() < 6 || n > top.last().map(|t| t.chars().count()).unwrap_or(0) {
                        if !top.contains(&s) {
                            top.push(s);
                            top.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
                            top.truncate(6);
                        }
                    }
                }
            }
            top.iter().map(|t| measure(t, font.clone())).fold(0.0, f32::max).min(cap)
        };
        let actor = longest(
            &|ev| (ev.kind != CombatKind::Unparsed).then(|| with_id(&ev.actor, ev.actor_id, show_ids)),
            font_of("@cb:enemy"),
            300.0,
        );
        let target = longest(
            &|ev| {
                (!matches!(ev.kind, CombatKind::Unparsed | CombatKind::IndirectDamage | CombatKind::Recovery))
                    .then(|| with_id(&ev.target, ev.target_id, show_ids))
            },
            font_of("@cb:enemy"),
            300.0,
        );
        let ability = longest(
            &|ev| (!matches!(ev.kind, CombatKind::Unparsed)).then(|| ev.ability.clone()),
            font_of("@cb:ability"),
            260.0,
        )
        .max(measure("recovered", font_of("@cb:muted")));
        let max_of = |f: &dyn Fn(&CombatEvent) -> i64| self.combat.events.iter().map(f).max().unwrap_or(0);
        let heading_font = fonts::ui_medium(12.5);
        let num_w = |v: i64, k: &str, h: &str| {
            measure(&format!("−{}", fmt_num(v.max(0) as usize)), font_of(k)).max(measure(h, heading_font.clone()))
        };
        let mut chip_font = fonts.font(true, false);
        chip_font.size *= 0.78;
        let kind = CombatKind::ALL.iter().map(|k| measure(&format!(" {} ", k.short()), chip_font.clone())).fold(0.0, f32::max);
        let time = measure(if self.settings.hour12 { "00:00:00 PM" } else { "00:00:00" }, font_of("@cb:time"));
        let cols = Cols {
            time,
            kind,
            actor: actor.max(measure(HEADINGS[2], heading_font.clone())),
            ability: ability.max(measure(HEADINGS[3], heading_font.clone())),
            target: target.max(measure(HEADINGS[4], heading_font.clone())),
            health: num_w(max_of(&|e| e.amounts.health), "@cb:health", HEADINGS[5]),
            armor: num_w(max_of(&|e| e.amounts.armor), "@cb:armor", HEADINGS[6]),
            power: num_w(max_of(&|e| e.amounts.power), "@cb:power", HEADINGS[7]),
        };
        self.combat.cols = Some((sig, cols));
        cols
    }

    pub fn combat_ui(&mut self, ui: &mut egui::Ui, store: &LogStore) {
        let now = ui.input(|i| i.time);
        self.combat_parse(store);
        self.combat_rows(store);
        let tf = self.time_fmt();
        let palette = self.palette().clone();
        if std::mem::take(&mut self.combat.demo_focus) {
            let ev = self.combat.events.iter().rev().find(|e| e.kind == CombatKind::DamageDealt && e.target_id.is_some());
            self.combat.focus_enemy = ev.and_then(other_party).map(|(n, id)| (n.to_string(), id));
        }

        egui::Panel::left("combat-filters")
            .resizable(true)
            .default_size(290.0)
            .frame(egui::Frame::new().fill(style::t().bg_panel).inner_margin(egui::Margin::same(12)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    style::heading(ui, "Event types");
                    ui.add_space(4.0);
                    for k in CombatKind::ALL {
                        let count = self.combat.counts.get(&k).copied().unwrap_or(0);
                        if count == 0 && k == CombatKind::Unparsed {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            let mut on = self.combat.enabled.contains(&k);
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2, kind_color(&palette, k));
                            if style::checkbox(ui, &mut on, k.label()).changed() {
                                if on {
                                    self.combat.enabled.insert(k);
                                } else {
                                    self.combat.enabled.remove(&k);
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(style::subtle(fmt_num(count)));
                            });
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("All").clicked() {
                            self.combat.enabled = CombatKind::ALL.iter().copied().collect();
                        }
                        if ui.small_button("None").clicked() {
                            self.combat.enabled.clear();
                        }
                        if ui.small_button("Only mine").clicked() {
                            self.combat.enabled =
                                [CombatKind::DamageDealt, CombatKind::YourMisses, CombatKind::YourUtility].into_iter().collect();
                        }
                        if ui.small_button("Incoming").clicked() {
                            self.combat.enabled =
                                [CombatKind::DamageTaken, CombatKind::AttacksAvoided, CombatKind::IndirectDamage]
                                    .into_iter()
                                    .collect();
                        }
                    });
                    ui.add_space(8.0);
                    ui.separator();
                    style::checkbox(ui, &mut self.combat.show_status, "Show Status messages")
                        .on_hover_text("Interleave [Status] lines such as XP gains, loot and \"X is Off-Guard!\"");
                    if style::checkbox(ui, &mut self.settings.combat_show_ids, "Show enemy IDs")
                        .on_hover_text("Show each enemy's #ID, e.g. Panther #2819160, to tell enemies with the same name apart")
                        .changed()
                    {
                        self.settings_dirty = true;
                    }
                    ui.add_space(8.0);
                    ui.label(style::subtle(
                        "Right-click a line to dim every other enemy or ability. The game only logs combat that involves your character, so pets' own attacks are not recorded. Heals and buffs from pets, summons and objects appear under \"Pets, summons & NPC effects\".",
                    ));
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(style::t().bg_chat)).show(ui, |ui| {
            let mut jump_row = None;
            let mut jump_msg: Option<u32> = None;
            let pc = |k: &str| style::chat_color(theme::style_of(&palette, k).color32());
            egui::Frame::new().fill(style::t().bg_raised).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("⚔ Combat log").font(fonts::ui_bold(17.0)).color(style::t().heading));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.combat.search)
                            .hint_text("Filter (enemy, ability, …)")
                            .desired_width(220.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        jump_row = super::date_jump_ui(
                            ui,
                            &mut self.combat.date,
                            "combat-date",
                            store,
                            &self.combat.rows,
                            &tf.tz,
                        );
                    });
                });
                let t = self.combat.totals.clone();
                ui.horizontal_wrapped(|ui| {
                    stat(ui, "Damage dealt", &fmt_num(t.dealt.max(0) as usize), kind_color(&palette, CombatKind::DamageDealt), false);
                    stat(ui, "Kills", &fmt_num(t.kills), pc("@cb:fatal"), false);
                    if stat(ui, "Biggest hit", &fmt_num(t.biggest_hit.max(0) as usize), pc("@cb:crit"), t.biggest_hit_msg.is_some())
                        .on_hover_text("Click to show this hit")
                        .clicked()
                    {
                        jump_msg = t.biggest_hit_msg;
                    }
                    stat(ui, "Damage taken", &fmt_num(t.taken.max(0) as usize), kind_color(&palette, CombatKind::DamageTaken), false);
                    stat(ui, "Crits taken", &fmt_num(t.crits_taken), pc("@cb:crit"), false);
                    if stat(
                        ui,
                        "Biggest hit taken",
                        &fmt_num(t.biggest_taken.max(0) as usize),
                        kind_color(&palette, CombatKind::DamageTaken),
                        t.biggest_taken_msg.is_some(),
                    )
                    .on_hover_text("Click to show this hit")
                    .clicked()
                    {
                        jump_msg = t.biggest_taken_msg;
                    }
                    stat(ui, "Indirect", &fmt_num(t.indirect.max(0) as usize), kind_color(&palette, CombatKind::IndirectDamage), false);
                    stat(ui, "Avoided", &fmt_num(t.evades), kind_color(&palette, CombatKind::AttacksAvoided), false);
                    stat(ui, "Health recovered", &fmt_num(t.recovered.max(0) as usize), kind_color(&palette, CombatKind::Recovery), false);
                    stat(ui, "Rows", &fmt_num(self.combat.rows.len()), style::t().text_dim, false);
                });
                // Active "dim everything else" filters.
                if self.combat.focus_enemy.is_some() || self.combat.focus_ability.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(style::subtle("Dimming everything except:"));
                        let th = style::t();
                        if let Some((n, id)) = self.combat.focus_enemy.clone() {
                            if style::chip(ui, &with_id(&n, id, true), th.chip_neutral, th.text).on_hover_text("Stop dimming").clicked() {
                                self.combat.focus_enemy = None;
                            }
                        }
                        if let Some(a) = self.combat.focus_ability.clone() {
                            if style::chip(ui, &a, th.chip_neutral, th.text).on_hover_text("Stop dimming").clicked() {
                                self.combat.focus_ability = None;
                            }
                        }
                    });
                }
            });
            let cols = self.combat_cols(ui, &palette);
            let rows = std::mem::take(&mut self.combat.rows);
            let mut view = self.combat.view.take().unwrap_or_else(|| ChatView::new("combat-view"));
            if std::mem::take(&mut self.latest_request) {
                view.scroll_to_bottom();
            }
            if let Some(r) = jump_row {
                view.jump_to(r, Some(rows[r] as u64), now);
            }
            if let Some(m) = jump_msg {
                if let Ok(r) = rows.binary_search(&m) {
                    view.jump_to(r, Some(m as u64), now);
                    view.select_single(m as u64);
                }
            }
            // Column headings (painted once the list has scrolled sideways this frame).
            let (head_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
            let mut menu_focus: Option<(Option<Party>, Option<String>)> = None;
            {
                let rs = RowStyle {
                    store,
                    palette: &palette,
                    fonts: &self.chat_fonts,
                    timefmt: &tf,
                    show_timestamps: true,
                    show_channels: true,
                    json_summary: true,
                    colourise: self.settings.colourise_by_channel,
                    event_viewer: false,
                };
                let src = CombatRows {
                    rows: &rows,
                    win: &self.combat,
                    rs,
                    fonts: &self.chat_fonts,
                    tf: &tf,
                    cols,
                    show_ids: self.settings.combat_show_ids,
                    bookmarks: &self.bookmark_set,
                };
                let mut opts = self.view_opts("No combat events match");
                opts.wrap = false;
                let empty = BTreeSet::new();
                let mut actions = Vec::new();
                let bms = &self.bookmark_set;
                let drop_item = self.drop_item_name();
                let win = &self.combat;
                let show_ids = self.settings.combat_show_ids;
                let res = view.show(ui, &src, &opts, &mut |ui, row| {
                    let msg = rows[row];
                    if let Some(ev) = win.event_for(msg) {
                        let party = other_party(ev).map(|(n, id)| (n.to_string(), id));
                        let mut any = false;
                        if let Some((n, id)) = &party {
                            ui.label(
                                RichText::new(with_id(n, *id, true)).font(fonts::ui_bold(14.0)).color(style::t().heading),
                            );
                            let on = win.focus_enemy.as_ref() == Some(&(n.clone(), *id));
                            let label = if on { "Stop dimming other enemies".to_string() } else { "Dim other enemies".to_string() };
                            let tip = if id.is_some() && !show_ids {
                                format!("Only this {n} (#{}) stays bright", id.unwrap_or(0))
                            } else {
                                format!("Only {} stays bright", with_id(n, *id, true))
                            };
                            if ui.add(style::menu_item("◑", label)).on_hover_text(tip).clicked() {
                                menu_focus = Some((if on { None } else { Some((n.clone(), *id)) }, win.focus_ability.clone()));
                                ui.close();
                            }
                            any = true;
                        }
                        if !ev.ability.is_empty() {
                            let on = win.focus_ability.as_deref() == Some(ev.ability.as_str());
                            let label = if on {
                                "Stop dimming other abilities".to_string()
                            } else {
                                format!("Dim abilities other than {}", ev.ability)
                            };
                            if ui.add(style::menu_item("◑", label)).clicked() {
                                menu_focus =
                                    Some((win.focus_enemy.clone(), if on { None } else { Some(ev.ability.clone()) }));
                                ui.close();
                            }
                            any = true;
                        }
                        if any {
                            ui.separator();
                        }
                    }
                    let st = MenuState {
                        highlighted: &[],
                        hidden_in_tab: &empty,
                        dimmed_channels: &empty,
                        bookmarked: bms.contains(&msg),
                        drop_item: drop_item.as_deref(),
                    };
                    message_menu(ui, store, msg, MenuCaps { tab: false, jump: true }, &st, &mut actions);
                });
                self.actions.extend(actions);
                self.note_view(&res, now);
            }
            if let Some((e, a)) = menu_focus {
                self.combat.focus_enemy = e;
                self.combat.focus_ability = a;
            }
            // Headings line up with the columns (the list scrolls sideways when it's too wide).
            let th = style::t();
            let p = ui.painter_at(head_rect);
            p.rect_filled(head_rect, 0, style::mix(th.bg_chat, th.bg_bar, 0.6));
            p.line_segment(
                [head_rect.left_bottom(), head_rect.right_bottom()],
                egui::Stroke::new(1.0, th.border),
            );
            let left = head_rect.left() + crate::ui::chat_view::ViewOpts::default().pad_left - view.x_offset();
            let starts = cols.starts();
            let widths = cols.widths();
            let hcol = pc("@cb:muted");
            for (i, h) in HEADINGS.iter().enumerate() {
                let right_aligned = (5..8).contains(&i);
                let (x, align) =
                    if right_aligned { (left + starts[i] + widths[i], egui::Align2::RIGHT_CENTER) } else { (left + starts[i], egui::Align2::LEFT_CENTER) };
                p.text(egui::pos2(x, head_rect.center().y), align, *h, fonts::ui_medium(12.5), hcol);
            }
            self.combat.rows = rows;
            self.combat.view = Some(view);
        });
    }
}

/// A figure above the combat log; `clickable` ones jump to the event.
fn stat(ui: &mut egui::Ui, label: &str, value: &str, col: Color32, clickable: bool) -> egui::Response {
    let th = style::t();
    let r = egui::Frame::new()
        .fill(style::mix(th.bg_raised, th.bg_chat, 0.4))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(value).font(fonts::ui_bold(15.0)).color(col));
                let l = if clickable { format!("{label}  ⏵") } else { label.to_string() };
                ui.label(RichText::new(l).size(11.0).color(th.text_dim));
            });
        });
    if !clickable {
        return r.response;
    }
    let resp = ui.interact(r.response.rect, ui.scope_id().with(("stat", label)), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_stroke(r.response.rect, 6, egui::Stroke::new(1.0, th.accent_dim), egui::StrokeKind::Inside);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
