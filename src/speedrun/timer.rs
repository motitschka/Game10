//! The timer: Split, Undo split, Skip split and Reset against one Category (FR-RUN-4 to 7), with
//! LiveSplit's rules. It never reads a clock; every call that needs the time is given it.

use std::time::{Instant, SystemTime};

use super::best::Ways;
use super::category::{Category, Run, Split, best_segments};
use super::time::TimeSpan;

/// What Split times are compared with (FR-RUN-6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Comparison {
    #[default]
    PersonalBest,
    SumOfBest,
}

impl Comparison {
    pub fn label(self) -> &'static str {
        match self {
            Comparison::PersonalBest => "Personal Best",
            Comparison::SumOfBest => "Sum of Best",
        }
    }

    /// The other one.
    pub fn other(self) -> Comparison {
        match self {
            Comparison::PersonalBest => Comparison::SumOfBest,
            Comparison::SumOfBest => Comparison::PersonalBest,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No Run: the next Split press starts one.
    Ready,
    Running,
    /// The last Split was recorded. Undo goes on with the Run, Reset ends it.
    Finished,
}

/// How a recorded Split did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Ahead,
    Behind,
    /// Its Segment is a new Best Segment, ahead or behind.
    BestSegment,
}

/// One Split as the timer shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row<'a> {
    pub name: &'a str,
    /// The time recorded in this Run.
    pub time: Option<TimeSpan>,
    /// The comparison's time here.
    pub comparison: Option<TimeSpan>,
    /// `time` minus `comparison`: negative is ahead.
    pub delta: Option<TimeSpan>,
    /// `None` until the Split is recorded, and when there is nothing to compare it with.
    pub standing: Option<Standing>,
}

#[derive(Debug, Clone)]
pub struct Timer {
    splits: Vec<Split>,
    offset: TimeSpan,
    ways: Ways,
    /// The Sum of Best's time at each Split, before this Run.
    best_times: Vec<Option<TimeSpan>>,
    pub comparison: Comparison,
    run: Option<Running>,
}

#[derive(Debug, Clone)]
struct Running {
    started: Instant,
    date: SystemTime,
    /// One for each Split done, so the current Split is the `times.len()`th; `None` when skipped.
    times: Vec<Option<TimeSpan>>,
}

impl Timer {
    /// A timer ready for a Run of `category`. `None` when that has no Splits.
    pub fn new(category: &Category, comparison: Comparison) -> Option<Timer> {
        let splits = category.splits().to_vec();
        let ways = Ways::new(&splits);
        (!splits.is_empty()).then(|| Timer {
            offset: category.offset(),
            best_times: ways.times(),
            splits,
            ways,
            comparison,
            run: None,
        })
    }

    pub fn phase(&self) -> Phase {
        match &self.run {
            None => Phase::Ready,
            Some(run) if run.times.len() == self.splits.len() => Phase::Finished,
            Some(_) => Phase::Running,
        }
    }

    /// The Split the next press records, while running.
    pub fn current(&self) -> Option<usize> {
        let run = self.run.as_ref()?;
        (self.phase() == Phase::Running).then_some(run.times.len())
    }

    /// The running time, stopped at the final time once finished. It starts at the Category's
    /// offset, as in LiveSplit: zero, unless its file says otherwise.
    pub fn time(&self, now: Instant) -> TimeSpan {
        let Some(run) = &self.run else { return self.offset };
        let last = run.times.last().copied().flatten();
        let finished = last.filter(|_| self.phase() == Phase::Finished);
        finished.unwrap_or_else(|| self.offset + now.saturating_duration_since(run.started).into())
    }

    /// Starts the Run, or records the current Split; on the last one the Run finishes. `date` dates
    /// a Run that starts. Does nothing once finished, or while a negative offset counts down.
    pub fn split(&mut self, now: Instant, date: SystemTime) {
        let time = self.time(now);
        match (self.phase(), &mut self.run) {
            (Phase::Running, Some(run)) if time >= TimeSpan::ZERO => run.times.push(Some(time)),
            (Phase::Ready, run) => {
                *run = Some(Running {
                    started: now,
                    date,
                    times: Vec::new(),
                });
            }
            _ => {}
        }
    }

    /// Takes back the last Split recorded or skipped. A finished Run goes on, as if its timer had
    /// never stopped.
    pub fn undo(&mut self) {
        if let Some(run) = &mut self.run {
            run.times.pop();
        }
    }

    /// Leaves the current Split without a time. The last Split can't be skipped.
    pub fn skip(&mut self) {
        let last = self.splits.len() - 1;
        if let Some(run) = self.run.as_mut().filter(|run| run.times.len() < last) {
            run.times.push(None);
        }
    }

    /// Stops the timer, ready for the next Run, and returns the one that was going, finished or
    /// not, for [`super::files::record`]. A Run counts only once recorded, so this is also how one
    /// ends when its Game stops.
    pub fn reset(&mut self, now: Instant) -> Option<Run> {
        let time = self.time(now);
        let mut run = self.run.take()?;
        run.times.resize(self.splits.len(), None);
        Some(Run {
            started: run.date,
            ended: run.date + (time - self.offset).duration(),
            splits: run.times,
        })
    }

