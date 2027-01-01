#[path = "../../src/cycle.rs"]
mod cycle;
#[allow(dead_code)]
#[path = "../../src/domain.rs"]
mod domain;
#[path = "../../src/simulate.rs"]
mod simulate;

use std::{cell::RefCell, collections::HashMap};

use domain::{Action, Actor, BAD, CONFLICT, DENIED, Event, FTC_LIVE_ACTOR, Failure, HANDOFF_CONFIRMATION,
    INTERNAL, MISSING, Role, ScheduledMatch, ViewContext, planned_start, utc_string};
use serde::Deserialize;
use serde_json::{Value, json};
use simulate::{Notice, Simulator, Stage};

const EVENT: &str = "fieldops-demo";
const FIELD: &str = "field-1";
const WEB_ONLY: Failure = (403, "No disponible en la demo web");

fn valid_event_url(_: &str) -> bool { false }

struct Memory {
    event: Event,
    people: Vec<Actor>,
    audit: HashMap<(String, String), (Value, Value)>,
    schedule: Vec<ScheduledMatch>,
    now: i64,
    since: i64,
    id: u64,
}

impl Memory {
    fn new(now: i64, timezone: &str) -> Result<Self, Failure> {
        let events = simulate::setup(timezone);
        let event = Event::create(EVENT.into(), &events).or_else(|_| Event::create(EVENT.into(), &simulate::setup("UTC")))?;
        let people: Vec<_> = simulate::PEOPLE.iter().enumerate().map(|(i, &(role, name))| Actor {
            id: if i == 0 { "operator".into() } else { format!("person-{i}") },
            name: name.into(), role, event: (i != 0).then(|| EVENT.into()),
        }).collect();
        let mut stage = Self { event, people, audit: HashMap::new(), schedule: vec![], now, since: now, id: 0 };
        let fta = stage.people[0].clone();
        let field = stage.action("field", json!({"name":simulate::FIELD}));
        stage.apply(&fta, field, FIELD.into())?;
        stage.act(Role::Fta, "event_settings", simulate::timing())?;
        stage.act(Role::Fta, "delegate", json!({"field":FIELD,"actor":stage.people[1].id}))?;
        Ok(stage)
    }

    fn keys(&self) -> Value {
        Value::Object(self.people.iter().map(|a| (
            serde_json::to_value(a.role).ok().and_then(|role| role.as_str().map(str::to_owned)).unwrap_or_default(),
            json!(a.id),
        )).collect())
    }

    fn context(&self) -> ViewContext {
        ViewContext {
            mode: "DEMO".into(), external_revision: 1, uninspected: vec![], schedule: self.schedule.clone(),
            now: utc_string(self.now).unwrap_or_default(), ftclive_since: Some(self.since),
            external: json!({
                "ftclive":{"state":"OK","as_of":utc_string(self.since),"detail":null},
                "nexus":{"state":"OFF","as_of":null,"detail":null,"now_queuing":null,"on_deck":[]},
            }),
        }
    }

    fn action(&self, kind: &str, data: Value) -> Action {
        Action { kind: kind.into(), event: Some(EVENT.into()), revision: Some(self.event.revision),
            request_id: self.id.to_string(), data }
    }

    fn next_id(&mut self) -> String {
        self.id += 1;
        format!("demo-{}", self.id)
    }

    fn apply(&mut self, actor: &Actor, action: Action, id: String) -> Result<Value, Failure> {
        let delegate = if action.kind == "delegate" && !action.data["actor"].is_null() {
            let who = domain::text(&action.data, "actor", 80)?;
            let person = self.people.iter().find(|a| a.id == who).ok_or(MISSING)?;
            if person.role != Role::Ftaa || person.event.as_deref() != Some(EVENT) { return Err(BAD); }
            Some(person.clone())
        } else { None };
        // Store applies to a loaded copy and only writes it back on success.
        let mut event: Event = serde_json::from_value(serde_json::to_value(&self.event).map_err(|_| INTERNAL)?)
            .map_err(|_| INTERNAL)?;
        let at = utc_string(self.now).ok_or(INTERNAL)?;
        let mut response = event.apply(&action, actor, &at, id, delegate)?;
        response["revision"] = json!(event.revision);
        self.event = event;
        Ok(response)
    }

    fn human_action(&mut self, actor: &Actor, action: Action) -> Result<Value, Failure> {
        if action.request_id.is_empty() || action.request_id.len() > 80 || !action.data.is_object() { return Err(BAD); }
        if matches!(action.kind.as_str(), "user" | "revoke" | "profile" | "create" | "photo_add") { return Err(WEB_ONLY); }
        if !actor.allows(&action) || actor.event.as_ref().is_some_and(|id| action.event.as_ref() != Some(id)) {
            return Err(DENIED);
        }
        let key = (actor.id.clone(), action.request_id.clone());
        let fingerprint = serde_json::to_value(&action).map_err(|_| INTERNAL)?;
        if let Some((saved, response)) = self.audit.get(&key) {
            return if *saved == fingerprint { Ok(response.clone()) } else { Err(CONFLICT) };
        }
        self.check_event(actor, action.event.as_deref().ok_or(BAD)?)?;
        let id = self.next_id();
        let response = self.apply(actor, action, id)?;
        self.audit.insert(key, (fingerprint, response.clone()));
        Ok(response)
    }

    fn check_event(&self, actor: &Actor, event: &str) -> Result<(), Failure> {
        if actor.event.as_deref().is_some_and(|scope| scope != event) { return Err(DENIED); }
        if event != EVENT { return Err(MISSING); }
        Ok(())
    }
}

