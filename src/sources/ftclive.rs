use std::{
    collections::{HashSet, VecDeque, hash_map::RandomState},
    hash::BuildHasher,
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use reqwest::{
    Client, RequestBuilder, StatusCode, Url, Version,
    header::{
        AUTHORIZATION, CONNECTION, HeaderValue, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY,
        SEC_WEBSOCKET_VERSION, UPGRADE,
    },
};
use serde::Deserialize;
use serde_json::Value;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, interval_at, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, connect_async,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        handshake::{client::generate_key, derive_accept_key},
        protocol::Role,
    },
};

use crate::domain::qualification_number;

use super::{
    FtcLiveConfig, Health, HttpFailure, NexusTimes, REQUEST_TIMEOUT, ScheduledMatch, SourceEvent, base_url,
    endpoint, epoch_ms, get_json, http_client, read_key,
};

const SILENCE: Duration = Duration::from_secs(30);
const HEARTBEAT: Duration = Duration::from_secs(15);
const RATE_WINDOW: Duration = Duration::from_secs(300);
const MAX_REQUESTS: usize = 30;
/// Queries of the window kept for MATCH_LOADs: a scheduled time never uses them.
const KEPT_FOR_LOADS: usize = 10;
/// With Nexus on, it gets this long to give the time before FTC Live is asked.
const NEXUS_GRACE: Duration = Duration::from_secs(10);
const SCHEDULE_INTERVAL: Duration = Duration::from_secs(600);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const SILENCE_DETAIL: &str = "FTC Live lleva 30 segundos sin mensajes.";
const CONNECT_ERROR: &str = "No se pudo conectar al WebSocket de FTC Live.";
const RATE_DETAIL: &str = "Se alcanzó el límite de consultas de FTC Live. Usa la captura manual.";
const NO_SCHEDULE: &str = "FTC Live no trae horario";

struct Adapter {
    http: Client,
    ws: Url,
    matches: Url,
    key: Option<HeaderValue>,
    prefer_active: bool,
    requests: VecDeque<Instant>,
    lookup_detail: Option<&'static str>,
    next_schedule: Option<Instant>,
    schedule_detail: Option<&'static str>,
    nexus_times: NexusTimes,
    /// Times this adapter knows, and whether they still have to be sent.
    times: Vec<ScheduledMatch>,
    times_changed: bool,
    /// Qualification MATCHES whose time is still missing, and those already asked for.
    wanted: VecDeque<u32>,
    asked: HashSet<u32>,
    lookup_from: Instant,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    update_type: String,
    update_time: Option<Value>,
    payload: Option<MatchRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatchRef {
    number: Option<Value>,
    field: Option<Value>,
    short_name: Option<String>,
}

fn unsigned(value: &Value) -> Option<u32> {
    match value {
        Value::Number(number) => number.as_u64()?.try_into().ok(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn nonzero_number(value: &Value) -> Option<u32> {
    unsigned(value).filter(|number| *number > 0)
}

impl MatchRef {
    fn field(&self) -> Option<u32> {
        self.field.as_ref().and_then(nonzero_number)
    }

    fn number(&self) -> Option<u32> {
        self.number.as_ref().and_then(unsigned)
    }

    fn name(&self) -> Option<&str> {
        self.short_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
    }

    fn label(&self) -> Option<String> {
        self.name()
            .map(str::to_owned)
            .or_else(|| self.number().map(|number| format!("MATCH {number}")))
    }
}

impl Adapter {
    fn new(config: FtcLiveConfig) -> Result<Self, &'static str> {
        let base = base_url(&config.base_url)?;
        let code = config.event_code.trim();
        if code.is_empty() {
            return Err("Falta el código del evento de FTC Live.");
        }
        let mut ws = endpoint(&base, &["api", "v2", "stream", ""])?;
        ws.query_pairs_mut().append_pair("code", code);
        Ok(Self {
            http: http_client()?,
            ws,
            matches: endpoint(&base, &["api", "v1", "events", code, "matches"])?,
            key: config.key_file.as_deref().map(read_key).transpose()?,
            prefer_active: true,
            requests: VecDeque::with_capacity(MAX_REQUESTS),
            lookup_detail: None,
            next_schedule: config.schedule.then(Instant::now),
            schedule_detail: None,
            nexus_times: NexusTimes::default(),
            times: Vec::new(),
            times_changed: false,
            wanted: VecDeque::new(),
            asked: HashSet::new(),
            lookup_from: Instant::now(),
        })
    }

    fn with_nexus(mut self, times: NexusTimes) -> Self {
        self.nexus_times = times;
        self
    }

    fn free_requests(&mut self, now: Instant) -> usize {
        while self
            .requests
            .front()
            .is_some_and(|time| now.duration_since(*time) >= RATE_WINDOW)
        {
            self.requests.pop_front();
        }
        MAX_REQUESTS.saturating_sub(self.requests.len())
    }

    fn reserve_request(&mut self, now: Instant) -> Result<(), &'static str> {
        if self.free_requests(now) == 0 {
            return Err(RATE_DETAIL);
        }
        self.requests.push_back(now);
        Ok(())
    }

    fn request(&self, url: Url) -> RequestBuilder {
        let request = self.http.get(url);
        match &self.key {
            Some(key) => request.header(AUTHORIZATION, key.clone()),
            None => request,
        }
    }

    async fn rest_get(&self, url: Url) -> Result<Value, HttpFailure> {
        get_json(self.request(url)).await
    }

    fn detail(&self) -> Option<&'static str> {
        self.lookup_detail.or(self.schedule_detail)
    }

    async fn refresh_schedule(&mut self, now: Instant) -> Option<SourceEvent> {
        if self.next_schedule.is_none_or(|due| due > now) {
            return None;
        }
        self.next_schedule = Some(now + SCHEDULE_INTERVAL);
        let result = self.load_schedule(now).await;
        self.schedule_detail = result.as_ref().err().copied();
        result.ok()
    }

    async fn load_schedule(&mut self, now: Instant) -> Result<SourceEvent, &'static str> {
        let url = endpoint(&self.matches, &[""])?;
        self.reserve_request(now)?;
        let response = self.rest_get(url).await.map_err(|error| error.detail())?;
        let mut matches = parse_schedule(&response)?;
        self.times.retain(|known| matches.iter().all(|entry| entry.label != known.label));
        matches.append(&mut self.times);
        self.times = matches;
        Ok(self.schedule_event())
    }

