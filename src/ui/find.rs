//! Find-in-view (Ctrl+F): substring or fuzzy, with next/previous navigation.

use crate::model::store::LogStore;
use crate::ui::chat_rows::FindHighlight;
use crate::ui::style;
use crate::util::fuzzy::FuzzyPattern;
use egui::{Key, RichText};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, RwLock};

#[derive(Clone, Debug, PartialEq)]
struct Sig {
    text: String,
    fuzzy: bool,
    rows: usize,
    first_row: u32,
    generation: u64,
    sens: u32,
}

#[derive(Default)]
pub struct FindState {
    pub open: bool,
    pub text: String,
    pub fuzzy: bool,
    pub matches: Vec<usize>,
    pub current: Option<usize>,
    sig: Option<Sig>,
    pending: Option<(Receiver<Vec<usize>>, Sig)>,
    pub focus_request: bool,
    pub busy: bool,
}

pub enum FindNav {
    None,
    Goto(usize),
    Close,
}

/// Rows (positions in `rows`) whose text matches `q` allowing typos.
pub fn fuzzy_rows(store: &LogStore, rows: &[u32], q: &str, sensitivity: f32) -> Vec<usize> {
    let pat = FuzzyPattern::new(q, sensitivity);
    if pat.is_empty() {
        return Vec::new();
    }
    rows.iter()
        .enumerate()
        .filter(|(_, m)| store.msgs.get(**m as usize).map(|msg| pat.is_match(store.search_text(msg))).unwrap_or(false))
        .map(|(i, _)| i)
        .collect()
}

pub fn substring_rows(store: &LogStore, rows: &[u32], q: &str) -> Vec<usize> {
    let needle = q.as_bytes().to_ascii_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let finder = memchr::memmem::Finder::new(&needle);
    let mut out = Vec::new();
    for (i, &m) in rows.iter().enumerate() {
        let Some(msg) = store.msgs.get(m as usize) else { continue };
        let f = &store.files[msg.file as usize];
        let s = if msg.head.1 > msg.head.0 { msg.head.0 } else { msg.text.0 };
        let (s, e) = ((s.max(msg.start)) as usize, (msg.end as usize).min(f.lower.len()));
        if s < e && finder.find(&f.lower[s..e]).is_some() {
            out.push(i);
        }
    }
    out
}

impl FindState {
    pub fn highlight(&self, sensitivity: f32) -> Option<FindHighlight> {
        if !self.open || self.text.trim().is_empty() {
            return None;
        }
        Some(if self.fuzzy {
            FindHighlight::Fuzzy(FuzzyPattern::new(&self.text, sensitivity))
        } else {
            FindHighlight::Substring(self.text.clone())
        })
    }

    pub fn current_row(&self) -> Option<usize> {
        self.current.and_then(|c| self.matches.get(c).copied())
    }

    pub fn open_and_focus(&mut self) {
        self.open = true;
        self.focus_request = true;
    }

    /// Recompute matches if the query or the rows changed. Returns true when results changed.
    pub fn update(
        &mut self,
        store: &Arc<RwLock<LogStore>>,
        guard: &LogStore,
        rows: &[u32],
        sensitivity: f32,
        ctx: &egui::Context,
    ) -> bool {
        let mut changed = false;
        if let Some((rx, sig)) = &self.pending {
            if let Ok(res) = rx.try_recv() {
                self.matches = res;
                self.sig = Some(sig.clone());
                self.pending = None;
                self.busy = false;
                self.current = if self.matches.is_empty() { None } else { Some(self.matches.len() - 1) };
                changed = true;
            }
        }
        if !self.open || self.text.trim().is_empty() {
            if !self.matches.is_empty() {
                self.matches.clear();
                self.current = None;
                changed = true;
            }
            self.sig = None;
            return changed;
        }
        let sig = Sig {
            text: self.text.clone(),
            fuzzy: self.fuzzy,
            rows: rows.len(),
            first_row: rows.first().copied().unwrap_or(0),
            generation: guard.generation,
            sens: (sensitivity * 100.0) as u32,
        };
        if self.sig.as_ref() == Some(&sig) || self.pending.as_ref().map(|p| &p.1) == Some(&sig) {
            return changed;
        }
        if self.fuzzy {
            let (tx, rx) = channel();
            let store = store.clone();
            let rows = rows.to_vec();
            let q = self.text.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let res = match store.read() {
                    Ok(s) => fuzzy_rows(&s, &rows, &q, sensitivity),
                    Err(_) => Vec::new(),
                };
                let _ = tx.send(res);
                ctx.request_repaint();
            });
            self.pending = Some((rx, sig));
            self.busy = true;
        } else {
            let prev_current_row = self.current_row();
            self.matches = substring_rows(guard, rows, &self.text);
            self.sig = Some(sig);
            self.current = if self.matches.is_empty() {
                None
            } else {
                match prev_current_row {
                    Some(r) => Some(self.matches.partition_point(|&m| m < r).min(self.matches.len() - 1)),
                    None => Some(self.matches.len() - 1),
                }
            };
            changed = true;
        }
        changed
    }

    pub fn next(&mut self) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        let c = match self.current {
            Some(c) => (c + 1) % self.matches.len(),
            None => 0,
        };
        self.current = Some(c);
        self.current_row()
    }

    pub fn prev(&mut self) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        let c = match self.current {
            Some(0) | None => self.matches.len() - 1,
            Some(c) => c - 1,
        };
        self.current = Some(c);
        self.current_row()
    }

    /// The find bar. `label` describes the scope.
    pub fn bar_ui(&mut self, ui: &mut egui::Ui, label: &str) -> FindNav {
        let mut nav = FindNav::None;
        if !self.open {
            return nav;
        }
        egui::Frame::new().fill(style::t().bg_raised).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("🔎").color(style::t().accent));
                let te = egui::TextEdit::singleline(&mut self.text)
                    .hint_text(format!("Find in {label}…"))
                    .desired_width(280.0);
                let r = ui.add(te);
                if self.focus_request {
                    r.request_focus();
                    self.focus_request = false;
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if enter {
                    let shift = ui.input(|i| i.modifiers.shift);
                    // Enter = older match (upwards), Shift+Enter = newer.
                    if let Some(row) = if shift { self.next() } else { self.prev() } {
                        nav = FindNav::Goto(row);
                    }
                    r.request_focus();
                }
                if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    nav = FindNav::Close;
                }
                style::checkbox(ui, &mut self.fuzzy, "Fuzzy")
                    .on_hover_text("Tolerate typos in each word (sensitivity in Settings → Search)");
                let count = if self.busy {
                    "searching…".to_string()
                } else if self.text.trim().is_empty() {
                    String::new()
                } else if self.matches.is_empty() {
                    "no matches".to_string()
                } else {
                    format!("{} / {}", self.current.map(|c| c + 1).unwrap_or(0), self.matches.len())
                };
                ui.label(style::subtle(count));
                if ui.button("⏶").on_hover_text("Previous (older) match — Enter").clicked() {
                    if let Some(row) = self.prev() {
                        nav = FindNav::Goto(row);
                    }
                }
                if ui.button("⏷").on_hover_text("Next (newer) match — Shift+Enter").clicked() {
                    if let Some(row) = self.next() {
                        nav = FindNav::Goto(row);
                    }
                }
                if ui.button("✖").on_hover_text("Close (Esc)").clicked() {
                    nav = FindNav::Close;
                }
            });
        });
        if matches!(nav, FindNav::Close) {
            self.open = false;
            self.matches.clear();
            self.current = None;
            self.sig = None;
        }
        nav
    }
}
