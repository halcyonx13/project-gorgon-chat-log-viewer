//! Turning messages into styled text (egui `LayoutJob`s) that mimic the in-game chat window.

use crate::model::channel::ChannelClass;
use crate::model::json_event;
use crate::model::parser::{flags, iter_links};
use crate::model::store::{LogStore, Message};
use crate::theme::{self, ChatStyle, Palette};
use crate::ui::fonts::ChatFonts;
use crate::util::time::{self, TimeFmt};
use egui::text::{LayoutJob, LayoutSection, TextFormat};
use egui::{Color32, Stroke};

pub struct RowStyle<'a> {
    pub store: &'a LogStore,
    pub palette: &'a Palette,
    pub fonts: &'a ChatFonts,
    pub timefmt: &'a TimeFmt,
    pub show_timestamps: bool,
    pub show_channels: bool,
    /// Render `[JSON:*]` lines as a readable summary instead of raw JSON.
    pub json_summary: bool,
    /// Give every part of a line its channel's hue.
    pub colourise: bool,
    /// Use the event viewer's colours for `[JSON:*]` lines.
    pub event_viewer: bool,
}

/// Find-in-view highlighting.
#[derive(Clone, Debug)]
pub enum FindHighlight {
    Substring(String),
    Fuzzy(crate::util::fuzzy::FuzzyPattern),
    /// Several plain words (global search terms).
    Terms(Vec<String>),
}

impl<'a> RowStyle<'a> {
    pub fn fmt(&self, st: &ChatStyle) -> TextFormat {
        TextFormat {
            font_id: self.fonts.font(st.bold, st.italic),
            color: crate::ui::style::chat_color(st.color32()),
            italics: self.fonts.fake_italic(st.italic),
            ..Default::default()
        }
    }

    /// [`Self::fmt`], tinted with the channel's hue when lines are colourised by channel.
    fn fmt_in(&self, st: &ChatStyle, channel: Option<Color32>) -> TextFormat {
        let mut f = self.fmt(st);
        if let (true, Some(ch)) = (self.colourise, channel) {
            f.color = crate::ui::style::chat_color(theme::colourise(st.color32(), ch));
        }
        f
    }

    pub fn style(&self, key: &str) -> ChatStyle {
        theme::style_of(self.palette, key)
    }

    /// Build the job for one message. Returns the job and the byte offset where the
    /// searchable content begins (after timestamp and channel tag).
    pub fn build(&self, m: &Message, wrap: f32) -> (LayoutJob, usize) {
        let s = self.store;
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap.max(40.0);
        let class = s.class(m);
        let key = s.channel_key(m);
        let ev_viewer = self.event_viewer && class == ChannelClass::Json;
        let ch_style = if ev_viewer {
            self.style(theme::event_key(s.event_name(m).unwrap_or("")))
        } else {
            self.style(key)
        };
        // Hue for "colourise lines by channel" (not for login / area lines).
        let hue = (class != ChannelClass::System && !ev_viewer).then(|| ch_style.color32());

        if self.show_timestamps {
            let utc = time::utc_of(m.time, m.tz_off);
            let dt = time::display_dt(utc, &self.timefmt.tz);
            let mut t = time::fmt_time(&dt, self.timefmt);
            if !self.timefmt.hour12 {
                t.push(':');
            }
            t.push(' ');
            let ts = if ev_viewer { "@ev:time" } else { theme::K_TIMESTAMP };
            job.append(&t, 0.0, self.fmt_in(&self.style(ts), hue));
        }
        if self.show_channels && class != ChannelClass::System {
            let tag = if class == ChannelClass::Json {
                format!("[{}] ", s.event_name(m).unwrap_or("JSON"))
            } else {
                format!("[{}] ", s.channels.tag(m.channel))
            };
            let tag_style = if ev_viewer {
                self.style("@ev:tag")
            } else {
                self.palette.get(theme::K_TAG).copied().unwrap_or(ch_style)
            };
            let mut f = self.fmt_in(&tag_style, hue);
            f.font_id = self.fonts.font(false, false);
            f.italics = false;
            job.append(&tag, 0.0, f);
        }
        let content_start = job.text.len();

        let text_fmt = self.fmt_in(&ch_style, hue);
        match class {
            ChannelClass::Chat | ChannelClass::Tell | ChannelClass::Npc if m.head.1 > m.head.0 => {
                let head = s.head(m);
                let (prefix, name) = if let Some(n) = head.strip_prefix("-SYSTEM- ") {
                    ("-SYSTEM- ", n)
                } else if let Some(n) = head.strip_prefix("-ADMIN- ") {
                    ("-ADMIN- ", n)
                } else {
                    ("", head)
                };
                if !prefix.is_empty() {
                    job.append(prefix, 0.0, self.fmt_in(&self.style(theme::K_FLAIR), hue));
                }
                let name_style = if class == ChannelClass::Npc {
                    self.style(theme::K_NPC)
                } else if m.has(flags::SYSTEM) {
                    self.style(theme::K_FLAIR)
                } else {
                    self.style(theme::K_PLAYER)
                };
                let nf = self.fmt_in(&name_style, hue);
                job.append(name, 0.0, nf.clone());
                job.append(":", 0.0, nf);
                let body = s.text(m);
                if !body.is_empty() {
                    job.append(" ", 0.0, text_fmt.clone());
                    append_multiline(&mut job, body, &text_fmt);
                }
            }
            ChannelClass::Json => {
                let raw = s.text(m);
                let ev = s.event_name(m).unwrap_or("");
                let shown = if self.json_summary {
                    json_event::parse(raw).map(|v| json_event::summary(ev, &v)).unwrap_or_else(|| raw.to_string())
                } else {
                    raw.to_string()
                };
                job.append(&shown, 0.0, text_fmt.clone());
            }
            ChannelClass::System => {
                let st = self.style("@system");
                let mut f = self.fmt(&st);
                f.font_id = self.fonts.font(true, false);
                f.italics = false;
                let t = s.text(m);
                let shown = if m.has(flags::AREA) {
                    format!("📍  {}", s.area_name(m).unwrap_or(t))
                } else if m.has(flags::LOGIN) {
                    let c = s.characters.get(m.character as usize);
                    match c {
                        Some(c) => format!("⏵  Logged in as {} on {}", c.name, c.server),
                        None => t.to_string(),
                    }
                } else if m.has(flags::LOGOUT) {
                    "⏹  Logged out".to_string()
                } else {
                    t.to_string()
                };
                job.append(&shown, 0.0, f);
            }
            _ => {
                append_multiline(&mut job, s.text(m), &text_fmt);
            }
        }

        if m.links.1 > m.links.0 {
            let block = s.links(m);
            job.append("\n", 0.0, text_fmt.clone());
            let mut first = true;
            for (is_recipe, name) in iter_links(block) {
                if !first {
                    job.append(" ", 0.0, text_fmt.clone());
                }
                first = false;
                let st = self.style(if is_recipe { theme::K_RECIPE } else { theme::K_ITEM });
                job.append(&format!("[{name}]"), 0.0, self.fmt_in(&st, hue));
            }
        }
        (job, content_start)
    }
}

