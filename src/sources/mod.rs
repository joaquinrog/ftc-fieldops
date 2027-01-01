//! Read-only external sources (FTC Live, Nexus). Contract: planning/contracts/ready-check-v2.md §6.
//! Nothing in this module may write to FTC Live or Nexus.
#![allow(dead_code)] // P4 wires this module into the app.

mod ftclive;
mod nexus;

use reqwest::{Client, StatusCode, Url, header::HeaderValue};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{runtime::Handle, time::Instant};

/// Contents of `local_private/sources.json` (0600). Missing file = both sources OFF.
#[derive(Clone, Debug, Default)]
pub struct SourcesConfig {
    pub ftclive: Option<FtcLiveConfig>,
    pub nexus: Option<NexusConfig>,
    /// Why a source could not be configured. Never holds contents of the file.
    ftclive_problem: Option<String>,
    nexus_problem: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FtcLiveConfig {
    pub enabled: bool,
    /// Read the optional FTC Live schedule from REST after the stream connects.
    #[serde(default)]
    pub schedule: bool,
    /// e.g. "http://192.168.1.10" or "http://192.168.1.10:8080" (no trailing slash)
    pub base_url: String,
    pub event_code: String,
    /// Optional path to a file holding an approved FTC Live API key (sent as `Authorization`).
    #[serde(default)]
    pub key_file: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NexusConfig {
    pub enabled: bool,
    /// Default "https://ftc.nexus/api/v1"
    #[serde(default)]
    pub base_url: Option<String>,
    pub event_key: String,
    /// Path to the file holding the Nexus API key (sent as `Nexus-Api-Key`).
    pub key_file: String,
    /// Poll interval, clamped to >= 30 s.
    #[serde(default)]
    pub poll_seconds: Option<u64>,
}

/// Events delivered to the integrator (P4 wiring) through an mpsc channel.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum SourceEvent {
    /// FTC Live MATCH_LOAD resolved with REST. `teams` order: RED 1, RED 2, BLUE 1, BLUE 2.
    MatchLoad {
        field: Option<u32>,
        label: String,
        teams: [Option<String>; 4],
    },
    /// On (re)connect only: a MATCH still in play or in review in a FIELD that already has the
    /// next one loaded. The loaded one is a `MatchLoad`.
    MatchInPlay {
        field: Option<u32>,
        label: String,
        teams: [Option<String>; 4],
    },
    /// On (re)connect only: the FIELD has several loaded MATCHES, all unplayed, in the order of the
    /// list. FTC Live does not say which one it has loaded; the app decides from what it saw.
    MatchChoice {
        field: Option<u32>,
        matches: Vec<(String, [Option<String>; 4])>,
    },
    /// MATCH_START / MATCH_ABORT / MATCH_COMMIT / MATCH_POST → "STARTED" | "ABORTED" | "COMMITTED" | "POSTED".
    MatchState {
        field: Option<u32>,
        label: String,
        state: String,
        /// Unix milliseconds reported by FTC Live.
        at_ms: Option<i64>,
    },
    /// Nexus queue snapshot.
    Queue {
        now_queuing: Option<String>,
        on_deck: Vec<String>,
    },
    /// Nexus inspection: team numbers that are NOT yet inspected.
    Inspection { uninspected: Vec<String> },
    /// Read-only schedule snapshot from NEXUS or FTC_LIVE.
    Schedule {
        matches: Vec<ScheduledMatch>,
        source: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ScheduledMatch {
    pub label: String,
    pub scheduled_ms: Option<i64>,
    pub estimated_ms: Option<i64>,
    /// Team numbers of the MATCH when the source gives them (Nexus does).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<String>,
}

/// Status of one source. `state`: "OK" | "STALE" | "OFF" | "ERROR".
#[derive(Clone, Debug, Serialize)]
pub struct SourceStatus {
    pub state: &'static str,
    pub as_of: Option<String>,
    pub detail: Option<String>,
}

impl SourceStatus {
    pub fn off() -> Self {
        Self {
            state: "OFF",
            as_of: None,
            detail: None,
        }
    }
}

#[derive(Clone)]
struct Health(Arc<Mutex<Observation>>);

struct Observation {
    status: SourceStatus,
    valid_until: Option<Instant>,
    stale_detail: &'static str,
    /// When the messages of this connection began (Unix ms); a cut starts it over.
    since: Option<i64>,
}

impl Default for Health {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Observation {
            status: SourceStatus::off(),
            valid_until: None,
            stale_detail: "",
            since: None,
        })))
    }
}

/// Qualification MATCHES whose scheduled time Nexus already gave, so FTC Live is not asked again.
#[derive(Clone, Default)]
struct NexusTimes {
    expected: bool,
    known: Arc<Mutex<HashSet<u32>>>,
}

impl NexusTimes {
    fn expected() -> Self {
        Self { expected: true, ..Self::default() }
    }

