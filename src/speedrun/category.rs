//! A Category: what a LiveSplit `.lss` file says, and the changes Panthalassa makes to it.
//!
//! The format is LiveSplit's (its `XMLRunSaver`, and livesplit-core's parser, which LiveSplit now
//! reads with). livesplit-core itself is not used: its parser skips tags it doesn't know, so they
//! would be gone after a rewrite. Here the file's own tags are kept and only the ones that change
//! are written ([`super::xml`]).

use std::collections::BTreeMap;
use std::fmt;
use std::time::SystemTime;

use super::time::{TimeSpan, date_to_lss, parse_date};
use super::xml::{Document, Element};

/// LiveSplit's name for the comparison that holds the Personal Best.
const PERSONAL_BEST: &str = "Personal Best";
/// LiveSplit's two kinds of time. Panthalassa times Runs in the first and keeps the second.
const METHODS: [&str; 2] = ["RealTime", "GameTime"];
/// The oldest file version read: before, times and the attempt history were written differently.
const OLDEST: (u32, u32) = (1, 5);

type Times = [Option<TimeSpan>; 2];

#[derive(Debug)]
pub enum CategoryError {
    Io(std::io::Error),
    /// Larger than any LiveSplit file.
    TooLarge,
    /// Not XML, or not what LiveSplit writes.
    Malformed(String),
    /// From a LiveSplit older than 1.5, which wrote its files differently. Carries the version.
    TooOld(String),
    /// A Category needs at least one Split.
    NoSplits,
    /// The Run was timed against Splits the Category no longer has.
    SplitsChanged,
}

impl fmt::Display for CategoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CategoryError::Io(e) => write!(f, "{e}"),
            CategoryError::TooLarge => write!(f, "too large for a LiveSplit file"),
            CategoryError::Malformed(message) => write!(f, "not a valid LiveSplit file: {message}"),
            CategoryError::TooOld(version) => {
                write!(
                    f,
                    "LiveSplit file version {version} is too old; open and save it in LiveSplit"
                )
            }
            CategoryError::NoSplits => write!(f, "a Category needs at least one Split"),
            CategoryError::SplitsChanged => write!(f, "the Category's Splits changed during the Run"),
        }
    }
}

impl std::error::Error for CategoryError {}

impl From<std::io::Error> for CategoryError {
    fn from(e: std::io::Error) -> CategoryError {
        CategoryError::Io(e)
    }
}

fn malformed(message: impl Into<String>) -> CategoryError {
    CategoryError::Malformed(message.into())
}

/// One Split of a Category, and the Segment that ends there.
#[derive(Debug, Clone, PartialEq)]
pub struct Split {
    pub name: String,
    /// The time from the start of the Run to here in the Personal Best. `None` when it was skipped.
    pub personal_best: Option<TimeSpan>,
    pub best_segment: Option<TimeSpan>,
    /// As in the file, where a Personal Best can hold a faster Segment than the Best Segment.
    best: Times,
    comparisons: Vec<(String, Times)>,
    /// The Segment's time by attempt id, with no time where the Split was skipped.
    history: BTreeMap<i32, Times>,
}

impl Split {
    /// Whether it has a time of any kind, which removing it would lose.
    pub fn has_times(&self) -> bool {
        let comparisons = self.comparisons.iter().map(|(_, times)| times);
        let mut times = comparisons.chain(self.history.values()).chain([&self.best]);
        times.any(|times| times.iter().any(Option::is_some))
    }

    /// The Segment's real time in an attempt: `Some(None)` when skipped, `None` when not reached.
    pub(super) fn history_time(&self, id: i32) -> Option<Option<TimeSpan>> {
        self.history.get(&id).map(|times| times[0])
    }

    /// The attempts that skipped this Split.
    pub(super) fn skipped_in(&self) -> impl Iterator<Item = i32> {
        self.history
            .iter()
            .filter(|(_, times)| times[0].is_none())
            .map(|(id, _)| *id)
    }
}

/// A Run that has ended, by finishing or by Reset ([`super::Timer::reset`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub started: SystemTime,
    pub ended: SystemTime,
    /// The time at each Split of the Category; `None` when skipped or not reached. The Run finished
    /// when the last one has a time.
    pub splits: Vec<Option<TimeSpan>>,
}

impl Run {
    /// The final time, for a finished Run.
    pub fn time(&self) -> Option<TimeSpan> {
        self.splits.last().copied().flatten()
    }
}

/// A line of the Run history (FR-RUN-8).
#[derive(Debug, Clone, PartialEq)]
pub struct FinishedRun {
    pub time: TimeSpan,
    /// When it started, unknown in files from elsewhere.
    pub date: Option<SystemTime>,
    pub personal_best: bool,
}

#[derive(Debug, Clone)]
pub struct Category {
    document: Document,
    name: String,
    offset: TimeSpan,
    attempt_count: u32,
    /// The highest attempt id used anywhere in the file, at least 0.
    last_id: i32,
    /// The finished Runs, oldest first.
    finished: Vec<(TimeSpan, Option<SystemTime>)>,
    splits: Vec<Split>,
}

