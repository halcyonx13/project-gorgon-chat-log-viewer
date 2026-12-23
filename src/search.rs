//! Global search query language.
//!
//! Plain words must all appear (case-insensitive). Supported operators:
//! * `"exact phrase"`, `-word` (exclude)
//! * `from:name` (sender; repeat for OR), `to:name` (tell recipient / partner)
//! * `has:item`, `has:recipe`, `has:link`
//! * `item:"name"` (shared item/recipe link name contains)
//! * `event:additem` (JSON events; `event:*` = any)
//! * `in:trade` / `channel:global` (repeat for OR)
//! * `area:serbule`, `char:lacrimosa`
//! * `after:2026-11-01`, `before:2026-11-20`, `on:2026-11-18`

use crate::model::channel::ChannelClass;
use crate::model::parser::{flags, iter_links};
use crate::model::store::{LogStore, Message, NONE, NONE16};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub terms: Vec<String>,
    pub neg_terms: Vec<String>,
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub has_item: bool,
    pub has_recipe: bool,
    pub has_link: bool,
    pub items: Vec<String>,
    pub events: Vec<String>,
    pub channels: Vec<String>,
    pub areas: Vec<String>,
    pub chars: Vec<String>,
    pub after: Option<i64>,
    pub before: Option<i64>,
}

impl Query {
    /// Does the query explicitly ask for particular channels / events (which then bypass
    /// the universal hide list)?
    pub fn targets_channels(&self) -> bool {
        !self.events.is_empty() || !self.channels.is_empty()
    }
}