    fn schedule_event(&self) -> SourceEvent {
        SourceEvent::Schedule {
            matches: self.times.clone(),
            source: "FTC_LIVE".into(),
        }
    }

    /// The cycle is measured against the plan, so a loaded Qualification MATCH needs its own time
    /// and the next one's. FTC Live gives them one MATCH at a time.
    fn want_times(&mut self, event: &SourceEvent, now: Instant) {
        let labels: Vec<&str> = match event {
            SourceEvent::MatchLoad { label, .. } => vec![label],
            SourceEvent::MatchChoice { matches, .. } => {
                matches.iter().rev().take(2).map(|(label, _)| label.as_str()).collect()
            }
            _ => return,
        };
        for number in labels.into_iter().filter_map(qualification_number) {
            for number in [number, number + 1] {
                let known = self.asked.contains(&number) || self.wanted.contains(&number)
                    || self.times.iter().any(|entry| entry.scheduled_ms.is_some()
                        && qualification_number(&entry.label) == Some(number));
                if !known {
                    self.wanted.push_back(number);
                }
            }
        }
        self.lookup_from = now + if self.nexus_times.expected { NEXUS_GRACE } else { Duration::ZERO };
    }

    /// Next MATCH to ask FTC Live about, with its query already counted.
    fn next_lookup(&mut self, now: Instant) -> Option<u32> {
        if now < self.lookup_from {
            return None;
        }
        while let Some(number) = self.wanted.pop_front() {
            if self.asked.contains(&number) || self.nexus_times.has(number) {
                continue;
            }
            if self.free_requests(now) < KEPT_FOR_LOADS || self.reserve_request(now).is_err() {
                self.wanted.clear();
                return None;
            }
            self.asked.insert(number);
            return Some(number);
        }
        None
    }

    fn start_lookup(&mut self, now: Instant) -> Option<(u32, JoinHandle<Result<Value, HttpFailure>>)> {
        let number = self.next_lookup(now)?;
        let url = endpoint(&self.matches, &[&number.to_string(), ""]).ok()?;
        Some((number, tokio::spawn(get_json(self.request(url)))))
    }

    fn finish_lookup(&mut self, number: u32, result: Result<Value, HttpFailure>) {
        match result {
            Ok(response) => self.learn_time(number, &response),
            // No such MATCH (the one after the last): do not ask again.
            Err(HttpFailure::Status(status))
                if status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS => {}
            Err(_) => { self.asked.remove(&number); }
        }
    }

    fn learn_time(&mut self, number: u32, response: &Value) {
        self.asked.insert(number);
        let entry = ["matchBrief", "match"].iter().find_map(|key| response.get(key)).unwrap_or(response);
        let Some(label) = match_name(entry).filter(|name| qualification_number(name) == Some(number)) else { return };
        let db = rusqlite::Connection::open_in_memory().ok();
        let Some(ms) = scheduled_ms(response, db.as_ref()).or_else(|| scheduled_ms(entry, db.as_ref())) else { return };
        self.times.retain(|known| known.label != label);
        self.times.push(ScheduledMatch {
            label: label.to_owned(),
            scheduled_ms: Some(ms),
            estimated_ms: None,
            teams: Vec::new(),
        });
        self.times_changed = true;
    }

