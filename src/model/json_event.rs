//! `[JSON:Type] {…}` event lines (added to the game in November 2026).
//!
//! Known types: AddItem, EarnedXP (and other `…XP` types), RecipeUsage, DeltaFavor, Book, Pigeon,
//! StartQuest, CompleteQuest, EntityReport, Tip, StartHangout. Unknown types are shown raw.

use serde_json::Value;

pub fn parse(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim()).ok()
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn n(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::Number(x)) => {
            if let Some(i) = x.as_i64() {
                i.to_string()
            } else if let Some(f) = x.as_f64() {
                format!("{f:.1}")
            } else {
                x.to_string()
            }
        }
        Some(Value::String(x)) => x.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// Split CamelCase skill names: `IceMagic` → `Ice Magic`.
pub fn split_camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    let mut prev_lower = false;
    for c in s.chars() {
        if c.is_uppercase() && prev_lower {
            out.push(' ');
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        out.push(c);
    }
    out
}

/// One-line human summary of an event.
pub fn summary(event: &str, v: &Value) -> String {
    match event {
        "AddItem" => {
            let stack = v.get("Stack").and_then(|x| x.as_i64()).unwrap_or(1);
            let mut out =
                if stack > 1 { format!("+{} × {}", stack, s(v, "Name")) } else { format!("+ {}", s(v, "Name")) };
            let from = s(v, "FromName");
            if !from.is_empty() {
                out.push_str(&format!("  (from {from})"));
            }
            if let Some(f) = v.get("Flags").and_then(|x| x.as_array()) {
                let flags: Vec<&str> = f.iter().filter_map(|x| x.as_str()).collect();
                if !flags.is_empty() {
                    out.push_str(&format!("  [{}]", flags.join(", ")));
                }
            }
            out
        }
        e if e.ends_with("XP") && v.get("Skill").is_some() => {
            let skill = split_camel(s(v, "Skill"));
            let old = n(v, "OldLevel");
            let new = n(v, "NewLevel");
            let lvl = if old != new { format!("  level {old} → {new}!") } else { format!("  (level {new})") };
            format!("{skill}  +{} XP{lvl}", n(v, "XP"))
        }
        "RecipeUsage" => format!("{}  (completions: {})", s(v, "RecipeName"), n(v, "Completions")),
        "DeltaFavor" => {
            let npc = s(v, "Npc").trim_start_matches("NPC_");
            let d = v.get("Delta").and_then(|x| x.as_f64()).unwrap_or(0.0);
            format!("{}  {:+.1} favor", split_camel(npc), d)
        }
        "Book" | "Pigeon" | "EntityReport" | "Tip" => {
            let title = s(v, "Title").replace("\\n", " ").replace('\n', " ");
            let body = strip_rich_text(s(v, "Body"));
            let first = body.split('\n').map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            let first: String = first.chars().take(90).collect();
            format!("{}  — {}", title.trim(), first)
        }
        "StartQuest" | "CompleteQuest" => format!("Quest #{}", n(v, "QuestId")),
        "StartHangout" => {
            let secs = v.get("SecondsRemaining").and_then(|x| x.as_i64()).unwrap_or(0);
            format!("{} — {}  ({})", s(v, "Npc"), s(v, "Description"), crate::util::time::duration_short(secs))
        }
        _ => compact(v),
    }
}

/// Compact `k: v, k: v` rendering of an object.
pub fn compact(v: &Value) -> String {
    match v {
        Value::Object(m) => m
            .iter()
            .map(|(k, x)| match x {
                Value::String(s) => format!("{k}: {s}"),
                other => format!("{k}: {other}"),
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}

/// Remove Unity rich-text tags (`<b>`, `<color=#fff>`, …).
pub fn strip_rich_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Keys used for the event viewer's "fields" table, in a pleasant order.
pub fn ordered_fields(v: &Value) -> Vec<(String, String)> {
    match v {
        Value::Object(m) => m
            .iter()
            .filter(|(k, _)| k.as_str() != "Body")
            .map(|(k, x)| {
                let val = match x {
                    Value::String(s) => s.clone(),
                    Value::Array(a) => a
                        .iter()
                        .map(|e| e.as_str().map(str::to_string).unwrap_or(e.to_string()))
                        .collect::<Vec<_>>()
                        .join(", "),
                    other => other.to_string(),
                };
                (k.clone(), val)
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summaries() {
        let v = parse(r#"{"Name": "Bottle of Milk", "TypeId": 5010, "Stack": 5, "Flags": ["NO-RESELL"]}"#).unwrap();
        assert_eq!(summary("AddItem", &v), "+5 × Bottle of Milk  [NO-RESELL]");
        let v = parse(r#"{"Skill":"IceMagic", "XP": 98, "OldLevel": 1, "NewLevel": 2}"#).unwrap();
        assert_eq!(summary("EarnedXP", &v), "Ice Magic  +98 XP  level 1 → 2!");
        let v = parse(r#"{"Npc":"NPC_Pegast", "Delta": 27.846}"#).unwrap();
        assert_eq!(summary("DeltaFavor", &v), "Pegast  +27.8 favor");
    }
}
