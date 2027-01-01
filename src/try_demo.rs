use std::{
    fs, io, net::Ipv4Addr, path::PathBuf, sync::{Arc, Mutex}, time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use tokio::{net::TcpListener, runtime::Handle, sync::{Semaphore, mpsc, oneshot, watch}};

use crate::{
    App, consume_sources, router, shutdown_signal,
    domain::{Action, Actor, CONFLICT, Failure, INTERNAL, Role, ViewContext},
    simulate::{self, HOLD_MS, Notice, Simulator, Stage},
    sources::{self, SourceEvent},
    store::{self, Store},
};

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

#[derive(Clone, Default)]
pub struct Touches(Arc<Mutex<Vec<(Role, i64)>>>);

impl Touches {
    pub fn mark(&self, role: Role) {
        let mut entries = self.0.lock().unwrap_or_else(|err| err.into_inner());
        let now = now_ms();
        entries.retain(|(r, at)| *r != role && now - at < HOLD_MS);
        entries.push((role, now));
    }
}

struct TempData(PathBuf);

impl TempData {
    fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!("fieldops-try-{}", store::random()?));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempData {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("Could not remove demo data / No se pudieron borrar los datos de la demo: {err}");
        }
    }
}

fn action(event: Option<&str>, revision: Option<u64>, kind: &str, data: Value) -> Result<Action, Failure> {
    Ok(Action {
        kind: kind.into(), event: event.map(str::to_owned), revision,
        request_id: store::random().map_err(|_| INTERNAL)?, data,
    })
}

type Person = (Actor, String);

struct SqliteStage {
    app: App,
    event: String,
    people: Vec<Person>,
    revision: u64,
    tx: mpsc::Sender<SourceEvent>,
    applied: mpsc::Receiver<Result<(), Failure>>,
}

impl Stage for SqliteStage {
    fn view(&mut self) -> Result<Value, Failure> {
        let store = self.app.store.lock().map_err(|_| INTERNAL)?;
        let external = self.app.external.lock().map_err(|_| INTERNAL)?;
        let event = store.event(&self.event)?;
        self.revision = event.revision;
        Ok(event.view(Role::Fta, &ViewContext {
            mode: store.mode.clone(), external: self.app.sources.status(),
            external_revision: external.external_revision, uninspected: vec![],
            now: store.now()?, schedule: external.schedule.clone(), ftclive_since: self.app.sources.ftclive_since(),
        }))
    }

    fn act(&mut self, role: Role, kind: &str, data: Value) -> Result<(), Failure> {
        let mut store = self.app.store.lock().map_err(|_| INTERNAL)?;
        // A request can take the role between view() and this write.
        if self.app.touches.as_ref().ok_or(INTERNAL)?.0.lock().map_err(|_| INTERNAL)?
            .iter().any(|(r, at)| *r == role && now_ms() - at < HOLD_MS)
        { return Err(CONFLICT); }
        let (actor, key) = self.people.iter().find(|(actor, _)| actor.role == role).ok_or(INTERNAL)?;
        let result = store.action(actor, key, action(Some(&self.event), Some(self.revision), kind, data)?)?;
        self.revision = result["revision"].as_u64().ok_or(INTERNAL)?;
        self.app.changes.send_modify(|n| *n += 1);
        Ok(())
    }

    fn notice(&mut self, notice: Notice) -> Result<(), Failure> {
        let event = match notice {
            Notice::Schedule(matches) => SourceEvent::Schedule {
                source: "FTC_LIVE".into(), matches: matches.into_iter().map(|m| sources::ScheduledMatch {
                    label: m.label, scheduled_ms: m.scheduled_ms, estimated_ms: m.estimated_ms, teams: m.teams,
                }).collect(),
            },
            Notice::Load { label, teams } => SourceEvent::MatchLoad { field: Some(1), label, teams },
            Notice::State { label, state, at_ms } => SourceEvent::MatchState {
                field: Some(1), label, state: state.into(), at_ms: Some(at_ms),
            },
        };
        self.tx.blocking_send(event).map_err(|_| INTERNAL)?;
        self.applied.blocking_recv().ok_or(INTERNAL)?
    }
}