impl Category {
    /// A Category without Runs, as LiveSplit would write it for the Game called `game`.
    pub fn new(game: &str, name: &str, splits: &[&str]) -> Result<Category, CategoryError> {
        if splits.is_empty() {
            return Err(CategoryError::NoSplits);
        }
        let source = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Run version=\"1.7.0\">\n</Run>";
        let mut document = Document::parse(source).map_err(malformed)?;
        let newline = document.newline;
        for (tag, text) in [
            ("GameIcon", ""),
            ("GameName", &clean(game)),
            ("CategoryName", &clean(name)),
            ("Metadata", ""),
            ("Offset", "00:00:00"),
            ("AttemptCount", "0"),
            ("AttemptHistory", ""),
            ("Segments", ""),
            ("AutoSplitterSettings", ""),
        ] {
            let element = document.root.child_or_new(tag, 1, newline);
            if !text.is_empty() {
                element.set_text(text);
            }
        }
        let segments = document.root.child_or_new("Segments", 1, newline);
        for split in splits {
            let segment = new_segment(split, &[PERSONAL_BEST.to_owned()], newline);
            segments.insert(usize::MAX, segment, 2, newline);
        }
        Category::decode(document)
    }

    /// Reads the text of a `.lss` file.
    pub fn parse(source: &str) -> Result<Category, CategoryError> {
        Category::decode(Document::parse(source).map_err(malformed)?)
    }

    /// The text of the `.lss` file: what was read, with only Panthalassa's changes.
    pub fn to_lss(&self) -> String {
        self.document.write()
    }

    fn decode(document: Document) -> Result<Category, CategoryError> {
        let root = &document.root;
        if root.name() != "Run" {
            return Err(malformed("it doesn't start with a Run tag"));
        }
        let version = root.attribute("version").unwrap_or_else(|| "1.0".into());
        let mut parts = version.split('.').map(|part| part.parse().ok());
        let number = (parts.next().flatten(), parts.next().unwrap_or(Some(0)));
        let (Some(major), Some(minor)) = number else {
            return Err(malformed(format!("version {version:?}")));
        };
        if (major, minor) < OLDEST {
            return Err(CategoryError::TooOld(version));
        }
        let text = |tag: &str| root.child(tag).map(|e| e.text().map_err(malformed)).transpose();
        let name = text("CategoryName")?.unwrap_or_default();
        let offset = text("Offset")?.filter(|t| !t.trim().is_empty());
        let offset = offset.map_or(Ok(TimeSpan::ZERO), |t| parse_time(&t))?;
        let attempt_count = text("AttemptCount")?.unwrap_or_default();
        let attempt_count = match attempt_count.trim() {
            "" => 0,
            count => count
                .parse()
                .map_err(|_| malformed("AttemptCount is not a number"))?,
        };

        let mut finished = Vec::new();
        let mut last_id = 0;
        for attempt in root.child("AttemptHistory").iter().flat_map(|e| e.elements()) {
            last_id = last_id.max(attempt_id(attempt)?);
            if let Some(time) = read_times(attempt)?[0] {
                let date = |key| attempt.attribute(key).and_then(|date| parse_date(&date));
                finished.push((time, date("started").or_else(|| date("ended"))));
            }
        }
        let segments = root
            .child("Segments")
            .ok_or_else(|| malformed("no Segments tag"))?;
        let mut splits: Vec<Split> = Vec::new();
        for segment in segments.elements().filter(|e| e.name() == "Segment") {
            let split = read_split(segment, splits.last())?;
            last_id = last_id.max(split.history.keys().copied().max().unwrap_or(0));
            splits.push(split);
        }
        Ok(Category {
            name,
            offset,
            attempt_count,
            last_id,
            finished,
            splits,
            document,
        })
    }

