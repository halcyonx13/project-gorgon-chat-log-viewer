//! Drop rate reports: how often an item entered the inventory between two messages, what was
//! fought and where.

use super::channel::ChannelClass;
use super::combat::{self, CombatKind};
use super::parser::flags;
use super::store::{LogStore, NONE};
use crate::util::time;
use std::collections::{HashMap, HashSet};

/// The item being counted.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: String,
    /// `TypeId`s with that name (matches renamed equipment, where the log has the id).
    pub ids: Vec<u32>,
    /// Ignore pickups of more than this many at once (deliveries, storage, stacks on the ground).
    pub max_stack: Option<u32>,
}

impl Target {
    fn counts(&self, count: u32) -> bool {
        self.max_stack.is_none_or(|m| count <= m)
    }
}

/// The target item entering the inventory once (possibly as a stack).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    pub utc: i64,
    pub count: u32,
}

/// A tell the player sent to their own character.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub utc: i64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub start: i64,
    pub end: i64,
    pub pickups: Vec<Pickup>,
    pub total: u64,
    /// Pickups left out for being too large, and how many items they held.
    pub ignored: (u32, u64),
    pub notes: Vec<Note>,
    /// Enemy types with how many different enemies of each were fought, most first.
    pub enemies: Vec<(String, u32)>,
    /// Zones fought in with how many enemies were fought there, most first. Without any combat:
    /// the zones the range covers (count 0).
    pub zones: Vec<(String, u32)>,
}

/// `Cotton x5 added to inventory.` → ("Cotton", 5).
pub fn parse_pickup(text: &str) -> Option<(&str, u32)> {
    let s = text.trim_end().strip_suffix(" added to inventory.")?;
    if let Some(i) = s.rfind(" x") {
        if let Ok(n) = s[i + 2..].parse::<u32>() {
            return Some((&s[..i], n));
        }
    }
    Some((s, 1))
}

fn type_id(json: &str) -> Option<u32> {
    let rest = &json[json.find("\"TypeId\":")? + 9..];
    let rest = rest.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// How many of the target entered the inventory in message `i`, if any.
fn pickup_at(store: &LogStore, i: usize, target: &Target) -> Option<u32> {
    let m = &store.msgs[i];
    if store.class(m) != ChannelClass::Status {
        return None;
    }
    let (name, count) = parse_pickup(store.text(m))?;
    // Since November 2026 the game follows each of these lines with an [JSON:AddItem] line for
    // the same pickup, which has the exact item type. Count it once.
    let id = || {
        let j = store.msgs.get(i + 1).filter(|j| store.event_name(j) == Some("AddItem"))?;
        type_id(store.text(j))
    };
    let hit = name == target.name || id().is_some_and(|id| target.ids.contains(&id));
    (hit && count > 0).then_some(count)
}

/// A farming session: a period in which the item kept being collected.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// The messages of its first and last pickup.
    pub first: u32,
    pub last: u32,
    pub start: i64,
    pub end: i64,
    pub count: u64,
}

impl Block {
    pub fn secs(&self) -> i64 {
        self.end - self.start
    }
}

/// Farming sessions since `since` (UTC seconds), oldest first. A pause longer than `gap`
/// seconds between pickups starts a new one.
pub fn blocks(store: &LogStore, target: &Target, since: i64, gap: i64) -> Vec<Block> {
    // Log files are named by day: skip the ones that end well before the period.
    let day = time::naive_of(since).date() - chrono::Days::new(2);
    let from = store.files.iter().find(|f| f.date.is_none_or(|d| d >= day)).map(|f| f.first_msg);
    let Some(from) = from else { return Vec::new() };
    let mut out: Vec<Block> = Vec::new();
    for i in from as usize..store.msgs.len() {
        let Some(count) = pickup_at(store, i, target).filter(|&c| target.counts(c)) else { continue };
        let m = &store.msgs[i];
        let utc = time::utc_of(m.time, m.tz_off);
        if utc < since {
            continue;
        }
        match out.last_mut() {
            Some(b) if utc - b.end <= gap => {
                b.last = i as u32;
                b.end = b.end.max(utc);
                b.count += count as u64;
            }
            _ => out.push(Block { first: i as u32, last: i as u32, start: utc, end: utc, count: count as u64 }),
        }
    }
    out
}