/// Split respecting double quotes: `from:"A B" foo` → [`from:A B`, `foo`].
pub fn tokenize(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for c in s.chars() {
        match c {
            '"' => in_q = !in_q,
            c if c.is_whitespace() && !in_q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn parse(s: &str) -> Query {
    let mut q = Query::default();
    for tok in tokenize(s) {
        let (neg, tok) = match tok.strip_prefix('-') {
            Some(t) if !t.is_empty() => (true, t.to_string()),
            _ => (false, tok),
        };
        if let Some((k, v)) = tok.split_once(':') {
            let v = v.trim().to_lowercase();
            let k = k.to_ascii_lowercase();
            let handled = match k.as_str() {
                "from" | "by" | "player" => {
                    if !v.is_empty() {
                        q.from.push(v.clone());
                    }
                    true
                }
                "to" | "with" => {
                    if !v.is_empty() {
                        q.to.push(v.clone());
                    }
                    true
                }
                "has" => {
                    match v.as_str() {
                        "item" | "items" => q.has_item = true,
                        "recipe" | "recipes" => q.has_recipe = true,
                        "link" | "links" => q.has_link = true,
                        _ => {}
                    }
                    true
                }
                "item" | "recipe" => {
                    if !v.is_empty() {
                        q.items.push(v.clone());
                    } else {
                        q.has_link = true;
                    }
                    true
                }
                "event" | "json" => {
                    q.events.push(if v.is_empty() { "*".into() } else { v.clone() });
                    true
                }
                "in" | "channel" | "ch" => {
                    if !v.is_empty() {
                        q.channels.push(v.clone());
                    }
                    true
                }
                "area" | "zone" => {
                    if !v.is_empty() {
                        q.areas.push(v.clone());
                    }
                    true
                }
                "char" | "character" => {
                    if !v.is_empty() {
                        q.chars.push(v.clone());
                    }
                    true
                }
                "after" | "since" => {
                    q.after = crate::util::time::parse_date(&v)
                        .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp());
                    true
                }
                "before" | "until" => {
                    q.before = crate::util::time::parse_date(&v)
                        .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp());
                    true
                }
                "on" | "date" => {
                    if let Some(d) = crate::util::time::parse_date(&v) {
                        let t = d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
                        q.after = Some(t);
                        q.before = Some(t + 86400);
                    }
                    true
                }
                _ => false,
            };
            if handled {
                continue;
            }
        }
        let t = tok.to_lowercase();
        if t.is_empty() {
            continue;
        }
        if neg {
            q.neg_terms.push(t);
        } else {
            q.terms.push(t);
        }
    }
    q
}

/// A query resolved against a store for fast evaluation.
pub struct Compiled {
    pub q: Query,
    terms: Vec<memchr::memmem::Finder<'static>>,
    neg: Vec<memchr::memmem::Finder<'static>>,
    from_ids: Option<HashSet<u32>>,
    to_ids: Option<HashSet<u32>>,
    channel_ids: Option<HashSet<u16>>,
    event_ids: Option<HashSet<u16>>,
    any_event: bool,
    area_ids: Option<HashSet<u32>>,
    char_ids: Option<HashSet<u16>>,
}

fn names_matching(store: &LogStore, wanted: &[String]) -> HashSet<u32> {
    let mut set = HashSet::new();
    for w in wanted {
        let exact: Vec<u32> =
            store.names_lower.iter().enumerate().filter(|(_, n)| *n == w).map(|(i, _)| i as u32).collect();
        if !exact.is_empty() {
            set.extend(exact);
        } else if let Some(prefix) = w.strip_suffix('*') {
            set.extend(
                store.names_lower.iter().enumerate().filter(|(_, n)| n.starts_with(prefix)).map(|(i, _)| i as u32),
            );
        } else if w == "me" || w == "you" {
            set.extend((0..store.names.len() as u32).filter(|&i| store.is_self(i)));
        }
    }
    set
}

pub fn compile(q: Query, store: &LogStore) -> Compiled {
    let finder = |t: &String| memchr::memmem::Finder::new(t.as_bytes()).into_owned();
    let terms = q.terms.iter().map(finder).collect();
    let neg = q.neg_terms.iter().map(finder).collect();
    let from_ids = (!q.from.is_empty()).then(|| names_matching(store, &q.from));
    let to_ids = (!q.to.is_empty()).then(|| names_matching(store, &q.to));
    let channel_ids = (!q.channels.is_empty()).then(|| {
        let mut set = HashSet::new();
        for c in &q.channels {
            for i in 0..store.channels.len() {
                let key = store.channels.key(i as u16);
                let tag = store.channels.tag(i as u16).to_lowercase();
                let disp = crate::model::channel::default_display_name(key).to_lowercase();
                let bare = key.trim_start_matches(['#', '@']);
                let aliases: &[&str] = match key {
                    "#group" => &["party", "group"],
                    "#privatemessage" => &["tell", "tells", "pm", "whisper"],
                    "#npc" => &["npc"],
                    "@json" => &["json", "event", "events"],
                    "#important" => &["info", "alert", "alerts"],
                    _ => &[],
                };
                if *c == tag || *c == disp || c == bare || *c == key || aliases.contains(&c.as_str()) {
                    set.insert(i as u16);
                }
            }
        }
        set
    });
    let any_event = q.events.iter().any(|e| e == "*");
    let event_ids = (!q.events.is_empty() && !any_event).then(|| {
        let mut set = HashSet::new();
        for (i, n) in store.events.names.iter().enumerate() {
            let l = n.to_lowercase();
            if q.events.iter().any(|e| l == *e || (e.ends_with('*') && l.starts_with(e.trim_end_matches('*')))) {
                set.insert(i as u16);
            }
        }
        set
    });
    let area_ids = (!q.areas.is_empty()).then(|| {
        store
            .areas
            .names
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                let l = a.to_lowercase();
                q.areas.iter().any(|w| l.contains(w.as_str()))
            })
            .map(|(i, _)| i as u32)
            .collect()
    });
    let char_ids = (!q.chars.is_empty()).then(|| {
        store
            .characters
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let l = c.name.to_lowercase();
                q.chars.iter().any(|w| l == *w || l.starts_with(w.as_str()))
            })
            .map(|(i, _)| i as u16)
            .collect()
    });
    Compiled { q, terms, neg, from_ids, to_ids, channel_ids, event_ids, any_event, area_ids, char_ids }
}