    /// May be empty, and two Categories of a Game may share it, in files LiveSplit wrote.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn splits(&self) -> &[Split] {
        &self.splits
    }

    /// Every Run whose timer started, finished or not (FR-RUN-4).
    pub fn attempt_count(&self) -> u32 {
        self.attempt_count
    }

    /// What the timer shows when a Run starts, usually zero.
    pub fn offset(&self) -> TimeSpan {
        self.offset
    }

    /// The Personal Best's final time. As in LiveSplit that is its time at the last Split, so there
    /// is none after a Split was added at the end, until a Run finishes there.
    pub fn personal_best(&self) -> Option<TimeSpan> {
        self.splits.last()?.personal_best
    }

    pub fn sum_of_best(&self) -> Option<TimeSpan> {
        super::best::Ways::new(&self.splits).times().last().copied()?
    }

    /// Every finished Run, newest first.
    pub fn finished_runs(&self) -> Vec<FinishedRun> {
        // Only a faster Run replaces the Personal Best, so of equal ones it is the oldest.
        let personal_best = self.personal_best();
        let personal_best = self
            .finished
            .iter()
            .position(|(time, _)| Some(*time) == personal_best);
        let runs = self
            .finished
            .iter()
            .enumerate()
            .map(|(i, &(time, date))| FinishedRun {
                time,
                date,
                personal_best: Some(i) == personal_best,
            });
        runs.rev().collect()
    }

    pub fn rename(&mut self, name: &str) {
        self.name = clean(name);
        let newline = self.document.newline;
        self.document
            .root
            .child_or_new("CategoryName", 1, newline)
            .set_text(&self.name);
    }

    pub fn rename_split(&mut self, at: usize, name: &str) {
        let Some(split) = self.splits.get_mut(at) else {
            return;
        };
        split.name = clean(name);
        let name = split.name.clone();
        let newline = self.document.newline;
        self.segment(at).child_or_new("Name", 3, newline).set_text(&name);
    }

    /// Adds a Split without times before the one at `at`, or last when `at` is the number of
    /// Splits. As in LiveSplit, finished Runs count as having skipped it, so the next Segment's
    /// times stay what they are.
    pub fn add_split(&mut self, at: usize, name: &str) -> Result<(), CategoryError> {
        let at = at.min(self.splits.len());
        let newline = self.document.newline;
        let mut history = Vec::new();
        if let Some(next) = self.splits.get(at) {
            let mut next = next.clone();
            history.extend(next.history.keys().copied());
            // Keeps the old Best Segment, now over two Segments, in the Sum of Best.
            if next.best != [None, None] {
                let first = self.splits.iter().filter_map(|s| s.history.keys().next()).min();
                let id = first.map_or(0, |id| id.saturating_sub(1).min(0));
                if !next.history.contains_key(&id) {
                    next.history.insert(id, next.best);
                    history.insert(0, id);
                }
            }
            self.store(at, next);
        }
        let comparisons: Vec<_> = match self.splits.first() {
            Some(split) => split.comparisons.iter().map(|(name, _)| name.clone()).collect(),
            None => vec![PERSONAL_BEST.to_owned()],
        };
        let mut segment = new_segment(name, &comparisons, newline);
        let skipped = segment.child_or_new("SegmentHistory", 3, newline);
        for id in history {
            let time = Element::new("Time", &[("id", &id.to_string())]);
            skipped.insert(usize::MAX, time, 4, newline);
        }
        self.segments().insert(at, segment, 2, newline);
        self.move_groups(|start, end| match at {
            _ if at <= start => (start + 1, end + 1),
            _ if at < end => (start, end + 1),
            _ => (start, end),
        });
        self.reread()
    }

    /// Removes a Split, joining its Segment to the next one as LiveSplit does. The last Split left
    /// can't be removed.
    pub fn remove_split(&mut self, at: usize) -> Result<(), CategoryError> {
        if at >= self.splits.len() {
            return Ok(());
        }
        if self.splits.len() == 1 {
            return Err(CategoryError::NoSplits);
        }
        let removed = self.splits[at].clone();
        for (id, times) in &removed.history {
            for (method, time) in times.iter().enumerate() {
                let Some(time) = *time else { continue };
                // On to the next Split this Run didn't skip.
                let later = (at + 1..self.splits.len()).find(|&i| {
                    self.splits[i]
                        .history
                        .get(id)
                        .is_some_and(|t| t[method].is_some())
                });
                if let Some(later) = later {
                    let mut split = self.splits[later].clone();
                    let joined = split.history.get_mut(id).and_then(|t| t[method].as_mut());
                    if let Some(joined) = joined {
                        *joined = *joined + time;
                    }
                    self.store(later, split);
                }
            }
        }
        if let Some(next) = self.splits.get(at + 1) {
            let mut next = next.clone();
            next.history.retain(|id, _| removed.history.contains_key(id));
            for method in 0..METHODS.len() {
                let sum = removed.best[method].zip(next.best[method]).map(|(a, b)| a + b);
                let joined = next.history.values().filter_map(|times| times[method]);
                next.best[method] = joined.chain(sum).min();
            }
            self.store(at + 1, next);
        }
        let mut index = 0;
        self.segments().remove(|e| {
            let segment = e.name() == "Segment";
            index += usize::from(segment);
            segment && index == at + 1
        });
        self.move_groups(|start, end| (start - usize::from(at < start), end - usize::from(at < end)));
        self.reread()
    }

    /// Moves the Split at `from` so it is the `to`th, taking its Segment's times along.
    pub fn move_split(&mut self, from: usize, to: usize) -> Result<(), CategoryError> {
        if from.max(to) >= self.splits.len() {
            return Ok(());
        }
        if from < to {
            (from..to).for_each(|at| self.swap_with_next(at));
        } else {
            (to..from).rev().for_each(|at| self.swap_with_next(at));
        }
        self.reread()
    }

    fn swap_with_next(&mut self, at: usize) {
        let (mut first, mut second) = (self.splits[at].clone(), self.splits[at + 1].clone());
        // A Run that skipped one of the two has one time for both, which fits neither alone.
        let skipped = |times: &Times| times.map(|t| t.is_none());
        let odd = |id: &i32, times: &Times, other: &Split| {
            other
                .history
                .get(id)
                .is_some_and(|other| skipped(other) != skipped(times))
        };
        let (old_first, old_second) = (first.clone(), second.clone());
        first.history.retain(|id, times| !odd(id, times, &old_second));
        second.history.retain(|id, times| !odd(id, times, &old_first));
        for (i, (_, times)) in first.comparisons.iter_mut().enumerate() {
            let Some((_, other)) = second.comparisons.get_mut(i) else {
                break;
            };
            for method in 0..METHODS.len() {
                let before = match at {
                    0 => Some(TimeSpan::ZERO),
                    _ => self.splits[at - 1]
                        .comparisons
                        .get(i)
                        .and_then(|(_, t)| t[method]),
                };
                // The time after both stays; between them it is the second's Segment alone.
                let segment = other[method].zip(times[method]).map(|(end, start)| end - start);
                let between = before.zip(segment).map(|(before, segment)| before + segment);
                times[method] = other[method];
                other[method] = between;
            }
        }
        self.store(at, first);
        self.store(at + 1, second);
        self.splits.swap(at, at + 1);
        self.segments().swap_with_next(at);
    }

    /// Writes what a Run changes (FR-RUN-4, FR-RUN-7), the way LiveSplit does on Reset: the attempt,
    /// its Segment times, new Best Segments, and the Personal Best if it finished faster.
    ///
    /// The Segment after a skipped Split is never a new Best Segment: its time covers the skipped
    /// one too. LiveSplit only does so when that time beats the Best Segment, or when there is none.
    pub fn record(&mut self, run: &Run) -> Result<(), CategoryError> {
        if run.splits.len() != self.splits.len() {
            return Err(CategoryError::SplitsChanged);
        }
        let id = self
            .last_id
            .checked_add(1)
            .ok_or_else(|| malformed("attempt ids are used up"))?;
        let id = id.to_string();
        let newline = self.document.newline;
        let faster = run
            .time()
            .is_some_and(|time| self.personal_best().is_none_or(|best| time < best));

        let root = &mut self.document.root;
        let count = self.attempt_count.saturating_add(1).to_string();
        root.child_or_new("AttemptCount", 1, newline).set_text(&count);
        let mut attempt = Element::new(
            "Attempt",
            &[
                ("id", &id),
                ("started", &date_to_lss(run.started)),
                ("isStartedSynced", "False"),
                ("ended", &date_to_lss(run.ended)),
                ("isEndedSynced", "False"),
            ],
        );
        set_time(&mut attempt, 0, run.time(), 3, newline);
        let attempts = root.child_or_new("AttemptHistory", 1, newline);
        attempts.insert(usize::MAX, attempt, 2, newline);

        let reached = run.splits.iter().rposition(|time| time.is_some());
        let golds = best_segments(&self.splits, &run.splits);
        let mut start = TimeSpan::ZERO;
        for (i, time) in run.splits.iter().enumerate() {
            let mut split = self.splits[i].clone();
            split.best[0] = if golds[i] {
                time.map(|t| t - start)
            } else {
                split.best_segment
            };
            if faster {
                match split
                    .comparisons
                    .iter_mut()
                    .find(|(name, _)| name == PERSONAL_BEST)
                {
                    Some((_, times)) => times[0] = *time,
                    None => {
                        let comparison = Element::new("SplitTime", &[("name", PERSONAL_BEST)]);
                        let times = self.segment(i).child_or_new("SplitTimes", 3, newline);
                        times.insert(usize::MAX, comparison, 4, newline);
                        self.splits[i]
                            .comparisons
                            .push((PERSONAL_BEST.to_owned(), [None; 2]));
                        split.comparisons.push((PERSONAL_BEST.to_owned(), [*time, None]));
                    }
                }
            }
            self.store(i, split);
            if Some(i) <= reached {
                let mut entry = Element::new("Time", &[("id", &id)]);
                set_time(&mut entry, 0, time.map(|t| t - start), 5, newline);
                let history = self.segment(i).child_or_new("SegmentHistory", 3, newline);
                history.insert(usize::MAX, entry, 4, newline);
            }
            start = time.unwrap_or(start);
        }
        if faster {
            // The old Personal Best's entry on speedrun.com, as LiveSplit forgets it.
            let metadata = self.document.root.elements_mut().find(|e| e.name() == "Metadata");
            if let Some(run) = metadata.and_then(|m| m.elements_mut().find(|e| e.name() == "Run")) {
                run.set_attribute("id", "");
            }
        }
        self.reread()
    }

    fn reread(&mut self) -> Result<(), CategoryError> {
        *self = Category::decode(self.document.clone())?;
        Ok(())
    }

    fn segments(&mut self) -> &mut Element {
        let newline = self.document.newline;
        self.document.root.child_or_new("Segments", 1, newline)
    }

    fn segment(&mut self, at: usize) -> &mut Element {
        let mut segments = self.segments().elements_mut().filter(|e| e.name() == "Segment");
        segments.nth(at).expect("every Split was read from a Segment tag")
    }

    /// Replaces the times of the Split at `at`, writing only those that changed.
    fn store(&mut self, at: usize, new: Split) {
        let newline = self.document.newline;
        let old = std::mem::replace(&mut self.splits[at], new.clone());
        let segment = self.segment(at);
        if new.best != old.best {
            let best = segment.child_or_new("BestSegmentTime", 3, newline);
            store_times(best, old.best, new.best, 4, newline);
        }
        if new.comparisons != old.comparisons {
            let times = segment.child_or_new("SplitTimes", 3, newline);
            let times = times.elements_mut().filter(|e| e.name() == "SplitTime");
            for ((element, (_, old)), (_, new)) in times.zip(old.comparisons).zip(new.comparisons) {
                store_times(element, old, new, 5, newline);
            }
        }
        if new.history != old.history {
            let history = segment.child_or_new("SegmentHistory", 3, newline);
            let id = |e: &Element| attempt_id(e).unwrap_or_default();
            history.remove(|e| !new.history.contains_key(&id(e)));
            for element in history.elements_mut() {
                let id = id(element);
                store_times(element, old.history[&id], new.history[&id], 5, newline);
            }
            // Only `add_split` adds one, with the lowest id.
            for (id, times) in new.history.iter().filter(|(id, _)| !old.history.contains_key(id)) {
                let mut element = Element::new("Time", &[("id", &id.to_string())]);
                store_times(&mut element, [None; 2], *times, 5, newline);
                history.insert(0, element, 4, newline);
            }
        }
    }

    /// Moves the ranges of LiveSplit's Split groups along with added or removed Splits.
    fn move_groups(&mut self, moved: impl Fn(usize, usize) -> (usize, usize)) {
        let groups = self
            .document
            .root
            .elements_mut()
            .find(|e| e.name() == "SegmentGroups");
        let Some(groups) = groups else { return };
        let range = |group: &Element| {
            let place = |key| {
                group
                    .attribute(key)?
                    .parse::<usize>()
                    .ok()
                    .filter(|p| *p < usize::MAX)
            };
            Some((place("start")?, place("end")?))
        };
        groups.remove(|group| range(group).is_some_and(|(s, e)| s < e && moved(s, e).0 == moved(s, e).1));
        for group in groups.elements_mut() {
            if let Some((start, end)) = range(group) {
                let (start, end) = moved(start, end);
                group.set_attribute("start", &start.to_string());
                group.set_attribute("end", &end.to_string());
            }
        }
    }
}