fn seed(store: &mut Store, key: String) -> Result<(String, Vec<Person>), Failure> {
    let fta = store.actor(&key)?;
    let event = store.action(&fta, &key, action(None, None, "create", simulate::setup("UTC"))?)?["event"]
        .as_str().ok_or(INTERNAL)?.to_owned();
    store.action(&fta, &key, action(Some(&event), Some(0), "field", json!({"name":simulate::FIELD}))?)?;
    let (_, field) = store.source_target(1)?.ok_or(INTERNAL)?;
    store.action(&fta, &key, action(Some(&event), Some(1), "event_settings", simulate::timing())?)?;
    let mut people = vec![];
    for (role, name) in simulate::PEOPLE.into_iter().skip(1) {
        let user = store.action(&fta, &key, action(Some(&event), None, "user", json!({"role":role,"name":name}))?)?;
        let actor: Actor = serde_json::from_value(user["user"].clone()).map_err(|_| INTERNAL)?;
        if role == Role::Ftaa {
            store.action(&fta, &key, action(Some(&event), Some(2), "delegate", json!({"field":field,"actor":actor.id}))?)?;
        }
        people.push((actor, user["key"].as_str().ok_or(INTERNAL)?.into()));
    }
    people.insert(0, (fta, key));
    Ok((event, people))
}

pub async fn run(port: Option<u16>) -> Result<(), Box<dyn std::error::Error>> {
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port.unwrap_or(8765))).await {
        Err(err) if port.is_none() && err.kind() == io::ErrorKind::AddrInUse => TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?,
        result => result?,
    };
    let folder = TempData::new()?;
    let mut store = Store::open(&folder.0, "demo")?;
    let key = fs::read_to_string(folder.0.join("demo.operator-key"))?;
    let (event, people) = seed(&mut store, key.trim().to_owned())
        .map_err(|_| "Could not set up demo / No se pudo preparar la demo")?;
    let host = listener.local_addr()?.to_string();
    let since = now_ms();
    let touches = Touches::default();
    let app = App {
        store: Arc::new(Mutex::new(store)), limit: Arc::new(Semaphore::new(24)),
        origin: format!("http://{host}"), host, sources: sources::SourcesHandle::simulated(since),
        external: Default::default(), changes: Arc::new(watch::channel(0).0), touches: Some(touches.clone()),
    };
    let (tx, rx) = mpsc::channel(64);
    let (ack, applied) = mpsc::channel(1);
    let consume = tokio::spawn(consume_sources(rx, app.store.clone(), app.external.clone(), app.changes.clone(), Some(ack)));
    let links: Vec<_> = people.iter().map(|(actor, key)| {
        let title = match actor.role {
            Role::Ftaa => "FTAA",
            Role::Hr => "Head Referee",
            Role::FieldSupervisor => "Field Supervisor",
            Role::Viewer => "Monitor",
            _ => "FTA",
        };
        format!("{title:<18}{}/#k={key}", app.origin)
    }).collect();
    let mut stage = SqliteStage { app: app.clone(), event, people, revision: 0, tx, applied };
    let mut simulator = Simulator::new(since);
    let (ready, opened) = oneshot::channel();
    let (stop, mut stopped) = oneshot::channel();
    let runtime = Handle::current();
    let simulate = tokio::task::spawn_blocking(move || {
        let opening = simulator.open(&mut stage, since);
        if ready.send(opening).is_err() || opening.is_err() { return; }
        let mut interval = runtime.block_on(async { tokio::time::interval(Duration::from_secs(1)) });
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        while runtime.block_on(async {
            tokio::select! { biased; _ = &mut stopped => false, _ = interval.tick() => true }
        }) {
            let now = now_ms();
            for &(role, at) in touches.0.lock().unwrap_or_else(|err| err.into_inner()).iter() {
                if now - at < HOLD_MS { simulator.touched(role, at); }
            }
            simulator.tick(&mut stage, now);
        }
    });
    let result = if matches!(opened.await, Ok(Ok(()))) {
        println!("DEMO · Simulated event / Evento simulado");
        println!("Only this laptop can open it / Solo se puede abrir en esta laptop");
        println!("Ctrl+C stops it and deletes its data / Ctrl+C lo detiene y borra sus datos");
        for link in links { println!("{link}"); }
        axum::serve(listener, router(app).into_make_service_with_connect_info::<std::net::SocketAddr>())
            .with_graceful_shutdown(async { shutdown_signal().await; let _ = stop.send(()); }).await
    } else {
        drop(stop);
        Err(io::Error::other("Could not open demo / No se pudo abrir la demo"))
    };
    simulate.await?;
    consume.await?;
    result?;
    Ok(())
}
