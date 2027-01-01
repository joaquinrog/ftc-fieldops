use super::*;
use axum::{Router, extract::State, http::StatusCode, routing::get};
use futures_util::SinkExt;
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
    time::{Instant, sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, accept_async, accept_hdr_async,
    tungstenite::{Message, handshake::server},
};

const FIXTURE_KEY: &str = "synthetic-source-fixture";

fn scratch_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("fta-wp3-{}-{name}", std::process::id()))
}

struct FixtureFile {
    path: PathBuf,
}

impl FixtureFile {
    fn new(name: &str, contents: &str) -> Self {
        use std::io::Write;
        let path = scratch_path(name);
        crate::store::create_private_file(&path)
            .unwrap()
            .write_all(contents.as_bytes())
            .unwrap();
        Self { path }
    }

    fn key(name: &str) -> Self {
        Self::new(name, &format!(" {FIXTURE_KEY}\n"))
    }
}

impl Drop for FixtureFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

async fn listener() -> TcpListener {
    TcpListener::bind("127.0.0.1:0").await.unwrap()
}

async fn serve(listener: TcpListener, app: Router) {
    axum::serve(listener, app).await.unwrap();
}

fn ftc_config(addr: SocketAddr, key: Option<&FixtureFile>) -> SourcesConfig {
    SourcesConfig {
        ftclive: Some(FtcLiveConfig {
            enabled: true,
            schedule: false,
            base_url: format!("http://{addr}"),
            event_code: "test-event".into(),
            key_file: key.map(|key| key.path.display().to_string()),
        }),
        ..Default::default()
    }
}

fn nexus_config(addr: SocketAddr, key: &FixtureFile) -> SourcesConfig {
    SourcesConfig {
        nexus: Some(NexusConfig {
            enabled: true,
            base_url: Some(format!("http://{addr}/api/v1/")),
            event_key: "test-event".into(),
            key_file: key.path.display().to_string(),
            poll_seconds: Some(1),
        }),
        ..Default::default()
    }
}

/// Accepts the next WebSocket attempt. The initial `/matches/active/` GET
/// reaches the same listener; tests without a REST server drop it.
async fn accept_stream_attempt(listener: &TcpListener) -> TcpStream {
    loop {
        let (stream, _) = listener.accept().await.unwrap();
        let mut start = [0; 18];
        if matches!(stream.peek(&mut start).await, Ok(18) if &start == b"GET /api/v2/stream") {
            return stream;
        }
    }
}

async fn connect_ws(listener: &TcpListener) -> WebSocketStream<TcpStream> {
    accept_async(accept_stream_attempt(listener).await)
        .await
        .unwrap()
}