/// Which Segments of a Run with these Split times are new Best Segments. In a Category's first Run
/// that is every one, as in LiveSplit.
pub(super) fn best_segments(splits: &[Split], times: &[Option<TimeSpan>]) -> Vec<bool> {
    let mut start = Some(TimeSpan::ZERO);
    let segments = splits.iter().zip(times).map(|(split, &time)| {
        let segment = time.zip(start).map(|(time, start)| time - start);
        start = time;
        segment.is_some_and(|segment| split.best_segment.is_none_or(|best| segment < best))
    });
    segments.collect()
}

fn new_segment(name: &str, comparisons: &[String], newline: &str) -> Element {
    let mut segment = Element::new("Segment", &[]);
    segment.child_or_new("Name", 3, newline).set_text(&clean(name));
    segment.child_or_new("Icon", 3, newline);
    let times = segment.child_or_new("SplitTimes", 3, newline);
    for comparison in comparisons {
        let comparison = Element::new("SplitTime", &[("name", comparison)]);
        times.insert(usize::MAX, comparison, 4, newline);
    }
    segment.child_or_new("BestSegmentTime", 3, newline);
    segment.child_or_new("SegmentHistory", 3, newline);
    segment
}

/// A name without the characters XML can't hold.
fn clean(name: &str) -> String {
    let bad = |c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}');
    name.chars().filter(|c| !bad(*c)).collect()
}