    async fn load_match(&mut self, update: MatchRef) -> Result<SourceEvent, &'static str> {
        let number = update
            .number()
            .ok_or("FTC Live omitió el número del MATCH.")?;
        let number_segment = number.to_string();
        let segment = if self.prefer_active {
            "active"
        } else {
            &number_segment
        };
        let url = endpoint(&self.matches, &[segment, ""])?;
        self.reserve_request(Instant::now())?;
        let response = match self.rest_get(url).await {
            Ok(response) => response,
            Err(HttpFailure::Status(
                StatusCode::NOT_FOUND
                | StatusCode::METHOD_NOT_ALLOWED
                | StatusCode::NOT_IMPLEMENTED,
            )) if self.prefer_active => {
                // A second GET would violate the per-notification budget.
                self.prefer_active = false;
                return Err(
                    "FTC Live no ofrece la consulta de MATCHES activos. Se usará el número en el próximo aviso.",
                );
            }
            Err(error) => return Err(error.detail()),
        };
        if !self.prefer_active && update.name().is_some_and(|name| qualification_number(name) == Some(number)) {
            self.learn_time(number, &response);
        }
        let entry = select_match(&response, &update, number, self.prefer_active)
            .ok_or("FTC Live no devolvió un MATCH que coincida con el aviso.")?;
        let teams = entry_teams(entry)
            .ok_or("FTC Live no devolvió datos reconocibles para las cuatro estaciones.")?;
        let label = update
            .name()
            .or_else(|| match_name(entry))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("MATCH {number}"));
        Ok(SourceEvent::MatchLoad {
            field: update.field().or_else(|| match_field(entry)),
            label,
            teams,
        })
    }

    /// Starts one read of the MATCHES already loaded so a restart shows them.
    /// Fail-open: without budget or URL there is simply no initial load.
    fn initial_load(&mut self) -> Option<JoinHandle<Result<Value, HttpFailure>>> {
        let url = endpoint(&self.matches, &["active", ""]).ok()?;
        self.reserve_request(Instant::now()).ok()?;
        Some(tokio::spawn(get_json(self.request(url))))
    }

    async fn update(&mut self, text: &str) -> Option<SourceEvent> {
        let Update {
            update_type,
            update_time,
            payload,
        } = serde_json::from_str(text).ok()?;
        let state = match update_type.as_str() {
            "MATCH_LOAD" => {
                let result = match payload {
                    Some(payload) => self.load_match(payload).await,
                    None => Err("FTC Live omitió los datos del aviso de carga."),
                };
                self.lookup_detail = result.as_ref().err().copied();
                return result.ok();
            }
            "MATCH_START" => "STARTED",
            "MATCH_ABORT" => "ABORTED",
            "MATCH_COMMIT" => "COMMITTED",
            "MATCH_POST" => "POSTED",
            _ => return None,
        };
        let payload = payload?;
        Some(SourceEvent::MatchState {
            field: payload.field(),
            label: payload.label()?,
            state: state.into(),
            at_ms: update_time.as_ref().and_then(epoch_ms),
        })
    }

    async fn session<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        mut ws: WebSocketStream<S>,
        health: &Health,
        tx: &mpsc::Sender<SourceEvent>,
    ) -> bool {
        health.set(
            "STALE",
            self.detail().or(Some("Esperando mensajes de FTC Live.")),
        );
        let mut heard = false;
        // Runs beside the WebSocket so a slow REST answer never delays live messages.
        let mut initial = self.initial_load();
        let mut lookup = None;
        let mut heartbeat = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let detail_before = self.detail();
            let schedule = self.refresh_schedule(Instant::now()).await;
            if self.detail() != detail_before {
                health.set(if heard { "OK" } else { "STALE" }, self.detail());
            }
            if let Some(event) = schedule
                && tx.send(event).await.is_err()
            {
                break;
            }
            if std::mem::take(&mut self.times_changed) && tx.send(self.schedule_event()).await.is_err() {
                break;
            }
            if lookup.is_none() {
                lookup = self.start_lookup(Instant::now());
            }
            let frame = tokio::select! {
                frame = ws.next() => frame,
                _ = sleep_until(self.next_schedule.unwrap_or_else(Instant::now)), if self.next_schedule.is_some() => continue,
                _ = sleep_until(self.lookup_from), if lookup.is_none() && !self.wanted.is_empty() => continue,
                (number, result) = async {
                    match lookup.as_mut() {
                        Some((number, handle)) => (*number, handle.await),
                        None => std::future::pending().await,
                    }
                }, if lookup.is_some() => {
                    lookup = None;
                    self.finish_lookup(number, result.unwrap_or(Err(HttpFailure::Transport)));
                    continue;
                }
                result = async {
                    match initial.as_mut() {
                        Some(handle) => handle.await,
                        None => std::future::pending().await,
                    }
                }, if initial.is_some() => {
                    initial = None;
                    // Any failure leaves the FIELDs as they are until the next MATCH_LOAD.
                    let loads = match result {
                        Ok(Ok(response)) => active_loads(&response),
                        _ => Vec::new(),
                    };
                    let mut closed = false;
                    for event in loads {
                        self.want_times(&event, Instant::now());
                        if tx.send(event).await.is_err() {
                            closed = true;
                            break;
                        }
                    }
                    if closed {
                        break;
                    }
                    continue;
                }
                _ = heartbeat.tick() => {
                    if !matches!(timeout(REQUEST_TIMEOUT, ws.send(Message::Ping(Default::default()))).await, Ok(Ok(()))) {
                        break;
                    }
                    continue;
                }
            };
            let Some(Ok(message)) = frame else { break };
            if message.is_close() {
                break;
            }
            heard = true;
            let detail_before = self.detail();
            health.observe(SILENCE, SILENCE_DETAIL, detail_before);
            if let Message::Text(text) = message
                && text.as_str() != "pong"
            {
                let event = self.update(text.as_str()).await;
                if self.detail() != detail_before {
                    health.set("OK", self.detail());
                }
                if let Some(event) = event {
                    self.want_times(&event, Instant::now());
                    if tx.send(event).await.is_err() {
                        break;
                    }
                }
            }
        }
        if let Some(handle) = initial {
            handle.abort();
        }
        if let Some((number, handle)) = lookup {
            handle.abort();
            self.asked.remove(&number);
        }
        heard
    }

    async fn connect(
        &mut self,
        health: &Health,
        tx: &mpsc::Sender<SourceEvent>,
    ) -> Result<bool, &'static str> {
        if self.ws.scheme() == "https" {
            let stream = timeout(REQUEST_TIMEOUT, self.tls_websocket())
                .await
                .map_err(|_| CONNECT_ERROR)??;
            return Ok(self.session(stream, health, tx).await);
        }

        let mut ws = self.ws.clone();
        ws.set_scheme("ws").map_err(|_| CONNECT_ERROR)?;
        let mut request = ws
            .as_str()
            .into_client_request()
            .map_err(|_| CONNECT_ERROR)?;
        if let Some(key) = &self.key {
            request.headers_mut().insert(AUTHORIZATION, key.clone());
        }
        let (stream, _) = timeout(REQUEST_TIMEOUT, connect_async(request))
            .await
            .map_err(|_| CONNECT_ERROR)?
            .map_err(|_| CONNECT_ERROR)?;
        Ok(self.session(stream, health, tx).await)
    }

    async fn tls_websocket(&self) -> Result<WebSocketStream<reqwest::Upgraded>, &'static str> {
        // tungstenite's TLS feature is disabled in the locked manifest. Let the
        // existing reqwest rustls client negotiate TLS and upgrade HTTP/1.1.
        let nonce = generate_key();
        let mut request = self
            .http
            .get(self.ws.clone())
            .version(Version::HTTP_11)
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(SEC_WEBSOCKET_KEY, &nonce);
        if let Some(key) = &self.key {
            request = request.header(AUTHORIZATION, key.clone());
        }
        let response = request.send().await.map_err(|_| CONNECT_ERROR)?;
        let headers = response.headers();
        let has_token = |header, expected: &str| {
            headers
                .get_all(header)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .flat_map(|value| value.split(','))
                .any(|token| token.trim().eq_ignore_ascii_case(expected))
        };
        let accept = derive_accept_key(nonce.as_bytes());
        if response.status() != StatusCode::SWITCHING_PROTOCOLS
            || !has_token(CONNECTION, "upgrade")
            || !has_token(UPGRADE, "websocket")
            || headers
                .get(SEC_WEBSOCKET_ACCEPT)
                .is_none_or(|value| value != accept.as_str())
            || headers.contains_key("sec-websocket-extensions")
            || headers.contains_key("sec-websocket-protocol")
        {
            return Err(CONNECT_ERROR);
        }
        let stream = response.upgrade().await.map_err(|_| CONNECT_ERROR)?;
        Ok(WebSocketStream::from_raw_socket(stream, Role::Client, None).await)
    }
}

