//! In-memory store of every parsed chat log message.

use super::channel::{ChannelClass, ChannelRegistry, KEY_SYSTEM};
use super::parser::{self, RawRecord, Span, flags};
use chrono::NaiveDate;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const NONE: u32 = u32::MAX;
pub const NONE16: u16 = u16::MAX;
pub const TZ_UNKNOWN: i32 = i32::MIN;

/// Name kinds (bit flags) recorded for interned names.
pub mod name_kind {
    pub const PLAYER: u8 = 1;
    pub const NPC: u8 = 2;
    pub const SYSTEM: u8 = 4;
    pub const SELF: u8 = 8;
}

#[derive(Default, Clone)]
pub struct Interner {
    map: HashMap<String, u32>,
    pub names: Vec<String>,
}

impl Interner {
    pub fn intern(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.map.get(s) {
            return i;
        }
        let i = self.names.len() as u32;
        self.names.push(s.to_string());
        self.map.insert(s.to_string(), i);
        i
    }
    pub fn get(&self, s: &str) -> Option<u32> {
        self.map.get(s).copied()
    }
    pub fn name(&self, i: u32) -> &str {
        self.names.get(i as usize).map(|s| s.as_str()).unwrap_or("")
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Message {
    pub file: u32,
    pub line: u32,
    pub start: u32,
    pub end: u32,
    pub head: Span,
    pub text: Span,
    pub links: Span,
    /// Naive local time (seconds, as written in the log).
    pub time: i64,
    /// Timezone offset (seconds) of the session that wrote this line, or [`TZ_UNKNOWN`].
    pub tz_off: i32,
    pub sender: u32,
    pub partner: u32,
    pub area: u32,
    pub event: u16,
    pub channel: u16,
    pub character: u16,
    pub flags: u16,
}

impl Message {
    pub fn has(&self, f: u16) -> bool {
        self.flags & f != 0
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct SessionState {
    pub character: u16,
    pub tz_off: i32,
    pub area: u32,
}

impl SessionState {
    pub fn unknown() -> Self {
        Self { character: NONE16, tz_off: TZ_UNKNOWN, area: NONE }
    }
}

pub struct LogFile {
    pub name: String,
    pub path: PathBuf,
    pub date: Option<NaiveDate>,
    pub text: String,
    /// ASCII-lowercased copy of `text` (same byte offsets) for fast case-insensitive search.
    pub lower: Vec<u8>,
    pub first_msg: u32,
    pub msg_count: u32,
    pub size: u64,
    pub start_state: SessionState,
}

#[derive(Clone, Debug)]
pub struct Character {
    pub name: String,
    pub server: String,
}

#[derive(Default)]
pub struct LoadProgress {
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    pub finished: AtomicBool,
}

impl LoadProgress {
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed).max(1);
        self.done.load(Ordering::Relaxed) as f32 / t as f32
    }
}

pub struct LogStore {
    pub dir: PathBuf,
    pub files: Vec<LogFile>,
    pub msgs: Vec<Message>,
    pub names: Interner,
    pub names_lower: Vec<String>,
    pub name_kind: Vec<u8>,
    pub name_count: Vec<u32>,
    pub name_last: Vec<i64>,
    pub areas: Interner,
    pub events: Interner,
    pub characters: Vec<Character>,
    char_map: HashMap<(String, String), u16>,
    pub channels: ChannelRegistry,
    /// Increases each time the store's content changes.
    pub generation: u64,
    /// After a refresh: messages with index >= this may have changed or are new.
    pub changed_from: u32,
    /// (generation, changed_from) for recent refreshes, oldest first.
    change_log: Vec<(u64, u32)>,
}

/// List chat log files in `dir`, sorted chronologically by name.
pub fn list_log_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("log")) == Some(true)
                    && p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("Chat-")) == Some(true)
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    v
}

fn read_text(path: &Path) -> (String, u64) {
    match std::fs::read(path) {
        Ok(bytes) => {
            let size = bytes.len() as u64;
            let text = match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
            };
            (text, size)
        }
        Err(_) => (String::new(), 0),
    }
}