    /// How many Splits there are; never none.
    pub fn split_count(&self) -> usize {
        self.splits.len()
    }

    /// Every Split, in order.
    pub fn rows(&self) -> Vec<Row<'_>> {
        let mut times = self.run.as_ref().map_or(Vec::new(), |run| run.times.clone());
        times.resize(self.splits.len(), None);
        let best = best_segments(&self.splits, &times);
        let rows = self.splits.iter().enumerate().map(|(i, split)| {
            let comparison = match self.comparison {
                Comparison::PersonalBest => split.personal_best,
                Comparison::SumOfBest => self.best_times[i],
            };
            let delta = times[i]
                .zip(comparison)
                .map(|(time, comparison)| time - comparison);
            let standing = match delta {
                _ if best[i] => Some(Standing::BestSegment),
                Some(delta) if delta < TimeSpan::ZERO => Some(Standing::Ahead),
                Some(_) => Some(Standing::Behind),
                None => None,
            };
            Row {
                name: &split.name,
                time: times[i],
                comparison,
                delta,
                standing,
            }
        });
        rows.collect()
    }

    /// The Personal Best before this Run.
    pub fn personal_best(&self) -> Option<TimeSpan> {
        self.splits.last()?.personal_best
    }

    /// The Sum of Best, with this Run's Segments counted already.
    pub fn sum_of_best(&self) -> Option<TimeSpan> {
        let mut ways = self.ways.clone();
        if let Some(run) = &self.run {
            ways.add_run(&run.times);
        }
        ways.times().last().copied()?
    }
}

#[cfg(test)]
mod tests {
    use super::super::category::tests::{FIXTURE, secs};
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// A timer with a clock the test sets, in seconds since the Run started.
    struct Bench {
        category: Category,
        timer: Timer,
        zero: Instant,
    }

    impl Bench {
        fn new(category: Category) -> Bench {
            let timer = Timer::new(&category, Comparison::PersonalBest).unwrap();
            Bench {
                category,
                timer,
                zero: Instant::now(),
            }
        }

        fn at(&self, seconds: u64) -> Instant {
            self.zero + Duration::from_secs(seconds)
        }

        fn split(&mut self, seconds: u64) {
            self.timer.split(self.at(seconds), UNIX_EPOCH);
        }

        /// Resets, records the Run and makes the next timer.
        fn reset(&mut self, seconds: u64) {
            let run = self.timer.reset(self.at(seconds)).unwrap();
            self.category.record(&run).unwrap();
            self.category = Category::parse(&self.category.to_lss()).unwrap();
            self.timer = Timer::new(&self.category, self.timer.comparison).unwrap();
        }

        fn standings(&self) -> Vec<Option<Standing>> {
            self.timer.rows().iter().map(|row| row.standing).collect()
        }

        fn best(&self) -> Vec<Option<TimeSpan>> {
            self.category.splits().iter().map(|s| s.best_segment).collect()
        }
    }

    /// Personal Best 10, 30, 60; Best Segments 9, 20, 30.
    fn fixture() -> Bench {
        Bench::new(Category::parse(FIXTURE).unwrap())
    }

    const BEST: [Option<TimeSpan>; 3] = [
        Some(TimeSpan::from_millis(9_000)),
        Some(TimeSpan::from_millis(20_000)),
        Some(TimeSpan::from_millis(30_000)),
    ];

    #[test]
    fn a_run_faster_than_the_personal_best_becomes_it() {
        let mut bench = fixture();
        assert_eq!((bench.timer.phase(), bench.timer.current()), (Phase::Ready, None));
        bench.split(0);
        assert_eq!(bench.timer.time(bench.at(5)), secs(5));
        bench.split(11);
        bench.split(29);
        assert_eq!(bench.timer.current(), Some(2));
        bench.split(59);
        assert_eq!(
            (bench.timer.phase(), bench.timer.current()),
            (Phase::Finished, None)
        );
        assert_eq!(bench.timer.time(bench.at(100)), secs(59));
        bench.split(101); // Nothing left to split.
        let deltas: Vec<_> = bench.timer.rows().iter().map(|row| row.delta).collect();
        assert_eq!(deltas, [Some(secs(1)), Some(secs(-1)), Some(secs(-1))]);
        let expected = [Standing::Behind, Standing::BestSegment, Standing::Ahead].map(Some);
        assert_eq!(bench.standings(), expected);
        assert_eq!(
            (bench.timer.personal_best(), bench.timer.sum_of_best()),
            (Some(secs(60)), Some(secs(57)))
        );
        bench.reset(120);
        assert_eq!(
            (bench.timer.personal_best(), bench.category.attempt_count()),
            (Some(secs(59)), 8)
        );
        assert_eq!(bench.best(), [Some(secs(9)), Some(secs(18)), Some(secs(30))]);
        assert_eq!(bench.timer.time(bench.at(130)), TimeSpan::ZERO);
    }

