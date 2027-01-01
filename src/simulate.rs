use serde::Serialize;
use serde_json::{Value, json};

use crate::domain::{CONFLICT, Failure, Role, ScheduledMatch, qualification_number, utc_millis};

pub const FIELD: &str = "FIELD 1";
pub const PEOPLE: [(Role, &str); 5] = [
    (Role::Fta, "FTA"), (Role::Ftaa, "Alex"), (Role::Hr, "Sam"),
    (Role::FieldSupervisor, "Robin"), (Role::Viewer, "Monitor FIELD 1"),
];

const MATCHES: u32 = 60;
const CYCLE_MS: i64 = 120_000;
const FIRST_START_MS: i64 = 45_000;
pub const HOLD_MS: i64 = 60_000;

pub fn setup(timezone: &str) -> Value {
    json!({"name":"FieldOps demo","season":"2026-2027 BIOBUZZ","timezone":timezone})
}

pub fn timing() -> Value {
    json!({"match_timing":{"auto_s":10,"transition_s":3,"teleop_s":32}})
}

pub enum Notice {
    Schedule(Vec<ScheduledMatch>),
    Load { label: String, teams: [Option<String>; 4] },
    State { label: String, state: &'static str, at_ms: i64 },
}

pub trait Stage {
    fn view(&mut self) -> Result<Value, Failure>;
    fn act(&mut self, role: Role, kind: &str, data: Value) -> Result<(), Failure>;
    fn notice(&mut self, notice: Notice) -> Result<(), Failure>;
}

#[derive(Clone, Serialize)]
pub struct Waiting {
    pub step: &'static str,
    pub role: Option<Role>,
    pub label: String,
    pub held: bool,
}

#[derive(PartialEq)]
enum Move {
    Act(Role, &'static str, Value),
    Load(u32),
    State(&'static str),
    Wait,
}

struct Next {
    step: &'static str,
    delay: i64,
    due: Option<i64>,
    earliest: i64,
    play: Move,
}

impl Next {
    fn new(step: &'static str, delay_s: i64, play: Move) -> Self {
        Self { step, delay: delay_s * 1000, due: None, earliest: i64::MIN, play }
    }

    fn not_before(mut self, at: i64) -> Self {
        self.earliest = at;
        self
    }

    fn due(mut self, at: i64) -> Self {
        self.due = Some(at);
        self
    }
}

pub struct Simulator {
    opened: i64,
    initialized: bool,
    holds: Vec<(Role, i64)>,
    pending: Option<(String, Move, i64)>,
    advanced_at: Option<i64>,
    retry_at: i64,
    waiting: Waiting,
}

impl Simulator {
    pub fn new(now_ms: i64) -> Self {
        Self {
            opened: now_ms, initialized: false, holds: vec![], pending: None,
            advanced_at: Some(now_ms), retry_at: now_ms,
            waiting: Waiting { step: "opening", role: None, label: "Q1".into(), held: false },
        }
    }

    fn plan(&self, number: u32) -> i64 {
        self.opened + FIRST_START_MS + i64::from(number - 1) * CYCLE_MS
    }

    pub fn open(&mut self, stage: &mut dyn Stage, now_ms: i64) -> Result<(), Failure> {
        if self.initialized { return Ok(()); }
        self.opened = now_ms;
        self.advanced_at = Some(now_ms);
        stage.notice(Notice::Schedule((1..=MATCHES).map(|number| ScheduledMatch {
            label: format!("Q{number}"), scheduled_ms: Some(self.plan(number)),
            estimated_ms: None, teams: teams(number).into_iter().flatten().collect(), source: "FTC_LIVE".into(),
        }).collect()))?;
        stage.notice(load(1))?;
        let view = stage.view()?;
        let field = &view["fields"][0];
        let current = &field["current"];
        let base = json!({"field":field["id"],"attempt":current["id"]});
        let act = |stage: &mut dyn Stage, role, kind, extra: Value| {
            stage.act(role, kind, with(&base, extra))
        };
        act(stage, Role::Fta, "ownership", json!({"action":"CONFIRM_FTA"}))?;
        // The FTAA opens directly on the stations once the session checklist is done.
        for item in field["session_check"]["items"].as_array().ok_or(CONFLICT)? {
            act(stage, Role::FieldSupervisor, "session_check", json!({"item":item["id"],"state":"OK"}))?;
        }
        act(stage, Role::FieldSupervisor, "field_reset", json!({"state":"OK"}))?;
        act(stage, Role::Ftaa, "teams_in", json!({"on":true}))?;
        for (station, entry) in current["stations"].as_array().ok_or(CONFLICT)?.iter().enumerate() {
            let items = entry["items"].as_array().ok_or(CONFLICT)?;
            let count = items.len().saturating_sub(usize::from(station == 3));
            for item in &items[..count] {
                act(stage, Role::Ftaa, "check_item", json!({"station":station,"item":item["id"],"state":"OK"}))?;
            }
        }
        self.initialized = true;
        self.waiting = Waiting { step: "opening_check", role: Some(Role::Ftaa), label: "Q1".into(), held: false };
        Ok(())
    }

    pub fn touched(&mut self, role: Role, now_ms: i64) {
        self.holds.retain(|(r, at)| *r != role && now_ms - at < HOLD_MS);
        self.holds.push((role, now_ms));
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn waiting(&self) -> Waiting { self.waiting.clone() }

    pub fn tick(&mut self, stage: &mut dyn Stage, now_ms: i64) {
        if !self.initialized || now_ms < self.retry_at { return; }
        let Ok(view) = stage.view() else { self.retry_at = now_ms + 2000; return };
        let field = &view["fields"][0];
        let current = &field["current"];
        let label = current["label"].as_str().unwrap_or("");
        let number = field["ftclive_loaded"]["label"].as_str().and_then(qualification_number)
            .or_else(|| qualification_number(label)).unwrap_or(1);
        let plan = self.plan(number);
        let Some(next) = next(field, number, plan, now_ms) else {
            self.pending = None;
            self.waiting = Waiting { step: "complete", role: None, label: label.into(), held: false };
            return;
        };
        let role = match next.play { Move::Act(role, ..) => Some(role), Move::Wait => Some(Role::Fta), _ => None };
        let held = role.is_some_and(|role| self.holds.iter().any(|(r, at)| *r == role && now_ms - at < HOLD_MS));
        self.waiting = Waiting { step: next.step, role, label: label.into(), held };
        let attempt = current["id"].as_str().unwrap_or("");
        let previous = self.advanced_at.take().unwrap_or(now_ms);
        let since = match &self.pending {
            Some((id, play, since)) if id == attempt && *play == next.play => *since,
            _ => {
                self.pending = Some((attempt.into(), next.play, previous));
                previous
            }
        };
        if held || now_ms < next.due.unwrap_or(since + next.delay).max(next.earliest) { return; }
        let Some((_, play, _)) = &self.pending else { return };
        let result = match play {
            Move::Act(role, kind, data) => stage.act(*role, kind, data.clone()),
            Move::Load(number) => stage.notice(load(*number)),
            Move::Wait => return,
            Move::State(state) => stage.notice(Notice::State { label: label.into(), state, at_ms: now_ms }),
        };
        if result.is_ok() {
            self.pending = None;
            self.advanced_at = Some(now_ms);
        } else {
            self.retry_at = now_ms + 2000;
        }
    }
}

fn teams(number: u32) -> [Option<String>; 4] {
    std::array::from_fn(|i| Some((70101 + ((number - 1) % 6) * 4 + i as u32).to_string()))
}

fn load(number: u32) -> Notice { Notice::Load { label: format!("Q{number}"), teams: teams(number) } }

fn with(base: &Value, extra: Value) -> Value {
    let mut data = base.clone();
    if let (Some(data), Value::Object(extra)) = (data.as_object_mut(), extra) { data.extend(extra); }
    data
}

fn next(field: &Value, number: u32, plan: i64, now: i64) -> Option<Next> {
    let current = &field["current"];
    let base = json!({"field":field["id"],"attempt":current["id"]});
    let act = |step, delay, role, kind, extra| Next::new(step, delay, Move::Act(role, kind, with(&base, extra)));
    let ownership = |step, delay, role, action| act(step, delay, role, "ownership", json!({"action":action}));
    let state = |step, state, due| Next::new(step, 0, Move::State(state)).due(due);
    let hr = field["owner"] == "HEAD_REFEREE";
    let release = || ownership("release", 6, Role::Hr, "ROBOTS_RELEASED");
    let start = current["match_started_at"].as_str().and_then(utc_millis);
    match current["match_state"].as_str() {
        Some("POSTED") => {
            if number < MATCHES { return Some(Next::new("load", 4, Move::Load(number + 1))); }
            return hr.then(release);
        }
        Some("COMMITTED") => {
            if let Some(start) = start {
                return Some(state("post", "POSTED", start + 57_000));
            }
        }
        Some("STARTED") => {
            if let Some(start) = start {
                // Scoring progresses even when a human keeps the HR role or the FIELD was taken back.
                if now >= start + 54_000 || !hr {
                    return Some(state("commit", "COMMITTED", start + 54_000));
                }
                return Some(release().due(start + 51_000));
            }
        }
        _ => {}
    }
    if field["return_requested"] == true {
        return Some(ownership("return", 4, Role::Hr, "RETURN_ACCEPTED"));
    }
    if field["hr_previous_match"] == true { return Some(release()); }
    if hr { return Some(Next::new("start", 4, Move::State("STARTED")).not_before(plan)); }
    if field["owner"] == "UNKNOWN" {
        return Some(ownership("field", 0, Role::Fta, "CONFIRM_FTA"));
    }
    if current["field_reset"]["complete"] != true {
        return Some(act("reset", 12, Role::FieldSupervisor, "field_reset", json!({"state":"OK"})));
    }
    if current["teams_in_at"].is_null() {
        return Some(act("entry", 5, Role::Ftaa, "teams_in", json!({"on":true})));
    }
    let issue = field["issues"].as_array()?.iter().find(|issue| issue["attempt"] == current["id"]
        && issue["category"] == "CSA" && issue["station"] == 3
        && issue["observations"][0]["text"] == "USB-C");
    let resolve = issue.filter(|issue| issue["closed"] == false).and_then(|issue| {
        let at = utc_millis(issue["observations"][0]["at"].as_str()?)?;
        Some(act("resolve", 35, Role::Ftaa, "resolve", json!({"issue":issue["id"]})).due(at + 35_000))
    });
    if resolve.as_ref().and_then(|next| next.due).is_some_and(|due| now >= due) { return resolve; }
    let issue_match = number.is_multiple_of(3);
    // Start BLUE 2 first on incident MATCHES so the other three stations can work during triage.
    let order = if issue_match { [3, 0, 1, 2] } else { [0, 1, 2, 3] };
    for station in order {
        let entry = &current["stations"][station];
        if entry["status"] != "PENDING" { continue; }
        let mut items = entry["items"].as_array()?.iter().filter(|item| item["state"] == "PENDING");
        if let Some(item) = items.next() {
            if issue_match && station == 3 && issue.is_none() && items.next().is_none() {
                return Some(act("issue", 1, Role::Ftaa, "station_issue", json!({"station":station,"category":"CSA","text":"USB-C"})));
            }
            let (step, delay) = if number == 1 && station == 3 { ("opening_check", 15) } else { ("check", 1) };
            return Some(act(step, delay, Role::Ftaa, "check_item", json!({"station":station,"item":item["id"],"state":"OK"})));
        }
    }
    if resolve.is_some() { return resolve; }
    if field["banner"] == "LISTO_PARA_HANDOFF" {
        return Some(ownership("handoff", if number == 1 { 12 } else { 4 }, Role::Ftaa, "HANDOFF"));
    }
    Some(Next::new("review", 0, Move::Wait))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Action, Actor, Event, FTC_LIVE_ACTOR, ViewContext, planned_start, utc_string};

    const NOW: i64 = 1_800_000_000_000;

    struct Scene {
        event: Event,
        now: i64,
        schedule: Vec<ScheduledMatch>,
    }

    impl Scene {
        fn context(&self) -> ViewContext {
            ViewContext {
                mode: "DEMO".into(), external: json!({}), external_revision: 0,
                uninspected: vec![], now: utc_string(self.now).unwrap(), schedule: self.schedule.clone(),
                ftclive_since: Some(NOW),
            }
        }

        fn apply(&mut self, actor: Actor, kind: &str, data: Value, delegate: Option<Actor>) -> Result<(), Failure> {
            let revision = self.event.revision;
            let action = Action { kind: kind.into(), event: Some(self.event.id.clone()), revision: Some(revision),
                request_id: revision.to_string(), data };
            self.event.apply(&action, &actor, &utc_string(self.now).unwrap(), format!("id{revision}"), delegate)?;
            Ok(())
        }

        fn new() -> (Self, Simulator) {
            let mut scene = Self { event: Event::create("demo".into(), &setup("UTC")).unwrap(), now: NOW, schedule: vec![] };
            scene.act(Role::Fta, "field", json!({"name":FIELD})).unwrap();
            scene.act(Role::Fta, "event_settings", timing()).unwrap();
            let field = scene.view().unwrap()["fields"][0]["id"].clone();
            scene.apply(actor(Role::Fta), "delegate", json!({"field":field}), Some(actor(Role::Ftaa))).unwrap();
            let mut sim = Simulator::new(NOW);
            sim.open(&mut scene, NOW).unwrap();
            (scene, sim)
        }

        fn step(&mut self, sim: &mut Simulator) -> Value {
            self.now += 1000;
            let now = self.now;
            sim.tick(self, now);
            self.view().unwrap()["fields"][0].clone()
        }
    }

    fn actor(role: Role) -> Actor {
        Actor { id: format!("{}", json!(role)), name: "Test".into(), role, event: Some("demo".into()) }
    }

    impl Stage for Scene {
        fn view(&mut self) -> Result<Value, Failure> { Ok(self.event.view(Role::Fta, &self.context())) }
        fn act(&mut self, role: Role, kind: &str, data: Value) -> Result<(), Failure> {
            self.apply(actor(role), kind, data, None)
        }
        fn notice(&mut self, notice: Notice) -> Result<(), Failure> {
            let (kind, mut data) = match notice {
                Notice::Schedule(schedule) => { self.schedule = schedule; return Ok(()); }
                Notice::Load { label, teams } => ("attempt", json!({"label":label,"teams":teams,"source":"FTC_LIVE"})),
                Notice::State { label, state, at_ms } => ("match_state", json!({"label":label,"state":state,"at_ms":at_ms})),
            };
            data["field"] = self.view()?["fields"][0]["id"].clone();
            data["scheduled_ms"] = json!(planned_start(&self.schedule, data["label"].as_str().unwrap()).map(|(ms, _)| ms));
            self.apply(Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) }, kind, data, None)
        }
    }