fn match_name(entry: &Value) -> Option<&str> {
    entry
        .get("matchName")?
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

fn parse_schedule(response: &Value) -> Result<Vec<ScheduledMatch>, &'static str> {
    let entries = response
        .get("matches")
        .unwrap_or(response)
        .as_array()
        .ok_or(NO_SCHEDULE)?;
    let db = rusqlite::Connection::open_in_memory().ok();
    let mut has_time = false;
    let matches = entries
        .iter()
        .filter_map(|entry| {
            let label = ["matchName", "shortName", "label"]
                .iter()
                .filter_map(|key| entry.get(key)?.as_str())
                .map(str::trim)
                .find(|label| !label.is_empty())?;
            let scheduled_ms = scheduled_ms(entry, db.as_ref());
            has_time |= scheduled_ms.is_some();
            Some(ScheduledMatch {
                label: label.to_owned(),
                scheduled_ms,
                estimated_ms: None,
                teams: Vec::new(),
            })
        })
        .collect();
    has_time.then_some(matches).ok_or(NO_SCHEDULE)
}

fn scheduled_ms(entry: &Value, db: Option<&rusqlite::Connection>) -> Option<i64> {
    [Some(entry), entry.get("times")]
        .into_iter()
        .flatten()
        .flat_map(|entry| {
            [
                "scheduledStartTime",
                "scheduledTime",
                "scheduledStart",
                "scheduledStartMs",
            ]
            .into_iter()
            .filter_map(|key| entry.get(key))
        })
        .find_map(|value| schedule_time(value, db))
        .filter(|ms| *ms > 0)
}

fn schedule_time(value: &Value, db: Option<&rusqlite::Connection>) -> Option<i64> {
    if let Some(ms) = epoch_ms(value) {
        return Some(ms);
    }
    let time = value.as_str()?.trim();
    let offset = time
        .len()
        .checked_sub(6)
        .and_then(|start| time.as_bytes().get(start..));
    let has_timezone =
        time.ends_with('Z') || matches!(offset, Some([b'+' | b'-', _, _, b':', _, _]));
    // Without an explicit timezone, SQLite would assume UTC for a local time.
    if !has_timezone || time.len() < 20 || time.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    db?.query_row(
        "SELECT CAST(ROUND(unixepoch(?1, 'subsec') * 1000) AS INTEGER)",
        [time],
        |row| row.get(0),
    )
    .ok()
}