impl Stage for Memory {
    fn view(&mut self) -> Result<Value, Failure> { Ok(self.event.view(Role::Fta, &self.context())) }

    fn act(&mut self, role: Role, kind: &str, data: Value) -> Result<(), Failure> {
        let actor = self.people.iter().find(|a| a.role == role).ok_or(INTERNAL)?.clone();
        let id = self.next_id();
        self.apply(&actor, self.action(kind, data), id)?;
        Ok(())
    }

    fn notice(&mut self, notice: Notice) -> Result<(), Failure> {
        let (kind, mut data) = match notice {
            Notice::Schedule(schedule) => { self.schedule = schedule; return Ok(()); }
            Notice::Load { label, teams } => ("attempt", json!({"label":label,"teams":teams,"source":"FTC_LIVE"})),
            Notice::State { label, state, at_ms } => ("match_state", json!({"label":label,"state":state,"at_ms":at_ms})),
        };
        data["field"] = json!(FIELD);
        data["scheduled_ms"] = json!(data["label"].as_str().and_then(|label|
            planned_start(&self.schedule, label).map(|(ms, _)| ms)));
        let actor = Actor { id: FTC_LIVE_ACTOR.into(), name: "FTC Live".into(), role: Role::Fta, event: Some(EVENT.into()) };
        let id = self.next_id();
        self.apply(&actor, self.action(kind, data), id)?;
        Ok(())
    }
}

struct Demo {
    stage: Memory,
    simulator: Simulator,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Open { timezone: String },
    Tick,
    Api { route: String, key: String, since: Option<String>, body: Option<Value> },
}

impl Demo {
    fn api(&mut self, route: &str, key: &str, since: Option<&str>, body: Option<Value>) -> Result<(u16, Value), Failure> {
        let stage = &mut self.stage;
        let actor = stage.people.iter().find(|a| a.id == key).ok_or((401, "Clave inválida o revocada"))?.clone();
        let (endpoint, id) = route.split_once('/').unwrap_or((route, ""));
        let fta = actor.role == Role::Fta;
        let response = match endpoint {
            "session" => json!({"actor":actor.id,"name":actor.name,"role":actor.role,"mode":"DEMO","web_demo":true}),
            "events" => json!({"schema_version":1,"mode":"DEMO","events":[{
                "id":EVENT,"name":stage.event.name,"season":stage.event.season,"archived":stage.event.archived,
            }]}),
            "event" => {
                stage.check_event(&actor, id)?;
                if since == Some(&format!("{}:1", stage.event.revision)) { return Ok((304, Value::Null)); }
                stage.event.view(actor.role, &stage.context())
            }
            "cycle" if fta => {
                stage.check_event(&actor, id)?;
                stage.event.cycle(&stage.context())
            }
            "users" if fta => json!(&stage.people[1..]),
            "profiles" if fta => json!([]),
            "cycle" | "users" | "profiles" => return Err(DENIED),
            "action" => {
                let action = serde_json::from_value(body.ok_or(BAD)?).map_err(|_| BAD)?;
                self.simulator.touched(actor.role, stage.now);
                stage.human_action(&actor, action)?
            }
            "user" | "revoke" | "profile" | "create" | "qr" | "photo" | "backup" | "bundle" | "export" => return Err(WEB_ONLY),
            "health" => json!({"mode":"DEMO","app":"OK","store":"OK","external":"UNKNOWN","source":"LOCAL"}),
            _ => return Err(MISSING),
        };
        Ok((200, response))
    }
}

fn dispatch(demo: &mut Option<Demo>, request: Request, now: i64) -> Result<(u16, Value), Failure> {
    let data = match request {
        Request::Open { timezone } => {
            let mut stage = Memory::new(now, &timezone)?;
            let mut simulator = Simulator::new(now);
            simulator.open(&mut stage, now)?;
            let data = json!({"keys":stage.keys(),"waiting":simulator.waiting()});
            *demo = Some(Demo { stage, simulator });
            data
        }
        Request::Tick => {
            let demo = demo.as_mut().ok_or(INTERNAL)?;
            demo.stage.now = now;
            demo.simulator.tick(&mut demo.stage, now);
            json!(demo.simulator.waiting())
        }
        Request::Api { route, key, since, body } => {
            let demo = demo.as_mut().ok_or(INTERNAL)?;
            demo.stage.now = now;
            return demo.api(&route, &key, since.as_deref(), body);
        }
    };
    Ok((200, data))
}

#[derive(Default)]
struct Instance {
    demo: Option<Demo>,
    input: Vec<u8>,
    output: Vec<u8>,
}

thread_local! { static WASM: RefCell<Instance> = RefCell::default(); }

#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    WASM.with_borrow_mut(|wasm| {
        wasm.input.resize(len, 0);
        wasm.input.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn call(now_ms: f64) -> *const u8 {
    WASM.with_borrow_mut(|wasm| {
        let result = serde_json::from_slice(&wasm.input).map_err(|_| BAD)
            .and_then(|request| dispatch(&mut wasm.demo, request, now_ms as i64));
        let (status, data) = result.unwrap_or_else(|failure @ (status, detail)| {
            let mut data = json!({"error":detail});
            if failure == HANDOFF_CONFIRMATION { data["confirm"] = json!("OTHER_FIELD_IN_MATCH"); }
            (status, data)
        });
        wasm.output = json!({"status":status,"data":data,"revision":wasm.demo.as_ref().map(|d| d.stage.event.revision)})
            .to_string().into_bytes();
        wasm.output.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> usize {
    WASM.with_borrow(|wasm| wasm.output.len())
}
