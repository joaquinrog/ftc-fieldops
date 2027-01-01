//! Pace of the cycle: which part holds the next START, against the event's plan (ADR-004).
//!
//! Pure rules over the moments the app already has. No clock, storage or network here, and no
//! model: the same moments always give the same answer. Times are Unix milliseconds.
//!
//! The cycle goes from the START of one MATCH to the START of the next one of the event:
//!
//! | Part      | Begins with            | Ends with                                   |
//! |-----------|------------------------|---------------------------------------------|
//! | Review    | end of the MATCH       | FIELD free (HR tap or score)                |
//! | Reset     | FIELD free             | «FIELD reseteado»                           |
//! | Entry     | FIELD free             | «Equipos en cancha», or the first check     |
//! | Checklist | teams in               | four stations ready                         |
//! | Start     | all of the above done  | START                                       |

use std::collections::BTreeMap;

use serde::Serialize;

use crate::domain::{CyclePart, DelayReason};
use CyclePart::{Checklist, Entry, Reset, Review, Start};

pub const PARTS: [CyclePart; 5] = [Review, Reset, Entry, Checklist, Start];

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// Usual time of each part: mean of the 8 cycles of 8:15 or less of a real one-FIELD event.
const TYPICAL: [i64; 5] = [74 * SECOND, 90 * SECOND, 38 * SECOND, 72 * SECOND, 27 * SECOND];
/// Length of the MATCHES of that event. A simulated event plays shorter ones at the same pace.
const TYPICAL_PLAY: i64 = 158 * SECOND;
/// The alarm sounds when the estimated START is later than planned by more than this.
const ALARM: i64 = 3 * MINUTE;
/// Competition Manual T406: rest of a team between its score and its next Qualification MATCH.
const REST: i64 = 5 * MINUTE;
/// A gap in the schedule longer than the usual one by this much is a break (lunch, awards)...
const BREAK_OVER_USUAL: i64 = 5 * MINUTE;
/// ...and so is any gap this long.
const BREAK: i64 = 20 * MINUTE;
/// A tap this early still counts as the end of the MATCH.
const EARLY_TAP: i64 = 20 * SECOND;

/// One MATCH as the app saw it. A moment it did not see is `None`.
#[derive(Clone, Debug, Default)]
pub struct Match {
    pub field: usize,
    pub attempt: String,
    pub label: String,
    /// Number in Qualification; `None` in practice and playoffs, which have no targets.
    pub number: Option<u32>,
    pub teams: Vec<String>,
    pub scheduled: Option<i64>,
    pub first_start: Option<i64>,
    /// START of the run that counts; `None` while an aborted MATCH waits to be started again.
    pub last_start: Option<i64>,
    pub free: Option<i64>,
    pub posted: Option<i64>,
    pub reset: Option<i64>,
    pub teams_in: Option<i64>,
    pub first_check: Option<i64>,
    pub ready: Option<i64>,
    pub handoff: Option<i64>,
    pub score_changed: bool,
    pub reasons: BTreeMap<CyclePart, DelayReason>,
}

impl Match {
    /// The teams are on the FIELD: the FTAA's tap, or the first robot checked if nobody tapped.
    fn entry(&self) -> Option<i64> { self.teams_in.into_iter().chain(self.first_check).min() }

    /// Ordinary moments up to `at`: a mark made after the START says nothing about this cycle.
    fn until(&self, at: i64) -> Self {
        let seen = |moment: Option<i64>| moment.filter(|moment| *moment <= at);
        Self {
            reset: seen(self.reset), teams_in: seen(self.teams_in), first_check: seen(self.first_check),
            ready: seen(self.ready), handoff: seen(self.handoff), ..self.clone()
        }
    }
}

/// What the app knows about the whole event.
pub struct Event<'a> {
    /// In the order they were loaded.
    pub matches: &'a [Match],
    pub fields: usize,
    /// How long a MATCH lasts.
    pub play: i64,
    pub now: i64,
    /// Since when FTC Live is connected without a cut; `None` = not connected.
    pub connected_since: Option<i64>,
    /// Planned START of a Qualification MATCH that is not loaded yet.
    pub planned: &'a dyn Fn(u32) -> Option<i64>,
    /// Usual gap between two MATCHES in the schedule.
    pub usual_gap: Option<i64>,
    /// Local day of a moment.
    pub day: &'a dyn Fn(i64) -> i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Mode {
    /// Measured against the plan.
    Targets,
    /// Times only: practice, playoffs, no plan, or a MATCH out of order.
    Times,
    /// With several FIELDS: another MATCH of the schedule goes first.
    Waiting,
    /// Lunch, awards, end of the day.
    Break,
    /// The last MATCH was aborted and has not been started again.
    Aborted,
    /// FTC Live is not connected.
    NoData,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PartState { Pending, Running, Late, Done, DoneLate, NoData }

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Part {
    pub part: CyclePart,
    pub state: PartState,
    pub begin: Option<i64>,
    pub end: Option<i64>,
    /// Late from this moment on.
    pub limit: Option<i64>,
    /// How long it takes when it is on target.
    pub target: Option<i64>,
    /// Late parts only: how many times today in this FIELD, this one included, and how many in a row.
    pub times_today: u32,
    pub in_a_row: u32,
    pub reason: Option<DelayReason>,
    /// MATCH that keeps the reason (the Review belongs to the one that ended).
    pub attempt: Option<String>,
    pub field: usize,
}

/// From the START of `after` to the START of `label`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cycle {
    pub mode: Mode,
    pub field: usize,
    pub after: String,
    /// `None` when FTC Live has not loaded the next MATCH and nothing tells which one it is.
    pub label: Option<String>,
    pub parts: Vec<Part>,
    pub began: i64,
    /// START of `label`, once it happened.
    pub started: Option<i64>,
    pub plan: Option<i64>,
    /// START that can be asked for: the plan, or the end of the T406 rest if it ends later.
    pub due: Option<i64>,
    pub estimate: Option<i64>,
    /// First part still open.
    pub missing: Option<CyclePart>,
    /// All stations are ready and nobody marked the reset.
    pub reset_unmarked: bool,
    pub rest_until: Option<i64>,
    pub alarm: bool,
    pub restarted: bool,
    pub score_changed: bool,
    /// A Qualification cycle without a planned time.
    #[serde(skip)]
    unplanned: bool,
}