fn entry_teams(entry: &Value) -> Option<[Option<String>; 4]> {
    let read = || {
        Some([
            station(entry, "red1", "redTeams", 0)?,
            station(entry, "red2", "redTeams", 1)?,
            station(entry, "blue1", "blueTeams", 0)?,
            station(entry, "blue2", "blueTeams", 1)?,
        ])
    };
    read().or_else(|| test_match_teams(entry))
}

/// Station label for an FTC Live Test Match: every station must still be checked by hand.
const TEST_TEAM: &str = "TEST";

/// FTC Live Test Match ("T-1"): each station holds a real team or a placeholder -1..-4
/// (seen 2026-12-10: T-1 all placeholders, T-6 with BLUE 1 = a real team).
fn test_match_teams(entry: &Value) -> Option<[Option<String>; 4]> {
    if !match_name(entry).is_some_and(|name| name.trim().to_ascii_uppercase().starts_with("T-")) {
        return None;
    }
    let slot = |color: &str, slot: &str| -> Option<Option<String>> {
        let value = entry.get(color)?.get(slot)?;
        let value = value.get("teamNumber").unwrap_or(value).as_i64()?;
        Some(match value {
            n if n < 0 => Some(TEST_TEAM.to_owned()),
            0 => None,
            n => Some(n.to_string()),
        })
    };
    Some([slot("red", "team1")?, slot("red", "team2")?, slot("blue", "team1")?, slot("blue", "team2")?])
}

/// One event per entry of `/matches/active/`; unreadable entries are skipped. A FIELD with a MATCH
/// in play or in review and the next one loaded has two entries. The loaded one is the last still
/// unplayed, and goes first so the FIELD ends on it. With several unplayed (one was aborted or left
/// for later) the list does not tell them apart, and the app gets them all.
fn active_loads(response: &Value) -> Vec<SourceEvent> {
    let Some(entries) = response.get("matches").and_then(Value::as_array) else {
        return Vec::new();
    };
    let matches: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let label = match_name(entry).map(str::to_owned).or_else(|| {
                entry
                    .get("matchNumber")
                    .and_then(unsigned)
                    .map(|number| format!("MATCH {number}"))
            })?;
            let unplayed = entry.get("matchState").and_then(Value::as_str) == Some("UNPLAYED");
            Some((match_field(entry), unplayed, label, entry_teams(entry)?))
        })
        .collect();
    let mut events: Vec<_> = matches
        .iter()
        .enumerate()
        .map(|(index, (field, unplayed, label, teams))| {
            let (field, label, teams) = (*field, label.clone(), teams.clone());
            // The final comes without a FIELD and may share any of them.
            let in_play = matches.iter().enumerate().any(|(other, (other_field, other_unplayed, ..))| {
                (*other_field == field || other_field.is_none() || field.is_none())
                    && (*other_unplayed, other) > (*unplayed, index)
            });
            let unplayed: Vec<_> = matches.iter()
                .filter(|(other_field, other_unplayed, ..)| *other_unplayed && *other_field == field)
                .map(|(_, _, label, teams)| (label.clone(), teams.clone()))
                .collect();
            if in_play {
                SourceEvent::MatchInPlay { field, label, teams }
            } else if unplayed.len() > 1 {
                SourceEvent::MatchChoice { field, matches: unplayed }
            } else {
                SourceEvent::MatchLoad { field, label, teams }
            }
        })
        .collect();
    events.sort_by_key(|event| matches!(event, SourceEvent::MatchInPlay { .. }));
    events
}

fn match_field(entry: &Value) -> Option<u32> {
    entry.get("field").and_then(nonzero_number)
}

fn select_match<'a>(
    response: &'a Value,
    update: &MatchRef,
    number: u32,
    active: bool,
) -> Option<&'a Value> {
    let entries = if let Some(matches) = response.get("matches").and_then(Value::as_array) {
        matches.iter()
    } else if !active {
        let entry = response.get("match").unwrap_or(response);
        std::slice::from_ref(entry).iter()
    } else {
        return None;
    };
    let mut matching = entries.filter(|entry| {
        let number_matches = entry
            .get("matchNumber")
            .map_or(!active, |value| unsigned(value) == Some(number));
        let different_field = matches!((update.field(), match_field(entry)), (Some(a), Some(b)) if a != b);
        let different_name = matches!((update.name(), match_name(entry)), (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b));
        number_matches && !different_field && !different_name
    });
    let matched = matching.next()?;
    matching.next().is_none().then_some(matched)
}