impl Compiled {
    pub fn matches(&self, store: &LogStore, m: &Message) -> bool {
        let q = &self.q;
        if let Some(a) = q.after {
            if m.time < a {
                return false;
            }
        }
        if let Some(b) = q.before {
            if m.time >= b {
                return false;
            }
        }
        if let Some(set) = &self.channel_ids {
            if !set.contains(&m.channel) {
                return false;
            }
        }
        if !q.events.is_empty() {
            if m.event == NONE16 {
                return false;
            }
            if !self.any_event {
                if let Some(set) = &self.event_ids {
                    if !set.contains(&m.event) {
                        return false;
                    }
                }
            }
        }
        if let Some(set) = &self.from_ids {
            if m.sender == NONE || !set.contains(&m.sender) {
                return false;
            }
        }
        if let Some(set) = &self.to_ids {
            let ok = m.partner != NONE && set.contains(&m.partner) && store.class(m) == ChannelClass::Tell;
            if !ok {
                return false;
            }
        }
        if q.has_item && !m.has(flags::HAS_ITEM) {
            return false;
        }
        if q.has_recipe && !m.has(flags::HAS_RECIPE) {
            return false;
        }
        if q.has_link && !m.has(flags::HAS_ITEM | flags::HAS_RECIPE) {
            return false;
        }
        if !q.items.is_empty() {
            if !m.has(flags::HAS_ITEM | flags::HAS_RECIPE) {
                return false;
            }
            let block = store.links(m).to_lowercase();
            let ok = iter_links(&block).any(|(_, name)| q.items.iter().any(|w| name.contains(w.as_str())));
            if !ok {
                return false;
            }
        }
        if let Some(set) = &self.area_ids {
            if m.area == NONE || !set.contains(&m.area) {
                return false;
            }
        }
        if let Some(set) = &self.char_ids {
            if !set.contains(&m.character) {
                return false;
            }
        }
        if !self.terms.is_empty() || !self.neg.is_empty() {
            let f = &store.files[m.file as usize];
            let s = if m.head.1 > m.head.0 { m.head.0 } else { m.text.0 };
            let s = (s.max(m.start)) as usize;
            let e = (m.end as usize).min(f.lower.len());
            let hay = if s < e { &f.lower[s..e] } else { &[][..] };
            for t in &self.terms {
                if t.find(hay).is_none() {
                    return false;
                }
            }
            for t in &self.neg {
                if t.find(hay).is_some() {
                    return false;
                }
            }
        }
        true
    }
}

/// The non-`from:` part of a query string (used by the player picker to rewrite `from:` terms).
pub fn strip_from_terms(s: &str) -> String {
    tokenize(s)
        .into_iter()
        .filter(|t| {
            let l = t.to_ascii_lowercase();
            !(l.starts_with("from:") || l.starts_with("by:") || l.starts_with("player:"))
        })
        .map(|t| if t.contains(' ') { quote_value(&t) } else { t })
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote_value(t: &str) -> String {
    match t.split_once(':') {
        Some((k, v)) if !k.contains(' ') => format!("{k}:\"{v}\""),
        _ => format!("\"{t}\""),
    }
}

pub fn from_terms(s: &str) -> Vec<String> {
    tokenize(s)
        .into_iter()
        .filter_map(|t| {
            let (k, v) = t.split_once(':')?;
            let k = k.to_ascii_lowercase();
            (k == "from" || k == "by" || k == "player").then(|| v.to_string())
        })
        .filter(|v| !v.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_operators() {
        let q =
            parse(r#"from:Leaf from:"Brannoc" has:item event:AddItem in:trade wts -wtb "big sword" after:2026-11-01"#);
        assert_eq!(q.from, vec!["leaf", "brannoc"]);
        assert!(q.has_item);
        assert_eq!(q.events, vec!["additem"]);
        assert_eq!(q.channels, vec!["trade"]);
        assert_eq!(q.terms, vec!["wts", "big sword"]);
        assert_eq!(q.neg_terms, vec!["wtb"]);
        assert!(q.after.is_some());
        assert_eq!(strip_from_terms("from:a hello in:trade"), "hello in:trade");
        assert_eq!(from_terms("from:a hello from:b"), vec!["a", "b"]);
    }
}