/// Report on messages `first..=last`.
pub fn compute(store: &LogStore, first: u32, last: u32, target: &Target) -> Report {
    let mut r = Report::default();
    let n = store.msgs.len();
    if n == 0 || first > last || last as usize >= n {
        return r;
    }
    let utc = |i: usize| {
        let m = &store.msgs[i];
        time::utc_of(m.time, m.tz_off)
    };
    r.start = utc(first as usize);
    r.end = utc(last as usize).max(r.start);
    let mut fought: HashSet<(String, u64)> = HashSet::new();
    let mut by_type: HashMap<String, u32> = HashMap::new();
    // Zones by first appearance, so ties keep their order.
    let mut zones: Vec<(u32, u32)> = Vec::new();
    for i in first as usize..=last as usize {
        let m = &store.msgs[i];
        // The store carries the zone forward from earlier messages, so this is right even when
        // the zone was entered before the range starts.
        if !zones.iter().any(|z| z.0 == m.area) {
            zones.push((m.area, 0));
        }
        match store.class(m) {
            ChannelClass::Status => {
                if let Some(count) = pickup_at(store, i, target) {
                    if !target.counts(count) {
                        r.ignored.0 += 1;
                        r.ignored.1 += count as u64;
                        continue;
                    }
                    r.pickups.push(Pickup { utc: utc(i), count });
                    r.total += count as u64;
                }
            }
            ChannelClass::Tell => {
                // A tell to yourself is logged twice (sent and received): use the sent one.
                if m.has(flags::OUTGOING) && m.partner != NONE && m.partner == m.sender {
                    r.notes.push(Note { utc: utc(i), text: store.text(m).replace("\r\n", "\n").trim().to_string() });
                }
            }
            ChannelClass::Combat => {
                let ev = combat::parse(store.text(m), store.character_name(m).unwrap_or(""), |_| false);
                let enemy = match ev.kind {
                    CombatKind::DamageDealt | CombatKind::YourMisses => (ev.target, ev.target_id),
                    CombatKind::DamageTaken | CombatKind::AttacksAvoided => (ev.actor, ev.actor_id),
                    _ => continue,
                };
                let (name, Some(id)) = enemy else { continue };
                if fought.insert((name.clone(), id)) {
                    *by_type.entry(name).or_default() += 1;
                    if let Some(z) = zones.iter_mut().find(|z| z.0 == m.area) {
                        z.1 += 1;
                    }
                }
            }
            _ => {}
        }
    }
    // Times can step back slightly across a clock or time zone change.
    r.pickups.sort_by_key(|p| p.utc);
    r.notes.sort_by_key(|p| p.utc);
    r.enemies = by_type.into_iter().collect();
    r.enemies.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if zones.iter().any(|z| z.1 > 0) {
        zones.retain(|z| z.1 > 0);
    } else if zones.iter().any(|z| z.0 != NONE) {
        zones.retain(|z| z.0 != NONE);
    }
    zones.sort_by_key(|z| std::cmp::Reverse(z.1));
    r.zones = zones
        .into_iter()
        .map(|(a, c)| (if a == NONE { "Unknown area".to_string() } else { store.areas.name(a).to_string() }, c))
        .collect();
    r
}

impl Report {
    pub fn secs(&self) -> i64 {
        self.end - self.start
    }

    pub fn per_minute(&self) -> Option<f64> {
        (self.secs() > 0).then(|| self.total as f64 * 60.0 / self.secs() as f64)
    }

    /// A rate per `unit` seconds is only an estimate when less time than that was measured.
    pub fn is_estimate(&self, unit: i64) -> bool {
        self.secs() > 0 && self.secs() < unit
    }

    pub fn unique_enemies(&self) -> u32 {
        self.enemies.iter().map(|e| e.1).sum()
    }

    pub fn bin_count(&self, bin_secs: i64) -> usize {
        // A range of exactly n bins has n columns; the last moment belongs to the last one.
        ((self.secs() + bin_secs - 1) / bin_secs).max(1) as usize
    }

    /// Items collected per `bin_secs`, counted from the start of the range.
    pub fn bins(&self, bin_secs: i64) -> Vec<u32> {
        let n = self.bin_count(bin_secs);
        let mut v = vec![0u32; n];
        for p in &self.pickups {
            let i = ((p.utc - self.start).max(0) / bin_secs) as usize;
            v[i.min(n - 1)] += p.count;
        }
        v
    }