    #[test]
    fn ten_matches_follow_the_plan_without_a_rest_hold() {
        let (mut scene, mut sim) = Scene::new();
        let mut posted = 0;
        let mut last = String::new();
        for _ in 0..1250 {
            let field = scene.step(&mut sim);
            let current = &field["current"];
            assert!(current["stations"].as_array().unwrap().iter().all(|s|
                s["team"].as_str().and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (70101..=70124).contains(&n))));
            let pace = scene.event.cycle(&scene.context());
            let cycle = &pace["fields"][0]["cycle"];
            if let Some(rest) = cycle["rest_until"].as_i64() {
                assert!(rest <= cycle["began"].as_i64().unwrap() + cycle["plan"].as_i64().unwrap());
            }
            if current["match_state"] == "POSTED" && current["label"] != last {
                posted += 1;
                last = current["label"].as_str().unwrap().to_owned();
                assert_eq!(last, format!("Q{posted}"));
                let plan = utc_millis(field["schedule"]["scheduled_at"].as_str().unwrap()).unwrap();
                let start = utc_millis(current["match_started_at"].as_str().unwrap()).unwrap();
                assert!((0..=10_000).contains(&(start - plan)), "{last}: {} ms late", start - plan);
                if posted % 3 == 0 {
                    let issue = field["issues"].as_array().unwrap().last().unwrap();
                    assert_eq!(issue["category"], "CSA");
                    assert_eq!(issue["closed"], true);
                    let at = |n: usize| utc_millis(issue["observations"][n]["at"].as_str().unwrap()).unwrap();
                    assert_eq!(at(1) - at(0), 35_000);
                }
                if posted == 10 { break; }
            }
        }
        assert_eq!(posted, 10);
    }

    #[test]
    fn held_role_resumes_and_take_back_only_delays_start() {
        let (mut scene, mut sim) = Scene::new();
        let original = scene.view().unwrap()["fields"][0].clone();
        sim.touched(Role::Ftaa, NOW);
        for _ in 0..59 {
            let field = scene.step(&mut sim);
            assert_eq!(field["current"]["stations"], original["current"]["stations"]);
        }
        assert!(sim.waiting().held);
        assert_eq!(scene.step(&mut sim)["current"]["stations"][3]["status"], "READY");
        let handed_off = (0..15).map(|_| scene.step(&mut sim)).find(|field| field["owner"] == "HEAD_REFEREE").unwrap();
        scene.act(Role::Fta, "ownership", json!({"field":handed_off["id"],"action":"TAKE_BACK"})).unwrap();
        sim.touched(Role::Fta, scene.now);
        assert!((0..25).map(|_| scene.step(&mut sim)).any(|field| field["current"]["match_state"] == "STARTED"));
    }
}
