//! Combat line parsing and classification.
//!
//! Shapes observed in the logs (the combat log only records events where *you* are the actor
//! or the target):
//! * `Self: Ability 9 on Enemy #123! Dmg: 2597 health, 2596 armor. (FATALITY!)`
//! * `Enemy #123: Water Spit on Self (CRIT!) Dmg: 395 health, 86 armor`
//! * `Enemy #123: Dinoslash on Self! Dmg:  none`
//! * `Enemy #123: TurretCrystalZap on Self (EVADED!)`
//! * `Ally #456: Healing Mist 7 on Self!` (heals / buffs: no damage part)
//! * `Self: Ice Armor 5 on Self!` (self buffs)
//! * `Self: Suffered indirect dmg: -30 health, -9 armor` (DoTs, environment)
//! * `Self: Recovered: 134 health, 135 armor, 191 power`

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum CombatKind {
    /// You damaged something.
    DamageDealt,
    /// Your attack connected but did no damage (`Dmg: none`), or was evaded.
    YourMisses,
    /// Your non-damaging ability on someone else (heals, debuffs, utility).
    YourUtility,
    /// Something damaged you.
    DamageTaken,
    /// An attack on you that did no damage or that you evaded.
    AttacksAvoided,
    /// Damage over time / environmental damage you suffered.
    IndirectDamage,
    /// Health / armor / power you recovered.
    Recovery,
    /// Your own buffs on yourself.
    SelfBuff,
    /// Heals / buffs from other players.
    AllySupport,
    /// Effects on you from pets, summons, objects and NPCs (no damage).
    OtherEffects,
    Unparsed,
}