fn station(entry: &Value, slot: &str, alliance: &str, index: usize) -> Option<Option<String>> {
    // FTC Live 8.x nests teams as {"red": {"team1": .., "team2": ..}, "blue": {..}}.
    // Playoff MATCHES nest the alliance instead: {"seed", "captain", "pick1", "pick2"}; with
    // 2-team ALLIANCES the stations are the captain and the first pick (pick2 is -1).
    let nested = || {
        let color = if slot.starts_with("red") { "red" } else { "blue" };
        let alliance = entry.get(color)?;
        alliance
            .get(format!("team{}", index + 1))
            .or_else(|| alliance.get(["captain", "pick1"][index]))
    };
    let team = entry
        .get(slot)
        .or_else(|| entry.get(alliance)?.get(index))
        .or_else(nested)?;
    let team = team.get("teamNumber").unwrap_or(team);
    if team.is_null() {
        return Some(None);
    }
    // P4 interprets an empty station as NO_PARTICIPA. Only explicit empty
    // slots can be represented that way.
    unsigned(team).map(|number| (number > 0).then(|| number.to_string()))
}

#[cfg(test)]
mod playoff_tests {
    use super::*;

    #[test]
    fn a_test_match_loads_with_test_placeholders() {
        // Exact shape served by FTC Live 8.1.0 for Test Match T-1 at the event (2026-12-10).
        let response = serde_json::json!({"matches":[{"matchName":"T-1","matchNumber":1,"field":1,
            "red":{"team1":-1,"team2":-2,"isTeam1Surrogate":false,"isTeam2Surrogate":false},
            "blue":{"team1":-3,"team2":-4,"isTeam1Surrogate":false,"isTeam2Surrogate":false},
            "finished":false,"matchState":"UNPLAYED","time":1796866115538u64}]});
        let loads = active_loads(&response);
        assert_eq!(loads.len(), 1);
        match &loads[0] {
            SourceEvent::MatchLoad { field, label, teams } => {
                assert_eq!(*field, Some(1));
                assert_eq!(label, "T-1");
                assert!(teams.iter().all(|t| t.as_deref() == Some("TEST")));
            }
            _ => panic!("expected a MatchLoad"),
        }
    }

    #[test]
    fn a_test_match_keeps_real_teams_beside_placeholders() {
        // Exact shape served by FTC Live 8.1.0 for T-6 at the event (2026-12-10), team synthetic.
        let response = serde_json::json!({"matches":[{"matchName":"T-6","matchNumber":6,"field":1,
            "red":{"team1":-1,"team2":-2,"isTeam1Surrogate":false,"isTeam2Surrogate":false},
            "blue":{"team1":70101,"team2":-4,"isTeam1Surrogate":false,"isTeam2Surrogate":false},
            "finished":false,"matchState":"REVIEW","time":1796866115538u64}]});
        match &active_loads(&response)[..] {
            [SourceEvent::MatchLoad { label, teams, .. }] => {
                assert_eq!(label, "T-6");
                let teams: Vec<_> = teams.iter().map(|t| t.as_deref()).collect();
                assert_eq!(teams, [Some("TEST"), Some("TEST"), Some("70101"), Some("TEST")]);
            }
            other => panic!("expected one MatchLoad, got {other:?}"),
        }
    }

    #[test]
    fn the_active_list_tells_the_loaded_match_from_the_one_in_play() {
        let entry = |number: u32, field: u32, state: &str| serde_json::json!({
            "matchName":format!("Q{number}"),"matchNumber":number,"field":field,"matchState":state,
            "red":{"team1":70101,"team2":70102},"blue":{"team1":70103,"team2":70104}});
        let kinds = |entries: &[Value]| -> Vec<String> {
            active_loads(&serde_json::json!({"matches": entries})).iter().map(|event| match event {
                SourceEvent::MatchLoad { label, .. } => format!("load {label}"),
                SourceEvent::MatchInPlay { label, .. } => format!("in play {label}"),
                SourceEvent::MatchChoice { matches, .. } => format!("one of {}",
                    matches.iter().map(|(label, _)| label.as_str()).collect::<Vec<_>>().join(" ")),
                other => panic!("unexpected {other:?}"),
            }).collect()
        };
        // One FIELD with Q28 in play and Q29 loaded after it (seen at the event, 2026-12-19).
        // The loaded one goes first: the FIELD must end on it.
        assert_eq!(kinds(&[entry(28, 1, "REVIEW"), entry(29, 1, "UNPLAYED")]), ["load Q29", "in play Q28"]);
        // Both unplayed: Q28 was aborted, or left for later. The list does not say which one is loaded.
        assert_eq!(kinds(&[entry(28, 1, "UNPLAYED"), entry(29, 1, "UNPLAYED")]), ["one of Q28 Q29", "in play Q28"]);
        assert_eq!(kinds(&[entry(7, 1, "UNPLAYED"), entry(8, 2, "UNPLAYED")]), ["load Q7", "load Q8"]);
        // A replay loaded while a later MATCH is in review, whatever the order of the list.
        assert_eq!(kinds(&[entry(5, 1, "UNPLAYED"), entry(20, 1, "REVIEW")]), ["load Q5", "in play Q20"]);
        // One MATCH per FIELD: each is what its FIELD has loaded.
        assert_eq!(kinds(&[entry(8, 1, "REVIEW"), entry(9, 2, "UNPLAYED")]), ["load Q8", "load Q9"]);
        assert_eq!(
            kinds(&[entry(8, 1, "REVIEW"), entry(9, 2, "UNPLAYED"), entry(10, 1, "UNPLAYED")]),
            ["load Q9", "load Q10", "in play Q8"],
        );
        // The final comes with field 0 and may be placed on the FIELD of the MATCH in review.
        assert_eq!(kinds(&[entry(6, 1, "REVIEW"), entry(7, 0, "UNPLAYED")]), ["load Q7", "in play Q6"]);
    }

