//! Chat log file parser.
//!
//! Format facts established from real logs:
//! * Every record starts on a new physical line with `YY-MM-DD HH:MM:SS\t` (local time).
//! * Records are terminated by CRLF, but a message may itself contain CRLF, bare LF or bare CR
//!   (players pasting multi-line text). Therefore a *new record* begins only at a line that
//!   starts with the timestamp pattern; anything else is a continuation of the previous record.
//! * Shared item / recipe links are appended to the message as extra line(s) consisting only
//!   of `[Item: Name]` / `[Recipe: Name]` tokens. In game these render on their own line.
//! * System lines: `**** Logged In As X. Server Y. Timezone Offset HH:MM:SS.`,
//!   `**** Logged Out`, `**** Entering Area: Z`.
//! * `[JSON:Type] {…}` event lines appeared from 2026-11-18 onwards.

use super::channel::{ChannelClass, tag_to_key};
use chrono::NaiveDate;

pub type Span = (u32, u32);

pub const EMPTY: Span = (0, 0);

pub mod flags {
    pub const HAS_ITEM: u16 = 1 << 0;
    pub const HAS_RECIPE: u16 = 1 << 1;
    pub const OUTGOING: u16 = 1 << 2;
    pub const INCOMING: u16 = 1 << 3;
    pub const SYSTEM: u16 = 1 << 4;
    pub const ADMIN: u16 = 1 << 5;
    pub const PIGEON: u16 = 1 << 6;
    pub const MULTILINE: u16 = 1 << 7;
    pub const LOGIN: u16 = 1 << 8;
    pub const LOGOUT: u16 = 1 << 9;
    pub const AREA: u16 = 1 << 10;
}

#[derive(Clone, Debug)]
pub struct RawRecord {
    pub start: u32,
    pub end: u32,
    /// 0-based physical line number of the record's first line.
    pub line: u32,
    /// Naive local timestamp as unix-like seconds.
    pub time: i64,
    pub tag: Span,
    pub class: ChannelClass,
    pub key: Option<String>,
    pub sender: Span,
    pub partner: Span,
    /// The `Name` / `A->B` / `-SYSTEM- X` part before `: ` (chat, tell, NPC lines).
    pub head: Span,
    pub text: Span,
    pub links: Span,
    pub flags: u16,
    /// For login lines: character name, server, timezone offset seconds.
    pub login: Option<(Span, Span, i32)>,
    /// For area lines: the area name.
    pub area: Span,
}

#[inline]
fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}

/// Does `b` start with `YY-MM-DD HH:MM:SS\t`?
#[inline]
pub fn is_timestamp(b: &[u8]) -> bool {
    b.len() >= 18
        && is_digit(b[0])
        && is_digit(b[1])
        && b[2] == b'-'
        && is_digit(b[3])
        && is_digit(b[4])
        && b[5] == b'-'
        && is_digit(b[6])
        && is_digit(b[7])
        && b[8] == b' '
        && is_digit(b[9])
        && is_digit(b[10])
        && b[11] == b':'
        && is_digit(b[12])
        && is_digit(b[13])
        && b[14] == b':'
        && is_digit(b[15])
        && is_digit(b[16])
        && b[17] == b'\t'
}

fn d2(b: &[u8], i: usize) -> u32 {
    ((b[i] - b'0') as u32) * 10 + (b[i + 1] - b'0') as u32
}

/// Parse the timestamp at the start of `b` into naive seconds since 1970 (no timezone applied).
pub fn parse_timestamp(b: &[u8]) -> Option<i64> {
    let y = 2000 + d2(b, 0) as i32;
    let mo = d2(b, 3);
    let d = d2(b, 6);
    let h = d2(b, 9);
    let mi = d2(b, 12);
    let s = d2(b, 15);
    let date = NaiveDate::from_ymd_opt(y, mo, d)?;
    let dt = date.and_hms_opt(h, mi, s.min(59))?;
    Some(dt.and_utc().timestamp())
}