impl CombatKind {
    pub const ALL: [CombatKind; 11] = [
        CombatKind::DamageDealt,
        CombatKind::YourMisses,
        CombatKind::YourUtility,
        CombatKind::DamageTaken,
        CombatKind::AttacksAvoided,
        CombatKind::IndirectDamage,
        CombatKind::Recovery,
        CombatKind::SelfBuff,
        CombatKind::AllySupport,
        CombatKind::OtherEffects,
        CombatKind::Unparsed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CombatKind::DamageDealt => "Your damage",
            CombatKind::YourMisses => "Your misses / no damage",
            CombatKind::YourUtility => "Your heals & utility",
            CombatKind::DamageTaken => "Damage taken",
            CombatKind::AttacksAvoided => "Attacks avoided",
            CombatKind::IndirectDamage => "Indirect / environmental",
            CombatKind::Recovery => "Recovered",
            CombatKind::SelfBuff => "Self buffs",
            CombatKind::AllySupport => "Ally heals & buffs",
            CombatKind::OtherEffects => "Pets, summons & NPC effects",
            CombatKind::Unparsed => "Other",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            CombatKind::DamageDealt => "DEALT",
            CombatKind::YourMisses => "MISS",
            CombatKind::YourUtility => "UTIL",
            CombatKind::DamageTaken => "TAKEN",
            CombatKind::AttacksAvoided => "AVOID",
            CombatKind::IndirectDamage => "DOT",
            CombatKind::Recovery => "REGEN",
            CombatKind::SelfBuff => "SELF",
            CombatKind::AllySupport => "ALLY",
            CombatKind::OtherEffects => "EFFECT",
            CombatKind::Unparsed => "OTHER",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Amounts {
    pub health: i64,
    pub armor: i64,
    pub power: i64,
    pub other: Vec<(String, i64)>,
}

impl Amounts {
    pub fn total(&self) -> i64 {
        self.health + self.armor + self.power + self.other.iter().map(|o| o.1).sum::<i64>()
    }
}

#[derive(Clone, Debug)]
pub struct CombatEvent {
    pub kind: CombatKind,
    pub actor: String,
    pub actor_id: Option<u64>,
    pub ability: String,
    pub target: String,
    pub target_id: Option<u64>,
    pub amounts: Amounts,
    pub no_damage: bool,
    pub crit: bool,
    pub evaded: bool,
    pub fatal: bool,
}

/// Split `Name #123` into ("Name", Some(123)). Handles names like `Energy Key #1 #9677840`.
fn split_id(s: &str) -> (String, Option<u64>) {
    let s = s.trim();
    if let Some(i) = s.rfind(" #") {
        if let Ok(id) = s[i + 2..].parse::<u64>() {
            return (s[..i].to_string(), Some(id));
        }
    }
    (s.to_string(), None)
}

fn parse_amounts(s: &str, negative: bool) -> Amounts {
    let mut a = Amounts::default();
    for part in s.split(',') {
        let part = part.trim().trim_end_matches('.');
        let mut it = part.splitn(2, ' ');
        let n = it.next().unwrap_or("");
        let what = it.next().unwrap_or("").trim();
        let n = n.trim_start_matches(if negative { '-' } else { '+' });
        let Ok(v) = n.parse::<i64>() else { continue };
        match what {
            "health" => a.health += v,
            "armor" => a.armor += v,
            "power" => a.power += v,
            other => a.other.push((other.to_string(), v)),
        }
    }
    a
}

/// Is `name` likely a player? Player names are a single alphanumeric word.
pub fn looks_like_player(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric())
}

/// Parse a combat line body (text after `[Combat] `). `self_name` is the logged-in character.
pub fn parse(line: &str, self_name: &str, is_known_player: impl Fn(&str) -> bool) -> CombatEvent {
    let mut ev = CombatEvent {
        kind: CombatKind::Unparsed,
        actor: String::new(),
        actor_id: None,
        ability: String::new(),
        target: String::new(),
        target_id: None,
        amounts: Amounts::default(),
        no_damage: false,
        crit: false,
        evaded: false,
        fatal: false,
    };
    let Some(colon) = line.find(": ") else {
        ev.ability = line.to_string();
        return ev;
    };
    let (actor, actor_id) = split_id(&line[..colon]);
    ev.actor = actor;
    ev.actor_id = actor_id;
    let rest = &line[colon + 2..];
    let actor_is_self = ev.actor_id.is_none() && (ev.actor == self_name || self_name.is_empty());

    if let Some(r) = rest.strip_prefix("Suffered indirect dmg: ") {
        ev.kind = CombatKind::IndirectDamage;
        ev.amounts = parse_amounts(r, true);
        ev.target = ev.actor.clone();
        return ev;
    }
    if let Some(r) = rest.strip_prefix("Recovered: ") {
        ev.kind = CombatKind::Recovery;
        ev.amounts = parse_amounts(r, false);
        ev.target = ev.actor.clone();
        return ev;
    }

    // "<ability> on <target><marker> [Dmg: …][. (FATALITY!)]"
    let marker = rest.find('!').into_iter().chain(rest.find(" (")).min().unwrap_or(rest.len());
    let head = &rest[..marker];
    let padded;
    let (head, shift) = if head.starts_with("on ") {
        padded = format!(" {head}");
        (padded.as_str(), 1usize)
    } else {
        (head, 0usize)
    };
    let Some(on) = head.rfind(" on ") else {
        ev.ability = rest.to_string();
        return ev;
    };
    let ability = head[..on].trim().to_string();
    let after = &rest[on + 4 - shift..];
    finish_target(ev, &ability, after, actor_is_self, self_name, &is_known_player)
}

fn finish_target(
    mut ev: CombatEvent,
    ability: &str,
    after: &str,
    actor_is_self: bool,
    self_name: &str,
    is_known_player: &impl Fn(&str) -> bool,
) -> CombatEvent {
    ev.ability = ability.to_string();
    // Target ends at '!' or ' (' marker.
    let t_end = after.find(" (").into_iter().chain(after.find('!')).min().unwrap_or(after.len());
    let (target, target_id) = split_id(&after[..t_end]);
    ev.target = target;
    ev.target_id = target_id;
    let tail = &after[t_end..];
    ev.crit = tail.contains("(CRIT!)");
    ev.evaded = tail.contains("(EVADED!)");
    ev.fatal = tail.contains("(FATALITY!)");
    let has_dmg = if let Some(i) = tail.find("Dmg:") {
        let d = tail[i + 4..].trim();
        let d = d.split(". (").next().unwrap_or(d);
        if d.trim() == "none" {
            ev.no_damage = true;
        } else {
            ev.amounts = parse_amounts(d, false);
        }
        true
    } else {
        false
    };
    let target_is_self = ev.target_id.is_none() && (ev.target == self_name);
    ev.kind = if actor_is_self {
        if target_is_self {
            CombatKind::SelfBuff
        } else if has_dmg && !ev.no_damage {
            CombatKind::DamageDealt
        } else if has_dmg || ev.evaded {
            CombatKind::YourMisses
        } else {
            CombatKind::YourUtility
        }
    } else if has_dmg && !ev.no_damage {
        CombatKind::DamageTaken
    } else if has_dmg || ev.evaded {
        CombatKind::AttacksAvoided
    } else if is_known_player(&ev.actor) || looks_like_player(&ev.actor) {
        CombatKind::AllySupport
    } else {
        CombatKind::OtherEffects
    };
    ev
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> CombatEvent {
        parse(s, "Aldra", |_| false)
    }

    #[test]
    fn classifies() {
        let e = p("Aldra: Flamestrike 9 on Ice Bear #2535450! Dmg: 3462 health, 643 armor. (FATALITY!)");
        assert_eq!(e.kind, CombatKind::DamageDealt);
        assert_eq!(e.target, "Ice Bear");
        assert_eq!(e.amounts.health, 3462);
        assert_eq!(e.amounts.armor, 643);
        assert!(e.fatal);
        let e = p("Seaworm #1880842: Water Spit on Aldra (CRIT!) Dmg: 395 health, 86 armor");
        assert_eq!(e.kind, CombatKind::DamageTaken);
        assert!(e.crit);
        assert_eq!(e.actor, "Seaworm");
        let e = p("Deinonychus #2211379: Dinoslash on Aldra! Dmg:  none");
        assert_eq!(e.kind, CombatKind::AttacksAvoided);
        let e = p("Defense Crystal #7254551: TurretCrystalZap on Aldra (EVADED!)");
        assert_eq!(e.kind, CombatKind::AttacksAvoided);
        assert!(e.evaded);
        let e = p("Velka #1: Triage 5 on Aldra!");
        assert_eq!(e.kind, CombatKind::AllySupport);
        let e = p("Summoned Golem Minion #22: Healing Mist 7 on Aldra!");
        assert_eq!(e.kind, CombatKind::OtherEffects);
        let e = p("Aldra: Ice Armor 5 on Aldra!");
        assert_eq!(e.kind, CombatKind::SelfBuff);
        let e = p("Aldra: Suffered indirect dmg: -30 health, -9 armor");
        assert_eq!(e.kind, CombatKind::IndirectDamage);
        assert_eq!(e.amounts.health, 30);
        let e = p("Aldra: Recovered: 134 health, 135 armor, 191 power");
        assert_eq!(e.kind, CombatKind::Recovery);
        assert_eq!(e.amounts.power, 191);
        let e = p("Aldra: Withering Shroud 3 on Energy Key #1 #9677840! Dmg: 90 health, 90 armor");
        assert_eq!(e.target, "Energy Key #1");
        let e = p("Aktaari Guardian #250423:  on Aldra! Dmg: 88 health, 88 armor");
        assert_eq!(e.kind, CombatKind::DamageTaken);
        let e = p("Aldra: Marking Cut 6 on Pumpkin #7434106 (EVADED!)");
        assert_eq!(e.kind, CombatKind::YourMisses);
        let e = p("Aldra: Treat Disease 3 on Merrit #7368794!");
        assert_eq!(e.kind, CombatKind::YourUtility);
    }
}