    fn set(&self, matches: &[ScheduledMatch]) {
        *self.known.lock().unwrap_or_else(|err| err.into_inner()) = matches
            .iter()
            .filter(|entry| entry.scheduled_ms.is_some())
            .filter_map(|entry| crate::domain::qualification_number(&entry.label))
            .collect();
    }

    fn has(&self, number: u32) -> bool {
        self.known.lock().unwrap_or_else(|err| err.into_inner()).contains(&number)
    }
}

impl Health {
    fn fail(&self, detail: String) {
        let mut observation = self.0.lock().unwrap_or_else(|err| err.into_inner());
        observation.status.state = "ERROR";
        observation.status.detail = Some(detail);
    }

    fn set(&self, state: &'static str, detail: Option<&'static str>) {
        let mut observation = self.0.lock().unwrap_or_else(|err| err.into_inner());
        observation.status.state = state;
        observation.status.detail = detail.map(str::to_owned);
    }

    fn observe(
        &self,
        valid_for: Duration,
        stale_detail: &'static str,
        detail: Option<&'static str>,
    ) {
        // Use the same UTC format as the event store, without a new time dependency.
        let as_of = rusqlite::Connection::open_in_memory()
            .and_then(|db| {
                db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
                    r.get(0)
                })
            })
            .ok();
        if self.connected_since().is_none() {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok();
            self.0.lock().unwrap_or_else(|err| err.into_inner()).since = now.map(|now| now.as_millis() as i64);
        }
        let mut observation = self.0.lock().unwrap_or_else(|err| err.into_inner());
        observation.status = SourceStatus {
            state: "OK",
            as_of,
            detail: detail.map(str::to_owned),
        };
        observation.valid_until = Instant::now().checked_add(valid_for);
        observation.stale_detail = stale_detail;
    }

    fn connected_since(&self) -> Option<i64> {
        let connected = self.snapshot().state == "OK";
        self.0.lock().unwrap_or_else(|err| err.into_inner()).since.filter(|_| connected)
    }

    fn snapshot(&self) -> SourceStatus {
        let observation = self.0.lock().unwrap_or_else(|err| err.into_inner());
        let mut status = observation.status.clone();
        if status.state == "OK"
            && observation
                .valid_until
                .is_some_and(|until| Instant::now() >= until)
        {
            status.state = "STALE";
            status.detail = Some(observation.stale_detail.into());
        }
        status
    }
}

/// Handle kept by main. `status()` feeds `external` in the event snapshot.
#[derive(Clone, Default)]
pub struct SourcesHandle {
    ftclive: Health,
    nexus: Health,
}

impl SourcesHandle {
    pub fn simulated(since: i64) -> Self {
        Self {
            ftclive: Health(Arc::new(Mutex::new(Observation {
                status: SourceStatus { state: "OK", as_of: crate::domain::utc_string(since), detail: None },
                valid_until: None, stale_detail: "", since: Some(since),
            }))),
            ..Self::default()
        }
    }

    /// `{"ftclive": SourceStatus, "nexus": SourceStatus}`
    pub fn status(&self) -> Value {
        json!({"ftclive": self.ftclive.snapshot(), "nexus": self.nexus.snapshot()})
    }

    /// Since when FTC Live sends messages without a cut (Unix ms); `None` = not connected.
    pub fn ftclive_since(&self) -> Option<i64> { self.ftclive.connected_since() }
}

/// Starts the enabled adapters as tokio tasks. Never panics, never blocks the server;
/// failures surface as STALE/ERROR in `status()`.
pub fn spawn(config: SourcesConfig, tx: tokio::sync::mpsc::Sender<SourceEvent>) -> SourcesHandle {
    let handle = SourcesHandle::default();
    let runtime = Handle::try_current().ok();
    for (health, problem) in [(&handle.ftclive, config.ftclive_problem), (&handle.nexus, config.nexus_problem)] {
        if let Some(problem) = problem {
            health.fail(problem);
        }
    }
    let nexus_config = config.nexus.filter(|config| config.enabled);
    let nexus_times = if nexus_config.is_some() { NexusTimes::expected() } else { NexusTimes::default() };
    if let Some(config) = config.ftclive.filter(|config| config.enabled) {
        let health = handle.ftclive.clone();
        if let Some(runtime) = &runtime {
            health.set("STALE", Some("Esperando conexión con FTC Live."));
            let tx = tx.clone();
            let nexus_times = nexus_times.clone();
            runtime.spawn(async move {
                tokio::select! {
                    _ = tx.closed() => {}
                    _ = ftclive::run(config, nexus_times, &health, &tx) => {}
                }
            });
        } else {
            health.set("ERROR", Some("El runtime de Tokio no está disponible."));
        }
    }
    if let Some(config) = nexus_config {
        let health = handle.nexus.clone();
        if let Some(runtime) = &runtime {
            health.set("STALE", Some("Esperando datos de Nexus."));
            runtime.spawn(async move {
                tokio::select! {
                    _ = tx.closed() => {}
                    _ = nexus::run(config, nexus_times, &health, &tx) => {}
                }
            });
        } else {
            health.set("ERROR", Some("El runtime de Tokio no está disponible."));
        }
    }
    handle
}