/// Parse a file name like `Chat-26-11-25.log` into a date.
pub fn date_from_file_name(name: &str) -> Option<NaiveDate> {
    let stem = name.strip_prefix("Chat-")?.strip_suffix(".log")?;
    let b = stem.as_bytes();
    if b.len() != 8 || b[2] != b'-' || b[5] != b'-' {
        return None;
    }
    if !b.iter().enumerate().all(|(i, c)| i == 2 || i == 5 || c.is_ascii_digit()) {
        return None;
    }
    NaiveDate::from_ymd_opt(2000 + d2(b, 0) as i32, d2(b, 3), d2(b, 6))
}

/// Physical line starts of `text` (split on CRLF, LF or lone CR), as byte offsets.
pub fn physical_line_starts(text: &[u8]) -> Vec<u32> {
    let mut v = Vec::with_capacity(text.len() / 60 + 1);
    let mut pos = 0usize;
    v.push(0);
    while pos < text.len() {
        match memchr::memchr2(b'\n', b'\r', &text[pos..]) {
            None => break,
            Some(i) => {
                let t = pos + i;
                let next = if text[t] == b'\r' && t + 1 < text.len() && text[t + 1] == b'\n' { t + 2 } else { t + 1 };
                pos = next;
                if pos < text.len() {
                    v.push(pos as u32);
                }
            }
        }
    }
    v
}

/// Is this line made only of `[Item: …]` / `[Recipe: …]` tokens?
pub fn is_link_line(line: &str) -> bool {
    let mut s = line.trim();
    if s.is_empty() {
        return false;
    }
    while !s.is_empty() {
        let rest = if let Some(r) = s.strip_prefix("[Item: ") {
            r
        } else if let Some(r) = s.strip_prefix("[Recipe: ") {
            r
        } else {
            return false;
        };
        let Some(close) = rest.find(']') else { return false };
        s = rest[close + 1..].trim_start();
    }
    true
}

/// Iterate `(kind_is_recipe, name)` over the link tokens in a link block.
pub fn iter_links(block: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut rest = block;
    std::iter::from_fn(move || {
        loop {
            let i = rest.find('[')?;
            let after = &rest[i + 1..];
            let (is_recipe, name_start) = if let Some(r) = after.strip_prefix("Item: ") {
                (false, r)
            } else if let Some(r) = after.strip_prefix("Recipe: ") {
                (true, r)
            } else {
                rest = after;
                continue;
            };
            let close = name_start.find(']')?;
            let name = &name_start[..close];
            rest = &name_start[close + 1..];
            return Some((is_recipe, name));
        }
    })
}

fn span(base: usize, s: usize, e: usize) -> Span {
    ((base + s) as u32, (base + e) as u32)
}

/// Split a record body into lines with their offsets (relative to body start).
fn body_lines(body: &str) -> Vec<(usize, usize)> {
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0;
    loop {
        match memchr::memchr2(b'\n', b'\r', &b[pos..]) {
            None => {
                out.push((pos, b.len()));
                break;
            }
            Some(i) => {
                let t = pos + i;
                out.push((pos, t));
                let next = if b[t] == b'\r' && t + 1 < b.len() && b[t + 1] == b'\n' { t + 2 } else { t + 1 };
                pos = next;
                if pos >= b.len() {
                    break;
                }
            }
        }
    }
    out
}

/// Parse one whole log file.
pub fn parse_file(text: &str) -> Vec<RawRecord> {
    let bytes = text.as_bytes();
    // Collect record starts with their line numbers.
    let mut starts: Vec<(usize, u32)> = Vec::with_capacity(bytes.len() / 70 + 1);
    let mut pos = 0usize;
    let mut line_no = 0u32;
    while pos < bytes.len() {
        if is_timestamp(&bytes[pos..]) {
            starts.push((pos, line_no));
        }
        match memchr::memchr2(b'\n', b'\r', &bytes[pos..]) {
            None => break,
            Some(i) => {
                let t = pos + i;
                let next =
                    if bytes[t] == b'\r' && t + 1 < bytes.len() && bytes[t + 1] == b'\n' { t + 2 } else { t + 1 };
                line_no += 1;
                pos = next;
            }
        }
    }

    let mut out = Vec::with_capacity(starts.len());
    for (k, &(start, line)) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map(|s| s.0).unwrap_or(bytes.len());
        while end > start && (bytes[end - 1] == b'\n' || bytes[end - 1] == b'\r') {
            end -= 1;
        }
        if let Some(r) = parse_record(text, start, end, line) {
            out.push(r);
        }
    }
    out
}