/// The message as plain text: date, time, channel, sender and text (plus shared links).
pub fn plain_text(store: &LogStore, tf: &TimeFmt, m: &Message) -> String {
    let dt = time::display_dt(time::utc_of(m.time, m.tz_off), &tf.tz);
    let mut s = format!("{} {} ", dt.format("%Y-%m-%d"), time::fmt_time(&dt, &TimeFmt { seconds: true, ..tf.clone() }));
    if store.class(m) != ChannelClass::System {
        s.push_str(&format!("[{}] ", store.channels.tag(m.channel)));
    }
    if m.head.1 > m.head.0 {
        s.push_str(store.head(m));
        s.push_str(": ");
    }
    s.push_str(&store.text(m).replace("\r\n", "\n").replace('\r', "\n"));
    if m.links.1 > m.links.0 {
        s.push('\n');
        s.push_str(store.links(m));
    }
    s
}

/// Append text that may contain CRLF / LF / CR line breaks.
fn append_multiline(job: &mut LayoutJob, text: &str, f: &TextFormat) {
    if !text.contains('\r') {
        job.append(text, 0.0, f.clone());
        return;
    }
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    job.append(&normalised, 0.0, f.clone());
}

/// Byte ranges in `hay` (from `from`) that match the highlight.
pub fn find_ranges(hay: &str, from: usize, hl: &FindHighlight) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let from = from.min(hay.len());
    match hl {
        FindHighlight::Terms(terms) => {
            let lower = hay.as_bytes()[from..].to_ascii_lowercase();
            for t in terms {
                let needle = t.as_bytes().to_ascii_lowercase();
                if needle.is_empty() {
                    continue;
                }
                for i in memchr::memmem::find_iter(&lower, &needle) {
                    out.push(from + i..from + i + needle.len());
                }
            }
        }
        FindHighlight::Substring(q) => {
            if q.is_empty() {
                return out;
            }
            let lower = hay.as_bytes()[from..].to_ascii_lowercase();
            let needle = q.as_bytes().to_ascii_lowercase();
            for i in memchr::memmem::find_iter(&lower, &needle) {
                out.push(from + i..from + i + needle.len());
            }
        }
        FindHighlight::Fuzzy(pat) => {
            for r in pat.ranges(&hay[from..]) {
                out.push(from + r.start..from + r.end);
            }
        }
    }
    out
}

/// Paint a background on the given byte ranges of a job, splitting sections as needed.
pub fn highlight_job(job: &mut LayoutJob, ranges: &[std::ops::Range<usize>], bg: Color32, fg: Option<Color32>) {
    if ranges.is_empty() {
        return;
    }
    let mut cuts: Vec<usize> = Vec::new();
    for r in ranges {
        cuts.push(r.start);
        cuts.push(r.end);
    }
    let old = std::mem::take(&mut job.sections);
    let mut new: Vec<LayoutSection> = Vec::with_capacity(old.len() + cuts.len());
    for sec in old {
        let mut start = sec.byte_range.start.0;
        let end = sec.byte_range.end.0;
        let mut points: Vec<usize> = cuts.iter().copied().filter(|&c| c > start && c < end).collect();
        points.sort_unstable();
        points.dedup();
        points.push(end);
        for p in points {
            if p <= start {
                continue;
            }
            let mut s = LayoutSection {
                leading_space: if start == sec.byte_range.start.0 { sec.leading_space } else { 0.0 },
                byte_range: egui::text::ByteIndex(start)..egui::text::ByteIndex(p),
                format: sec.format.clone(),
            };
            let inside = ranges.iter().any(|r| r.start <= start && p <= r.end);
            if inside {
                s.format.background = bg;
                if let Some(fg) = fg {
                    s.format.color = fg;
                }
                s.format.underline = Stroke::NONE;
            }
            new.push(s);
            start = p;
        }
    }
    job.sections = new;
}
