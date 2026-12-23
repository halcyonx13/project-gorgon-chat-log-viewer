//! Physical lines of every chat log file, numbered as one continuous feed (oldest first).

use super::parser::{is_timestamp, physical_line_starts};
use super::store::LogStore;
use crate::util::fuzzy::FuzzyPattern;
use rayon::prelude::*;
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct LineIndex {
    /// Store generation this index was built from.
    pub generation: u64,
    /// Line start offsets per file.
    starts: Vec<Arc<Vec<u32>>>,
    /// Text length per file when it was indexed.
    text_len: Vec<usize>,
    /// Feed row of each file's first line, plus the total at the end.
    first: Vec<usize>,
}

impl LineIndex {
    /// Bring the index up to date; only new or grown files are scanned.
    pub fn update(&mut self, store: &LogStore) {
        let old = std::mem::take(&mut self.starts);
        let old_len = std::mem::take(&mut self.text_len);
        self.starts = store
            .files
            .par_iter()
            .enumerate()
            .map(|(i, f)| match old.get(i) {
                Some(s) if old_len[i] == f.text.len() => s.clone(),
                _ if f.text.is_empty() => Arc::default(),
                _ => Arc::new(physical_line_starts(f.text.as_bytes())),
            })
            .collect();
        self.text_len = store.files.iter().map(|f| f.text.len()).collect();
        self.first = std::iter::once(0)
            .chain(self.starts.iter().scan(0, |n, s| {
                *n += s.len();
                Some(*n)
            }))
            .collect();
        self.generation = store.generation;
    }

    pub fn len(&self) -> usize {
        self.first.last().copied().unwrap_or(0)
    }

    pub fn files(&self) -> usize {
        self.starts.len()
    }

    /// Feed rows of one file.
    pub fn file_rows(&self, file: usize) -> Range<usize> {
        self.first[file]..self.first[file + 1]
    }

    /// (file, line within the file) of a feed row.
    pub fn locate(&self, row: usize) -> (usize, usize) {
        let f = self.first.partition_point(|&s| s <= row).saturating_sub(1).min(self.starts.len().saturating_sub(1));
        (f, row - self.first[f])
    }

    pub fn row_of(&self, file: usize, line: usize) -> usize {
        let r = self.file_rows(file);
        (r.start + line).min(r.end.saturating_sub(1)).max(r.start)
    }

    fn span(&self, file: usize, line: usize) -> Range<usize> {
        let s = &self.starts[file];
        s[line] as usize..s.get(line + 1).map(|&e| e as usize).unwrap_or(self.text_len[file])
    }

    /// The text of a feed row, without its line break.
    pub fn line<'a>(&self, store: &'a LogStore, row: usize) -> &'a str {
        let (f, l) = self.locate(row);
        store.files[f].text.get(self.span(f, l)).unwrap_or("").trim_end_matches(['\r', '\n'])
    }

    /// Feed rows in `rows` that match `q` (all files at once, in order).
    pub fn search(&self, store: &LogStore, rows: Range<usize>, q: &LineQuery) -> Vec<u32> {
        let per_file: Vec<Vec<u32>> = (0..self.files())
            .into_par_iter()
            .map(|f| {
                let all = self.file_rows(f);
                let (lo, hi) = (all.start.max(rows.start), all.end.min(rows.end));
                if lo >= hi {
                    return Vec::new();
                }
                match q {
                    LineQuery::Substring(needle) => {
                        let starts = &self.starts[f];
                        let lower = &store.files[f].lower;
                        let from = starts[lo - all.start] as usize;
                        let to = self.span(f, hi - 1 - all.start).end.min(lower.len());
                        let finder = memchr::memmem::Finder::new(needle);
                        let (mut out, mut pos, mut line) = (Vec::new(), from, lo - all.start);
                        while pos < to {
                            let Some(i) = finder.find(&lower[pos..to]) else { break };
                            line += starts[line..].partition_point(|&s| s as usize <= pos + i) - 1;
                            out.push((all.start + line) as u32);
                            // One hit per line is enough.
                            pos = self.span(f, line).end;
                        }
                        out
                    }
                    LineQuery::Fuzzy(p) => (lo..hi)
                        .into_par_iter()
                        .filter(|&r| {
                            let l = self.line(store, r);
                            p.is_match(if is_timestamp(l.as_bytes()) { &l[18..] } else { l })
                        })
                        .map(|r| r as u32)
                        .collect(),
                }
            })
            .collect();
        per_file.concat()
    }
}