async fn wait_for(counter: &AtomicUsize, expected: usize) {
    timeout(Duration::from_secs(2), async {
        while counter.load(Ordering::SeqCst) < expected {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn ws_text(ws: &mut WebSocketStream<TcpStream>, text: &str) {
    ws.send(Message::text(text)).await.unwrap();
}

async fn match_message(ws: &mut WebSocketStream<TcpStream>, kind: &str, number: u32) {
    ws_text(
        ws,
        &json!({
            "updateType": kind,
            "payload": { "number": number, "field": 2, "shortName": format!("Q{number}") }
        })
        .to_string(),
    )
    .await;
}

async fn receive(rx: &mut mpsc::Receiver<SourceEvent>) -> SourceEvent {
    timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap()
}

async fn state(handle: &SourcesHandle, source: &str, expected: &str, wait: Duration) -> Value {
    timeout(wait, async {
        loop {
            let status = handle.status()[source].clone();
            if status["state"] == expected {
                return status;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("expected {source} {expected}, got {}", handle.status()))
}

#[tokio::test]
async fn ftc_load_uses_one_get_and_transitions_use_only_websocket() {
    let listener = listener().await;
    let key = FixtureFile::key("ftc-key");
    let calls = Arc::new(AtomicUsize::new(0));
    let extra_gets = Arc::new(AtomicUsize::new(0));
    let observed_extra = extra_gets.clone();
    let app = Router::new()
        .route(
            "/api/v1/events/test-event/matches/active/",
            get(
                |State(calls): State<Arc<AtomicUsize>>, headers: axum::http::HeaderMap| async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    assert!(headers["authorization"] == FIXTURE_KEY);
                    axum::Json(json!({"matches": [
                        {"matchNumber": 9, "field": 1, "matchName": "Q9",
                         "red1": 22, "red2": 23, "blue1": 24, "blue2": 25},
                        {"matchNumber": 9, "field": 2, "matchName": "Q9",
                         "red1": 70101, "red2": "70102", "blue1": 70103, "blue2": "70104"}
                    ]}))
                },
            ),
        )
        .route(
            "/api/v1/events/test-event/matches/",
            get(move || async move {
                observed_extra.fetch_add(1, Ordering::SeqCst);
                axum::Json(json!({"matches": []}))
            }),
        )
        .with_state(calls.clone());
    let config = parse_config(&json!({"ftclive": {
        "enabled": true, "base_url": format!("http://{}", listener.local_addr().unwrap()),
        "event_code": "test-event", "key_file": key.path
    }}).to_string());
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(config, tx);
    let stream = listener.accept().await.unwrap().0;
    let mut ws = accept_hdr_async(stream, |request: &server::Request, response| {
        assert_eq!(request.uri(), "/api/v2/stream/?code=test-event");
        assert!(request.headers()["authorization"] == FIXTURE_KEY);
        Ok(response)
    })
    .await
    .unwrap();
    tokio::spawn(serve(listener, app));

    // The initial GET at connect loads both FIELDs before any WebSocket message.
    assert_eq!(
        receive(&mut rx).await,
        SourceEvent::MatchLoad {
            field: Some(1),
            label: "Q9".into(),
            teams: ["22", "23", "24", "25"].map(|team| Some(team.into()))
        }
    );
    assert_eq!(
        receive(&mut rx).await,
        SourceEvent::MatchLoad {
            field: Some(2),
            label: "Q9".into(),
            teams: ["70101", "70102", "70103", "70104"].map(|team| Some(team.into()))
        }
    );
    match_message(&mut ws, "MATCH_LOAD", 9).await;
    assert_eq!(
        receive(&mut rx).await,
        SourceEvent::MatchLoad {
            field: Some(2),
            label: "Q9".into(),
            teams: ["70101", "70102", "70103", "70104"].map(|team| Some(team.into()))
        }
    );
    const START_MS: i64 = 1_795_888_800_123;
    for (update, state, input_time, expected_time) in [
        (
            "MATCH_START",
            "STARTED",
            Some(json!(START_MS)),
            Some(START_MS),
        ),
        ("MATCH_ABORT", "ABORTED", None, None),
        (
            "MATCH_COMMIT",
            "COMMITTED",
            Some(json!({"invalid": true})),
            None,
        ),
        (
            "MATCH_POST",
            "POSTED",
            Some(json!((START_MS + 158_000).to_string())),
            Some(START_MS + 158_000),
        ),
    ] {
        let mut update = json!({
            "updateType": update,
            "payload": {"number": 9, "field": 2, "shortName": "Q9"}
        });
        if let Some(time) = input_time {
            update["updateTime"] = time;
        }
        ws_text(&mut ws, &update.to_string()).await;
        assert_eq!(
            serde_json::to_value(receive(&mut rx).await).unwrap(),
            json!({"MatchState": {"field": 2, "label": "Q9", "state": state, "at_ms": expected_time}})
        );
    }
    state(&handle, "ftclive", "OK", Duration::from_secs(1)).await;
    // One initial GET at connect plus one for the MATCH_LOAD.
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(extra_gets.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn ftc_schedule_waits_for_websocket_and_shares_match_load_budget() {
    let listener = listener().await;
    let key = FixtureFile::key("ftc-schedule");
    let config = parse_config(&json!({"ftclive": {
        "enabled": true, "base_url": format!("http://{}", listener.local_addr().unwrap()),
        "event_code": "test-event", "key_file": key.path, "schedule": true
    }}).to_string());
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(config, tx);
    let mut ws = connect_ws(&listener).await;
    let schedule_calls = Arc::new(AtomicUsize::new(0));
    let load_calls = Arc::new(AtomicUsize::new(0));
    let seen_schedule = schedule_calls.clone();
    let seen_load = load_calls.clone();
    let app = Router::new()
        .route(
            "/api/v1/events/test-event/matches/",
            get(move |headers: axum::http::HeaderMap| async move {
                assert!(headers["authorization"] == FIXTURE_KEY);
                seen_schedule.fetch_add(1, Ordering::SeqCst);
                axum::Json(json!({"matches": [
                    {"matchName": "Q9", "scheduledStartTime": 1795888800123_i64},
                    {"shortName": "Q10", "scheduledTime": "2026-11-28T18:00:00.456Z"},
                    {"label": "Q11", "actualStartTime": 1795888800123_i64},
                    {"label": "Q12", "scheduledStartTime": "18:00"}
                ]}))
            }),
        )
        .route(
            "/api/v1/events/test-event/matches/active/",
            get(move || async move {
                seen_load.fetch_add(1, Ordering::SeqCst);
                axum::Json(json!({"matches": [{
                    "matchNumber": 9, "field": 2, "matchName": "Q9",
                    "red1": 70101, "red2": 70102, "blue1": 70103, "blue2": 70104
                }]}))
            }),
        );
    tokio::spawn(serve(listener, app));

    assert_eq!(
        serde_json::to_value(receive(&mut rx).await).unwrap(),
        json!({"Schedule": {"source": "FTC_LIVE", "matches": [
            {"label":"Q9","scheduled_ms":1795888800123_i64,"estimated_ms":null},
            {"label":"Q10","scheduled_ms":1795888800456_i64,"estimated_ms":null},
            {"label":"Q11","scheduled_ms":null,"estimated_ms":null},
            {"label":"Q12","scheduled_ms":null,"estimated_ms":null}
        ]}})
    );
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::MatchLoad { label, .. } if label == "Q9"
    ));
    // Initial GET + schedule + 28 MATCH_LOADs use the 30 requests of the window.
    for _ in 0..28 {
        match_message(&mut ws, "MATCH_LOAD", 9).await;
        assert!(matches!(
            receive(&mut rx).await,
            SourceEvent::MatchLoad { .. }
        ));
    }
    match_message(&mut ws, "MATCH_LOAD", 9).await;
    match_message(&mut ws, "MATCH_START", 9).await;
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::MatchState { .. }
    ));
    assert!(
        handle.status()["ftclive"]["detail"]
            .as_str()
            .unwrap()
            .contains("límite")
    );
    assert_eq!(load_calls.load(Ordering::SeqCst), 29);
    assert_eq!(schedule_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn ftc_schedule_reports_missing_times_without_emitting_an_event() {
    let listener = listener().await;
    let config = parse_config(&json!({"ftclive": {
        "enabled": true, "base_url": format!("http://{}", listener.local_addr().unwrap()),
        "event_code": "test-event", "schedule": true
    }}).to_string());
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(config, tx);
    let mut ws = connect_ws(&listener).await;
    let app = Router::new().route(
        "/api/v1/events/test-event/matches/",
        get(|| async {
            axum::Json(
                json!({"matches": [{"matchName": "Q1", "actualStartTime": 1795888800123_i64}]}),
            )
        }),
    );
    tokio::spawn(serve(listener, app));

    timeout(Duration::from_secs(2), async {
        loop {
            if handle.status()["ftclive"]["detail"] == "FTC Live no trae horario" {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    match_message(&mut ws, "MATCH_START", 9).await;
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::MatchState { .. }
    ));
    assert_eq!(
        handle.status()["ftclive"]["detail"],
        "FTC Live no trae horario"
    );
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn ftc_falls_back_on_the_next_load_without_retrying_the_first() {
    let listener = listener().await;
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(ftc_config(listener.local_addr().unwrap(), None), tx);
    let mut ws = connect_ws(&listener).await;
    let active_calls = Arc::new(AtomicUsize::new(0));
    let number_calls = Arc::new(AtomicUsize::new(0));
    let observed_active = active_calls.clone();
    let observed_number = number_calls.clone();
    let app = Router::new()
        .route(
            "/api/v1/events/test-event/matches/active/",
            get(move || async move {
                observed_active.fetch_add(1, Ordering::SeqCst);
                StatusCode::NOT_FOUND
            }),
        )
        .route(
            "/api/v1/events/test-event/matches/10/",
            get(move || async move {
                observed_number.fetch_add(1, Ordering::SeqCst);
                axum::Json(json!({"matchNumber": 10, "field": 2, "matchName": "Q10",
                             "red1": 70101, "red2": 70102, "blue1": 70103, "blue2": 70104}))
            }),
        );
    tokio::spawn(serve(listener, app));
    // A 404 on the initial GET is skipped and does not switch to numbered lookups.
    wait_for(&active_calls, 1).await;
    match_message(&mut ws, "MATCH_LOAD", 9).await;
    match_message(&mut ws, "MATCH_START", 9).await;
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::MatchState { .. }
    ));
    assert!(handle.status()["ftclive"]["detail"].is_string());
    assert_eq!(active_calls.load(Ordering::SeqCst), 2);
    assert_eq!(number_calls.load(Ordering::SeqCst), 0);

    match_message(&mut ws, "MATCH_LOAD", 10).await;
    assert!(
        matches!(receive(&mut rx).await, SourceEvent::MatchLoad { label, .. } if label == "Q10")
    );
    assert_eq!(active_calls.load(Ordering::SeqCst), 2);
    assert_eq!(number_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn ftc_rejects_unknown_slots_and_observes_the_five_minute_budget() {
    let listener = listener().await;
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(ftc_config(listener.local_addr().unwrap(), None), tx);
    let mut ws = connect_ws(&listener).await;
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .route(
            "/api/v1/events/test-event/matches/active/",
            get(|State(calls): State<Arc<AtomicUsize>>| async move {
                let call = calls.fetch_add(1, Ordering::SeqCst);
                let mut entry = json!({
                    "matchNumber": 9, "field": 2, "matchName": "Q9",
                    "red1": 70101, "red2": null, "blue1": 70103
                });
                // Call 0 is the initial GET, call 1 the first MATCH_LOAD: both lack blue2.
                if call > 1 {
                    entry["blue2"] = json!(70104);
                }
                axum::Json(json!({"matches": [entry]}))
            }),
        )
        .with_state(calls.clone());
    tokio::spawn(serve(listener, app));

    wait_for(&calls, 1).await;
    match_message(&mut ws, "MATCH_LOAD", 9).await;
    match_message(&mut ws, "MATCH_START", 9).await;
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::MatchState { .. }
    ));
    assert!(handle.status()["ftclive"]["detail"].is_string());

    // Two more queries went to the times of Q9 and Q10 (this server has none).
    for _ in 2..28 {
        match_message(&mut ws, "MATCH_LOAD", 9).await;
        assert_eq!(
            receive(&mut rx).await,
            SourceEvent::MatchLoad {
                field: Some(2),
                label: "Q9".into(),
                teams: [
                    Some("70101".into()),
                    None,
                    Some("70103".into()),
                    Some("70104".into())
                ]
            }
        );
    }
    match_message(&mut ws, "MATCH_LOAD", 9).await;
    match_message(&mut ws, "MATCH_POST", 9).await;
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::MatchState { .. }
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 28);
}

#[tokio::test]
async fn ftc_initial_load_shows_the_active_match_before_any_websocket_message() {
    let listener = listener().await;
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(ftc_config(listener.local_addr().unwrap(), None), tx);
    let _ws = connect_ws(&listener).await;
    // Shape returned by FTC Live 8.1.0 at the venue.
    let app = Router::new().route(
        "/api/v1/events/test-event/matches/active/",
        get(|| async {
            axum::Json(json!({"matches": [
                {"matchName": "P2", "matchNumber": 2, "field": 2,
                 "red": {"team1": 70110, "team2": 70105, "isTeam1Surrogate": false, "isTeam2Surrogate": false},
                 "blue": {"team1": 70106, "team2": 70107, "isTeam1Surrogate": false, "isTeam2Surrogate": false},
                 "finished": false, "matchState": "REVIEW", "time": 0},
                {"matchName": "P3", "field": 1, "red": {"team1": "x"}, "blue": {}}
            ]}))
        }),
    );
    tokio::spawn(serve(listener, app));

    assert_eq!(
        receive(&mut rx).await,
        SourceEvent::MatchLoad {
            field: Some(2),
            label: "P2".into(),
            teams: ["70110", "70105", "70106", "70107"].map(|team| Some(team.into()))
        }
    );
    // The unreadable P3 entry is skipped on its own and nothing else is emitted.
    sleep(Duration::from_millis(100)).await;
    assert!(rx.try_recv().is_err());
    assert_eq!(handle.status()["ftclive"]["state"], "STALE");
}

#[tokio::test]
async fn ftc_initial_load_failure_or_empty_list_keeps_the_session() {
    for initial in [StatusCode::NOT_FOUND, StatusCode::OK] {
        let listener = listener().await;
        let (tx, mut rx) = mpsc::channel(8);
        let handle = spawn(ftc_config(listener.local_addr().unwrap(), None), tx);
        let mut ws = connect_ws(&listener).await;
        let calls = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route(
                "/api/v1/events/test-event/matches/active/",
                get(move |State(calls): State<Arc<AtomicUsize>>| async move {
                    if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                        return (initial, axum::Json(json!({"matches": []})));
                    }
                    (StatusCode::OK, axum::Json(json!({"matches": [{
                        "matchNumber": 3, "field": 2, "matchName": "Q3",
                        "red1": 70101, "red2": 70102, "blue1": 70103, "blue2": 70104
                    }]})))
                }),
            )
            .with_state(calls.clone());
        tokio::spawn(serve(listener, app));

        wait_for(&calls, 1).await;
        sleep(Duration::from_millis(100)).await;
        assert!(rx.try_recv().is_err(), "initial {initial} emitted an event");
        // The active lookup is still preferred: the next MATCH_LOAD uses it.
        match_message(&mut ws, "MATCH_LOAD", 3).await;
        assert_eq!(
            receive(&mut rx).await,
            SourceEvent::MatchLoad {
                field: Some(2),
                label: "Q3".into(),
                teams: ["70101", "70102", "70103", "70104"].map(|team| Some(team.into()))
            }
        );
        state(&handle, "ftclive", "OK", Duration::from_secs(1)).await;
        assert_eq!(handle.status()["ftclive"]["detail"], Value::Null);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}

/// FTC Live for a whole session: `/matches/active/` always lists `matches`; every WebSocket the
/// app opens is handed to the test.
async fn fake_ftc_live(
    listener: TcpListener,
    matches: Value,
    sockets: mpsc::Sender<WebSocketStream<TcpStream>>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = json!({ "matches": matches }).to_string();
    loop {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut start = [0; 18];
        if matches!(stream.peek(&mut start).await, Ok(18) if &start == b"GET /api/v2/stream") {
            let socket = accept_async(stream).await.unwrap();
            if sockets.send(socket).await.is_err() {
                return;
            }
            continue;
        }
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(stream.read_u8().await.unwrap());
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all((head + &body).as_bytes()).await.unwrap();
    }
}

#[tokio::test]
async fn ftc_reconnect_with_a_match_in_play_and_the_next_loaded_keeps_both() {
    use crate::{domain::Action, store::Store};

    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // As at the event (2026-12-19 16:37): the connection drops with Q28 in play and Q29 loaded.
    let folder = Folder(scratch_path("reconnect"));
    let mut store = Store::open(&folder.0, "demo").unwrap();
    let key = std::fs::read_to_string(folder.0.join("demo.operator-key")).unwrap();
    let fta = store.actor(key.trim()).unwrap();
    let mut requests = 0;
    let mut act = |store: &mut Store, kind: &str, event: Option<&str>, revision: Option<u64>, data: Value| {
        requests += 1;
        let request_id = format!("request-{requests}");
        let action = Action { kind: kind.into(), event: event.map(str::to_owned), revision, request_id, data };
        store.action(&fta, key.trim(), action).unwrap()
    };
    let created = act(&mut store, "create", None, None, json!({
        "name": "Demo", "season": "BIOBUZZ", "timezone": "America/Monterrey"
    }));
    let id = created["event"].as_str().unwrap().to_owned();
    act(&mut store, "field", Some(&id), Some(0), json!({"name": "FIELD 1"}));

    let entry = |number: u32| {
        json!({
            "matchName": format!("Q{number}"), "matchNumber": number, "field": 1,
            "red": {"team1": 70077 + number, "team2": 70102}, "blue": {"team1": 70103, "team2": 70104}
        })
    };
    let listener = listener().await;
    let config = ftc_config(listener.local_addr().unwrap(), None);
    let (sockets, mut connections) = mpsc::channel(2);
    tokio::spawn(fake_ftc_live(listener, json!([entry(28), entry(29)]), sockets));
    let store = Arc::new(std::sync::Mutex::new(store));
    let (tx, rx) = mpsc::channel(8);
    let _handle = spawn(config, tx);
    let changes = Arc::new(tokio::sync::watch::channel(0u64).0);
    tokio::spawn(crate::consume_sources(rx, store.clone(), Default::default(), changes, None));

    let snapshot = || serde_json::to_value(store.lock().unwrap().event(&id).unwrap()).unwrap();
    let until = async |what: &str, done: &dyn Fn(&Value) -> bool| {
        for _ in 0..300 {
            let event = snapshot();
            if done(&event["fields"][0]["attempts"]) {
                return event;
            }
            sleep(Duration::from_millis(10)).await;
        }
        panic!("{what}: {:#}", snapshot()["fields"][0]["attempts"]);
    };
    let notice = |kind: &str, time: i64| {
        json!({"updateType": kind, "updateTime": time,
               "payload": {"number": 28, "field": 1, "shortName": "Q28"}})
        .to_string()
    };

    // A laptop that joins late still gets both MATCHES, in order.
    let mut ws = connections.recv().await.unwrap();
    until("both MATCHES", &|a| a[0]["label"] == "Q28" && a[1]["label"] == "Q29").await;
    ws_text(&mut ws, &notice("MATCH_START", 1_796_500_000_000)).await;
    let event = until("Q28 in play", &|a| a[0]["match_state"] == "STARTED").await;
    let field = &event["fields"][0];
    act(&mut store.lock().unwrap(), "check_item", Some(&id), event["revision"].as_u64(), json!({
        "field": field["id"], "attempt": field["attempts"][1]["id"], "station": 0, "item": "cables", "state": "OK"
    }));
    let before = snapshot()["fields"][0].clone();

    drop(ws);
    let mut ws = timeout(Duration::from_secs(4), connections.recv()).await.unwrap().unwrap();
    // The list is read on connect; the START that follows proves it was already applied.
    sleep(Duration::from_millis(200)).await;
    assert_eq!(snapshot()["fields"][0], before, "the reconnect changed the FIELD");

    // Q28 was aborted while offline: it starts again and ends normally.
    ws_text(&mut ws, &notice("MATCH_START", 1_796_500_390_000)).await;
    until("Q28 starts over", &|a| a[0]["match_started_at"].as_str() > before["attempts"][0]["match_started_at"].as_str()).await;
    ws_text(&mut ws, &notice("MATCH_POST", 1_796_500_700_000)).await;
    let event = until("Q28 posted", &|a| a[0]["match_state"] == "POSTED").await;
    let attempts = event["fields"][0]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[1], before["attempts"][1]);
}

#[tokio::test]
async fn ftc_reconnects_with_backoff() {
    let listener = listener().await;
    let config = ftc_config(listener.local_addr().unwrap(), None);
    let (tx, _rx) = mpsc::channel(8);
    let handle = spawn(config, tx);
    let mut first = connect_ws(&listener).await;
    ws_text(&mut first, "pong").await;
    state(&handle, "ftclive", "OK", Duration::from_secs(2)).await;
    let dropped = Instant::now();
    drop(first);
    state(&handle, "ftclive", "ERROR", Duration::from_secs(1)).await;
    let failed = timeout(Duration::from_secs(2), accept_stream_attempt(&listener))
        .await
        .unwrap();
    assert!(dropped.elapsed() >= Duration::from_secs(1));
    let failed_at = Instant::now();
    drop(failed);
    state(&handle, "ftclive", "ERROR", Duration::from_secs(1)).await;
    let mut second = timeout(Duration::from_secs(4), connect_ws(&listener))
        .await
        .unwrap();
    assert!(failed_at.elapsed() >= Duration::from_millis(1600));
    ws_text(&mut second, "pong").await;
    state(&handle, "ftclive", "OK", Duration::from_secs(1)).await;
}

#[tokio::test]
async fn a_cut_starts_the_connection_time_over() {
    let health = Health::default();
    let hear = || health.observe(Duration::from_secs(30), "", None);
    assert_eq!(health.connected_since(), None);
    hear();
    let first = health.connected_since().expect("connected");
    sleep(Duration::from_millis(5)).await;
    hear();
    assert_eq!(health.connected_since(), Some(first), "more messages of the same connection");
    health.set("ERROR", None);
    assert_eq!(health.connected_since(), None);
    hear();
    assert!(health.connected_since() > Some(first));
}

#[tokio::test]
async fn ftc_silence_becomes_stale_and_pong_recovers() {
    let listener = listener().await;
    let config = ftc_config(listener.local_addr().unwrap(), None);
    let (tx, mut rx) = mpsc::channel(8);
    let handle = spawn(config, tx);
    let mut ws = connect_ws(&listener).await;
    ws_text(&mut ws, "pong").await;
    let ok = state(&handle, "ftclive", "OK", Duration::from_secs(2)).await;
    let stale = state(&handle, "ftclive", "STALE", Duration::from_secs(32)).await;
    assert_eq!(stale["as_of"], ok["as_of"]);
    assert!(rx.try_recv().is_err());
    ws_text(&mut ws, "pong").await;
    let recovered = state(&handle, "ftclive", "OK", Duration::from_secs(2)).await;
    assert_ne!(recovered["as_of"], ok["as_of"]);
}

#[tokio::test]
async fn nexus_reads_queue_and_inspection_then_times_out() {
    let listener = listener().await;
    let key = FixtureFile::key("nexus-key");
    let config = nexus_config(listener.local_addr().unwrap(), &key);
    let (tx, mut rx) = mpsc::channel(8);
    let mode = Arc::new(AtomicU8::new(0));
    let app = Router::new()
        .route(
            "/api/v1/event/test-event",
            get(
                |State(mode): State<Arc<AtomicU8>>, headers: axum::http::HeaderMap| async move {
                    assert!(headers["nexus-api-key"] == FIXTURE_KEY);
                    if mode.load(Ordering::SeqCst) == 1 {
                        std::future::pending::<()>().await;
                    }
                    axum::Json(json!({"nowQueuing": "Qualification 4", "matches": [
                        {"label": "Qualification 3", "status": "On deck"},
                        {"label": "Qualification 1", "status": "On field"},
                        {"label": "Qualification 5", "status": "Queuing soon"}
                    ]}))
                },
            ),
        )
        .route(
            "/api/v1/event/test-event/inspection",
            get(|headers: axum::http::HeaderMap| async move {
                assert!(headers["nexus-api-key"] == FIXTURE_KEY);
                axum::Json(json!({"70101": {"inspected": false}, "70104": {"inspected": true}}))
            }),
        )
        .with_state(mode.clone());
    tokio::spawn(serve(listener, app));
    let handle = spawn(config, tx);
    assert_eq!(
        receive(&mut rx).await,
        SourceEvent::Queue {
            now_queuing: Some("Qualification 4".into()),
            on_deck: vec!["Qualification 3".into()]
        }
    );
    assert_eq!(
        receive(&mut rx).await,
        SourceEvent::Inspection {
            uninspected: vec!["70101".into()]
        }
    );
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::Schedule { .. }
    ));
    let ok = state(&handle, "nexus", "OK", Duration::from_secs(1)).await;
    let timestamp = ok["as_of"].as_str().unwrap();
    assert!(timestamp.contains('T') && timestamp.ends_with('Z'));
    mode.store(1, Ordering::SeqCst);
    assert!(timeout(Duration::from_secs(1), rx.recv()).await.is_err());
    let stale = state(&handle, "nexus", "STALE", Duration::from_secs(62)).await;
    assert_eq!(stale["as_of"], ok["as_of"]);
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn nexus_schedule_carries_the_team_numbers_of_each_match() {
    let listener = listener().await;
    let key = FixtureFile::key("nexus-teams");
    let config = nexus_config(listener.local_addr().unwrap(), &key);
    let (tx, mut rx) = mpsc::channel(8);
    let app = Router::new()
        .route(
            "/api/v1/event/test-event",
            get(|| async {
                axum::Json(json!({"matches": [
                    {"label": "Qualification 1", "redTeams": ["70101", " 70109 "], "blueTeams": [70107, null, ""],
                     "times": {"scheduledStartTime": 1_795_824_000_000_i64}}
                ]}))
            }),
        )
        .route(
            "/api/v1/event/test-event/inspection",
            get(|| async { (StatusCode::NOT_FOUND, axum::Json(json!("Event has not started inspection in Nexus."))) }),
        );
    tokio::spawn(serve(listener, app));
    let handle = spawn(config, tx);
    assert!(matches!(receive(&mut rx).await, SourceEvent::Queue { .. }));
    assert_eq!(
        serde_json::to_value(receive(&mut rx).await).unwrap()["Schedule"]["matches"][0]["teams"],
        json!(["70101", "70109", "70107"])
    );
    state(&handle, "nexus", "OK", Duration::from_secs(1)).await;
}

#[tokio::test]
async fn nexus_keeps_schedule_when_inspection_has_not_started() {
    // Real FTC Nexus answers 404 "Event has not started inspection in Nexus." before inspection opens.
    let listener = listener().await;
    let key = FixtureFile::key("nexus-no-inspection");
    let config = nexus_config(listener.local_addr().unwrap(), &key);
    let (tx, mut rx) = mpsc::channel(8);
    let app = Router::new()
        .route(
            "/api/v1/event/test-event",
            get(|| async {
                axum::Json(json!({"matches": [
                    {"label": "Practice 1", "status": "Queuing soon", "times": {"scheduledStartTime": 1_795_824_000_000_i64}}
                ]}))
            }),
        )
        .route(
            "/api/v1/event/test-event/inspection",
            get(|| async { (StatusCode::NOT_FOUND, axum::Json(json!("Event has not started inspection in Nexus."))) }),
        );
    tokio::spawn(serve(listener, app));
    let handle = spawn(config, tx);
    assert!(matches!(receive(&mut rx).await, SourceEvent::Queue { .. }));
    assert_eq!(
        serde_json::to_value(receive(&mut rx).await).unwrap(),
        json!({"Schedule": {"source": "NEXUS", "matches": [
            {"label": "Practice 1", "scheduled_ms": 1_795_824_000_000_i64, "estimated_ms": null}
        ]}})
    );
    state(&handle, "nexus", "OK", Duration::from_secs(1)).await;
}

#[tokio::test]
async fn nexus_publishes_schedule_only_when_its_content_changes() {
    let listener = listener().await;
    let key = FixtureFile::key("nexus-schedule");
    let config = nexus_config(listener.local_addr().unwrap(), &key);
    let (tx, mut rx) = mpsc::channel(8);
    let calls = Arc::new(AtomicUsize::new(0));
    const START_MS: i64 = 1_795_888_800_123;
    let app = Router::new()
        .route(
            "/api/v1/event/test-event",
            get(|State(calls): State<Arc<AtomicUsize>>| async move {
                let poll = calls.fetch_add(1, Ordering::SeqCst);
                let matches = if poll >= 2 {
                    json!([])
                } else {
                    json!([
                        {"label": "Qualification 3", "status": if poll == 0 { "On deck" } else { "On field" },
                         "times": {"scheduledStartTime": START_MS, "estimatedStartTime": (START_MS + 60000).to_string()}},
                        {"label": "Qualification 4", "status": "Queuing soon",
                         "times": {"scheduledStartTime": null, "estimatedStartTime": 1.5}},
                        {"label": "Qualification 5", "status": null, "times": false},
                        {"label": "Qualification 6", "status": "Queuing soon"}
                    ])
                };
                axum::Json(json!({"matches": matches}))
            }),
        )
        .route(
            "/api/v1/event/test-event/inspection",
            get(|| async { axum::Json(json!({})) }),
        )
        .with_state(calls.clone());
    tokio::spawn(serve(listener, app));
    let _handle = spawn(config, tx);

    assert!(matches!(receive(&mut rx).await, SourceEvent::Queue { .. }));
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::Inspection { .. }
    ));
    assert_eq!(
        serde_json::to_value(receive(&mut rx).await).unwrap(),
        json!({"Schedule": {"source": "NEXUS", "matches": [
            {"label": "Qualification 3", "scheduled_ms": START_MS, "estimated_ms": START_MS + 60000},
            {"label": "Qualification 4", "scheduled_ms": null, "estimated_ms": null},
            {"label": "Qualification 5", "scheduled_ms": null, "estimated_ms": null},
            {"label": "Qualification 6", "scheduled_ms": null, "estimated_ms": null}
        ]}})
    );
    async fn next_poll(rx: &mut mpsc::Receiver<SourceEvent>) -> SourceEvent {
        timeout(Duration::from_secs(35), rx.recv())
            .await
            .unwrap()
            .unwrap()
    }
    assert_eq!(
        next_poll(&mut rx).await,
        SourceEvent::Queue {
            now_queuing: None,
            on_deck: vec![]
        }
    );
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::Inspection { .. }
    ));
    assert!(matches!(
        next_poll(&mut rx).await,
        SourceEvent::Queue { .. }
    ));
    assert!(matches!(
        receive(&mut rx).await,
        SourceEvent::Inspection { .. }
    ));
    assert_eq!(
        serde_json::to_value(receive(&mut rx).await).unwrap(),
        json!({"Schedule": {"source":"NEXUS", "matches": []}})
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn nexus_401_is_error_without_exposing_key() {
    let listener = listener().await;
    let key = FixtureFile::key("nexus-401");
    let config = nexus_config(listener.local_addr().unwrap(), &key);
    let (tx, mut rx) = mpsc::channel(8);
    let app = Router::new().fallback(get(|| async { (StatusCode::UNAUTHORIZED, FIXTURE_KEY) }));
    tokio::spawn(serve(listener, app));
    assert!(!format!("{config:?}").contains(FIXTURE_KEY));
    let handle = spawn(config, tx);
    let status = state(&handle, "nexus", "ERROR", Duration::from_secs(2)).await;
    assert!(!format!("{status:?}").contains(FIXTURE_KEY));
    assert!(!handle.status().to_string().contains(FIXTURE_KEY));
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn missing_and_disabled_config_stay_off_without_network() {
    let listener = listener().await;
    let key = FixtureFile::key("disabled-key");
    let addr = listener.local_addr().unwrap();
    let mut config = ftc_config(addr, Some(&key));
    config.ftclive.as_mut().unwrap().enabled = false;
    config.nexus = nexus_config(addr, &key).nexus;
    config.nexus.as_mut().unwrap().enabled = false;
    for config in [config, load_config(&scratch_path("missing"))] {
        let (tx, _rx) = mpsc::channel(8);
        let handle = spawn(config, tx);
        for source in ["ftclive", "nexus"] {
            assert_eq!(
                handle.status()[source],
                json!({"state": "OFF", "as_of": null, "detail": null})
            );
        }
    }
    assert!(
        timeout(Duration::from_millis(150), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_broken_config_says_what_is_wrong_without_showing_its_contents() {
    let status = |contents: &str| {
        let file = FixtureFile::new("broken-config", contents);
        let (tx, _rx) = mpsc::channel(8);
        spawn(load_config(&file.path), tx).status()
    };
    // A missing comma: neither source can start.
    let broken = status(&format!("{{\n  \"ftclive\": {{\"enabled\": true}}\n  \"nexus\": \"{FIXTURE_KEY}\"\n}}"));
    for source in ["ftclive", "nexus"] {
        assert_eq!(broken[source]["state"], "ERROR", "{broken}");
        assert_eq!(broken[source]["detail"], "sources.json está mal escrito en la línea 3.");
    }
    // One bad section does not turn the other one off.
    let partial = status(
        r#"{"ftclive": {"enabled": true, "base_url": "http://127.0.0.1:9", "event_code": "test"},
            "nexus": {"enabled": true, "key_file": "x"}}"#,
    );
    assert_eq!(partial["ftclive"]["state"], "STALE");
    assert_eq!(partial["nexus"]["state"], "ERROR");
    assert_eq!(partial["nexus"]["detail"], "Falta «event_key» en sources.json.");
    let wrong_type = status(&format!(r#"{{"nexus": {{"enabled": "{FIXTURE_KEY}", "event_key": "a", "key_file": "b"}}}}"#));
    assert_eq!(wrong_type["ftclive"]["state"], "OFF");
    assert_eq!(wrong_type["nexus"]["detail"], "Un dato de esta fuente no es válido en sources.json.");
    let list = status("[]");
    assert_eq!((&list["ftclive"]["state"], &list["nexus"]["state"]), (&"ERROR".into(), &"ERROR".into()));
    assert!(!format!("{broken}{partial}{wrong_type}").contains(FIXTURE_KEY));
}

/// FTC Live with the numbered lookup: `matches/{n}/` answers with the time of Q1..Q40, as v8.1.0 does.
async fn numbered_ftc_live(listener: TcpListener, asked: Arc<std::sync::Mutex<Vec<String>>>) {
    let entry = |number: u32| {
        json!({"matchName": format!("Q{number}"), "matchNumber": number, "field": 2,
               "red": {"team1": 70101, "team2": 70102}, "blue": {"team1": 70103, "team2": 70104},
               "finished": false, "matchState": "UNPLAYED", "time": 0})
    };
    let app = Router::new().route(
        "/api/v1/events/test-event/matches/{segment}/",
        get(move |axum::extract::Path(segment): axum::extract::Path<String>| async move {
            asked.lock().unwrap().push(segment.clone());
            match segment.parse::<u32>() {
                Err(_) => (StatusCode::OK, axum::Json(json!({"matches": (1..=40).map(entry).collect::<Vec<_>>()}))),
                Ok(number) if number <= 40 => (StatusCode::OK, axum::Json(json!({
                    "matchBrief": entry(number), "startTime": -1, "resultPostedTime": -1,
                    "scheduledTime": 1_798_651_200_000_i64 + i64::from(number) * 480_000,
                }))),
                Ok(_) => (StatusCode::NOT_FOUND, axum::Json(json!({}))),
            }
        }),
    );
    serve(listener, app).await;
}

#[tokio::test]
async fn without_nexus_the_time_of_the_next_match_arrives_before_it_is_loaded() {
    let listener = listener().await;
    let (tx, mut rx) = mpsc::channel(256);
    let _handle = spawn(ftc_config(listener.local_addr().unwrap(), None), tx);
    let mut ws = connect_ws(&listener).await;
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    tokio::spawn(numbered_ftc_live(listener, asked.clone()));
    // Skip the initial list: this test follows the notices.
    sleep(Duration::from_millis(300)).await;
    while rx.try_recv().is_ok() {}
    asked.lock().unwrap().clear();

    let mut next_schedule = async |ws: &mut WebSocketStream<TcpStream>, number: u32, wanted: &[&str]| {
        match_message(ws, "MATCH_LOAD", number).await;
        assert!(matches!(receive(&mut rx).await, SourceEvent::MatchLoad { .. }), "the MATCH goes first");
        loop {
            let SourceEvent::Schedule { matches, source } = receive(&mut rx).await else { panic!("expected a schedule") };
            assert_eq!(source, "FTC_LIVE");
            let known: Vec<_> = matches.iter().filter(|m| m.scheduled_ms.is_some()).map(|m| m.label.as_str()).collect();
            if wanted.iter().all(|label| known.contains(label)) {
                return matches.iter().find(|m| m.label == wanted[wanted.len() - 1]).unwrap().scheduled_ms;
            }
        }
    };
    // The first load needs its own time and the next one's; after that, one more query per load.
    assert_eq!(next_schedule(&mut ws, 9, &["Q9", "Q10"]).await, Some(1_798_651_200_000 + 10 * 480_000));
    assert_eq!(next_schedule(&mut ws, 10, &["Q9", "Q10", "Q11"]).await, Some(1_798_651_200_000 + 11 * 480_000));
    assert_eq!(*asked.lock().unwrap(), ["active", "9", "10", "active", "11"]);
}