    #[test]
    fn negative_teams_outside_a_test_match_stay_unreadable() {
        let response = serde_json::json!({"matches":[{"matchName":"Q1","matchNumber":1,"field":1,
            "red":{"team1":-1,"team2":-2},"blue":{"team1":-3,"team2":-4}}]});
        assert!(active_loads(&response).is_empty());
    }

    #[test]
    fn a_playoff_match_load_reads_captain_and_first_pick() {
        // Exact shape served by FTC Live for M1 at the event (2026-11-28).
        let response = serde_json::json!({"matches":[{"matchName":"M1","matchNumber":1,"field":1,
            "red":{"seed":4,"captain":70112,"pick1":70109,"pick2":-1,"dq":false},
            "blue":{"seed":5,"captain":70108,"pick1":70111,"pick2":-1,"dq":false},
            "finished":false,"matchState":"UNPLAYED","time":1795883928425u64}]});
        let loads = active_loads(&response);
        assert_eq!(loads.len(), 1);
        match &loads[0] {
            SourceEvent::MatchLoad { field, label, teams } => {
                assert_eq!(*field, Some(1));
                assert_eq!(label, "M1");
                let teams: Vec<_> = teams.iter().map(|t| t.as_deref()).collect();
                assert_eq!(teams, [Some("70112"), Some("70109"), Some("70108"), Some("70111")]);
            }
            _ => panic!("expected a MatchLoad"),
        }
        // The final arrives with field 0 (seen at the event for M10): no FIELD, teams intact.
        let response = serde_json::json!({"matches":[{"matchName":"M10","matchNumber":10,"field":0,
            "red":{"seed":1,"captain":70103,"pick1":70104,"pick2":-1,"dq":false},
            "blue":{"seed":5,"captain":70108,"pick1":70111,"pick2":-1,"dq":false},
            "finished":false,"matchState":"UNPLAYED","time":1795883928425u64}]});
        match &active_loads(&response)[..] {
            [SourceEvent::MatchLoad { field: None, label, teams }] => {
                assert_eq!(label, "M10");
                assert_eq!(teams[0].as_deref(), Some("70103"));
                assert_eq!(teams[3].as_deref(), Some("70111"));
            }
            _ => panic!("expected one MatchLoad without FIELD"),
        }
    }
}

fn jittered(delay: Duration) -> Duration {
    let base = delay.as_millis() as u64;
    let min = (base - base / 5).max(1_000);
    let max = (base + base / 5).min(MAX_BACKOFF.as_millis() as u64);
    let offset = RandomState::new().hash_one(Instant::now()) % (max - min + 1);
    Duration::from_millis(min + offset)
}