impl LogStore {
    pub fn empty(dir: PathBuf) -> Self {
        Self {
            dir,
            files: Vec::new(),
            msgs: Vec::new(),
            names: Interner::default(),
            names_lower: Vec::new(),
            name_kind: Vec::new(),
            name_count: Vec::new(),
            name_last: Vec::new(),
            areas: Interner::default(),
            events: Interner::default(),
            characters: Vec::new(),
            char_map: HashMap::new(),
            channels: ChannelRegistry::default(),
            generation: 0,
            changed_from: 0,
            change_log: Vec::new(),
        }
    }

    /// First message index that may differ from what a view built at generation `since` saw.
    /// Returns 0 (rebuild everything) if `since` is too old or unknown.
    pub fn changed_since(&self, since: u64) -> u32 {
        if since == 0 || since > self.generation {
            return 0;
        }
        if since == self.generation {
            return self.msgs.len() as u32;
        }
        match self.change_log.first() {
            Some(&(g, _)) if g <= since + 1 => self
                .change_log
                .iter()
                .filter(|(g, _)| *g > since)
                .map(|(_, c)| *c)
                .min()
                .unwrap_or(self.msgs.len() as u32),
            _ => 0,
        }
    }

    /// Load and parse every chat log in `dir`.
    pub fn load(dir: &Path, progress: &LoadProgress) -> Self {
        let mut store = Self::empty(dir.to_path_buf());
        store.channels.get_or_insert(KEY_SYSTEM, ChannelClass::System, "");
        let paths = list_log_files(dir);
        progress.total.store(paths.len(), Ordering::Relaxed);
        let parsed: Vec<(PathBuf, String, u64, Vec<RawRecord>)> = paths
            .par_iter()
            .map(|p| {
                let (text, size) = read_text(p);
                let recs = parser::parse_file(&text);
                progress.done.fetch_add(1, Ordering::Relaxed);
                (p.clone(), text, size, recs)
            })
            .collect();
        let mut state = SessionState::unknown();
        for (path, text, size, recs) in parsed {
            state = store.append_file(path, text, size, recs, state);
        }
        store.generation = 1;
        store.changed_from = 0;
        progress.finished.store(true, Ordering::Relaxed);
        store
    }

    fn intern_name(&mut self, s: &str, kind: u8, time: i64) -> u32 {
        let id = self.names.intern(s);
        if id as usize >= self.name_kind.len() {
            self.names_lower.push(s.to_lowercase());
            self.name_kind.push(0);
            self.name_count.push(0);
            self.name_last.push(i64::MIN);
        }
        let i = id as usize;
        self.name_kind[i] |= kind;
        self.name_count[i] += 1;
        if time > self.name_last[i] {
            self.name_last[i] = time;
        }
        id
    }

    fn intern_character(&mut self, name: &str, server: &str) -> u16 {
        let key = (name.to_string(), server.to_string());
        if let Some(&i) = self.char_map.get(&key) {
            return i;
        }
        let i = self.characters.len() as u16;
        self.characters.push(Character { name: name.to_string(), server: server.to_string() });
        self.char_map.insert(key, i);
        i
    }

    /// Append a parsed file. Returns the session state at the end of the file.
    fn append_file(
        &mut self,
        path: PathBuf,
        text: String,
        size: u64,
        recs: Vec<RawRecord>,
        start_state: SessionState,
    ) -> SessionState {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let file_idx = self.files.len() as u32;
        let first_msg = self.msgs.len() as u32;
        let state = self.build_messages(file_idx, &text, &recs, start_state);
        let lower = text.as_bytes().to_ascii_lowercase();
        self.files.push(LogFile {
            date: parser::date_from_file_name(&name),
            name,
            path,
            text,
            lower,
            first_msg,
            msg_count: self.msgs.len() as u32 - first_msg,
            size,
            start_state,
        });
        state
    }

