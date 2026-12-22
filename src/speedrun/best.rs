//! The Sum of Best: the least time a Category could take, going by everything recorded.

use std::collections::BTreeMap;

use super::category::Split;
use super::time::TimeSpan;

/// The fastest known ways from one Split to a later one, each `(from, to)` counted in Splits done.
/// Without skipped Splits every way is one Segment long and the fastest is its Best Segment. A Run
/// that skipped Splits has a way over all the Segments up to its next Split, as LiveSplit counts
/// it, which is also how a Category keeps its Sum of Best when a Split is added.
#[derive(Debug, Clone)]
pub struct Ways {
    splits: usize,
    fastest: BTreeMap<(usize, usize), TimeSpan>,
}

impl Ways {
    pub fn new(splits: &[Split]) -> Ways {
        let mut ways = Ways {
            splits: splits.len(),
            fastest: BTreeMap::new(),
        };
        for (i, split) in splits.iter().enumerate() {
            if let Some(best) = split.best_segment {
                ways.add(i, i + 1, best);
            }
            for id in split.skipped_in() {
                if i > 0 && splits[i - 1].history_time(id) == Some(None) {
                    continue; // Counted from the first Split skipped in a row.
                }
                let later = splits.iter().enumerate().skip(i + 1);
                let mut later = later.map_while(|(to, split)| Some((to, split.history_time(id)?)));
                if let Some((to, time)) = later.find_map(|(to, time)| Some((to, time?))) {
                    ways.add(i, to + 1, time);
                }
            }
        }
        let personal_best: Vec<_> = splits.iter().map(|s| s.personal_best).collect();
        ways.add_run(&personal_best);
        ways
    }

    /// Adds the ways of a Run with these Split times.
    pub fn add_run(&mut self, times: &[Option<TimeSpan>]) {
        let (mut from, mut start) = (0, TimeSpan::ZERO);
        for (i, time) in times.iter().enumerate() {
            if let Some(time) = *time {
                self.add(from, i + 1, time - start);
                (from, start) = (i + 1, time);
            }
        }
    }

    fn add(&mut self, from: usize, to: usize, time: TimeSpan) {
        if time >= TimeSpan::ZERO {
            let fastest = self.fastest.entry((from, to)).or_insert(time);
            *fastest = time.min(*fastest);
        }
    }

    /// The least time to each Split; `None` where no recorded times lead.
    pub fn times(&self) -> Vec<Option<TimeSpan>> {
        let mut times = vec![None; self.splits + 1];
        times[0] = Some(TimeSpan::ZERO);
        // In order of `from`, so the time to `from` is final before it is used.
        for (&(from, to), &way) in &self.fastest {
            let Some(start) = times[from] else { continue };
            let time: TimeSpan = start + way;
            times[to] = Some(times[to].map_or(time, |known: TimeSpan| known.min(time)));
        }
        times.remove(0);
        times
    }
}