/// Parse the record occupying `text[start..end]`.
pub fn parse_record(text: &str, start: usize, end: usize, line: u32) -> Option<RawRecord> {
    let b = text.as_bytes();
    let time = parse_timestamp(&b[start..])?;
    let body_start = start + 18;
    if body_start > end {
        return None;
    }
    let body = &text[body_start..end];
    let mut rec = RawRecord {
        start: start as u32,
        end: end as u32,
        line,
        time,
        tag: EMPTY,
        class: ChannelClass::System,
        key: None,
        sender: EMPTY,
        partner: EMPTY,
        head: EMPTY,
        text: span(body_start, 0, body.len()),
        links: EMPTY,
        flags: 0,
        login: None,
        area: EMPTY,
    };

    // ---- System lines -------------------------------------------------------------------
    if body.starts_with("**") {
        let stripped = body.trim_start_matches('*');
        let off = body.len() - stripped.len();
        let lead_ws = stripped.len() - stripped.trim_start().len();
        let s = stripped.trim();
        let s_off = off + lead_ws;
        rec.text = span(body_start, s_off, s_off + s.len());
        if let Some(rest) = s.strip_prefix("Logged In As ") {
            rec.flags |= flags::LOGIN;
            // "Aldra. Server Laeth. Timezone Offset 12:00:00."
            let base = s_off + ("Logged In As ".len());
            if let Some(dot) = rest.find(". Server ") {
                let name = (base, base + dot);
                let after = &rest[dot + ". Server ".len()..];
                let server_base = base + dot + ". Server ".len();
                let (server, tz) = if let Some(d2) = after.find(". Timezone Offset ") {
                    let tz_str = after[d2 + ". Timezone Offset ".len()..].trim_end_matches('.');
                    ((server_base, server_base + d2), parse_offset(tz_str))
                } else {
                    let e = after.trim_end_matches('.').len();
                    ((server_base, server_base + e), None)
                };
                rec.login = Some((
                    span(body_start, name.0, name.1),
                    span(body_start, server.0, server.1),
                    tz.unwrap_or(i32::MIN),
                ));
            }
        } else if s.starts_with("Logged Out") {
            rec.flags |= flags::LOGOUT;
        } else if let Some(area) = s.strip_prefix("Entering Area: ") {
            rec.flags |= flags::AREA;
            let a0 = s_off + "Entering Area: ".len();
            rec.area = span(body_start, a0, a0 + area.trim_end().len());
        }
        return Some(rec);
    }

    // ---- Tagged lines ---------------------------------------------------------------------
    let (tag_end, rest_off) = if body.starts_with('[') {
        match body.find("] ") {
            Some(i) => (i, i + 2),
            None if body.ends_with(']') => (body.len() - 1, body.len()),
            None => (0, 0),
        }
    } else {
        (0, 0)
    };
    if tag_end == 0 {
        // Untagged line: treat as a status message.
        rec.class = ChannelClass::Status;
        rec.key = Some(super::channel::KEY_STATUS.to_string());
        return Some(rec);
    }
    let tag = &body[1..tag_end];
    rec.tag = span(body_start, 1, tag_end);
    let (key, class) = tag_to_key(tag);
    rec.key = Some(key);
    rec.class = class;

    let rest = &body[rest_off..];
    let rest_base = body_start + rest_off;

    if class == ChannelClass::Json {
        rec.text = span(rest_base, 0, rest.len());
        return Some(rec);
    }

    // Split lines; peel trailing link-only lines.
    let lines = body_lines(rest);
    let mut text_end_line = lines.len();
    if class != ChannelClass::Combat && class != ChannelClass::Status {
        while text_end_line > 1 {
            let (ls, le) = lines[text_end_line - 1];
            if is_link_line(&rest[ls..le]) {
                text_end_line -= 1;
            } else {
                break;
            }
        }
    }
    if text_end_line < lines.len() {
        let links_start = lines[text_end_line].0;
        let links_end = lines.last().unwrap().1;
        rec.links = span(rest_base, links_start, links_end);
        let block = &rest[links_start..links_end];
        for (is_recipe, _) in iter_links(block) {
            rec.flags |= if is_recipe { flags::HAS_RECIPE } else { flags::HAS_ITEM };
        }
    }
    let text_end = lines[text_end_line - 1].1;
    if text_end_line > 1 {
        rec.flags |= flags::MULTILINE;
    }
    let first_line_end = lines[0].1;
    let first = &rest[..first_line_end];

    rec.text = span(rest_base, 0, text_end);

    match class {
        ChannelClass::Chat | ChannelClass::Tell | ChannelClass::Npc => {
            let colon = first.find(": ").or_else(|| first.strip_suffix(':').map(|s| s.len()));
            if let Some(ci) = colon {
                let mut name_s = 0usize;
                let mut name = &first[..ci];
                if let Some(n) = name.strip_prefix("-SYSTEM- ") {
                    rec.flags |= flags::SYSTEM;
                    name_s = "-SYSTEM- ".len();
                    name = n;
                } else if let Some(n) = name.strip_prefix("-ADMIN- ") {
                    rec.flags |= flags::ADMIN;
                    name_s = "-ADMIN- ".len();
                    name = n;
                }
                let mut text_start = (ci + 2).min(text_end);
                let rb = rest.as_bytes();
                while text_start < text_end && (rb[text_start] == b'\n' || rb[text_start] == b'\r') {
                    text_start += 1;
                }
                let valid_name = !name.is_empty()
                    && (class == ChannelClass::Npc
                        || rec.flags & flags::SYSTEM != 0
                        || class == ChannelClass::Tell
                        || !name.contains(' '));
                if valid_name {
                    if class == ChannelClass::Tell && rec.flags & flags::SYSTEM == 0 {
                        if let Some(arrow) = name.find("->") {
                            let a = &name[..arrow];
                            let bname = &name[arrow + 2..];
                            if a == "You" {
                                rec.flags |= flags::OUTGOING;
                                rec.partner = span(rest_base, name_s + arrow + 2, name_s + name.len());
                            } else {
                                rec.flags |= flags::INCOMING;
                                rec.sender = span(rest_base, name_s, name_s + arrow);
                                rec.partner = rec.sender;
                                let _ = bname;
                            }
                        } else {
                            rec.sender = span(rest_base, name_s, name_s + name.len());
                            rec.partner = rec.sender;
                        }
                    } else if class == ChannelClass::Tell {
                        // -SYSTEM- Pigeon From X / -SYSTEM- Povus Threat Alert
                        rec.flags |= flags::INCOMING;
                        if let Some(from) = name.strip_prefix("Pigeon From ") {
                            rec.flags |= flags::PIGEON;
                            let off = name_s + "Pigeon From ".len();
                            rec.partner = span(rest_base, off, off + from.len());
                            rec.sender = rec.partner;
                        } else {
                            rec.sender = span(rest_base, name_s, name_s + name.len());
                            rec.partner = rec.sender;
                        }
                    } else {
                        rec.sender = span(rest_base, name_s, name_s + name.len());
                    }
                    rec.head = span(rest_base, 0, ci);
                    rec.text = span(rest_base, text_start, text_end.max(text_start));
                }
            }
        }
        ChannelClass::Emote | ChannelClass::ActionEmote => {
            let sp = first.find(' ').unwrap_or(first.len());
            let name = &first[..sp];
            if !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric()) {
                rec.sender = span(rest_base, 0, sp);
            }
        }
        _ => {}
    }
    Some(rec)
}