impl Cycle {
    /// The older fixed alerts stay only when this cycle cannot be measured: no FTC Live or no plan.
    pub fn replaces_alerts(&self) -> bool {
        let blind = self.mode == Mode::NoData || self.mode == Mode::Times && self.unplanned;
        !blind
    }
}

/// The cycle that is running in each FIELD, by its position; `None` before its first MATCH.
pub fn live(event: &Event) -> Vec<Option<Cycle>> {
    let Some(after) = event.matches.iter().filter(|one| one.first_start.is_some()).max_by_key(|one| one.first_start) else {
        return vec![None; event.fields];
    };
    let closed = history(event);
    (0..event.fields).map(|field| {
        let next = event.matches.iter().rfind(|one| one.field == field).filter(|one| one.first_start.is_none());
        let mut cycle = Between::new(event, after, next, field, None).cycle();
        count(&mut cycle, &closed, event.now, event.day);
        Some(cycle)
    }).collect()
}

/// Every cycle of the event already closed, in order.
pub fn history(event: &Event) -> Vec<Cycle> {
    let mut started: Vec<&Match> = event.matches.iter().filter(|one| one.first_start.is_some()).collect();
    started.sort_by_key(|one| one.first_start);
    let mut rows: Vec<Cycle> = vec![];
    for pair in started.windows(2) {
        let (after, next) = (pair[0], pair[1]);
        let mut cycle = Between::new(event, after, Some(next), next.field, next.first_start).cycle();
        count(&mut cycle, &rows, next.first_start.unwrap_or(event.now), event.day);
        rows.push(cycle);
    }
    rows
}

/// Numbers the late parts of `cycle` with those of the same FIELD and day in `before`.
fn count(cycle: &mut Cycle, before: &[Cycle], moment: i64, day: &dyn Fn(i64) -> i64) {
    let today = day(moment);
    let same_day: Vec<&Cycle> = before.iter()
        .filter(|row| row.field == cycle.field && row.started.is_some_and(|started| day(started) == today)).collect();
    for part in cycle.parts.iter_mut().filter(|part| matches!(part.state, PartState::Late | PartState::DoneLate)) {
        let measured = || same_day.iter().rev().filter_map(|row| {
            let other = &row.parts[part.part as usize];
            other.limit.map(|_| other.state).filter(|state| *state != PartState::NoData)
        });
        part.times_today = 1 + measured().filter(|state| *state == PartState::DoneLate).count() as u32;
        part.in_a_row = 1 + measured().take_while(|state| *state == PartState::DoneLate).count() as u32;
    }
}

/// What the report adds up, over the cycles measured against the plan.
#[derive(Debug, Serialize)]
pub struct Summary {
    pub cycles: usize,
    /// How much longer than the plan they took in all.
    pub over_plan_ms: i64,
    pub parts: Vec<PartSummary>,
    /// Late parts by the reason the FTA marked; `NONE` for the ones without a mark.
    pub reasons: BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
pub struct PartSummary {
    pub part: CyclePart,
    pub measured: usize,
    pub late: usize,
    pub over_ms: i64,
    pub over_median_ms: Option<i64>,
    pub over_max_ms: Option<i64>,
}

pub fn summary(rows: &[Cycle]) -> Summary {
    let measured: Vec<&Cycle> = rows.iter().filter(|row| row.mode == Mode::Targets).collect();
    let mut reasons = BTreeMap::new();
    let parts = PARTS.map(|kind| {
        let all: Vec<&Part> = measured.iter().map(|row| &row.parts[kind as usize]).filter(|part| part.limit.is_some()).collect();
        let late: Vec<&&Part> = all.iter().filter(|part| part.state == PartState::DoneLate).collect();
        for part in &late {
            let reason = part.reason.and_then(|reason| serde_json::to_value(reason).ok()?.as_str().map(str::to_owned));
            *reasons.entry(reason.unwrap_or_else(|| "NONE".into())).or_default() += 1;
        }
        let over: Vec<i64> = late.iter().filter_map(|part| Some(part.end? - part.limit?)).collect();
        PartSummary {
            part: kind, measured: all.len(), late: late.len(), over_ms: over.iter().sum(),
            over_max_ms: over.iter().max().copied(), over_median_ms: median(over),
        }
    }).into();
    Summary {
        cycles: measured.len(),
        over_plan_ms: measured.iter().filter_map(|row| Some(row.started? - row.began - row.plan?)).sum(),
        parts, reasons,
    }
}

/// Usual cycle of the day of `event.now`, breaks aside.
pub fn usual(event: &Event, rows: &[Cycle]) -> Option<i64> {
    let today = (event.day)(event.now);
    median(rows.iter().filter(|row| matches!(row.mode, Mode::Targets | Mode::Times))
        .filter_map(|row| row.started.filter(|started| (event.day)(*started) == today).map(|started| started - row.began))
        .filter(|cycle| *cycle < BREAK).collect())
}

pub fn median(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    let middle = values.len() / 2;
    if values.len() % 2 == 1 { Some(values[middle]) } else { Some((values.get(middle.checked_sub(1)?)? + values.get(middle)?) / 2) }
}

/// The cycle between two STARTs, seen at `at`: now, or the second START once it happened.
struct Between<'a> {
    event: &'a Event<'a>,
    after: &'a Match,
    /// The next MATCH, or an empty one while FTC Live has not loaded it.
    next: Match,
    loaded: bool,
    started: Option<i64>,
    at: i64,
    /// End of `after`, `None` if it is aborted.
    ended: Option<i64>,
    /// The MATCH that `next` had to wait for in its own FIELD, and when it ended.
    previous_ended: Option<i64>,
    /// The FIELD of `after` is free / the FIELD of `next` is free.
    after_free: Option<i64>,
    next_free: Option<i64>,
    /// Neither the HR nor the score freed the FIELD: only a mark of the next MATCH says it was free
    /// by then. That is enough to go on, not to say how long the review took.
    guessed: bool,
    /// `next` is played in the FIELD of `after`.
    same_field: bool,
}