/// Reads `local_private/sources.json`. A missing file leaves both sources OFF; one that cannot be
/// used says where the problem is, on screen and in the log, without repeating its contents.
pub fn load_config(path: &std::path::Path) -> SourcesConfig {
    let config = match std::fs::read_to_string(path) {
        Ok(text) => parse_config(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => SourcesConfig::default(),
        Err(_) => SourcesConfig::unusable("No se pudo leer sources.json.".to_owned()),
    };
    for (source, problem) in [("FTC Live", &config.ftclive_problem), ("Nexus", &config.nexus_problem)] {
        if let Some(problem) = problem {
            eprintln!("{source}: {problem}");
        }
    }
    config
}

impl SourcesConfig {
    fn unusable(problem: String) -> Self {
        Self { ftclive_problem: Some(problem.clone()), nexus_problem: Some(problem), ..Self::default() }
    }
}

fn parse_config(text: &str) -> SourcesConfig {
    let sections: Value = match serde_json::from_str(text) {
        Ok(sections @ Value::Object(_)) => sections,
        Ok(_) => return SourcesConfig::unusable("Un dato de esta fuente no es válido en sources.json.".into()),
        Err(error) => {
            return SourcesConfig::unusable(format!("sources.json está mal escrito en la línea {line}.", line = error.line()));
        }
    };
    let (ftclive, ftclive_problem) = section(&sections["ftclive"], &["enabled", "base_url", "event_code"]);
    let (nexus, nexus_problem) = section(&sections["nexus"], &["enabled", "event_key", "key_file"]);
    SourcesConfig { ftclive, nexus, ftclive_problem, nexus_problem }
}

/// One source of the file: its configuration, or what is wrong with it. One bad section does not
/// turn the other source off.
fn section<T: DeserializeOwned>(value: &Value, required: &[&str]) -> (Option<T>, Option<String>) {
    if value.is_null() {
        return (None, None);
    }
    if let Ok(config) = serde_json::from_value(value.clone()) {
        return (Some(config), None);
    }
    let missing = required.iter().find(|field| value.is_object() && value.get(field).is_none());
    (None, Some(match missing {
        Some(field) => format!("Falta «{field}» en sources.json."),
        None => "Un dato de esta fuente no es válido en sources.json.".to_owned(),
    }))
}

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

fn epoch_ms(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn read_key(path: &str) -> Result<HeaderValue, &'static str> {
    let contents =
        std::fs::read_to_string(path).map_err(|_| "No se pudo leer el archivo de clave.")?;
    let key = contents.trim();
    if key.is_empty() {
        return Err("El archivo de clave está vacío.");
    }
    let mut header =
        HeaderValue::from_str(key).map_err(|_| "La clave no es válida para un encabezado HTTP.")?;
    header.set_sensitive(true);
    Ok(header)
}

fn http_client() -> Result<Client, &'static str> {
    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .build()
        .map_err(|_| "No se pudo crear el cliente HTTP.")
}

fn base_url(raw: &str) -> Result<Url, &'static str> {
    let url = Url::parse(raw).map_err(|_| "La URL base no es válida.")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "La URL base debe usar HTTP(S) y no incluir credenciales, consulta ni fragmento.",
        );
    }
    Ok(url)
}

fn endpoint(base: &Url, path: &[&str]) -> Result<Url, &'static str> {
    if path.iter().any(|segment| matches!(*segment, "." | "..")) {
        return Err("La ruta de la fuente no es válida.");
    }
    let mut url = base.clone();
    url.path_segments_mut()
        .map_err(|_| "La ruta de la fuente no es válida.")?
        .pop_if_empty()
        .extend(path.iter().copied());
    Ok(url)
}

enum HttpFailure {
    Timeout,
    Transport,
    Status(StatusCode),
    InvalidResponse,
}

impl HttpFailure {
    fn detail(&self) -> &'static str {
        match self {
            Self::Timeout => "La solicitud agotó el tiempo de espera.",
            Self::Transport => "No se pudo completar la conexión HTTP.",
            Self::Status(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                "La fuente rechazó la autorización HTTP."
            }
            Self::Status(_) => "La fuente respondió con un estado HTTP inesperado.",
            Self::InvalidResponse => "La respuesta HTTP no tiene el formato esperado.",
        }
    }
}

impl From<reqwest::Error> for HttpFailure {
    fn from(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::Timeout
        } else if err.is_decode() {
            Self::InvalidResponse
        } else {
            Self::Transport
        }
    }
}

async fn get_json<T: DeserializeOwned>(request: reqwest::RequestBuilder) -> Result<T, HttpFailure> {
    let response = request.send().await?;
    if !response.status().is_success() {
        return Err(HttpFailure::Status(response.status()));
    }
    Ok(response.json().await?)
}

#[cfg(test)]
mod tests;