    /// The report as text to paste elsewhere.
    pub fn text(&self, item: &str) -> String {
        let zones: Vec<&str> = self.zones.iter().map(|z| z.0.as_str()).collect();
        let mut s = format!(
            "{} {item} Farm Results / Time: {} | Collected: {} | Per minute: {} | Number of unique enemy types: {}",
            zones.join(", "),
            fmt_duration(self.secs()),
            self.total,
            match self.per_minute() {
                Some(v) if self.is_estimate(60) => format!("{} (estimated)", fmt_rate(v)),
                Some(v) => fmt_rate(v),
                None => "-".into(),
            },
            self.enemies.len()
        );
        let top: Vec<&str> = self.enemies.iter().take(5).map(|e| e.0.as_str()).collect();
        if !top.is_empty() {
            s.push_str(&format!(" | Top {} enemy types: {}", top.len(), top.join(", ")));
        }
        s
    }
}

/// `2h 5m`, `48m`, or seconds below a minute.
pub fn fmt_duration(secs: i64) -> String {
    match (secs / 3600, secs % 3600 / 60) {
        (0, 0) => format!("{secs}s"),
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// A length of time in words, to two units: `1 day 3 hours`, `4 hours 10 minutes`.
pub fn fmt_span(secs: i64) -> String {
    let part = |n: i64, unit: &str| match n {
        0 => String::new(),
        1 => format!("1 {unit}"),
        n => format!("{n} {unit}s"),
    };
    let m = secs.max(0) / 60;
    let (a, b) = match m {
        0 => return "less than a minute".into(),
        1..60 => (part(m, "minute"), String::new()),
        60..1440 => (part(m / 60, "hour"), part(m % 60, "minute")),
        _ => (part(m / 1440, "day"), part(m % 1440 / 60, "hour")),
    };
    if b.is_empty() { a } else { format!("{a} {b}") }
}

/// Two decimals; more for rates that would otherwise round to almost nothing, none for big ones.
pub fn fmt_rate(v: f64) -> String {
    match v {
        0.0 => "0".into(),
        v if v < 0.1 => format!("{v:.4}"),
        v if v < 1000.0 => format!("{v:.2}"),
        v => format!("{v:.0}"),
    }
}

/// Neighbouring events drawn as one point.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    pub x: f32,
    pub weight: u32,
    /// Which events (indices into the input) it stands for.
    pub range: std::ops::Range<usize>,
}

/// Merge events (`x` ascending) until no two points overlap. `half_width` is the space a point of
/// a given weight needs on each side.
pub fn cluster(events: &[(f32, u32)], gap: f32, half_width: impl Fn(u32) -> f32) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    for (i, &(x, weight)) in events.iter().enumerate() {
        let mut c = Cluster { x, weight, range: i..i + 1 };
        while let Some(p) = out.last() {
            if c.x - p.x >= half_width(p.weight) + half_width(c.weight) + gap {
                break;
            }
            let p = out.pop().unwrap();
            let w = p.weight + c.weight;
            c = Cluster {
                x: (p.x * p.weight as f32 + c.x * c.weight as f32) / w.max(1) as f32,
                weight: w,
                range: p.range.start..c.range.end,
            };
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::store::LoadProgress;

    const LOG: &str = "26-11-20 09:00:00\t**** Logged In As Aldra. Server Dreva. Timezone Offset 13:00:00.\r
26-11-20 09:00:00\t******************** Entering Area: Serbule\r
26-11-20 09:30:00\t[Global] Velka: hello\r
26-11-20 09:30:10\t[Combat] Aldra: Fire Bolt 7 on Wild Boar #11! Dmg: 412 health, 120 armor\r
26-11-20 09:30:12\t[Combat] Wild Boar #11: Gore on Aldra! Dmg: 5 health\r
26-11-20 09:30:20\t[Status] Cotton added to inventory.\r
26-11-20 09:30:20\t[JSON:AddItem] {\"Name\": \"Cotton\", \"TypeId\": 12501, \"Stack\": 1, \"Flags\": []}\r
26-11-20 09:31:00\t[Tell] Aldra->You: switched spot\r
26-11-20 09:31:00\t[Tell] You->Aldra: switched spot\r
26-11-20 09:31:05\t[Tell] You->Velka: not a note\r
26-11-20 09:32:00\t[Combat] Aldra: Fire Bolt 7 on Wild Boar #12 (EVADED!)\r
26-11-20 09:32:30\t[Combat] Aldra: Suffered indirect dmg: -30 health, -9 armor\r
26-11-20 09:33:00\t[Status] Soft Cotton x5 added to inventory.\r
26-11-20 09:33:00\t[JSON:AddItem] {\"Name\": \"Soft Cotton\", \"TypeId\": 12501, \"Stack\": 5, \"Flags\": []}\r
26-11-20 09:33:30\t[Status] Cotton Shirt added to inventory.\r
26-11-20 09:34:00\t******************** Entering Area: Eltibule\r
26-11-20 09:34:30\t[Combat] Panther #9: Bite on Aldra (EVADED!)\r
26-11-20 09:40:00\t[Global] Velka: bye\r
26-11-20 09:41:00\t[Status] Cotton x9 added to inventory.\r
";

    fn store() -> LogStore {
        // Tests run side by side: give each its own folder.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pgchat-drops-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Chat-26-11-20.log"), LOG).unwrap();
        let s = LogStore::load(&dir, &LoadProgress::default());
        let _ = std::fs::remove_dir_all(&dir);
        s
    }

    #[test]
    fn reports_on_a_range() {
        let s = store();
        let at = |t: &str| (0..s.msgs.len()).find(|&i| s.raw(&s.msgs[i]).contains(t)).unwrap() as u32;
        let target = Target { name: "Cotton".into(), ids: vec![12501], max_stack: None };
        let r = compute(&s, at("hello"), at("bye"), &target);
        // Status + JSON lines count once, stacks count in full, renamed items match by type,
        // similar names and later pickups don't.
        assert_eq!(r.pickups.iter().map(|p| p.count).collect::<Vec<_>>(), [1, 5]);
        assert_eq!((r.total, r.secs(), r.ignored), (6, 600, (0, 0)));
        // Only single pickups: the stack of 5 is left out, and reported as such.
        let single = Target { max_stack: Some(1), ..target.clone() };
        let one = compute(&s, at("hello"), at("bye"), &single);
        assert_eq!((one.total, one.ignored, one.pickups.len()), (1, (1, 5), 1));
        let five = compute(&s, at("hello"), at("bye"), &Target { max_stack: Some(5), ..target.clone() });
        assert_eq!((five.total, five.ignored), (6, (0, 0)));
        assert_eq!(r.per_minute(), Some(0.6));
        // The note to self appears once; other tells aren't notes.
        assert_eq!(r.notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["switched spot"]);
        // The same boar twice is one enemy.
        assert_eq!(r.enemies, [("Wild Boar".to_string(), 2), ("Panther".to_string(), 1)]);
        // Serbule was entered before the range.
        assert_eq!(r.zones, [("Serbule".to_string(), 2), ("Eltibule".to_string(), 1)]);
        assert_eq!(r.bins(60), [1, 0, 0, 5, 0, 0, 0, 0, 0, 0]);
        assert_eq!(r.bins(600), [6]);
        assert_eq!(
            r.text("Cotton"),
            "Serbule, Eltibule Cotton Farm Results / Time: 10m | Collected: 6 | Per minute: 0.60 | Number of unique enemy types: 2 | Top 2 enemy types: Wild Boar, Panther"
        );
        // Another item over the same range.
        let r = compute(&s, at("hello"), at("bye"), &Target { name: "Cotton Shirt".into(), ids: vec![], max_stack: None });
        assert_eq!(r.total, 1);
        // A range without combat still knows its zone.
        let r = compute(&s, at("Soft Cotton"), at("Soft Cotton"), &target);
        assert_eq!(r.zones, [("Serbule".to_string(), 0)]);
        assert_eq!((r.per_minute(), r.bins(60)), (None, vec![5]));
    }

    #[test]
    fn finds_collection_blocks() {
        let s = store();
        let target = Target { name: "Cotton".into(), ids: vec![12501], max_stack: None };
        let line = |i: u32| s.raw(&s.msgs[i as usize]).lines().next().unwrap().to_string();
        let all = blocks(&s, &target, 0, 30 * 60);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].count, all[0].secs()), (15, 640));
        assert!(line(all[0].first).contains("Cotton added") && line(all[0].last).contains("Cotton x9"));
        // Pickups are 160 s and 480 s apart: a pause must be longer than the gap to split.
        let counts = |gap| blocks(&s, &target, 0, gap).iter().map(|b| b.count).collect::<Vec<_>>();
        assert_eq!((counts(480), counts(479), counts(159)), (vec![15], vec![6, 9], vec![1, 5, 9]));
        // Large pickups don't start, extend or join sessions.
        let small = Target { max_stack: Some(5), ..target.clone() };
        assert_eq!(blocks(&s, &small, 0, 480).iter().map(|b| (b.count, b.secs())).collect::<Vec<_>>(), [(6, 160)]);
        // Older pickups are left out.
        let late = blocks(&s, &target, all[0].end - 60, 1800);
        assert_eq!((late.len(), late[0].count, late[0].secs()), (1, 9, 0));
        assert!(blocks(&s, &target, all[0].end + 5 * 86400, 1800).is_empty());
    }

    /// On the real logs, when present: sessions and reports agree on how much was collected.
    #[test]
    fn sessions_add_up_on_real_logs() {
        let dir = std::path::Path::new("ChatLogs");
        if !dir.is_dir() {
            return;
        }
        let s = LogStore::load(dir, &LoadProgress::default());
        for max_stack in [None, Some(1)] {
            let target = Target { name: "Cotton".into(), ids: vec![12501], max_stack };
            let t = std::time::Instant::now();
            let b = blocks(&s, &target, 0, 1800);
            println!("{} sessions in {} messages: {:?}", b.len(), s.msgs.len(), t.elapsed());
            let r = compute(&s, 0, s.msgs.len() as u32 - 1, &target);
            assert_eq!(b.iter().map(|b| b.count).sum::<u64>(), r.total);
            assert!(r.total > 0 && (r.ignored.0 > 0) == max_stack.is_some());
        }
    }

    #[test]
    fn short_ranges_give_estimates() {
        let r = |secs| Report { start: 0, end: secs, total: 3, ..Default::default() };
        assert!(r(600).is_estimate(3600) && !r(600).is_estimate(60));
        assert!(!r(3600).is_estimate(3600) && !r(0).is_estimate(60));
        assert!(r(30).text("X").contains("Per minute: 6.00 (estimated) |"));
        assert!(r(60).text("X").contains("Per minute: 3.00 |"));
        assert_eq!(fmt_span(4 * 3600 + 600), "4 hours 10 minutes");
        assert_eq!(fmt_span(27 * 3600 + 59), "1 day 3 hours");
        assert_eq!((fmt_span(3600), fmt_span(60), fmt_span(59)), ("1 hour".into(), "1 minute".into(), "less than a minute".into()));
    }

    #[test]
    fn points_never_overlap() {
        let ev: Vec<(f32, u32)> = (0..200).map(|i| ((i * i % 997) as f32, 1 + i % 4)).collect();
        let mut ev = ev;
        ev.sort_by(|a, b| a.0.total_cmp(&b.0));
        let hw = |w: u32| 3.0 + (w as f32).sqrt() * 2.0;
        let c = cluster(&ev, 3.0, hw);
        assert!(c.len() > 1);
        for p in c.windows(2) {
            assert!(p[1].x - p[0].x >= hw(p[0].weight) + hw(p[1].weight) + 3.0);
            assert_eq!(p[0].range.end, p[1].range.start);
        }
        assert_eq!(c.iter().map(|c| c.weight).sum::<u32>(), ev.iter().map(|e| e.1).sum::<u32>());
    }

    #[test]
    fn durations_and_pickups() {
        assert_eq!(fmt_duration(45), "45s");
        assert_eq!(fmt_duration(3600 * 2 + 300), "2h 5m");
        assert_eq!(fmt_duration(7200), "2h");
        assert_eq!(parse_pickup("Ground Flower Seeds x100 added to inventory."), Some(("Ground Flower Seeds", 100)));
        assert_eq!(parse_pickup("Tailoring: Mask added to inventory."), Some(("Tailoring: Mask", 1)));
        assert_eq!(parse_pickup("You earned 5 XP"), None);
    }
}
