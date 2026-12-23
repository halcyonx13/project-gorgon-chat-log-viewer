//! A virtualised, variable-row-height list that can scroll smoothly through millions of rows.
//!
//! Scroll position is kept as an *anchor*: the row at the top of the viewport plus how many
//! pixels of it are scrolled out of view. Only rows near the viewport are ever laid out, so
//! the cost per frame is independent of the total number of rows.
//!
//! Rows can be selected by clicking and dragging (Shift+click extends, Ctrl+A selects all) and
//! copied with Ctrl+C or the context menu. Row ids must increase with the row index, so a
//! selection is simply a range of ids and survives rows being appended or filtered.

use crate::settings::LiveAnim;
use egui::epaint::TextShape;
use egui::{Color32, CornerRadius, Galley, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;
use std::sync::Arc;

use super::style::t;

pub struct RowLayout {
    /// Optional separator drawn above the row (e.g. a date heading).
    pub header: Option<Arc<Galley>>,
    pub galley: Arc<Galley>,
    /// Centre the galley and draw rules either side (area changes, logins).
    pub divider: bool,
    /// Extra left indent for the galley.
    pub indent: f32,
    /// Drawn at the left edge, before the indent (line numbers).
    pub gutter: Option<Arc<Galley>>,
}

impl RowLayout {
    pub fn new(galley: Arc<Galley>) -> Self {
        Self { header: None, galley, divider: false, indent: 0.0, gutter: None }
    }

    pub fn with_divider(mut self, divider: bool) -> Self {
        self.divider = divider;
        self
    }
}

pub const HEADER_H: f32 = 30.0;
const ROW_PAD_Y: f32 = 2.0;
const DIVIDER_PAD_Y: f32 = 6.0;
/// Most lines copied at once.
const MAX_COPY: usize = 50_000;

impl RowLayout {
    pub fn height(&self) -> f32 {
        let pad = if self.divider { DIVIDER_PAD_Y } else { ROW_PAD_Y };
        self.galley.size().y + pad * 2.0 + if self.header.is_some() { HEADER_H } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RowDecor {
    pub bg: Option<Color32>,
    pub text_override: Option<Color32>,
    pub opacity: f32,
    pub bookmarked: bool,
    pub current_match: bool,
}

impl Default for RowDecor {
    fn default() -> Self {
        Self { bg: None, text_override: None, opacity: 1.0, bookmarked: false, current_match: false }
    }
}

pub trait RowSource {
    fn len(&self) -> usize;
    /// Stable identifier of the row's content (usually the message index). Must increase
    /// with the row index.
    fn id_of(&self, row: usize) -> u64;
    fn layout(&self, ui: &Ui, row: usize, wrap_width: f32) -> RowLayout;
    fn decor(&self, _row: usize) -> RowDecor {
        RowDecor::default()
    }
    /// Plain text of a row, for copying.
    fn copy_text(&self, _row: usize) -> String {
        String::new()
    }
}

/// First row whose id is `>= id`.
fn lower_bound(src: &dyn RowSource, id: u64) -> usize {
    let (mut lo, mut hi) = (0usize, src.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if src.id_of(mid) < id {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[derive(Clone)]
pub struct ViewOpts {
    pub pad_left: f32,
    pub pad_right: f32,
    pub animations: bool,
    pub empty_text: String,
    pub bg: Color32,
    /// Arrival time (egui time) of rows that should animate in.
    pub fade_in: Option<Arc<HashMap<u64, f64>>>,
    pub live_anim: LiveAnim,
    pub anim_duration: f32,
    /// Keep following new rows while scrolled to the bottom.
    pub auto_scroll: bool,
    /// This view receives Ctrl+C / Ctrl+A.
    pub keyboard: bool,
    /// Wrap long lines (otherwise scroll sideways with Shift + wheel).
    pub wrap: bool,
}

impl Default for ViewOpts {
    fn default() -> Self {
        Self {
            pad_left: 16.0,
            pad_right: 8.0,
            animations: true,
            empty_text: "No messages".into(),
            bg: t().bg_chat,
            fade_in: None,
            live_anim: LiveAnim::GlideFade,
            anim_duration: 0.45,
            auto_scroll: true,
            keyboard: true,
            wrap: true,
        }
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct ViewResult {
    pub hovered_row: Option<usize>,
    pub top_row: Option<usize>,
    pub clicked_row: Option<usize>,
    pub double_clicked_row: Option<usize>,
    pub at_bottom: bool,
    pub visible: (usize, usize),
    /// Rows below the viewport.
    pub newer: usize,
    /// Lines copied this frame (and whether the copy was cut short).
    pub copied: Option<(usize, bool)>,
}

#[derive(Clone)]
pub struct ChatView {
    pub id: Id,
    anchor: usize,
    anchor_off: f32,
    pub follow: bool,
    jump: Option<(usize, JumpAlign)>,
    flash: Option<(u64, f64)>,
    thumb_grab: Option<f32>,
    /// The focused row of the selection (most recently clicked).
    pub selected: Option<u64>,
    /// The other end of a range selection.
    sel_anchor: Option<u64>,
    dragging: bool,
    menu_id: Option<u64>,
    pending_scroll: f32,
    glide: f32,
    last_len: usize,
    last_tail: u64,
    x_off: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JumpAlign {
    Top,
    Center,
}

struct LayoutCache<'a> {
    src: &'a dyn RowSource,
    wrap: f32,
    map: HashMap<usize, RowLayout>,
}

impl<'a> LayoutCache<'a> {
    fn height(&mut self, ui: &Ui, i: usize) -> f32 {
        if !self.map.contains_key(&i) {
            let l = self.src.layout(ui, i, self.wrap);
            self.map.insert(i, l);
        }
        self.map[&i].height()
    }
}

impl ChatView {
    pub fn new(id: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id),
            anchor: 0,
            anchor_off: 0.0,
            follow: true,
            jump: None,
            flash: None,
            thumb_grab: None,
            selected: None,
            sel_anchor: None,
            dragging: false,
            menu_id: None,
            pending_scroll: 0.0,
            glide: 0.0,
            last_len: 0,
            last_tail: 0,
            x_off: 0.0,
        }
    }

    /// Scroll so that `row` is visible (centred) and flash it briefly.
    pub fn jump_to(&mut self, row: usize, flash_id: Option<u64>, now: f64) {
        self.follow = false;
        self.jump = Some((row, JumpAlign::Center));
        if let Some(id) = flash_id {
            self.flash = Some((id, now));
        }
    }

    /// Keep `row` at the top (used to preserve position when the row list is rebuilt).
    pub fn set_top(&mut self, row: usize) {
        self.follow = false;
        self.jump = Some((row, JumpAlign::Top));
    }

    /// How far the list is scrolled sideways (when lines don't wrap).
    pub fn x_offset(&self) -> f32 {
        self.x_off
    }

    pub fn scroll_to_bottom(&mut self) {
        self.follow = true;
        self.jump = None;
        self.glide = 0.0;
    }

    pub fn scroll_to_top(&mut self) {
        self.follow = false;
        self.anchor = 0;
        self.anchor_off = 0.0;
        self.jump = None;
    }

    pub fn top_row(&self) -> usize {
        self.anchor
    }

    /// Select one row (by id).
    pub fn select_single(&mut self, id: u64) {
        self.selected = Some(id);
        self.sel_anchor = None;
    }

    /// Select every row with an id from `a` to `b`.
    pub fn select_range(&mut self, a: u64, b: u64) {
        self.sel_anchor = Some(a);
        self.selected = Some(b);
    }

    /// Selected id range (inclusive).
    pub fn selection(&self) -> Option<(u64, u64)> {
        let f = self.selected?;
        let a = self.sel_anchor.unwrap_or(f);
        Some((a.min(f), a.max(f)))
    }

    fn is_selected(&self, id: u64) -> bool {
        self.selection().map(|(a, b)| id >= a && id <= b).unwrap_or(false)
    }

    /// Selected rows as a half-open row range.
    pub fn selected_rows(&self, src: &dyn RowSource) -> Option<std::ops::Range<usize>> {
        let (a, b) = self.selection()?;
        let lo = lower_bound(src, a);
        let hi = lower_bound(src, b.saturating_add(1));
        (lo < hi).then_some(lo..hi)
    }

    /// Text of the selected rows (at most [`MAX_COPY`] lines), how many lines that is, and
    /// whether it was cut short.
    pub fn selection_text(&self, src: &dyn RowSource) -> Option<(String, usize, bool)> {
        let r = self.selected_rows(src)?;
        let total = r.len();
        let end = r.start + total.min(MAX_COPY);
        let mut out = String::new();
        for i in r.start..end {
            if i > r.start {
                out.push('\n');
            }
            out.push_str(&src.copy_text(i));
        }
        Some((out, end - r.start, total > MAX_COPY))
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        src: &dyn RowSource,
        opts: &ViewOpts,
        menu: &mut dyn FnMut(&mut Ui, usize),
    ) -> ViewResult {
        let mut result = ViewResult::default();
        let th = t();
        let full = ui.available_rect_before_wrap();
        let bar_w = 12.0;
        let view_rect = Rect::from_min_max(full.min, pos2(full.max.x - bar_w, full.max.y));
        let bar_rect = Rect::from_min_max(pos2(full.max.x - bar_w, full.min.y), full.max);
        let resp = ui.interact(view_rect, self.id.with("rows"), Sense::click_and_drag());
        ui.allocate_rect(full, Sense::hover());
        ui.painter().rect_filled(full, CornerRadius::ZERO, opts.bg);
        let n = src.len();
        let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
        if n == 0 {
            ui.painter().text(
                view_rect.center(),
                egui::Align2::CENTER_CENTER,
                &opts.empty_text,
                egui::FontId::proportional(15.0),
                th.text_faint,
            );
            result.at_bottom = true;
            self.last_len = 0;
            return result;
        }
        let h_view = view_rect.height().max(1.0);
        let wrap =
            if opts.wrap { (view_rect.width() - opts.pad_left - opts.pad_right).max(60.0) } else { f32::INFINITY };
        let mut cache = LayoutCache { src, wrap, map: HashMap::new() };

        if self.anchor >= n {
            self.anchor = n - 1;
            self.anchor_off = 0.0;
        }

        // ---- New rows appended since last frame -----------------------------------------------
        let appended = self.last_len > 0
            && n > self.last_len
            && n - self.last_len <= 400
            && src.id_of(self.last_len - 1) == self.last_tail;
        if appended && self.follow {
            if !opts.auto_scroll {
                // Stay where we are: pin the view to the old bottom.
                self.anchor_from_bottom(ui, &mut cache, self.last_len, h_view);
                self.follow = false;
            } else if opts.animations && opts.live_anim.glides() {
                let added: f32 = (self.last_len..n).map(|i| cache.height(ui, i)).sum();
                self.glide = (self.glide + added).min(h_view);
            }
        }
        self.last_len = n;
        self.last_tail = src.id_of(n - 1);

        // ---- Input ------------------------------------------------------------------------------
        let hovered = resp.contains_pointer() || ui.rect_contains_pointer(bar_rect);
        let mut delta = std::mem::take(&mut self.pending_scroll);
        let no_text_focus = ui.ctx().memory(|m| m.focused().is_none());
        if hovered {
            let (scroll, mods) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
            if !mods.command {
                delta += scroll.y;
                if !opts.wrap {
                    self.x_off = (self.x_off - scroll.x).max(0.0);
                }
            }
            if no_text_focus {
                ui.input(|i| {
                    if i.key_pressed(egui::Key::PageUp) {
                        delta += h_view * 0.9;
                    }
                    if i.key_pressed(egui::Key::PageDown) {
                        delta -= h_view * 0.9;
                    }
                    if !i.modifiers.command && i.key_pressed(egui::Key::ArrowUp) {
                        delta += 40.0;
                    }
                    if !i.modifiers.command && i.key_pressed(egui::Key::ArrowDown) {
                        delta -= 40.0;
                    }
                });
                if ui.input(|i| i.key_pressed(egui::Key::Home)) {
                    self.scroll_to_top();
                }
                if ui.input(|i| i.key_pressed(egui::Key::End)) {
                    self.scroll_to_bottom();
                }
            }
        }
        if opts.keyboard && no_text_focus {
            let (copy, select_all) = ui.input_mut(|i| {
                let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
                (copy, i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
            });
            if select_all {
                self.sel_anchor = Some(src.id_of(0));
                self.selected = Some(src.id_of(n - 1));
            }
            if copy {
                if let Some((text, lines, cut)) = self.selection_text(src) {
                    ui.ctx().copy_text(text);
                    result.copied = Some((lines, cut));
                }
            }
        }

        // Drag-selecting past the top or bottom edge scrolls.
        if self.dragging {
            if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
                if p.y < view_rect.top() {
                    delta += ((view_rect.top() - p.y) * 0.6).min(80.0);
                    ui.ctx().request_repaint();
                } else if p.y > view_rect.bottom() {
                    delta -= ((p.y - view_rect.bottom()) * 0.6).min(80.0);
                    ui.ctx().request_repaint();
                }
            }
        }

        if let Some((row, align)) = self.jump.take() {
            let row = row.min(n - 1);
            self.follow = false;
            self.glide = 0.0;
            self.anchor = row;
            self.anchor_off = match align {
                JumpAlign::Top => 0.0,
                JumpAlign::Center => -((h_view - cache.height(ui, row)) * 0.5).max(0.0),
            };
        }

        if self.follow && delta > 0.0 {
            // Leaving the bottom: convert to an anchor first.
            self.anchor_from_bottom(ui, &mut cache, n, h_view);
            self.follow = false;
            self.glide = 0.0;
        }
        if !self.follow {
            self.anchor_off -= delta;
            self.normalise(ui, &mut cache, n);
        }

        // ---- Layout -----------------------------------------------------------------------------
        let mut placed: Vec<(usize, f32, f32)> = Vec::new();
        if !self.follow {
            let mut y = view_rect.top() - self.anchor_off;
            let mut i = self.anchor;
            while i < n && y < view_rect.bottom() {
                let h = cache.height(ui, i);
                placed.push((i, y, h));
                y += h;
                i += 1;
            }
            if i >= n && y <= view_rect.bottom() + 0.5 {
                // Ran out of rows above the bottom edge → we're at the end.
                self.follow = true;
            }
        }
        if self.follow {
            if self.glide > 0.5 {
                self.glide *= (-dt / (opts.anim_duration.max(0.05) / 3.0)).exp();
                ui.ctx().request_repaint();
            } else {
                self.glide = 0.0;
            }
            placed.clear();
            let mut y = view_rect.bottom() + self.glide;
            let mut i = n;
            while i > 0 && y > view_rect.top() {
                i -= 1;
                let h = cache.height(ui, i);
                y -= h;
                placed.push((i, y, h));
            }
            placed.reverse();
            if y > view_rect.top() {
                // Content shorter than the view: start at the top.
                let shift = y - view_rect.top();
                for p in &mut placed {
                    p.1 -= shift;
                }
            }
            if let Some(&(first, fy, _)) = placed.first() {
                self.anchor = first;
                self.anchor_off = (view_rect.top() - fy).max(0.0);
            }
            result.at_bottom = true;
        }

        // ---- Pointer → rows -------------------------------------------------------------------
        let row_at = |p: Pos2, clamp: bool| -> Option<usize> {
            for &(row, y, h) in &placed {
                if p.y >= y && p.y < y + h {
                    return Some(row);
                }
            }
            if clamp {
                if p.y < view_rect.top() {
                    return placed.first().map(|p| p.0);
                }
                return placed.last().map(|p| p.0);
            }
            None
        };
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| view_rect.contains(*p));
        let shift = ui.input(|i| i.modifiers.shift);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(r) = origin.and_then(|p| row_at(p, false)) {
                let id = src.id_of(r);
                if !shift || self.selected.is_none() {
                    self.sel_anchor = Some(id);
                } else if self.sel_anchor.is_none() {
                    self.sel_anchor = self.selected;
                }
                self.selected = Some(id);
                self.dragging = true;
            }
        }
        if self.dragging {
            if ui.input(|i| i.pointer.primary_down()) {
                if let Some(r) = ui.input(|i| i.pointer.latest_pos()).and_then(|p| row_at(p, true)) {
                    self.selected = Some(src.id_of(r));
                }
            } else {
                self.dragging = false;
                if self.sel_anchor == self.selected {
                    self.sel_anchor = None;
                }
            }
        }
        if resp.clicked() {
            if let Some(r) = pointer.and_then(|p| row_at(p, false)) {
                let id = src.id_of(r);
                if shift && self.selected.is_some() {
                    if self.sel_anchor.is_none() {
                        self.sel_anchor = self.selected;
                    }
                    self.selected = Some(id);
                } else {
                    self.select_single(id);
                }
                result.clicked_row = Some(r);
            }
        }
        if resp.double_clicked() {
            result.double_clicked_row = pointer.and_then(|p| row_at(p, false));
        }
        if resp.secondary_clicked() {
            if let Some(r) = pointer.and_then(|p| row_at(p, false)) {
                let id = src.id_of(r);
                if !self.is_selected(id) {
                    self.select_single(id);
                }
                self.menu_id = Some(id);
            }
        }
        result.hovered_row = pointer.and_then(|p| row_at(p, false));

        // ---- Paint ------------------------------------------------------------------------------
        let painter = ui.painter_at(view_rect);
        let flash_alpha = |id: u64| -> f32 {
            match self.flash {
                Some((fid, t0)) if fid == id => {
                    let age = (now - t0) as f32;
                    if age < 1.8 { 1.0 - age / 1.8 } else { 0.0 }
                }
                _ => 0.0,
            }
        };
        let selection = self.selection();
        let single = self.sel_anchor.is_none() || self.sel_anchor == self.selected;
        let mut need_repaint = false;
        let dur = opts.anim_duration.max(0.05);
        let mut max_w: f32 = 0.0;
        for &(row, y, h) in &placed {
            let layout = cache.map.remove(&row).unwrap_or_else(|| src.layout(ui, row, wrap));
            let row_rect = Rect::from_min_size(pos2(view_rect.left(), y), vec2(view_rect.width(), h));
            let mut msg_rect = row_rect;
            if let Some(header) = &layout.header {
                let hr = Rect::from_min_size(row_rect.min, vec2(row_rect.width(), HEADER_H));
                paint_rule_text(&painter, hr, header.clone(), th.accent_dim, 1.0);
                msg_rect.min.y += HEADER_H;
            }
            let id = src.id_of(row);
            let decor = src.decor(row);
            let is_hover = result.hovered_row == Some(row);
            let inner = msg_rect.shrink2(vec2(3.0, 0.0));
            let rr = CornerRadius::same(4);
            if let Some(bg) = decor.bg {
                painter.rect_filled(inner, rr, bg);
            }
            let selected = selection.map(|(a, b)| id >= a && id <= b).unwrap_or(false);
            if selected {
                painter.rect_filled(inner, if single { rr } else { CornerRadius::ZERO }, th.row_select);
                if single {
                    painter.rect_stroke(inner, rr, Stroke::new(1.0, th.attention.gamma_multiply(0.7)), egui::StrokeKind::Inside);
                } else {
                    // A bar down the left edge marks a multi-line selection.
                    let bar = Rect::from_min_max(inner.min, pos2(inner.left() + 3.0, inner.bottom()));
                    painter.rect_filled(bar, CornerRadius::ZERO, th.attention);
                }
            } else if is_hover {
                painter.rect_filled(inner, rr, th.row_hover);
            }
            if decor.current_match {
                painter.rect_stroke(inner, rr, Stroke::new(1.5, th.accent_bright), egui::StrokeKind::Inside);
            }
            let fa = flash_alpha(id);
            if fa > 0.0 {
                let a = if opts.animations { fa } else { 0.6 };
                painter.rect_filled(inner, rr, th.accent_bright.gamma_multiply(a * 0.28));
                painter.rect_stroke(
                    inner,
                    rr,
                    Stroke::new(1.5, th.accent_bright.gamma_multiply(a)),
                    egui::StrokeKind::Inside,
                );
                need_repaint = true;
            }
            if decor.bookmarked {
                let x = inner.left() + 3.0;
                let top = inner.top() + 3.0;
                let pts = vec![
                    pos2(x, top),
                    pos2(x + 7.0, top),
                    pos2(x + 7.0, top + 12.0),
                    pos2(x + 3.5, top + 9.0),
                    pos2(x, top + 12.0),
                ];
                painter.add(egui::Shape::convex_polygon(pts, th.attention, Stroke::NONE));
            }
            let mut opacity = decor.opacity;
            let mut slide = 0.0;
            if opts.animations {
                if let Some(&t0) = opts.fade_in.as_ref().and_then(|f| f.get(&id)) {
                    let age = (now - t0) as f32;
                    if age < dur {
                        let k = (age / dur).clamp(0.0, 1.0);
                        let e = 1.0 - (1.0 - k) * (1.0 - k);
                        match opts.live_anim {
                            LiveAnim::GlideFade | LiveAnim::Fade => opacity *= e,
                            LiveAnim::SlideIn => {
                                opacity *= e;
                                slide = (1.0 - e) * 48.0;
                            }
                            LiveAnim::Glow => {
                                painter.rect_filled(inner, rr, th.accent.gamma_multiply((1.0 - k) * 0.45));
                            }
                            LiveAnim::Glide | LiveAnim::None => {}
                        }
                        need_repaint = true;
                    }
                }
            }
            let galley = layout.galley.clone();
            max_w = max_w.max(galley.size().x + layout.indent);
            if layout.divider {
                let r = Rect::from_min_max(
                    pos2(msg_rect.left() + opts.pad_left, msg_rect.top()),
                    pos2(msg_rect.right() - opts.pad_right, msg_rect.bottom()),
                );
                paint_rule_text(&painter, r, galley, th.border_strong, opacity);
            } else {
                let left = msg_rect.left() + opts.pad_left;
                if let Some(g) = &layout.gutter {
                    let mut shape = TextShape::new(pos2(left, msg_rect.top() + ROW_PAD_Y), g.clone(), th.text_faint);
                    shape.opacity_factor = opacity;
                    painter.add(shape);
                }
                let pos = pos2(left + layout.indent + slide - self.x_off, msg_rect.top() + ROW_PAD_Y);
                let mut shape = TextShape::new(pos, galley, th.text);
                shape.override_text_color = decor.text_override;
                shape.opacity_factor = opacity;
                if layout.gutter.is_some() || self.x_off > 0.0 {
                    let clip = Rect::from_min_max(pos2(left + layout.indent - 2.0, view_rect.top()), view_rect.max);
                    painter.with_clip_rect(clip.intersect(view_rect)).add(shape);
                } else {
                    painter.add(shape);
                }
            }
        }
        if opts.wrap {
            self.x_off = 0.0;
        } else {
            let max_off = (max_w - (view_rect.width() - opts.pad_left - opts.pad_right)).max(0.0);
            self.x_off = self.x_off.min(max_off);
        }
        if need_repaint {
            ui.ctx().request_repaint();
        }
        result.top_row = placed.iter().find(|(_, y, _)| *y + 2.0 >= view_rect.top()).or(placed.first()).map(|p| p.0);
        result.visible = (placed.first().map(|p| p.0).unwrap_or(0), placed.last().map(|p| p.0).unwrap_or(0));
        let last_fully = placed
            .iter()
            .rev()
            .find(|(_, y, h)| y + h <= view_rect.bottom() + 1.0)
            .map(|p| p.0)
            .unwrap_or(result.visible.1);
        result.newer = if result.at_bottom { 0 } else { n.saturating_sub(last_fully + 1) };

        // ---- Context menu ---------------------------------------------------------------------
        let menu_row = self.menu_id.map(|id| lower_bound(src, id)).filter(|&r| r < n);
        let sel_count = self.selected_rows(src).map(|r| r.len()).unwrap_or(0);
        let mut copy_sel = false;
        if let Some(row) = menu_row {
            resp.context_menu(|ui| {
                if sel_count > 1 {
                    let label = format!("Copy {} selected lines", crate::app::fmt_num(sel_count));
                    if ui.add(super::style::menu_item("📋", label).shortcut_text("Ctrl+C")).clicked() {
                        copy_sel = true;
                        ui.close();
                    }
                    ui.separator();
                }
                menu(ui, row);
            });
        }
        if copy_sel {
            if let Some((text, lines, cut)) = self.selection_text(src) {
                ui.ctx().copy_text(text);
                result.copied = Some((lines, cut));
            }
        }

        // ---- Scrollbar --------------------------------------------------------------------------
        let visible_count = placed.len().max(1);
        self.paint_scrollbar(ui, bar_rect, n, visible_count, &mut cache, h_view);
        result
    }

    fn normalise(&mut self, ui: &Ui, cache: &mut LayoutCache, n: usize) {
        while self.anchor_off < 0.0 {
            if self.anchor == 0 {
                self.anchor_off = 0.0;
                break;
            }
            self.anchor -= 1;
            self.anchor_off += cache.height(ui, self.anchor);
        }
        loop {
            let h = cache.height(ui, self.anchor);
            if self.anchor_off >= h && self.anchor + 1 < n {
                self.anchor_off -= h;
                self.anchor += 1;
            } else {
                break;
            }
        }
    }

    fn anchor_from_bottom(&mut self, ui: &Ui, cache: &mut LayoutCache, n: usize, h_view: f32) {
        let mut y = h_view;
        let mut i = n;
        while i > 0 && y > 0.0 {
            i -= 1;
            y -= cache.height(ui, i);
        }
        self.anchor = i;
        self.anchor_off = (-y).max(0.0);
    }

    fn paint_scrollbar(
        &mut self,
        ui: &mut Ui,
        bar: Rect,
        n: usize,
        visible: usize,
        cache: &mut LayoutCache,
        h_view: f32,
    ) {
        let th = t();
        let painter = ui.painter();
        painter.rect_filled(bar, CornerRadius::ZERO, th.scroll_track);
        let track = bar.shrink2(vec2(2.5, 3.0));
        let max_top = (n.saturating_sub(visible)).max(1) as f32;
        let ah = cache.height(ui, self.anchor).max(1.0);
        let pos = self.anchor as f32 + (self.anchor_off / ah).clamp(0.0, 1.0);
        let mut f = if self.follow { 1.0 } else { (pos / max_top).clamp(0.0, 1.0) };
        if n <= visible {
            f = 0.0;
        }
        let ratio = (visible as f32 / n as f32).clamp(0.0, 1.0);
        let thumb_h = (track.height() * ratio).max(28.0).min(track.height());
        let travel = (track.height() - thumb_h).max(1.0);
        let thumb = Rect::from_min_size(pos2(track.left(), track.top() + f * travel), vec2(track.width(), thumb_h));
        let resp = ui.interact(bar, self.id.with("scrollbar"), Sense::click_and_drag());
        let pointer = resp.interact_pointer_pos();
        if resp.drag_started() {
            if let Some(p) = pointer {
                self.thumb_grab = Some(if thumb.contains(p) { p.y - thumb.top() } else { thumb_h * 0.5 });
            }
        }
        if resp.dragged() {
            if let (Some(p), Some(g)) = (pointer, self.thumb_grab) {
                let nf = ((p.y - g - track.top()) / travel).clamp(0.0, 1.0);
                self.set_fraction(nf, n, max_top, ui, cache);
            }
        } else if resp.clicked() {
            if let Some(p) = pointer {
                if p.y < thumb.top() {
                    self.pending_scroll += h_view * 0.9;
                } else if p.y > thumb.bottom() {
                    self.pending_scroll -= h_view * 0.9;
                }
                ui.ctx().request_repaint();
            }
        }
        if resp.drag_stopped() {
            self.thumb_grab = None;
        }
        let active = resp.dragged() || resp.hovered();
        let col = if active { th.accent } else { th.scroll_thumb };
        ui.painter().rect_filled(thumb, CornerRadius::same(4), col);
    }

    fn set_fraction(&mut self, f: f32, n: usize, max_top: f32, ui: &Ui, cache: &mut LayoutCache) {
        if f >= 0.999 {
            self.follow = true;
            return;
        }
        self.follow = false;
        self.glide = 0.0;
        let pos = f * max_top;
        let row = (pos.floor() as usize).min(n - 1);
        let frac = pos - row as f32;
        self.anchor = row;
        self.anchor_off = frac * cache.height(ui, row);
    }
}

/// Draw `galley` centred in `rect` with horizontal rules on both sides.
pub fn paint_rule_text(painter: &egui::Painter, rect: Rect, galley: Arc<Galley>, rule: Color32, opacity: f32) {
    let gs = galley.size();
    let cx = rect.center().x;
    let cy = rect.center().y;
    let pos = Pos2::new(cx - gs.x * 0.5, cy - gs.y * 0.5);
    let gap = 12.0;
    let col = rule.gamma_multiply(opacity);
    if gs.x + gap * 2.0 < rect.width() {
        painter.line_segment([pos2(rect.left() + 4.0, cy), pos2(pos.x - gap, cy)], Stroke::new(1.0, col));
        painter.line_segment([pos2(pos.x + gs.x + gap, cy), pos2(rect.right() - 4.0, cy)], Stroke::new(1.0, col));
    }
    let mut shape = TextShape::new(pos, galley, t().text_dim);
    shape.opacity_factor = opacity;
    painter.add(shape);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rows(Vec<u64>);
    impl RowSource for Rows {
        fn len(&self) -> usize {
            self.0.len()
        }
        fn id_of(&self, r: usize) -> u64 {
            self.0[r]
        }
        fn layout(&self, _ui: &Ui, _row: usize, _w: f32) -> RowLayout {
            unreachable!()
        }
        fn copy_text(&self, r: usize) -> String {
            format!("line {}", self.0[r])
        }
    }

    #[test]
    fn selection_is_a_range_of_ids() {
        let src = Rows(vec![2, 5, 9, 12, 20]);
        let mut v = ChatView::new("t");
        assert!(v.selection_text(&src).is_none());
        // Dragged upwards: anchor below the focus.
        v.select_range(12, 5);
        assert_eq!(v.selected_rows(&src), Some(1..4));
        let (text, n, cut) = v.selection_text(&src).unwrap();
        assert_eq!(text, "line 5\nline 9\nline 12");
        assert_eq!((n, cut), (3, false));
        // The selection survives rows being filtered out or appended.
        let src2 = Rows(vec![5, 12, 20, 25]);
        assert_eq!(v.selected_rows(&src2), Some(0..2));
        v.select_single(20);
        assert_eq!(v.selection_text(&src).unwrap().0, "line 20");
    }
}
