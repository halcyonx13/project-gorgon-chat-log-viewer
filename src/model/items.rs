//! The game's item list (`items.json`).

use serde::Deserialize;
use std::collections::HashMap;

/// One item name. Some names are shared by several item types.
#[derive(Clone, Debug)]
pub struct ItemEntry {
    pub name: String,
    lower: String,
    pub icon: u32,
    /// Every `TypeId` with this name.
    pub ids: Vec<u32>,
}

#[derive(Default)]
pub struct ItemDb {
    /// Sorted by name.
    pub items: Vec<ItemEntry>,
    by_name: HashMap<String, usize>,
    /// The game data version it came from.
    pub version: String,
}

#[derive(Deserialize)]
struct RawItem {
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "IconId", default)]
    icon: u32,
}

impl ItemDb {
    pub fn parse(json: &str) -> Result<Self, String> {
        let raw: HashMap<String, RawItem> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut all: Vec<(u32, RawItem)> = raw
            .into_iter()
            .filter_map(|(k, v)| Some((k.strip_prefix("item_")?.parse().ok()?, v)))
            .filter(|(_, v)| !v.name.trim().is_empty())
            .collect();
        all.sort_by_key(|(id, _)| *id);
        let mut map: HashMap<String, ItemEntry> = HashMap::new();
        for (id, r) in all {
            let lower = r.name.to_lowercase();
            map.entry(r.name.clone())
                .or_insert(ItemEntry { name: r.name, lower, icon: r.icon, ids: Vec::new() })
                .ids
                .push(id);
        }
        let mut items: Vec<ItemEntry> = map.into_values().collect();
        items.sort_by(|a, b| a.lower.cmp(&b.lower).then_with(|| a.name.cmp(&b.name)));
        let by_name = items.iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect();
        Ok(Self { items, by_name, version: String::new() })
    }

    pub fn get(&self, name: &str) -> Option<&ItemEntry> {
        self.by_name.get(name).map(|&i| &self.items[i])
    }

    /// Items whose name contains every word of `q`: exact names first, then names that start
    /// with it, then names with a word that starts with it, then the rest.
    pub fn search(&self, q: &str, limit: usize) -> Vec<usize> {
        let q = q.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, e)| words.iter().all(|w| e.lower.contains(w)))
            .map(|(i, e)| {
                let rank = if e.lower == q {
                    0
                } else if e.lower.starts_with(&q) {
                    1
                } else if e.lower.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(words[0])) {
                    2
                } else {
                    3
                };
                (rank, i)
            })
            .collect();
        hits.sort();
        hits.into_iter().take(limit).map(|(_, i)| i).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_names_and_ranks_matches() {
        let db = ItemDb::parse(
            r#"{"item_1":{"Name":"Empty Bottle","IconId":5009},"item_2":{"Name":"Bottle of Milk","IconId":1},
                "item_3":{"Name":"Bottle","IconId":2},"item_7":{"Name":"Bottle","IconId":3},"item_9":{"Name":"Unbottled","IconId":3}}"#,
        )
        .unwrap();
        assert_eq!(db.get("Bottle").unwrap().ids, vec![3, 7]);
        let names: Vec<&str> = db.search("bottle", 10).into_iter().map(|i| db.items[i].name.as_str()).collect();
        assert_eq!(names, ["Bottle", "Bottle of Milk", "Empty Bottle", "Unbottled"]);
        assert_eq!(db.search("milk bot", 10).len(), 1);
        assert!(db.search("  ", 10).is_empty());
    }
}