    fn build_messages(
        &mut self,
        file_idx: u32,
        text: &str,
        recs: &[RawRecord],
        mut state: SessionState,
    ) -> SessionState {
        let sl = |sp: Span| &text[sp.0 as usize..sp.1 as usize];
        self.msgs.reserve(recs.len());
        for r in recs {
            let mut m = Message {
                file: file_idx,
                line: r.line,
                start: r.start,
                end: r.end,
                head: r.head,
                text: r.text,
                links: r.links,
                time: r.time,
                tz_off: state.tz_off,
                sender: NONE,
                partner: NONE,
                area: state.area,
                event: NONE16,
                channel: 0,
                character: state.character,
                flags: r.flags,
            };
            if let Some((n, s, tz)) = r.login {
                let c = self.intern_character(sl(n), sl(s));
                state.character = c;
                if tz != TZ_UNKNOWN {
                    state.tz_off = tz;
                }
                m.character = c;
                m.tz_off = state.tz_off;
                let cname = self.characters[c as usize].name.clone();
                self.intern_name(&cname, name_kind::PLAYER | name_kind::SELF, r.time);
            }
            if r.flags & flags::AREA != 0 {
                let a = self.areas.intern(sl(r.area));
                state.area = a;
                m.area = a;
            }
            let (key, class) = match &r.key {
                Some(k) => (k.as_str(), r.class),
                None => (KEY_SYSTEM, ChannelClass::System),
            };
            let tag = if r.tag.1 > r.tag.0 { sl(r.tag) } else { "" };
            m.channel = self.channels.get_or_insert(key, class, tag);
            if class == ChannelClass::Json {
                let ev = tag.strip_prefix("JSON:").unwrap_or(tag);
                m.event = self.events.intern(ev) as u16;
            }
            // Names
            if r.sender.1 > r.sender.0 {
                let kind = if r.flags & flags::SYSTEM != 0 {
                    name_kind::SYSTEM
                } else if class == ChannelClass::Npc {
                    name_kind::NPC
                } else if class.has_player_sender() {
                    name_kind::PLAYER
                } else {
                    0
                };
                m.sender = self.intern_name(sl(r.sender), kind, r.time);
            }
            if r.flags & flags::OUTGOING != 0 && state.character != NONE16 {
                let cname = self.characters[state.character as usize].name.clone();
                m.sender = self.intern_name(&cname, name_kind::PLAYER | name_kind::SELF, r.time);
            }
            if r.partner.1 > r.partner.0 {
                if r.partner == r.sender && m.sender != NONE {
                    m.partner = m.sender;
                } else {
                    let kind = if r.flags & flags::SYSTEM != 0 && r.flags & flags::PIGEON == 0 {
                        name_kind::SYSTEM
                    } else {
                        name_kind::PLAYER
                    };
                    m.partner = self.intern_name(sl(r.partner), kind, r.time);
                }
            }
            self.msgs.push(m);
        }
        state
    }

    /// Re-scan the log directory for appended data or new files (live update).
    /// Returns true if anything changed.
    pub fn refresh(&mut self) -> bool {
        let paths = list_log_files(&self.dir);
        let mut changed_from: Option<u32> = None;
        // Re-parse the last file if it grew.
        if let Some(last) = self.files.last() {
            let cur_size = std::fs::metadata(&last.path).map(|m| m.len()).unwrap_or(last.size);
            if cur_size != last.size {
                let idx = self.files.len() - 1;
                let path = self.files[idx].path.clone();
                let start_state = self.files[idx].start_state;
                let first = self.files[idx].first_msg;
                let old_count = self.files[idx].msg_count;
                self.truncate_messages(first);
                self.files.pop();
                let (text, size) = read_text(&path);
                let recs = parser::parse_file(&text);
                // Earlier messages re-parse identically (the file is append-only), so their
                // indices stay valid. The previous last record may have gained continuation
                // lines, so it counts as changed.
                self.append_file(path, text, size, recs, start_state);
                let from = (first + old_count.saturating_sub(1)).min(self.msgs.len() as u32);
                changed_from = Some(from);
            }
        }
        // New files.
        let known: std::collections::HashSet<String> = self.files.iter().map(|f| f.name.clone()).collect();
        let last_name = self.files.last().map(|f| f.name.clone()).unwrap_or_default();
        for p in paths {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if known.contains(&n) || n < last_name {
                continue;
            }
            let state = self.end_state();
            let first = self.msgs.len() as u32;
            let (text, size) = read_text(&p);
            let recs = parser::parse_file(&text);
            self.append_file(p, text, size, recs, state);
            changed_from = Some(changed_from.map(|c| c.min(first)).unwrap_or(first));
        }
        if let Some(c) = changed_from {
            self.changed_from = c;
            self.generation += 1;
            self.change_log.push((self.generation, c));
            if self.change_log.len() > 2000 {
                self.change_log.drain(..1000);
            }
            true
        } else {
            false
        }
    }