impl<'a> Between<'a> {
    fn new(event: &'a Event<'a>, after: &'a Match, next: Option<&Match>, field: usize, started: Option<i64>) -> Self {
        let at = started.unwrap_or(event.now);
        let loaded = next.is_some();
        let next = next.map(|next| next.until(at)).unwrap_or_else(|| Self::expected(event, after, field));
        let end = |one: &Match| one.last_start.map(|start| start + event.play);
        let previous = event.matches.iter()
            .filter(|one| one.field == field && one.attempt != next.attempt && one.first_start.is_some_and(|start| start < started.unwrap_or(i64::MAX)))
            .max_by_key(|one| one.first_start);
        let previous_ended = previous.and_then(end);
        // Whoever marks something of the next MATCH in the FIELD already has it free.
        let next_free = match previous {
            Some(previous) => previous_ended.and_then(|end| {
                [previous.free, next.reset, next.teams_in, next.handoff].into_iter().flatten()
                    .filter(|moment| *moment >= end - EARLY_TAP).map(|moment| moment.max(end)).min()
            }),
            None => after.first_start,
        };
        let same_field = previous.is_some_and(|previous| previous.attempt == after.attempt);
        let after_free = if same_field { next_free } else { after.free.zip(end(after)).map(|(free, end)| free.max(end)) };
        let guessed = previous.is_some_and(|previous| previous.free.is_none());
        Self { event, after, next, loaded, started, at, ended: end(after), previous_ended, after_free, next_free, guessed, same_field }
    }

    /// With one FIELD the next MATCH is known before it is loaded: the one that follows in the schedule.
    fn expected(event: &Event, after: &Match, field: usize) -> Match {
        let number = after.number.map(|number| number + 1)
            .filter(|number| event.fields == 1 && (event.planned)(*number).is_some());
        Match { field, number, label: number.map(|number| format!("Q{number}")).unwrap_or_default(), ..Match::default() }
    }

    fn scheduled(&self, one: &Match) -> Option<i64> { one.scheduled.or_else(|| (self.event.planned)(one.number?)) }

    fn plan(&self) -> Option<i64> {
        // A schedule tighter than the MATCH itself cannot be a target.
        self.scheduled(&self.next).zip(self.scheduled(self.after)).map(|(next, after)| next - after).filter(|plan| *plan > self.event.play)
    }

    fn mode(&self) -> Mode {
        let live = self.started.is_none();
        if live && self.event.connected_since.is_none() { return Mode::NoData; }
        if self.ended.is_none() { return Mode::Aborted; }
        let (Some(after), Some(next)) = (self.after.number, self.next.number) else {
            return if self.stopped() { Mode::Break } else if self.loaded || self.event.fields == 1 { Mode::Times } else { Mode::Waiting };
        };
        if next > after + 1 && live && self.event.fields > 1 { return Mode::Waiting; }
        match self.plan() {
            _ if next != after + 1 => Mode::Times,
            None if self.stopped() => Mode::Break,
            None => Mode::Times,
            Some(plan) if plan >= BREAK || self.event.usual_gap.is_some_and(|usual| plan > usual + BREAK_OVER_USUAL) => Mode::Break,
            Some(_) => Mode::Targets,
        }
    }

    /// Without a plan, the only sign of a break is that nothing has started for long.
    fn stopped(&self) -> bool { self.after.first_start.is_some_and(|start| self.at - start >= BREAK) }

    fn end(&self, part: CyclePart) -> Option<i64> {
        match part {
            Review => self.after_free,
            Reset => self.next.reset,
            Entry => self.next.entry(),
            Checklist => self.next.ready,
            Start => self.started,
        }
    }

    fn begin(&self, part: CyclePart) -> Option<i64> {
        match part {
            Review => self.ended,
            Reset | Entry => self.next_free.filter(|free| !self.guessed || self.end(part) != Some(*free)),
            Checklist => self.next_free.zip(self.next.entry()).map(|(free, entry)| free.max(entry)),
            Start => {
                let (ready, reset) = (self.next.ready, self.next.reset);
                let waiting = self.started.is_none() && (self.after_free.is_none()
                    || self.next.handoff.is_none() && (ready.is_none() || reset.is_none()));
                // The teams were in, but nobody saw the four stations ready: the handoff says it.
                let ready = ready.or(self.next.handoff);
                if waiting || ready.is_none() && self.next.entry().is_some() { return None; }
                [ready, reset, self.after_free].into_iter().flatten().max()
            }
        }
    }

    /// End of the T406 rest of the teams of the next MATCH.
    fn rest(&self) -> Option<i64> {
        self.next.number?;
        self.event.matches.iter()
            .filter(|one| one.number.is_some() && one.attempt != self.next.attempt && one.first_start < Some(self.at))
            .filter(|one| one.teams.iter().any(|team| self.next.teams.contains(team)))
            .filter_map(|one| one.posted.filter(|posted| *posted < self.at || self.started.is_none() && *posted <= self.at))
            .max().map(|posted| posted + REST)
    }

    fn typical(&self, part: CyclePart) -> i64 { TYPICAL[part as usize] * self.event.play / TYPICAL_PLAY }

    /// How long a part takes when it is on target. With one FIELD the plan is shared out; with
    /// several, the next MATCH is prepared while another one is played.
    fn share(&self, part: CyclePart, plan: i64) -> i64 {
        if self.event.fields > 1 { return self.typical(part); }
        TYPICAL[part as usize] * (plan - self.event.play) / TYPICAL.iter().sum::<i64>()
    }

