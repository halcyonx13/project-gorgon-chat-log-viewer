//! Typo-tolerant ("fuzzy") substring search.
//!
//! Each word of the query must appear somewhere in the text with at most `k` edits
//! (insertions, deletions or substitutions), where `k` grows with the word length and
//! shrinks as the sensitivity setting increases. Matching uses Myers' bit-parallel
//! approximate string matching, so it is fast enough to scan millions of chat lines.

use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Debug)]
struct Word {
    chars: Vec<char>,
    k: usize,
    ascii: [u64; 128],
    other: HashMap<char, u64>,
}

#[derive(Clone, Debug)]
pub struct FuzzyPattern {
    words: Vec<Word>,
}

/// Allowed edits for a word of `len` characters. Sensitivity 0 = loose, 1 = exact.
pub fn max_errors(len: usize, sensitivity: f32) -> usize {
    let s = sensitivity.clamp(0.0, 1.0);
    let k = (len as f32 * (1.0 - s) * 0.45).round() as usize;
    k.min(len.saturating_sub(1)).min(8)
}

fn lower(c: char) -> char {
    if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) }
}

impl FuzzyPattern {
    pub fn new(query: &str, sensitivity: f32) -> Self {
        let words = query
            .split_whitespace()
            .map(|w| {
                let chars: Vec<char> = w.chars().map(lower).take(64).collect();
                let mut ascii = [0u64; 128];
                let mut other = HashMap::new();
                for (i, &c) in chars.iter().enumerate() {
                    if (c as u32) < 128 {
                        ascii[c as usize] |= 1 << i;
                    } else {
                        *other.entry(c).or_insert(0) |= 1 << i;
                    }
                }
                Word { k: max_errors(chars.len(), sensitivity), chars, ascii, other }
            })
            .filter(|w| !w.chars.is_empty())
            .collect();
        Self { words }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Does every word occur (approximately) in `text`?
    pub fn is_match(&self, text: &str) -> bool {
        !self.words.is_empty() && self.words.iter().all(|w| myers_find(w, text))
    }

    /// Byte ranges of approximate occurrences of each word in `text`.
    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, lower(c))).collect();
        let mut out = Vec::new();
        for w in &self.words {
            for r in dp_occurrences(&w.chars, w.k, &chars) {
                // Grow to whole words so "barl" shows as "barley".
                let mut a = r.start;
                let mut b = r.end;
                while a > 0 && chars[a - 1].1.is_alphanumeric() {
                    a -= 1;
                }
                while b < chars.len() && chars[b].1.is_alphanumeric() {
                    b += 1;
                }
                let s = chars[a].0;
                let e = chars.get(b).map(|c| c.0).unwrap_or(text.len());
                out.push(s..e);
            }
        }
        out
    }
}

#[inline]
fn peq(w: &Word, c: char) -> u64 {
    if (c as u32) < 128 { w.ascii[c as usize] } else { w.other.get(&c).copied().unwrap_or(0) }
}

/// Myers (1999) bit-vector approximate substring search.
fn myers_find(w: &Word, text: &str) -> bool {
    let m = w.chars.len();
    if m == 0 {
        return true;
    }
    let k = w.k;
    let mask: u64 = if m == 64 { !0 } else { (1u64 << m) - 1 };
    let high = 1u64 << (m - 1);
    let mut pv: u64 = mask;
    let mut mv: u64 = 0;
    let mut score = m;
    for c in text.chars() {
        let eq = peq(w, lower(c));
        let xv = eq | mv;
        let xh = (((eq & pv).wrapping_add(pv)) ^ pv) | eq;
        let mut ph = mv | !(xh | pv);
        let mut mh = pv & xh;
        if ph & high != 0 {
            score += 1;
        } else if mh & high != 0 {
            score -= 1;
        }
        ph = (ph << 1) & mask;
        mh = (mh << 1) & mask;
        pv = (mh | !(xv | ph)) & mask;
        mv = ph & xv;
        if score <= k {
            return true;
        }
    }
    false
}

/// All approximate occurrences (char index ranges) via dynamic programming with start tracking.
fn dp_occurrences(pat: &[char], k: usize, text: &[(usize, char)]) -> Vec<Range<usize>> {
    let m = pat.len();
    let n = text.len();
    if m == 0 || n == 0 {
        return Vec::new();
    }
    // prev/cur rows over pattern index i (0..=m), for each text column j.
    let mut d_prev: Vec<usize> = (0..=m).collect();
    let mut s_prev: Vec<usize> = vec![0; m + 1];
    let mut ends: Vec<(usize, usize, usize)> = Vec::new(); // (end_exclusive, start, dist)
    for j in 0..n {
        let mut d_cur = vec![0usize; m + 1];
        let mut s_cur = vec![j + 1; m + 1];
        d_cur[0] = 0;
        s_cur[0] = j + 1;
        for i in 1..=m {
            let cost = if pat[i - 1] == text[j].1 { 0 } else { 1 };
            let diag = d_prev[i - 1] + cost;
            let up = d_cur[i - 1] + 1;
            let left = d_prev[i] + 1;
            if diag <= up && diag <= left {
                d_cur[i] = diag;
                s_cur[i] = if i == 1 { j } else { s_prev[i - 1] };
            } else if left <= up {
                d_cur[i] = left;
                s_cur[i] = s_prev[i];
            } else {
                d_cur[i] = up;
                s_cur[i] = s_cur[i - 1];
            }
        }
        if d_cur[m] <= k {
            ends.push((j + 1, s_cur[m].min(j), d_cur[m]));
        }
        d_prev = d_cur;
        s_prev = s_cur;
    }
    // Keep the best end per run of consecutive matching ends; merge overlaps.
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    while i < ends.len() {
        let mut best = ends[i];
        let mut j = i + 1;
        while j < ends.len() && ends[j].0 == ends[j - 1].0 + 1 {
            if ends[j].2 < best.2 {
                best = ends[j];
            }
            j += 1;
        }
        let r = best.1..best.0;
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typo_tolerant() {
        let p = FuzzyPattern::new("barly", 0.5);
        assert!(p.is_match("we have 320 barley on the list"));
        assert!(!p.is_match("we have 320 apples on the list"));
        let p = FuzzyPattern::new("wts sword", 0.5);
        assert!(p.is_match("WTS Sword: Precision Pierce 3"));
        assert!(!p.is_match("Also put up work orders for 100x mulberries"));
        let p = FuzzyPattern::new("sword", 1.0);
        assert!(!p.is_match("swrd"));
        assert!(FuzzyPattern::new("sword", 0.5).is_match("swrd"));
        let r = FuzzyPattern::new("barly", 0.5).ranges("320 barley here");
        assert_eq!(r.len(), 1);
        assert!(
            &"320 barley here"[r[0].clone()] == "barle"
                || &"320 barley here"[r[0].clone()] == "barley"
                || &"320 barley here"[r[0].clone()] == "barl"
        );
    }
}