    fn end_state(&self) -> SessionState {
        match self.msgs.last() {
            Some(m) => SessionState { character: m.character, tz_off: m.tz_off, area: m.area },
            None => SessionState::unknown(),
        }
    }

    fn truncate_messages(&mut self, from: u32) {
        for m in &self.msgs[from as usize..] {
            if m.sender != NONE {
                let i = m.sender as usize;
                self.name_count[i] = self.name_count[i].saturating_sub(1);
            }
        }
        self.msgs.truncate(from as usize);
    }

    // ---- Accessors ---------------------------------------------------------------------------

    #[inline]
    pub fn slice(&self, file: u32, sp: Span) -> &str {
        let t = &self.files[file as usize].text;
        t.get(sp.0 as usize..sp.1 as usize).unwrap_or("")
    }

    #[inline]
    pub fn text(&self, m: &Message) -> &str {
        self.slice(m.file, m.text)
    }

    #[inline]
    pub fn head(&self, m: &Message) -> &str {
        self.slice(m.file, m.head)
    }

    #[inline]
    pub fn links(&self, m: &Message) -> &str {
        self.slice(m.file, m.links)
    }

    /// The whole raw record, including timestamp.
    pub fn raw(&self, m: &Message) -> &str {
        self.slice(m.file, (m.start, m.end))
    }

    pub fn channel_key(&self, m: &Message) -> &str {
        self.channels.key(m.channel)
    }

    pub fn class(&self, m: &Message) -> ChannelClass {
        self.channels.class(m.channel)
    }

    pub fn character_name(&self, m: &Message) -> Option<&str> {
        self.characters.get(m.character as usize).map(|c| c.name.as_str())
    }

    pub fn area_name(&self, m: &Message) -> Option<&str> {
        (m.area != NONE).then(|| self.areas.name(m.area))
    }

    pub fn event_name(&self, m: &Message) -> Option<&str> {
        (m.event != NONE16).then(|| self.events.name(m.event as u32))
    }

    pub fn file_path(&self, m: &Message) -> &Path {
        &self.files[m.file as usize].path
    }

    pub fn is_player(&self, name_id: u32) -> bool {
        name_id != NONE && self.name_kind.get(name_id as usize).map(|k| k & name_kind::PLAYER != 0).unwrap_or(false)
    }

    pub fn is_self(&self, name_id: u32) -> bool {
        name_id != NONE && self.name_kind.get(name_id as usize).map(|k| k & name_kind::SELF != 0).unwrap_or(false)
    }

    pub fn name_id_ci(&self, name: &str) -> Option<u32> {
        if let Some(i) = self.names.get(name) {
            return Some(i);
        }
        let l = name.to_lowercase();
        self.names_lower.iter().position(|n| *n == l).map(|i| i as u32)
    }

    /// Players sorted by message count (descending), for autocomplete.
    pub fn players_by_activity(&self) -> Vec<u32> {
        let mut v: Vec<u32> =
            (0..self.names.len() as u32).filter(|&i| self.name_kind[i as usize] & name_kind::PLAYER != 0).collect();
        v.sort_by(|&a, &b| self.name_count[b as usize].cmp(&self.name_count[a as usize]));
        v
    }

    /// Find the message starting at physical `line` (0-based) of file `file`.
    pub fn msg_at_line(&self, file: u32, line: u32) -> Option<u32> {
        let f = self.files.get(file as usize)?;
        let range = &self.msgs[f.first_msg as usize..(f.first_msg + f.msg_count) as usize];
        let i = range.partition_point(|m| m.line <= line);
        if i == 0 {
            return None;
        }
        Some(f.first_msg + i as u32 - 1)
    }