    /// The moment from which each part is late. Each one answers only for its own time.
    fn limits(&self, plan: i64, rest: Option<i64>) -> [Option<i64>; 5] {
        let due = self.after.first_start.unwrap_or(self.at) + plan;
        PARTS.map(|part| {
            let own = self.share(part, plan) + if part == Entry { self.share(Reset, plan) } else { 0 };
            if part == Review && self.same_field && self.guessed && self.after_free.is_some() { return None; }
            let mut limit = self.begin(part)? + own;
            if self.event.fields > 1 {
                // Late only if it also threatens the planned START.
                limit = limit.max(match part {
                    Review | Reset | Checklist => due - self.typical(Start),
                    Entry => due - self.typical(Start) - self.typical(Checklist),
                    Start => due,
                });
            }
            if part == Start {
                // Everything is ready early: its time counts from the scheduled START.
                limit = limit.max(self.scheduled(&self.next).map_or(limit, |scheduled| scheduled + own));
            }
            if part == Entry {
                match (self.next.reset, self.next.entry()) {
                    // The teams cannot be late for a FIELD that was not ready.
                    (Some(reset), entry) if entry.is_none_or(|entry| reset <= entry) => limit = limit.max(reset + self.share(Entry, plan)),
                    (None, None) if self.started.is_none() => return None,
                    _ => {}
                }
            }
            Some(if part == Review { limit } else { limit.max(rest.unwrap_or(limit)) })
        })
    }

    /// Expected START: each part still open takes its usual time.
    fn estimate(&self, rest: Option<i64>) -> Option<i64> {
        let now = self.at;
        let review = self.after_free.unwrap_or(now.max(self.ended? + self.typical(Review)));
        // The first MATCH of a FIELD waits for nobody.
        let free = match self.next_free {
            Some(free) => free,
            None => now.max(self.previous_ended? + self.typical(Review)),
        };
        let mut reset = self.next.reset.unwrap_or(if self.next.ready.is_none() { now.max(free + self.typical(Reset)) } else { now });
        let entry = self.next.entry().unwrap_or_else(|| {
            let after_reset = self.next.reset.map_or(now, |reset| reset + self.typical(Entry));
            now.max(free + self.typical(Reset) + self.typical(Entry)).max(after_reset)
        });
        let mut checklist = self.next.ready.unwrap_or(now.max(entry + self.typical(Checklist)));
        if let Some(handoff) = self.next.handoff {
            reset = reset.min(handoff);
            checklist = checklist.min(handoff);
        }
        Some(now.max(review.max(reset).max(checklist) + self.typical(Start)).max(rest.unwrap_or(now)))
    }

    /// The first part still open. Once the teams are in, a reset nobody marked does not hold them;
    /// with everything ready, that tap is what is missing.
    fn missing(&self) -> Option<CyclePart> {
        let (reset, entry, ready) = (self.next.reset.is_some(), self.next.entry().is_some(), self.next.ready.is_some());
        let handed_off = self.next.handoff.is_some();
        if self.next_free.is_none() || (self.after_free.is_none() && (ready || handed_off)) {
            return self.ended.is_some_and(|end| end <= self.at).then_some(Review);
        }
        Some(if handed_off { Start }
            else if !reset && !entry { Reset }
            else if !entry { Entry }
            else if !ready { Checklist }
            else if !reset { Reset }
            else { Start })
    }

    fn state(&self, part: CyclePart, mode: Mode, limit: Option<i64>) -> PartState {
        let live = self.started.is_none();
        if !live && part == Review && self.same_field && self.guessed { return PartState::NoData; }
        if let Some(end) = self.end(part).filter(|end| !live || *end <= self.at) {
            return if limit.is_some_and(|limit| end > limit) { PartState::DoneLate } else { PartState::Done };
        }
        if !live || mode == Mode::NoData { return PartState::NoData; }
        let Some(begin) = self.begin(part).filter(|begin| *begin <= self.at) else { return PartState::Pending };
        // Only FTC Live closes these two: after a cut, their notice may have been lost.
        if matches!(part, Review | Start) && self.event.connected_since.is_none_or(|since| since > begin) {
            return PartState::NoData;
        }
        if limit.is_some_and(|limit| self.at > limit) { PartState::Late } else { PartState::Running }
    }