/// Parse `12:00:00` / `-05:00:00` / `+05:30:00` to seconds.
pub fn parse_offset(s: &str) -> Option<i32> {
    let s = s.trim();
    let (neg, s) =
        if let Some(r) = s.strip_prefix('-') { (true, r) } else { (false, s.strip_prefix('+').unwrap_or(s)) };
    let mut it = s.split(':');
    let h: i32 = it.next()?.trim().parse().ok()?;
    let m: i32 = it.next().unwrap_or("0").trim().parse().ok()?;
    let sec: i32 = it.next().unwrap_or("0").trim().parse().ok()?;
    let v = h * 3600 + m * 60 + sec;
    Some(if neg { -v } else { v })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s<'a>(t: &'a str, sp: Span) -> &'a str {
        &t[sp.0 as usize..sp.1 as usize]
    }

    #[test]
    fn parses_chat_with_links_and_multiline() {
        let t = "26-05-04 23:07:48\t[Trade] Sorrel: WTB\n[Item: Beetle] [Recipe: Poached Egg]\r\n26-05-04 23:07:51\t[Status] Basic Metal Slab x3 added to inventory.\r\n26-08-06 15:12:22\t[Nearby] Quillon: Spooky\r.\nSend shivers\r\n";
        let r = parse_file(t);
        assert_eq!(r.len(), 3);
        assert_eq!(s(t, r[0].sender), "Sorrel");
        assert_eq!(s(t, r[0].text), "WTB");
        assert_eq!(s(t, r[0].links), "[Item: Beetle] [Recipe: Poached Egg]");
        assert!(r[0].flags & flags::HAS_ITEM != 0 && r[0].flags & flags::HAS_RECIPE != 0);
        assert_eq!(r[1].class, ChannelClass::Status);
        assert_eq!(r[1].line, 2);
        assert_eq!(s(t, r[2].text), "Spooky\r.\nSend shivers");
        assert!(r[2].flags & flags::MULTILINE != 0);
    }

    #[test]
    fn parses_tells_and_system() {
        let t = "26-05-08 20:39:51\t[Tell] Leaf->You: hi\r\n26-05-08 20:39:52\t[Tell] You->Brannoc: yo\r\n26-05-20 23:32:43\t[Tell] -SYSTEM- Pigeon From Brannoc: \nYou received: Faded Blue Book\r\n26-05-04 22:55:46\t**************************************** Logged In As Aldra. Server Laeth. Timezone Offset 12:00:00.\r\n26-05-04 22:55:46\t******************** Entering Area: Serbule Hills\r\n";
        let r = parse_file(t);
        assert_eq!(r.len(), 5);
        assert_eq!(s(t, r[0].partner), "Leaf");
        assert!(r[0].flags & flags::INCOMING != 0);
        assert_eq!(s(t, r[1].partner), "Brannoc");
        assert!(r[1].flags & flags::OUTGOING != 0);
        assert_eq!(s(t, r[2].partner), "Brannoc");
        assert_eq!(s(t, r[2].text), "You received: Faded Blue Book");
        assert!(r[2].flags & flags::PIGEON != 0);
        let (n, sv, tz) = r[3].login.unwrap();
        assert_eq!(s(t, n), "Aldra");
        assert_eq!(s(t, sv), "Laeth");
        assert_eq!(tz, 12 * 3600);
        assert_eq!(s(t, r[4].area), "Serbule Hills");
    }

    #[test]
    fn link_line_detection() {
        assert!(is_link_line("[Item: Sprinter's \"Povus Special\" Leggings]"));
        assert!(is_link_line("[Item: A] [Item: B]"));
        assert!(!is_link_line("[Tonight's Povus invasion is worth extra]"));
        assert!(!is_link_line("hello [Item: A]"));
    }
}