    #[test]
    fn a_slower_run_only_joins_the_history() {
        let mut bench = fixture();
        for seconds in [0, 10, 31, 61] {
            bench.split(seconds);
        }
        bench.reset(61);
        assert_eq!(bench.category.personal_best(), Some(secs(60)));
        assert_eq!(bench.best(), BEST);
        let runs = bench.category.finished_runs();
        assert_eq!(
            (runs[0].time, runs[0].personal_best, runs[1].personal_best),
            (secs(61), false, true)
        );
    }

    #[test]
    fn a_best_segment_counts_in_a_run_later_reset() {
        let mut bench = fixture();
        bench.split(0);
        bench.split(7);
        assert_eq!(bench.standings()[0], Some(Standing::BestSegment));
        bench.reset(12);
        assert_eq!(bench.best()[0], Some(secs(7)));
        assert_eq!(
            (bench.category.personal_best(), bench.category.attempt_count()),
            (Some(secs(60)), 8)
        );
        assert_eq!(bench.category.finished_runs().len(), 1);
    }

    #[test]
    fn an_undone_best_segment_is_none() {
        let mut bench = fixture();
        bench.timer.undo();
        bench.split(0);
        bench.split(7);
        bench.timer.undo();
        assert_eq!(bench.standings()[0], None);
        bench.split(10);
        bench.split(30);
        bench.split(59);
        bench.timer.undo(); // Also after finishing: the Run goes on.
        assert_eq!(
            (bench.timer.phase(), bench.timer.time(bench.at(61))),
            (Phase::Running, secs(61))
        );
        bench.split(62);
        bench.reset(62);
        assert_eq!(bench.best(), BEST);
        assert_eq!(bench.category.personal_best(), Some(secs(60)));
    }

    #[test]
    fn the_segment_after_a_skipped_split_is_no_best_segment() {
        let mut bench = fixture();
        bench.split(0);
        bench.timer.skip();
        bench.split(19); // Two Segments in less than the second's Best Segment.
        bench.timer.skip(); // Not the last.
        assert_eq!(bench.standings(), [None, Some(Standing::Ahead), None]);
        bench.split(45);
        assert_eq!(bench.standings()[2], Some(Standing::BestSegment));
        assert_eq!(bench.timer.sum_of_best(), Some(secs(45)));
        bench.reset(45);
        assert_eq!(bench.best(), [Some(secs(9)), Some(secs(20)), Some(secs(26))]);
        let personal_best: Vec<_> = bench.category.splits().iter().map(|s| s.personal_best).collect();
        assert_eq!(personal_best, [None, Some(secs(19)), Some(secs(45))]);
        // Still in the Sum of Best once another Run is the Personal Best.
        for seconds in [100, 110, 130, 144] {
            bench.split(seconds);
        }
        bench.zero += Duration::from_secs(100);
        bench.reset(44);
        assert_eq!(bench.category.personal_best(), Some(secs(44)));
        assert_eq!(bench.category.sum_of_best(), Some(secs(33)));
        bench.timer.comparison = Comparison::SumOfBest;
        let times: Vec<_> = bench.timer.rows().iter().map(|row| row.comparison).collect();
        assert_eq!(times, [Some(secs(9)), Some(secs(19)), Some(secs(33))]);
    }

    #[test]
    fn a_first_run_of_a_single_split_is_the_personal_best() {
        let mut bench = Bench::new(Category::new("Alpha", "Any%", &["End"]).unwrap());
        assert_eq!(
            (bench.timer.personal_best(), bench.timer.sum_of_best()),
            (None, None)
        );
        bench.split(0);
        bench.timer.skip();
        assert_eq!(bench.timer.current(), Some(0));
        bench.split(42);
        assert_eq!(bench.timer.phase(), Phase::Finished);
        assert_eq!(
            (bench.timer.rows()[0].delta, bench.standings()[0]),
            (None, Some(Standing::BestSegment))
        );
        bench.reset(50);
        assert_eq!(
            (bench.category.personal_best(), bench.category.sum_of_best()),
            (Some(secs(42)), Some(secs(42)))
        );
        assert!(bench.category.finished_runs()[0].personal_best);
        assert!(bench.timer.reset(bench.at(51)).is_none());
    }

    #[test]
    fn a_files_offset_shifts_the_time() {
        let file = FIXTURE.replace("<Offset>00:00:00<", "<Offset>-00:00:03<");
        let mut bench = Bench::new(Category::parse(&file).unwrap());
        bench.split(0);
        bench.split(1); // Still counting down.
        assert_eq!(
            (bench.timer.current(), bench.timer.time(bench.at(1))),
            (Some(0), secs(-2))
        );
        bench.split(13);
        assert_eq!(bench.timer.rows()[0].time, Some(secs(10)));
        let run = bench.timer.reset(bench.at(20)).unwrap();
        assert_eq!(run.ended, UNIX_EPOCH + Duration::from_secs(20));
    }
}