    fn cycle(&self) -> Cycle {
        let live = self.started.is_none();
        let mode = self.mode();
        let plan = self.plan().filter(|_| mode == Mode::Targets);
        let began = self.after.first_start.unwrap_or(self.at);
        let rest = self.rest().filter(|_| plan.is_some());
        let limits = plan.map_or([None; 5], |plan| self.limits(plan, rest));
        let restarted = self.after.last_start.is_some_and(|last| last > began);
        let parts: Vec<Part> = PARTS.into_iter().zip(limits).map(|(part, limit)| {
            let owner = if part == Review { self.after } else { &self.next };
            let state = self.state(part, mode, limit);
            Part {
                part, state, begin: self.begin(part), end: self.end(part),
                limit: limit.filter(|_| state != PartState::NoData),
                target: plan.map(|plan| self.share(part, plan) + if part == Entry { self.share(Reset, plan) } else { 0 }),
                times_today: 0, in_a_row: 0,
                reason: owner.reasons.get(&part).copied(),
                attempt: (part == Review || self.loaded).then(|| owner.attempt.clone()), field: owner.field,
            }
        }).collect();
        let missing = self.missing().filter(|_| live && !matches!(mode, Mode::Aborted | Mode::Break));
        let due = plan.map(|plan| (began + plan).max(rest.unwrap_or(i64::MIN)));
        let estimate = plan.filter(|_| live).and_then(|_| self.estimate(rest));
        let known = missing.is_none_or(|part| parts[part as usize].state != PartState::NoData);
        // A second START is late news by itself; otherwise nothing is late while the MATCH is played.
        let from = if restarted { self.after.last_start } else { self.after.first_start.map(|start| start + self.event.play) };
        let alarm = known && from.is_some_and(|from| self.at >= from)
            && estimate.zip(due).is_some_and(|(estimate, due)| estimate - due > ALARM);
        Cycle {
            mode, field: self.next.field, after: self.after.label.clone(),
            label: Some(self.next.label.clone()).filter(|label| !label.is_empty()),
            began, started: self.started, plan, due, estimate, missing,
            reset_unmarked: missing == Some(Reset) && self.next.ready.is_some(),
            rest_until: rest, alarm, restarted, score_changed: self.after.score_changed, parts,
            unplanned: self.after.number.is_some() && self.plan().is_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60;

    /// A MATCH of FIELD `field` (0-based). Moments in seconds.
    fn m(number: u32, field: usize, teams: &[&str]) -> Match {
        Match {
            field, attempt: format!("a{number}"), label: format!("Q{number}"), number: Some(number),
            teams: teams.iter().map(|team| team.to_string()).collect(),
            scheduled: Some(i64::from(number) * 8 * MIN * SECOND), ..Match::default()
        }
    }

    fn at(seconds: i64) -> Option<i64> { Some(seconds * SECOND) }

    fn started(mut one: Match, seconds: i64) -> Match {
        one.first_start = at(seconds);
        one.last_start = at(seconds);
        one
    }

    /// Q1 started at 0 on one FIELD with a plan of 8:00. It ends at 2:38.
    fn first() -> Match { started(m(1, 0, &["1", "2", "3", "4"]), 0) }

    fn free(mut one: Match, seconds: i64) -> Match {
        one.free = at(seconds);
        one.posted = at(seconds);
        one
    }

    fn second() -> Match { m(2, 0, &["5", "6", "7", "8"]) }

    struct Setup { matches: Vec<Match>, fields: usize, connected_since: Option<i64>, usual_gap: Option<i64>, planned: bool }

    impl Setup {
        fn new(matches: &[Match]) -> Self {
            Self { matches: matches.to_vec(), fields: 1, connected_since: Some(-1_000_000), usual_gap: at(8 * MIN), planned: true }
        }

        fn run<T>(&self, now: i64, f: impl Fn(&Event) -> T) -> T {
            f(&Event {
                matches: &self.matches, fields: self.fields, play: 158 * SECOND, now: now * SECOND,
                connected_since: self.connected_since,
                planned: &|number| self.planned.then_some(i64::from(number) * 8 * MIN * SECOND),
                usual_gap: self.usual_gap, day: &|ms| ms.div_euclid(86_400 * SECOND),
            })
        }

        fn live(&self, now: i64) -> Cycle { self.run(now, live).into_iter().flatten().next().expect("a running cycle") }
    }

    fn part(cycle: &Cycle, part: CyclePart) -> &Part { cycle.parts.iter().find(|x| x.part == part).unwrap() }

    fn late(cycle: &Cycle) -> Vec<CyclePart> {
        cycle.parts.iter().filter(|x| matches!(x.state, PartState::Late | PartState::DoneLate)).map(|x| x.part).collect()
    }

    fn seconds(value: Option<i64>) -> i64 { value.unwrap().div_euclid(SECOND) }

    #[test]
    fn the_plan_of_8_minutes_gives_each_part_its_target() {
        let cycle = Setup::new(&[free(first(), 200), second()]).live(210);
        let targets: Vec<_> = cycle.parts.iter().map(|x| seconds(x.target)).collect();
        assert_eq!(targets, [79, 96, 136, 77, 28], "1:19, 1:36, 2:17 from the free FIELD, 1:17 and 0:29 (cut to the second)");
        assert_eq!((cycle.plan, cycle.due), (at(480), at(480)));
    }

    #[test]
    fn a_slow_review_is_late_before_the_next_match_is_loaded() {
        // With one FIELD, FTC Live loads the next MATCH after the score.
        let setup = Setup::new(&[first()]);
        let cycle = setup.live(100);
        assert_eq!(part(&cycle, Review).state, PartState::Pending, "Q1 is still being played");
        assert_eq!(cycle.missing, None);
        let cycle = setup.live(158 + 79);
        assert_eq!((cycle.label.as_deref(), cycle.mode), (Some("Q2"), Mode::Targets));
        assert_eq!((cycle.missing, late(&cycle)), (Some(Review), vec![]));
        let cycle = setup.live(158 + 81);
        assert_eq!(late(&cycle), [Review]);
        assert_eq!(part(&cycle, Review).attempt.as_deref(), Some("a1"), "the reason belongs to Q1");
        assert_eq!(part(&cycle, Reset).state, PartState::Pending);
    }

    #[test]
    fn each_part_that_runs_over_names_whom_to_hurry() {
        // Reset and entry run at the same time from the free FIELD (3:20).
        let cycle = Setup::new(&[free(first(), 200), second()]).live(200 + 100);
        assert_eq!((cycle.missing, late(&cycle)), (Some(Reset), vec![Reset]));

        let ready_field = Match { reset: at(260), ..second() };
        let cycle = Setup::new(&[free(first(), 200), ready_field.clone()]).live(200 + 140);
        assert_eq!((cycle.missing, late(&cycle)), (Some(Entry), vec![Entry]));

        let teams_in = Match { teams_in: at(300), ..ready_field };
        let cycle = Setup::new(&[free(first(), 200), teams_in.clone()]).live(300 + 80);
        assert_eq!((cycle.missing, late(&cycle)), (Some(Checklist), vec![Checklist]));

        // Q1 started 2 minutes late, so the time of Q2 (6:00) is already over.
        let q1 = Match { scheduled: at(-2 * MIN), ..free(first(), 200) };
        let all_ready = Match { ready: at(360), scheduled: at(6 * MIN), ..teams_in };
        let cycle = Setup::new(&[q1, all_ready]).live(360 + 31);
        assert_eq!((cycle.missing, late(&cycle)), (Some(Start), vec![Start]));
    }

    #[test]
    fn waiting_for_the_scheduled_time_is_not_a_late_start() {
        let q1 = Match { scheduled: at(0), ..free(first(), 200) };
        let next = Match { reset: at(260), teams_in: at(300), ready: at(360), scheduled: at(8 * MIN), ..second() };
        let setup = Setup::new(&[q1, next]);
        let cycle = setup.live(480 + 28);
        assert_eq!((cycle.missing, late(&cycle)), (Some(Start), vec![]));
        assert_eq!(late(&setup.live(480 + 30)), [Start]);
    }

    #[test]
    fn a_simulated_event_with_shorter_matches_keeps_the_same_pace() {
        // MATCHES of 45 s every 2 minutes: nobody is 3 minutes late while Q1 is played.
        let q1 = Match { scheduled: at(0), ..first() };
        let next = Match { scheduled: at(120), ..second() };
        let setup = Setup::new(&[q1, next]);
        let estimate = |play| setup.run(50, |event| live(&Event { play: play * SECOND, ..*event })[0].as_ref().unwrap().estimate);
        assert_eq!(estimate(45).map(|at| at / SECOND), Some(45 + 85));
    }

    #[test]
    fn the_first_check_stands_in_for_the_tap_the_ftaa_forgot() {
        let next = Match { reset: at(260), first_check: at(290), ..second() };
        assert_eq!(part(&Setup::new(&[free(first(), 200), next.clone()]).live(300), Entry).end, at(290));
        let next = Match { teams_in: at(280), ..next };
        assert_eq!(part(&Setup::new(&[free(first(), 200), next]).live(300), Entry).end, at(280));
    }

    #[test]
    fn a_late_reset_is_not_the_fault_of_the_teams() {
        // Nobody can enter while the FIELD is not ready: with the reset open the entry is not late.
        let cycle = Setup::new(&[free(first(), 200), second()]).live(200 + 170);
        assert_eq!(late(&cycle), [Reset]);
        // Marked at 6:00, the teams have 0:40 from there.
        let next = Match { reset: at(360), ..second() };
        assert_eq!(late(&Setup::new(&[free(first(), 200), next.clone()]).live(360 + 40)), [Reset]);
        assert_eq!(late(&Setup::new(&[free(first(), 200), next]).live(360 + 42)), [Reset, Entry]);
    }

    #[test]
    fn the_hr_may_free_the_field_before_the_score() {
        let ended = Match { free: at(170), posted: at(260), ..first() };
        let cycle = Setup::new(&[ended, second()]).live(265);
        assert_eq!(part(&cycle, Review).end, at(170));
        assert_eq!(part(&cycle, Reset).begin, at(170));
        // Neither the HR nor the score: the reset was marked, so the FIELD was free by then.
        let next = Match { reset: at(230), ..second() };
        let cycle = Setup::new(&[first(), next]).live(265);
        assert_eq!((part(&cycle, Review).end, part(&cycle, Reset).end), (at(230), at(230)));
        // A mark made during the MATCH frees nothing.
        let next = Match { reset: at(60), ..second() };
        assert_eq!(part(&Setup::new(&[first(), next]).live(200), Review).end, None);
    }

    #[test]
    fn ready_robots_with_the_reset_unmarked_miss_that_tap() {
        let next = Match { teams_in: at(260), ready: at(300), ..second() };
        let cycle = Setup::new(&[free(first(), 200), next.clone()]).live(310);
        assert_eq!((cycle.missing, cycle.reset_unmarked), (Some(Reset), true));
        assert_eq!(part(&cycle, Start).state, PartState::Pending);
        // Handed off anyway: only the START is missing.
        let next = Match { handoff: at(305), ..next };
        let cycle = Setup::new(&[free(first(), 200), next]).live(310);
        assert_eq!((cycle.missing, cycle.reset_unmarked), (Some(Start), false));
    }

    #[test]
    fn the_alarm_waits_for_an_estimated_start_more_than_3_minutes_late() {
        let next = Match { reset: at(300), teams_in: at(320), ready: at(400), ..second() };
        let setup = Setup::new(&[free(first(), 200), next]);
        // Everything ready at 6:40 and nobody starts: 8:00 of plan + 3:00.
        assert_eq!(setup.live(410).estimate, at(427), "ready plus the usual 0:27");
        assert!(!setup.live(660).alarm);
        let cycle = setup.live(661);
        assert_eq!((cycle.alarm, cycle.missing, cycle.estimate), (true, Some(Start), at(661)));
    }

    #[test]
    fn the_rest_of_a_team_moves_the_start_and_nobody_is_late_meanwhile() {
        // Team 4 played Q1, whose score came at 7:00: T406 lets it play from 12:00.
        let next = Match { teams: vec!["4".into(), "9".into()], ..second() };
        let setup = Setup::new(&[free(first(), 420), next.clone()]);
        let cycle = setup.live(700);
        assert_eq!((cycle.rest_until, cycle.due), (at(720), at(720)));
        assert_eq!(late(&cycle), [Review], "the review was late on its own");
        assert_eq!(late(&setup.live(725)), [Review, Reset]);
        assert!(cycle.estimate >= at(720));
        // The rest is over before the plan: it changes nothing.
        let cycle = Setup::new(&[free(first(), 170), next]).live(300);
        assert_eq!((cycle.rest_until, cycle.due), (at(470), at(480)));
    }

    #[test]
    fn with_two_fields_a_part_is_late_only_if_it_threatens_the_planned_start() {
        // Q2 is played in FIELD 2 while FIELD 1 gets Q3 ready. The scores come in order.
        let field = |number, field| Match { scheduled: at(i64::from(number) * 6 * MIN), ..m(number, field, &[]) };
        let q1 = free(started(field(1, 0), -360), -130);
        let q2 = started(field(2, 1), 0);
        let mut setup = Setup::new(&[q1.clone(), q2.clone(), field(3, 0)]);
        setup.fields = 2;
        // The reset of FIELD 1 took more than usual, but the planned START is at 6:00.
        let cycles = setup.run(60, live);
        let cycle = cycles[0].as_ref().unwrap();
        assert_eq!((cycle.label.as_deref(), cycle.mode, late(cycle)), (Some("Q3"), Mode::Targets, vec![]));
        setup.matches[1] = free(q2.clone(), 230);
        assert_eq!(late(setup.run(330, live)[0].as_ref().unwrap()), []);
        assert_eq!(late(setup.run(335, live)[0].as_ref().unwrap()), [Reset], "0:27 before the START it does");
        // The score of Q2 also holds Q3: the same HR reviews both.
        let ready = Match { reset: at(20), teams_in: at(30), ready: at(90), ..field(3, 0) };
        setup.matches = vec![q1.clone(), q2.clone(), ready.clone()];
        let cycle = setup.run(200, live)[0].clone().unwrap();
        assert_eq!((cycle.missing, part(&cycle, Review).attempt.as_deref()), (Some(Review), Some("a2")));
        // The first MATCH of FIELD 2 has nothing before it there, and still gets its expected START.
        setup.matches = vec![started(field(1, 0), 0), field(2, 1)];
        let cycle = setup.run(200, live)[1].clone().unwrap();
        assert_eq!((cycle.label.as_deref(), cycle.estimate.is_some()), (Some("Q2"), true));
        // Before Q2 starts there is no moment to compare Q3 with.
        setup.matches = vec![q1, field(2, 1), field(3, 0)];
        let cycles = setup.run(-10, live);
        assert_eq!(cycles[0].as_ref().unwrap().mode, Mode::Waiting);
        assert_eq!((cycles[1].as_ref().unwrap().label.as_deref(), cycles[1].as_ref().unwrap().mode), (Some("Q2"), Mode::Targets));
    }

    #[test]
    fn a_score_after_the_next_start_closes_its_own_review() {
        let field = |number, field| Match { scheduled: at(i64::from(number) * 6 * MIN), ..m(number, field, &[]) };
        let q1 = free(started(field(1, 0), -360), -130);
        let q2 = free(started(field(2, 1), 0), 380);
        let q3 = started(Match { reset: at(20), first_check: at(30), ready: at(90), handoff: at(300), ..field(3, 0) }, 350);
        let mut setup = Setup::new(&[q1, q2, q3]);
        setup.fields = 2;
        let rows = setup.run(400, history);
        assert_eq!(rows.len(), 2);
        assert_eq!(part(&rows[1], Review).end, at(380));
        assert_eq!(rows[1].started, at(350));
        assert_eq!(late(&rows[1]), [Review]);
    }

    #[test]
    fn no_targets_without_plan_in_practice_in_playoffs_or_out_of_order() {
        let ended = || free(first(), 200);
        let quiet = |setup: Setup| {
            let cycle = setup.live(1000);
            assert_eq!((late(&cycle), cycle.alarm, cycle.due), (vec![], false, None), "{:?}", cycle.mode);
            assert!(part(&cycle, Review).end.is_some(), "the times are still there");
            cycle.mode
        };
        let mut no_plan = Setup::new(&[ended(), Match { scheduled: None, ..second() }]);
        no_plan.planned = false;
        assert_eq!(quiet(no_plan), Mode::Times);
        let other = |label: &str| Match { label: label.into(), number: None, ..second() };
        assert_eq!(quiet(Setup::new(&[ended(), other("M1")])), Mode::Times);
        assert_eq!(quiet(Setup::new(&[Match { label: "P1".into(), number: None, ..ended() }, other("P2")])), Mode::Times);
        assert_eq!(quiet(Setup::new(&[ended(), m(7, 0, &[])])), Mode::Times);
    }

    #[test]
    fn lunch_is_not_a_delay() {
        let late_schedule = |minutes: i64| Setup::new(&[free(first(), 200), Match { scheduled: at((8 + minutes) * MIN), ..second() }]);
        for (minutes, mode) in [(8, Mode::Targets), (12, Mode::Targets), (14, Mode::Break), (60, Mode::Break)] {
            let cycle = late_schedule(minutes).live(3000);
            assert_eq!((cycle.mode, cycle.alarm), (mode, mode == Mode::Targets), "a gap of {minutes} min");
        }
        // Without the rest of the schedule, a gap of 20 min is already a break.
        let mut setup = late_schedule(20);
        setup.usual_gap = None;
        assert_eq!(setup.live(3000).mode, Mode::Break);
    }

    #[test]
    fn without_ftc_live_nothing_is_late() {
        let mut setup = Setup::new(&[free(first(), 200), second()]);
        setup.connected_since = None;
        let cycle = setup.live(1000);
        assert_eq!((cycle.mode, late(&cycle), cycle.alarm), (Mode::NoData, vec![], false));
        assert_eq!(part(&cycle, Reset).state, PartState::NoData);
        assert_eq!(part(&cycle, Review).state, PartState::Done);
    }

    #[test]
    fn a_start_without_the_checks_done_is_missing_data() {
        // The teams entered and nobody finished the checklist in the app: the wait has no beginning.
        let next = Match { reset: at(290), teams_in: at(300), ..second() };
        let rows = Setup::new(&[free(first(), 200), started(next.clone(), 500)]).run(600, history);
        assert_eq!((part(&rows[0], Checklist).state, part(&rows[0], Start).state), (PartState::NoData, PartState::Done));
        assert_eq!((part(&rows[0], Start).begin, late(&rows[0])), (None, vec![]));
        let q1 = Match { scheduled: at(-80), ..free(first(), 200) };
        let rows = Setup::new(&[q1, started(Match { handoff: at(400), scheduled: at(400), ..next }, 500)]).run(600, history);
        assert_eq!(late(&rows[0]), [Start], "from the handoff");
    }

    #[test]
    fn a_review_that_nobody_closed_is_not_measured() {
        // Without the HR tap and the score, the reset only says that the FIELD was free by 9:00.
        let next = Match { reset: at(540), teams_in: at(560), ready: at(600), ..second() };
        let live = Setup::new(&[first(), next.clone()]).live(610);
        assert_eq!((part(&live, Review).state, part(&live, Reset).begin, late(&live)), (PartState::Done, None, vec![]));
        let rows = Setup::new(&[first(), started(next, 620)]).run(700, history);
        assert_eq!((part(&rows[0], Review).state, late(&rows[0])), (PartState::NoData, vec![]));
    }

    #[test]
    fn a_score_lost_during_a_cut_is_missing_data_not_a_delay() {
        // The connection came back at 4:00, after the MATCH ended: the score may have been lost.
        let mut setup = Setup::new(&[first()]);
        setup.connected_since = at(240);
        let cycle = setup.live(1000);
        assert_eq!((part(&cycle, Review).state, cycle.alarm, late(&cycle)), (PartState::NoData, false, vec![]));
        // Same for a START lost with everything ready.
        let ready = Match { reset: at(290), teams_in: at(320), ready: at(390), ..second() };
        let mut setup = Setup::new(&[free(first(), 200), ready.clone()]);
        setup.connected_since = at(450);
        let cycle = setup.live(1000);
        assert_eq!((part(&cycle, Start).state, cycle.alarm, late(&cycle)), (PartState::NoData, false, vec![]));
        // A closed cycle without its score has no Review.
        let rows = Setup::new(&[first(), started(Match { reset: None, ..second() }, 500)]).run(600, history);
        assert_eq!(part(&rows[0], Review).state, PartState::NoData);
    }

    #[test]
    fn an_aborted_match_waits_and_its_second_start_counts_from_the_first() {
        let aborted = Match { last_start: None, ..first() };
        let cycle = Setup::new(std::slice::from_ref(&aborted)).live(400);
        assert_eq!((cycle.mode, cycle.alarm, late(&cycle)), (Mode::Aborted, false, vec![]));
        // Started again at 10:00: Q2 is already late and the FTA should know at once.
        let again = Match { last_start: at(600), ..aborted };
        let cycle = Setup::new(&[again.clone(), second()]).live(601);
        assert_eq!((cycle.began, cycle.restarted, cycle.alarm), (0, true, true));
        assert_eq!(part(&cycle, Review).state, PartState::Pending);
        assert_eq!(part(&Setup::new(&[again, second()]).live(780), Review).begin, at(758));
    }

    #[test]
    fn late_parts_count_the_times_of_the_day_and_the_ones_in_a_row() {
        // Every review takes 2:00 except the one of Q3. FIELD free → START in 3:00.
        let day = |matches: u32, offset: i64| -> Vec<Match> {
            (1..=matches).map(|n| {
                let start = offset + i64::from(n - 1) * 480;
                let end = start + 158 + if n == 3 { 30 } else { 120 };
                let one = Match { reset: at(start - 100), teams_in: at(start - 90), ready: at(start - 30), ..m(n, 0, &[]) };
                Match { scheduled: at(offset + i64::from(n) * 480), ..free(started(one, start), end) }
            }).collect()
        };
        let mut matches = day(6, 86_400);
        matches.push(Match { scheduled: at(86_400 + 7 * 480), ..m(7, 0, &[]) });
        let setup = Setup::new(&matches);
        let rows = setup.run(86_400 + 2800, history);
        let counts: Vec<_> = rows.iter().map(|row| part(row, Review)).map(|x| (x.times_today, x.in_a_row)).collect();
        assert_eq!(counts, [(1, 1), (2, 2), (0, 0), (3, 1), (4, 2)]);
        let cycle = setup.run(86_400 + 2800, live)[0].clone().unwrap();
        assert_eq!((part(&cycle, Review).times_today, part(&cycle, Review).in_a_row), (5, 3), "the running cycle counts itself");
        // Yesterday's do not count.
        let mut matches = day(3, 0);
        matches.extend(day(2, 86_400));
        let rows = Setup::new(&matches).run(90_000, history);
        assert_eq!(part(rows.last().unwrap(), Review).times_today, 1);
    }

    /// Replays recorded events second by second and prints what the app would have said.
    /// `FIELDOPS_REPLAY=cycles.json cargo test replay_recorded -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the recorded events (tools/lab/replay_cycle.py)"]
    fn replay_recorded_events() {
        #[derive(serde::Deserialize)]
        struct Recorded { fields: usize, gap: i64, matches: Vec<Moments> }
        #[derive(serde::Deserialize)]
        struct Moments {
            number: u32, field: usize, teams: Vec<String>, scheduled: i64, first_start: i64, last_start: i64,
            free: Option<i64>, posted: Option<i64>, reset: Option<i64>, first_check: Option<i64>, ready: Option<i64>,
            handoff: Option<i64>,
        }
        let path = std::env::var("FIELDOPS_REPLAY").expect("FIELDOPS_REPLAY");
        let recorded: Vec<Recorded> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut answer = vec![];
        for event in &recorded {
            let all: Vec<Match> = event.matches.iter().map(|x| Match {
                field: x.field, attempt: x.number.to_string(), label: format!("Q{}", x.number), number: Some(x.number),
                teams: x.teams.clone(), scheduled: Some(x.scheduled), first_start: Some(x.first_start),
                last_start: Some(x.last_start), free: x.free, posted: x.posted, reset: x.reset,
                first_check: x.first_check, ready: x.ready, handoff: x.handoff, ..Match::default()
            }).collect();
            let view = |matches: &[Match], now: i64, f: fn(&Event) -> Vec<Option<Cycle>>| f(&Event {
                matches, fields: event.fields, play: 158 * SECOND, now, connected_since: Some(i64::MIN),
                planned: &|number| all.iter().find(|x| x.number == Some(number)).and_then(|x| x.scheduled),
                usual_gap: Some(event.gap), day: &|ms| ms.div_euclid(86_400 * SECOND),
            });
            for row in view(&all, i64::MAX / 2, |event| history(event).into_iter().map(Some).collect()).into_iter().flatten() {
                let (from, to) = (row.began, row.started.unwrap());
                if to - from >= BREAK { continue; }
                // Second by second, only with what had already happened.
                let mut alarm = None;
                let mut now = from;
                while now < to && alarm.is_none() {
                    let seen = |moment: Option<i64>| moment.filter(|moment| *moment <= now);
                    let known: Vec<Match> = all.iter().filter(|x| x.first_start <= Some(to)).map(|x| {
                        let begun = seen(x.first_start).is_some();
                        Match {
                            first_start: seen(x.first_start),
                            last_start: if seen(x.last_start).is_some() { x.last_start } else { seen(x.first_start) },
                            free: seen(x.free).filter(|_| begun), posted: seen(x.posted), reset: seen(x.reset),
                            first_check: seen(x.first_check), ready: seen(x.ready), handoff: seen(x.handoff), ..x.clone()
                        }
                    }).collect();
                    let cycle = view(&known, now, live).into_iter().flatten().find(|x| x.label == row.label);
                    if let Some(cycle) = cycle.filter(|cycle| cycle.alarm) {
                        alarm = Some((now, cycle.missing, cycle.restarted));
                    }
                    now += SECOND;
                }
                answer.push(serde_json::json!({"fields": event.fields, "row": row, "alarm": alarm}));
            }
        }
        println!("REPLAY {}", serde_json::to_string(&answer).unwrap());
    }
}