    pub fn file_index(&self, name: &str) -> Option<u32> {
        self.files.iter().position(|f| f.name == name).map(|i| i as u32)
    }

    /// Stable hash of a message's raw text (for bookmarks).
    pub fn msg_hash(&self, m: &Message) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in self.raw(m).bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }

    /// Is the ASCII-lowercase needle present within the message's searchable region
    /// (sender + text + links; excludes timestamp and channel tag)?
    pub fn contains_ci(&self, m: &Message, needle_lower: &[u8]) -> bool {
        let f = &self.files[m.file as usize];
        let s = if m.head.1 > m.head.0 { m.head.0 } else { m.text.0.min(m.start + 18) };
        let s = s.max(m.start) as usize;
        let e = (m.end as usize).min(f.lower.len());
        if s >= e {
            return false;
        }
        memchr::memmem::find(&f.lower[s..e], needle_lower).is_some()
    }

    /// Text used for fuzzy matching (head + text + links).
    pub fn search_text(&self, m: &Message) -> &str {
        let s = if m.head.1 > m.head.0 { m.head.0 } else { m.text.0 };
        let e = if m.links.1 > m.links.0 { m.links.1 } else { m.text.1 };
        self.slice(m.file, (s.min(e), e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_refresh_appends_and_tracks_changes() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pgchat-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("Chat-26-11-24.log");
        let login = "26-11-24 23:59:00\t**************************************** Logged In As Aldra. Server Dreva. Timezone Offset 13:00:00.\r\n";
        std::fs::write(&f1, format!("{login}26-11-24 23:59:01\t[Global] Leaf: hi\r\n")).unwrap();
        let p = LoadProgress::default();
        let mut s = LogStore::load(&dir, &p);
        assert_eq!(s.msgs.len(), 2);
        let g0 = s.generation;
        // Append a continuation line to the last record, plus a new record.
        let mut fh = std::fs::OpenOptions::new().append(true).open(&f1).unwrap();
        fh.write_all(b"[Item: Sugar]\r\n26-11-24 23:59:30\t[Trade] Bob: wts\r\n").unwrap();
        drop(fh);
        assert!(s.refresh());
        assert_eq!(s.msgs.len(), 3);
        assert_eq!(s.changed_since(g0), 1, "the old last record gained a link line");
        assert_eq!(s.links(&s.msgs[1]), "[Item: Sugar]");
        let g1 = s.generation;
        // A new day's file arrives; session state carries over.
        std::fs::write(dir.join("Chat-26-11-25.log"), "26-11-25 00:00:05\t[Global] Leaf: new day\r\n").unwrap();
        assert!(s.refresh());
        assert_eq!(s.msgs.len(), 4);
        assert_eq!(s.changed_since(g1), 3);
        assert_eq!(s.changed_since(g0), 1);
        assert_eq!(s.character_name(&s.msgs[3]), Some("Aldra"));
        assert_eq!(s.msgs[3].tz_off, 13 * 3600);
        assert!(!s.refresh());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_real_logs_if_present() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("ChatLogs");
        if !dir.exists() {
            return;
        }
        let p = LoadProgress::default();
        let t = std::time::Instant::now();
        let s = LogStore::load(&dir, &p);
        eprintln!(
            "loaded {} files, {} msgs, {} names, {} channels in {:?}",
            s.files.len(),
            s.msgs.len(),
            s.names.len(),
            s.channels.len(),
            t.elapsed()
        );
        for i in 0..s.channels.len() {
            eprintln!("  channel {} {:?} [{}]", s.channels.keys[i], s.channels.classes[i], s.channels.tags[i]);
        }
        for c in &s.characters {
            eprintln!("  character {} @ {}", c.name, c.server);
        }
        assert!(s.msgs.len() > 1000);
        // Every message's spans must be valid UTF-8 slices.
        for m in s.msgs.iter().step_by(97) {
            let _ = s.text(m);
            let _ = s.head(m);
            let _ = s.links(m);
        }
    }
}