pub(super) async fn run(
    config: FtcLiveConfig, nexus_times: NexusTimes, health: &Health, tx: &mpsc::Sender<SourceEvent>,
) {
    let mut adapter = match tokio::task::spawn_blocking(move || Adapter::new(config)).await {
        Ok(Ok(adapter)) => adapter.with_nexus(nexus_times),
        Ok(Err(detail)) => return health.set("ERROR", Some(detail)),
        Err(_) => return health.set("ERROR", Some("No se pudo iniciar FTC Live.")),
    };
    let initial = Duration::from_secs(1);
    let mut delay = initial;
    loop {
        match adapter.connect(health, tx).await {
            Ok(heard) => {
                health.set("ERROR", Some("Se cerró el WebSocket de FTC Live."));
                if heard {
                    delay = initial;
                }
            }
            Err(detail) => health.set("ERROR", Some(detail)),
        }
        sleep(jittered(delay)).await;
        delay = (delay * 2).min(MAX_BACKOFF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, routing::get};
    use serde_json::json;

    #[test]
    fn station_reads_nested_alliances_from_ftc_live_8() {
        // Shape returned by FTC Live v8.1.0 at the Regional (27-nov-2026).
        let entry = json!({"matchName":"P1","matchNumber":1,"field":1,
            "red":{"team1":70102,"team2":70112,"isTeam1Surrogate":false,"isTeam2Surrogate":false},
            "blue":{"team1":70113,"team2":0,"isTeam1Surrogate":false,"isTeam2Surrogate":false},
            "finished":false,"matchState":"UNPLAYED","time":0});
        assert_eq!(station(&entry, "red1", "redTeams", 0), Some(Some("70102".into())));
        assert_eq!(station(&entry, "red2", "redTeams", 1), Some(Some("70112".into())));
        assert_eq!(station(&entry, "blue1", "blueTeams", 0), Some(Some("70113".into())));
        assert_eq!(station(&entry, "blue2", "blueTeams", 1), Some(None));
        assert_eq!(station(&json!({"red":{}}), "red1", "redTeams", 0), None);
    }
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    #[tokio::test]
    async fn schedule_refresh_is_limited_to_one_get_per_ten_minutes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut adapter = Adapter::new(FtcLiveConfig {
            enabled: true,
            schedule: true,
            base_url: format!("http://{}", listener.local_addr().unwrap()),
            event_code: "test-event".into(),
            key_file: None,
        })
        .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let app = Router::new().route(
            "/api/v1/events/test-event/matches/",
            get(move || async move {
                observed.fetch_add(1, Ordering::Relaxed);
                Json(json!([{
                    "label": "Q1",
                    "times": {"scheduledStartTime": "2026-11-28T12:00:00-06:00"}
                }]))
            }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let now = Instant::now();
        let expected = SourceEvent::Schedule {
            matches: vec![ScheduledMatch {
                label: "Q1".into(),
                scheduled_ms: Some(1_795_888_800_000),
                estimated_ms: None,
                teams: Vec::new(),
            }],
            source: "FTC_LIVE".into(),
        };
        assert_eq!(adapter.refresh_schedule(now).await, Some(expected.clone()));
        assert_eq!(
            adapter
                .refresh_schedule(now + Duration::from_secs(599))
                .await,
            None
        );
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(
            adapter
                .refresh_schedule(now + Duration::from_secs(600))
                .await,
            Some(expected)
        );
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn the_time_of_the_next_match_is_asked_only_when_missing_and_with_budget_to_spare() {
        let adapter = |nexus: NexusTimes| Adapter::new(FtcLiveConfig {
            enabled: true,
            schedule: false,
            base_url: "http://127.0.0.1:9".into(),
            event_code: "test-event".into(),
            key_file: None,
        }).unwrap().with_nexus(nexus);
        let load = |label: &str| SourceEvent::MatchLoad { field: Some(1), label: label.into(), teams: Default::default() };
        let now = Instant::now();
        let ask = |adapter: &mut Adapter, now: Instant| -> Vec<u32> {
            std::iter::from_fn(|| adapter.next_lookup(now)).collect()
        };

        let mut alone = adapter(NexusTimes::default());
        alone.want_times(&load("Q9"), now);
        assert_eq!(ask(&mut alone, now), [9, 10]);
        alone.want_times(&load("Q10"), now);
        assert_eq!(ask(&mut alone, now), [11]);
        for label in ["Q10", "P3", "M2", "T-1"] { alone.want_times(&load(label), now); }
        assert_eq!(ask(&mut alone, now), [0u32; 0]);

        // Nexus has the times: no extra queries, even if it answers a few seconds later.
        let nexus = NexusTimes::expected();
        let mut with_nexus = adapter(nexus.clone());
        with_nexus.want_times(&load("Q9"), now);
        assert_eq!(ask(&mut with_nexus, now), [0u32; 0], "gives Nexus time to answer");
        let entry = |label: &str, scheduled_ms| ScheduledMatch { label: label.into(), scheduled_ms, estimated_ms: None, teams: vec![] };
        nexus.set(&[entry("Qualification 9", Some(1)), entry("Q10", Some(2)), entry("Q11", None)]);
        let later = now + Duration::from_secs(60);
        assert_eq!(ask(&mut with_nexus, later), [0u32; 0]);
        with_nexus.want_times(&load("Q10"), later);
        assert_eq!(ask(&mut with_nexus, later + Duration::from_secs(60)), [11], "Nexus has no time for Q11");

        // A busy or failing server is asked again with the next load; a MATCH it does not have, never.
        for (status, again) in [(429, true), (500, true), (404, false)] {
            let mut busy = adapter(NexusTimes::default());
            busy.want_times(&load("Q9"), now);
            assert_eq!(ask(&mut busy, now), [9, 10]);
            busy.finish_lookup(10, Err(HttpFailure::Status(StatusCode::from_u16(status).unwrap())));
            busy.want_times(&load("Q9"), now);
            assert_eq!(ask(&mut busy, now), if again { vec![10] } else { vec![] }, "{status}");
        }

        // Ten queries are kept for the loads.
        let mut busy = adapter(NexusTimes::default());
        for _ in 0..20 { busy.reserve_request(now).unwrap(); }
        busy.want_times(&load("Q9"), now);
        assert_eq!(ask(&mut busy, now), [9]);
        busy.want_times(&load("Q12"), now);
        assert_eq!(ask(&mut busy, now), [0u32; 0]);
    }

    #[tokio::test]
    async fn reqwest_upgrade_negotiates_a_tungstenite_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adapter = Adapter::new(FtcLiveConfig {
            enabled: true,
            schedule: false,
            base_url: format!("http://{}", listener.local_addr().unwrap()),
            event_code: "test-event".into(),
            key_file: None,
        })
        .unwrap();
        let exchange = async {
            let (stream, _) = listener.accept().await.unwrap();
            let mut server = accept_async(stream).await.unwrap();
            server.send(Message::text("pong")).await.unwrap();
        };
        let client = async {
            let mut stream = adapter.tls_websocket().await.unwrap();
            assert_eq!(stream.next().await.unwrap().unwrap(), Message::text("pong"));
        };
        // Exercise the HTTP/1.1 upgrade used for WSS without a private CA.
        timeout(Duration::from_secs(2), async {
            tokio::join!(exchange, client)
        })
        .await
        .unwrap();
    }
}