fn attempt_id(element: &Element) -> Result<i32, CategoryError> {
    let id = element.attribute("id").and_then(|id| id.trim().parse().ok());
    id.ok_or_else(|| malformed(format!("a {} tag without an id", element.name())))
}

fn parse_time(text: &str) -> Result<TimeSpan, CategoryError> {
    TimeSpan::parse(text).ok_or_else(|| malformed("a time that isn't one"))
}

fn read_times(element: &Element) -> Result<Times, CategoryError> {
    let mut times = [None; 2];
    for (time, method) in times.iter_mut().zip(METHODS) {
        let Some(element) = element.child(method) else {
            continue;
        };
        let text = element.text().map_err(malformed)?;
        if !text.trim().is_empty() {
            *time = Some(parse_time(&text)?);
        }
    }
    Ok(times)
}

fn read_split(segment: &Element, before: Option<&Split>) -> Result<Split, CategoryError> {
    let name = segment
        .child("Name")
        .map_or(Ok(String::new()), |e| e.text().map_err(malformed))?;
    let mut comparisons = Vec::new();
    let times = segment.child("SplitTimes");
    for time in times
        .iter()
        .flat_map(|e| e.elements())
        .filter(|e| e.name() == "SplitTime")
    {
        comparisons.push((time.attribute("name").unwrap_or_default(), read_times(time)?));
    }
    let personal_best = comparisons.iter().find(|(name, _)| name == PERSONAL_BEST);
    let personal_best = personal_best.and_then(|(_, times)| times[0]);
    let best = segment
        .child("BestSegmentTime")
        .map_or(Ok([None; 2]), read_times)?;
    let mut history = BTreeMap::new();
    for time in segment.child("SegmentHistory").iter().flat_map(|e| e.elements()) {
        history.insert(attempt_id(time)?, read_times(time)?);
    }
    // LiveSplit corrects both on loading: a negative Best Segment is none, and the Personal Best's
    // own Segment counts.
    let start = before.map_or(Some(TimeSpan::ZERO), |split| split.personal_best);
    let in_personal_best = personal_best.zip(start).map(|(end, start)| end - start);
    let known = best[0].into_iter().chain(in_personal_best);
    Ok(Split {
        name,
        personal_best,
        best_segment: known.filter(|time| *time >= TimeSpan::ZERO).min(),
        best,
        comparisons,
        history,
    })
}