pub enum LineQuery {
    /// ASCII-lowercase needle.
    Substring(Vec<u8>),
    Fuzzy(FuzzyPattern),
}

impl LineQuery {
    pub fn new(q: &str, fuzzy: bool, sensitivity: f32) -> Self {
        if fuzzy {
            Self::Fuzzy(FuzzyPattern::new(q, sensitivity))
        } else {
            Self::Substring(q.trim().as_bytes().to_ascii_lowercase())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::store::LoadProgress;

    #[test]
    fn joins_files_and_searches_them_all() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pgchat-lines-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = "26-11-20 09:00:00\t[Global] Velka: Red red apple\r\nsecond line red\r\n26-11-20 09:01:00\t[Global] Velka: pear\r\n";
        let b = "26-11-21 09:00:00\t[Global] Velka: a RED cloak\r\n";
        std::fs::write(dir.join("Chat-26-11-20.log"), a).unwrap();
        std::fs::write(dir.join("Chat-26-11-21.log"), b).unwrap();
        let mut s = LogStore::load(&dir, &LoadProgress::default());
        let mut ix = LineIndex::default();
        ix.update(&s);
        assert_eq!((ix.len(), ix.locate(0), ix.locate(2), ix.locate(3)), (4, (0, 0), (0, 2), (1, 0)));
        assert_eq!(ix.line(&s, 1), "second line red");
        assert!(ix.line(&s, 3).ends_with("a RED cloak"));
        assert_eq!((ix.row_of(1, 0), ix.row_of(0, 99)), (3, 2));
        let red = LineQuery::new("Red", false, 0.5);
        assert_eq!(ix.search(&s, 0..4, &red), [0, 1, 3]);
        assert_eq!(ix.search(&s, 1..3, &red), [1]);
        assert_eq!(ix.search(&s, 0..4, &LineQuery::new("cloak", true, 0.5)), [3]);
        // Appended lines join the end; earlier rows keep their numbers.
        let mut f = std::fs::OpenOptions::new().append(true).open(dir.join("Chat-26-11-21.log")).unwrap();
        f.write_all(b"26-11-21 09:05:00\t[Global] Velka: red again\r\n").unwrap();
        drop(f);
        assert!(s.refresh());
        ix.update(&s);
        assert_eq!(ix.len(), 5);
        assert_eq!(ix.search(&s, ix.file_rows(1), &red), [3, 4]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Checks the index against a plain line-by-line scan of the real logs, when present.
    #[test]
    fn matches_a_plain_scan_of_real_logs() {
        let dir = std::path::Path::new("ChatLogs");
        if !dir.is_dir() {
            return;
        }
        let s = LogStore::load(dir, &LoadProgress::default());
        let mut ix = LineIndex::default();
        let t = std::time::Instant::now();
        ix.update(&s);
        let t_index = t.elapsed();
        for q in ["cotton", "zzqx no such text"] {
            let t = std::time::Instant::now();
            let got = ix.search(&s, 0..ix.len(), &LineQuery::new(q, false, 0.5));
            let took = t.elapsed();
            let want: Vec<u32> = (0..ix.len())
                .into_par_iter()
                .filter(|&r| ix.line(&s, r).to_ascii_lowercase().contains(q))
                .map(|r| r as u32)
                .collect();
            println!("{q}: {} of {} lines, index {t_index:?}, search {took:?}", got.len(), ix.len());
            assert_eq!(got, want);
        }
        let t = std::time::Instant::now();
        let n = ix.search(&s, 0..ix.len(), &LineQuery::new("coton", true, 0.5)).len();
        println!("fuzzy: {n} lines in {:?}", t.elapsed());
    }
}