fn store_times(element: &mut Element, old: Times, new: Times, depth: usize, newline: &str) {
    for method in 0..METHODS.len() {
        if old[method] != new[method] {
            set_time(element, method, new[method], depth, newline);
        }
    }
}

fn set_time(element: &mut Element, method: usize, time: Option<TimeSpan>, depth: usize, newline: &str) {
    let tag = METHODS[method];
    match time {
        Some(time) => {
            if element.child(tag).is_none() {
                // Real time comes first.
                let at = if method == 0 { 0 } else { usize::MAX };
                element.insert(at, Element::new(tag, &[]), depth, newline);
            }
            element.child_or_new(tag, depth, newline).set_text(&time.to_lss());
        }
        None => element.remove(|e| e.name() == tag),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// Three Splits, two attempts (the second finished), game times, icons, a second comparison,
    /// autosplitter settings and tags LiveSplit doesn't have. The odd spacing is on purpose.
    pub const FIXTURE: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r
<!-- made up -->\r
<Run version=\"1.7.0\" extra='a \"b\"'>\r
  <GameIcon><![CDATA[AAEAAAD/////AQ==]]></GameIcon>\r
  <GameName>Alpha &amp; Omega</GameName>\r
  <CategoryName>Any% &lt;glitched&gt;</CategoryName>\r
  <LayoutPath />\r
  <Metadata>\r
    <Run id=\"abc123\" other='1' />\r
    <Platform usesEmulator=\"True\">Made Up</Platform>\r
    <Variables><Variable name=\"Kind\">Fast</Variable></Variables>\r
  </Metadata>\r
  <Offset>00:00:00</Offset>\r
  <AttemptCount>7</AttemptCount>\r
  <AttemptHistory>\r
    <Attempt id=\"1\" started=\"01/02/2024 10:00:00\" isStartedSynced=\"True\" ended=\"01/02/2024 10:00:09\" isEndedSynced=\"True\" />\r
    <Attempt id=\"2\" started=\"01/03/2024 10:00:00\" isStartedSynced=\"True\" ended=\"01/03/2024 10:01:00\" isEndedSynced=\"True\">\r
      <RealTime>00:01:00</RealTime>\r
      <GameTime>00:00:50</GameTime>\r
    </Attempt>\r
  </AttemptHistory>\r
  <Segments>\r
    <Segment>\r
      <Name>One</Name>\r
      <Icon><![CDATA[AAEC]]></Icon>\r
      <SplitTimes>\r
        <SplitTime name=\"Personal Best\">\r
          <RealTime>00:00:10</RealTime>\r
          <GameTime>00:00:08</GameTime>\r
        </SplitTime>\r
        <SplitTime name=\"Friend\"><RealTime>00:00:11.1234567</RealTime></SplitTime>\r
      </SplitTimes>\r
      <BestSegmentTime>\r
        <RealTime>00:00:09</RealTime>\r
        <GameTime>00:00:07.5000000</GameTime>\r
      </BestSegmentTime>\r
      <SegmentHistory>\r
        <Time id=\"1\"><RealTime>00:00:09</RealTime><GameTime>00:00:07.5</GameTime></Time>\r
        <Time id=\"2\"><RealTime>00:00:10</RealTime><GameTime>00:00:08</GameTime></Time>\r
      </SegmentHistory>\r
    </Segment>\r
    <Segment>\r
      <Name>Two</Name>\r
      <Icon />\r
      <SplitTimes>\r
        <SplitTime name=\"Personal Best\"><RealTime>00:00:30</RealTime></SplitTime>\r
        <SplitTime name=\"Friend\" />\r
      </SplitTimes>\r
      <BestSegmentTime><RealTime>00:00:20</RealTime></BestSegmentTime>\r
      <SegmentHistory><Time id=\"2\"><RealTime>00:00:20</RealTime></Time></SegmentHistory>\r
      <Unknown deep='yes'><a><b/></a></Unknown>\r
    </Segment>\r
    <Segment>\r
      <Name>End</Name>\r
      <Icon />\r
      <SplitTimes>\r
        <SplitTime name=\"Personal Best\"><RealTime>00:01:00</RealTime><GameTime>00:00:50</GameTime></SplitTime>\r
        <SplitTime name=\"Friend\" />\r
      </SplitTimes>\r
      <BestSegmentTime><RealTime>00:00:30</RealTime></BestSegmentTime>\r
      <SegmentHistory><Time id=\"2\"><RealTime>00:00:30</RealTime></Time></SegmentHistory>\r
    </Segment>\r
  </Segments>\r
  <SegmentGroups><SegmentGroup start=\"1\" end=\"3\"><Name>Late</Name></SegmentGroup></SegmentGroups>\r
  <AutoSplitterSettings><Version>1.0</Version><Custom on=\"a&amp;b\">x  y</Custom></AutoSplitterSettings>\r
  <FromTheFuture  a = \"1\"/>\r
</Run>\r
";

    pub fn secs(seconds: i64) -> TimeSpan {
        TimeSpan::from_millis(seconds * 1000)
    }

    pub fn run(times: &[Option<i64>]) -> Run {
        let started = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        Run {
            started,
            ended: started + Duration::from_secs(60),
            splits: times.iter().map(|time| time.map(secs)).collect(),
        }
    }

    /// Name, Personal Best and Best Segment of every Split, in seconds.
    fn splits(category: &Category) -> Vec<(&str, Option<TimeSpan>, Option<TimeSpan>)> {
        category
            .splits()
            .iter()
            .map(|s| (s.name.as_str(), s.personal_best, s.best_segment))
            .collect()
    }

    #[test]
    fn a_file_is_read() {
        let category = Category::parse(FIXTURE).unwrap();
        assert_eq!(category.name(), "Any% <glitched>");
        assert_eq!(category.attempt_count(), 7);
        let one = ("One", Some(secs(10)), Some(secs(9)));
        let end = ("End", Some(secs(60)), Some(secs(30)));
        assert_eq!(
            splits(&category),
            [one, ("Two", Some(secs(30)), Some(secs(20))), end]
        );
        assert_eq!(category.sum_of_best(), Some(secs(59)));
        let runs = category.finished_runs();
        assert_eq!(
            (runs.len(), runs[0].time, runs[0].personal_best),
            (1, secs(60), true)
        );
        assert_eq!(runs[0].date, parse_date("01/03/2024 10:00:00"));
    }

    #[test]
    fn a_rewrite_changes_only_the_time_that_changed() {
        let mut category = Category::parse(FIXTURE).unwrap();
        assert_eq!(category.to_lss(), FIXTURE);
        let mut one = category.splits[0].clone();
        one.comparisons[0].1[0] = Some(secs(12));
        category.store(0, one);
        let changed = FIXTURE.replacen(
            "<RealTime>00:00:10</RealTime>",
            "<RealTime>00:00:12.0000000</RealTime>",
            1,
        );
        assert_ne!(changed, FIXTURE);
        assert_eq!(category.to_lss(), changed);
    }

    #[test]
    fn a_recorded_run_keeps_everything_else() {
        let mut category = Category::parse(FIXTURE).unwrap();
        category.record(&run(&[Some(8), Some(29), Some(55)])).unwrap();
        let written = category.to_lss();
        let category = Category::parse(&written).unwrap();
        assert_eq!(
            (category.attempt_count(), category.personal_best()),
            (8, Some(secs(55)))
        );
        let best: Vec<_> = category.splits().iter().map(|s| s.best_segment).collect();
        assert_eq!(best, [Some(secs(8)), Some(secs(20)), Some(secs(26))]);
        let times: Vec<_> = category
            .finished_runs()
            .iter()
            .map(|r| (r.time, r.personal_best))
            .collect();
        assert_eq!(times, [(secs(55), true), (secs(60), false)]);
        assert!(written.contains("<Run id=\"\" other=\"1\" />"));
        assert!(written.contains(
            "\r\n    <Attempt id=\"3\" started=\"11/14/2023 22:13:20\" isStartedSynced=\"False\" \
             ended=\"11/14/2023 22:14:20\" isEndedSynced=\"False\">\r\n      <RealTime>00:00:55.0000000</RealTime>\r\n    \
             </Attempt>\r\n  </AttemptHistory>"
        ));
        // Every line of the file without a changed value is still there, in order.
        let mut lines = written.lines();
        for line in FIXTURE
            .lines()
            .filter(|l| !l.contains("RealTime") && !l.contains("abc123") && !l.contains(">7<"))
        {
            assert!(lines.any(|written| written == line), "{line}");
        }
        for game_time in ["00:00:08", "00:00:07.5000000", "00:00:50", "00:00:07.5"] {
            let tag = format!("<GameTime>{game_time}</GameTime>");
            assert_eq!(
                written.matches(&tag).count(),
                FIXTURE.matches(&tag).count(),
                "{tag}"
            );
        }
    }

    #[test]
    fn a_new_category_has_no_times_and_takes_runs() {
        let mut category = Category::new("A & B", "Any%\u{0}", &["One", "<Two>"]).unwrap();
        assert_eq!(splits(&category), [("One", None, None), ("<Two>", None, None)]);
        assert_eq!((category.name(), category.sum_of_best()), ("Any%", None));
        category.record(&run(&[Some(5), None])).unwrap();
        assert_eq!((category.attempt_count(), category.finished_runs().len()), (1, 0));
        category.record(&run(&[Some(6), Some(9)])).unwrap();
        let category = Category::parse(&category.to_lss()).unwrap();
        assert_eq!(
            splits(&category),
            [
                ("One", Some(secs(6)), Some(secs(5))),
                ("<Two>", Some(secs(9)), Some(secs(3)))
            ]
        );
    }

    #[test]
    fn an_added_split_has_no_times_and_a_removed_one_joins_the_next() {
        let mut category = Category::parse(FIXTURE).unwrap();
        category.add_split(1, "New").unwrap();
        assert_eq!(splits(&category)[1], ("New", None, None));
        assert_eq!(splits(&category)[2], ("Two", Some(secs(30)), Some(secs(20))));
        assert_eq!(category.sum_of_best(), Some(secs(59)));
        assert!(category.to_lss().contains("start=\"2\" end=\"4\""));
        category.remove_split(1).unwrap();
        assert_eq!(splits(&category), splits(&Category::parse(FIXTURE).unwrap()));

        category.remove_split(0).unwrap();
        assert_eq!(splits(&category)[0], ("Two", Some(secs(30)), Some(secs(29))));
        assert_eq!(category.finished_runs().len(), 1);
        assert!(category.to_lss().contains("start=\"0\" end=\"2\""));
        category.add_split(9, "Last").unwrap();
        assert_eq!(
            (category.personal_best(), category.finished_runs().len()),
            (None, 1)
        );
        for _ in 0..2 {
            category.remove_split(0).unwrap();
        }
        assert!(matches!(category.remove_split(0), Err(CategoryError::NoSplits)));
        assert!(!category.to_lss().contains("<SegmentGroup "));
    }

    #[test]
    fn a_moved_split_takes_its_segment_along() {
        let mut category = Category::parse(FIXTURE).unwrap();
        category.move_split(0, 2).unwrap();
        let two = ("Two", Some(secs(20)), Some(secs(20)));
        let end = ("End", Some(secs(50)), Some(secs(30)));
        assert_eq!(
            splits(&category),
            [two, end, ("One", Some(secs(60)), Some(secs(9)))]
        );
        category.rename_split(2, "Uno & Co");
        category.move_split(2, 0).unwrap();
        assert_eq!(splits(&category)[0], ("Uno & Co", Some(secs(10)), Some(secs(9))));
        assert_eq!(
            (category.sum_of_best(), category.finished_runs().len()),
            (Some(secs(59)), 1)
        );
    }

    #[test]
    fn broken_files_are_errors() {
        let is_malformed = |source: &str| matches!(Category::parse(source), Err(CategoryError::Malformed(_)));
        for source in [
            "",
            "text",
            "<Run",
            "<a></b>",
            "<Layout/>",
            "<Run version=\"1.7.0\"></Run>",
            "</Run>",
        ] {
            assert!(is_malformed(source), "{source}");
        }
        assert!(is_malformed(&FIXTURE.replace("00:01:00", "soon")));
        assert!(is_malformed(&FIXTURE.replace("id=\"2\"", "id=\"two\"")));
        assert!(is_malformed(
            &FIXTURE.replace("Alpha &amp; Omega</GameName>", "&amp;</Name>")
        ));
        let end = FIXTURE.trim_end().len();
        for cut in (0..end).filter(|&cut| FIXTURE.is_char_boundary(cut)) {
            assert!(is_malformed(&FIXTURE[..cut]), "cut at {cut}");
        }
        for depth in [200, 1_000_000] {
            let deep = "<a>".repeat(depth) + &"</a>".repeat(depth);
            assert!(is_malformed(&FIXTURE.replace("<b/>", &deep)), "{depth}");
            assert!(is_malformed(&"<a>".repeat(depth)), "{depth}");
        }
        let old = FIXTURE.replace("version=\"1.7.0\"", "version=\"1.4.2\"");
        assert!(matches!(Category::parse(&old), Err(CategoryError::TooOld(_))));
    }
}
