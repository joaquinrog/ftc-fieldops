# Contract · FTC FieldOps API v2 (first named Ready Check; fixed 27-nov-2026)

The contract between the server and the web interface. Example data: `tests/fixtures/event-v2.json`. [Leer en español](api-contract.es.md).
Code is in English; the interface is in Spanish and English (`web/i18n.js`), and FIRST terms stay in English: FIELD, MATCH, Head Referee, etc. The server sends its texts in Spanish and the interface translates them.

## 1. Roles and access
| Role (JSON) | Who | Can do |
|---|---|---|
| `FTA` | operator | everything |
| `FTAA` | FTA Assistant tablet | `check_item`, `session_check`, `station_issue`, `observe`, `resolve`, `ownership` (only if delegate of that FIELD, as today; otherwise **403 "No estás asignado a este FIELD…"**) |
| `HR` | Head Referee (new) | `ownership` with `action` ∈ {`RETURN_ACCEPTED`,`RETURN_DECLINED`} only |
| `CSA` | as today | `observe` |
| `VIEWER` | FIELD monitors | read only |

- Every key is 64 hex chars, sent as `Authorization: Bearer <key>`. Keys are per person, scoped to one event, revocable (`revoke`, existing).
- QR login: URL `http://<host>:<port>/#k=<key>`. The web app reads `#k=`, stores it in `localStorage["fta.key"]`, then removes the fragment with `history.replaceState`. Fallback: paste the key in a field.
- `GET /api/v1/qr/{user}` (FTA only) → `image/svg+xml` QR of that URL. The key is recomputed as today's invitation: `hash("fta invitation:{operator_key}:{request_id}")`, where `request_id` is the one in the `audit` row (`kind='user'`) that created that user. Revoked user → 404. Origin used in the URL = the server's configured origin.

## 2. Server start and network (ADR-002)
`fieldops DIR PORT demo|real [ORIGIN]` where ORIGIN may now be `http://<lan-ip>:<port>` (HTTP allowed) or `https://…` (as before).
- With ORIGIN `http://IP:PORT`, the server binds to that IP (not 0.0.0.0); without ORIGIN, `127.0.0.1` as today.
- Host/Origin guard stays (Host must equal the origin authority; POST must carry the matching Origin).
- Sources config: `DIR/sources.json` (see `src/sources/mod.rs::SourcesConfig`). Missing → OFF.

## 3. Routes
| Route | Serves |
|---|---|
| `/`, `/t`, `/fs`, `/monitor`, `/monitor/{field_id}` | `web/index.html` (SPA; JS routes by `location.pathname`) |
| `/app.js`, `/style.css` | `web/app.js`, `web/style.css` |
| `/fonts/{name}.woff2` | `web/fonts/` (only: `geist-sans-400`, `geist-sans-500`, `geist-sans-600`, `commit-mono-400`, `commit-mono-500`) |
| `GET /api/v1/session` | as today + `role` may be `HR` |
| `GET /api/v1/events` | as today |
| `GET /api/v1/event/{id}?since=R:E` | snapshot v2 (§4); **304 Not Modified, empty body** when `revision == R` and `external_revision == E` (§7) |
| `POST /api/v1/action` | §5 |
| `GET /api/v1/qr/{user}` | §1 |
| `GET /api/v1/cycle/{id}` | §10, FTA only |
| `GET /api/v1/users`, `/health`, `/bundle`, `/export`, `/profiles` | as today |

The web layer is exactly these files: `web/index.html`, `web/app.js`, `web/style.css`, `web/fonts/*.woff2` (the 5 above). No other files, no build step, no CDN, no inline `<script>`/`<style>`/`style=""` (CSP `default-src 'self'`). Setting `el.style.x` from JS is fine.

## 4. Snapshot `GET /api/v1/event/{id}` (schema_version 2)
Everything marked *derived* is computed by the server at read time (`Event::view`), never stored.
```jsonc
{
  "schema_version": 2,
  "mode": "DEMO" | "REAL",
  "id": "…", "name": "…", "season": "…", "timezone": "America/Monterrey",
  "revision": 41,                 // stored event revision
  "external_revision": 7,         // derived: bumps when external status/queue/inspection changes
  "server_time": "2026-11-28T17:02:11.120Z",   // derived, for timers without clock skew
  "checklists": {                 // stored; editable by FTA via checklist_template
    "short": [{"id":"cables","label":"Cables, seguridad y sin enredos","detail":"…"|null,"ref":"…"|null}, …],
    "long":  [{"id":"field_reset","label":"FIELD reseteado","detail":null,"ref":null}, …]
  },
  "fields": [{
    "id": "f1", "name": "FIELD 1",
    "owner": "UNKNOWN" | "FTA" | "HEAD_REFEREE",
    "return_requested": false,
    "hr_previous_match": false,                            // derived; see 9.6
    "delegate": {"id":"…","name":"Ana","role":"FTAA"} | null,
    "banner": "UNKNOWN" | "FTA_OWNS" | "LISTO_PARA_HANDOFF" | "HR_OWNS" | "RETURN_REQ",   // derived
    "alliances": {"red": "READY" | "PENDING", "blue": "READY" | "PENDING"},             // derived
    "session_check": {            // stored; LONG checklist per FIELD
      "items": [{"id":"field_reset","label":"…","state":"OK"|"NA"|"PENDING"}],
      "complete": false,          // derived: all OK/NA
      "done_by": "Ana" | null, "at": "…" | null
    },
    "current": {                  // = last attempt, or null if none
      "id": "…", "label": "Q12", "source": "MANUAL" | "FTC_LIVE",
      "created_at": "…",
      "match_state": null | "STARTED" | "ABORTED" | "COMMITTED" | "POSTED",
      "stations": [               // always 4, order RED 1, RED 2, BLUE 1, BLUE 2
        {
          "station": "RED 1",     // derived label
          "team": "70101" | null,
          "items": [{"id":"cables","label":"…","state":"OK"|"NA"|"PENDING"}],  // one per short-checklist item
          "status": "READY" | "PENDING" | "ISSUE" | "NO_PARTICIPA",          // derived (§4.1)
          "first_pending": "LEDs Control y Expansion Hub" | null,             // derived: label of first PENDING item
          "issue_since": "…" | null,  // derived: opened_at of the open issue on this station
          "issue": {"category":"CSA","text":"DS no ve al RC"} | null,  // derived: open issue on this station; shown to every role
          "alerts": ["FIRST_TIME","UNINSPECTED","NOTE","TRIAGE_LONG"],        // derived (§4.2)
          "notes": [{"at":"…","text":"…"}],   // derived: scratch notes tagged with this team; omitted for VIEWER/HR
          "bypass": false          // stored
        }, …
      ]
    },
    "issues": [ … ]               // VIEWER/HR: without observations/nexus_ref
  }],
  "external": {                   // derived from SourcesHandle
    "ftclive": {"state":"OK"|"STALE"|"OFF"|"ERROR","as_of":"…"|null,"detail":null},
    "nexus":   {"state":"…","as_of":null,"detail":null,
                "now_queuing": "Q14" | null, "on_deck": ["Q15"]}
  },
  "scratch": [ … ]                // FTA only; each note may carry "team"
}
```
`attempts[]` history is no longer sent to clients (only `current`); export still has everything.

### 4.1 Station status (derived, first match wins)
1. `bypass == true` or `team == null` → `NO_PARTICIPA`
2. open issue on this attempt+station → `ISSUE`
3. all items `OK` or `NA` → `READY`
4. else `PENDING`

Alliance `READY` when both its stations ∈ {READY, NO_PARTICIPA}.
Banner: owner `HEAD_REFEREE` → `RETURN_REQ` if `return_requested` else `HR_OWNS`; owner `FTA` → `LISTO_PARA_HANDOFF` if both alliances READY (and `current` not null) else `FTA_OWNS`; owner `UNKNOWN` → `UNKNOWN`. **Informative only; no transition is automatic.**

### 4.2 Alerts (derived)
- `FIRST_TIME`: team not present in any earlier attempt of this event.
- `UNINSPECTED`: team in the latest Nexus `Inspection.uninspected` list (only when nexus state OK/STALE).
- `NOTE`: at least one scratch note tagged with this team.
- `TRIAGE_LONG`: open issue on this station for > 120 s (server_time − issue_since).

The UI also shows STALE on its own: if the last successful poll is > 5 s old, the monitor greys out and says **SIN CONEXIÓN · dato de hace N s**.

## 5. Actions `POST /api/v1/action`
Envelope unchanged: `{kind, event, revision, request_id, data}`; optimistic `revision` check and idempotency as today.
New/changed `kind`s:
| kind | data | rule |
|---|---|---|
| `attempt` | `{field, label, teams:[4], source?}` | as today; `source` defaults `MANUAL`; only the system actor may send `FTC_LIVE`. Items start as PENDING copies of the current short checklist. On reconnect the system actor adds `in_play: true` for a MATCH still in play while the next one is loaded: it is added only if missing, and never becomes `current`. |
| `check_item` | `{field, attempt, station:0-3, item, state:"OK"\|"NA"\|"PENDING"}` | attempt must be current else 409 |
| `station_issue` | `{field, attempt, station, category, text}` | creates an Issue (same as `exception` with a station). `category` ∈ `REINSPECTION` (RI) \| `FIELD_DAMAGE` \| `ELECTRICAL` \| `CSA` \| `OTHER`; `station` may be null only for `FIELD_DAMAGE`. Issue JSON gains `category` (v1 issues default `OTHER`). `resolve` closes it. |
| `station_bypass` | `{field, attempt, station, on:bool}` | FTA only. Records observation. |
| `session_check` | `{field, item, state}` | sets done_by/at when it becomes complete |
| `session_reset` | `{field}` | FTA or FIELD delegate: all long items back to PENDING (after a break) |
| `checklist_template` | `{short:[{id,label,detail?,ref?}], long:[…same]}` | FTA only; 1–12 items each, id `[a-z0-9_]{1,32}`, label ≤ 80, detail ≤ 800, ref ≤ 200. Applies to new attempts / next session_reset. |
| `scratch` | `{text, team?}` | `team` optional, ≤ 32 |
| `match_state` | `{field, label, state}` | system actor only (FTC Live) |
| `ownership` | as today | + HR role may send RETURN_ACCEPTED / RETURN_DECLINED |
`readiness` and `exception` keep working for v1 compatibility.

System actor: id `system:ftclive`, role FTA, never has a key; used only inside the server, through `Store::system_action`.

## 6. Sources interface
In `src/sources/mod.rs`:
`load_config(&Path) -> SourcesConfig`, `spawn(SourcesConfig, mpsc::Sender<SourceEvent>) -> SourcesHandle`, `SourcesHandle::status() -> Value`, plus `SourceEvent` variants as declared.
The server maps `field: Some(n)` → the event FIELD whose name ends in ` n` (e.g. "FIELD 1").

## 7. Sync
Clients poll every 1 s with `?since=<revision>:<external_revision>`; server answers 304 if both equal. (Format: `since=41:7`.)

## 8. Default checklist text (v2.1, 27-nov, from the FTA review)
Items carry `detail` (shown behind «+ Detalles») and `ref` (source). They are stored in Spanish; their English versions are in `web/i18n.js`. Defaults:
- short `cables` «Cables, seguridad y sin enredos» · detail: busca problemas obvios de seguridad, enredos o cables desconectados · ref: Field Operations Guide v26-27.1 p. 15, paso 5.
- short `hubs` «LEDs Control y Expansion Hub» · detail: OK = verde fijo con parpadeos azules cada ~5 s (n.º de parpadeos = dirección del Hub, de fábrica 2), en Control Hub y Expansion Hub si existe. No listo: azul fijo (espera comunicación con el DS; > 30 s ver troubleshooting), azul parpadeando (keep alive perdido), naranja parpadeando (batería < 7 V o Expansion Hub solo con USB). N/A solo si no aplica (p. ej. sin Expansion Hub: evalúa el Control Hub). · ref: Field Operations Guide v26-27.1 p. 15, paso 6; FTC Control System Troubleshooting Guide (2026-09-29) p. 70 «LED Blink Codes».
- short `preload` «Precarga» · detail: cuando aplica, confirmar que precargaron los scoring elements permitidos; N/A si el equipo no precarga · ref: Field Operations Guide v26-27.1 p. 15, paso 7.
- short `ds` «DS Readiness» · detail: botón INIT/Start con fondo verde y play blanco (DS app ≥ 11.0) si: 1) DS conectado a RC con el mismo número de equipo, 2) al menos un gamepad conectado y registrado, 3) OpMode seleccionado e inicializado, 4) timer de 30 s activado (solo autónomo). Sin la señal, revisar a mano gamepads, play y timer. · ref: Field Operations Guide v26-27.1 p. 16.
- long `displays` label changes to «Displays y tablets de scoring conectados» · detail: lo revisa el FTAA en el FIELD; el Scorekeeper se queda en su computadora cuidando el flujo.

## 9. v2.2 (27-nov) · Field Supervisor, MATCH flow, fallbacks, schedule, FTA tools
Everything below is additive; v2.1 clients keep working.

### 9.1 Role `FIELD_SUPERVISOR` (JSON `"FIELD_SUPERVISOR"`)
Can: `session_check`, `session_reset`, `field_reset`, `station_issue` only with `category: FIELD_DAMAGE` and `station: null`. Sees both FIELDs (no scratch, no notes). Cannot touch stations or ownership.

### 9.2 Sub-checklists (long checklist)
Template items may have `children: [{id,label,detail?,ref?}]` (0–10). In `session_check.items[]` each item may carry `children: [{id,label,state}]`.
- `session_check {field, item, child?, state}`: without `child`, sets the item **and all its children** to `state`; with `child`, sets that child, then the parent is derived: all children OK/NA → parent `OK` (or `NA` if all NA); any PENDING → parent `PENDING`.
- Default long items (ids stable): `field_reset_session` «FIELD montado y reseteado» (children = the reset A–E below), `no_maintenance` «Sin mantenimiento pendiente» (children: `hives_calibrated` «HIVES calibradas (Field Acceptance Checklist 2.2–2.7)», `flowers_height` «FLOWERS a 21.5 ± 0.25 in del piso», `no_damage` «Ningún componente dañado o flojo»), `elements` «Scoring elements completos» (children: `pollen_count` «POLLEN completo (FLOWERS, ALLIANCE AREAS, GARDENS)», `nectar_count` «NECTAR: 5 por bandeja + 3 por HIVE»), `apriltags`, `displays`, `ftaa_present` as v2.1. Every long item gets `detail`/`ref`.
  (Renamed: old `field_reset` long id → `field_reset_session`; v1/v2.1 snapshots keep their stored items.)

### 9.3 Per-MATCH Field Reset (Field Supervisor)
Template `checklists.reset: [{id,label,detail,ref}]` default from Field Reset Guide BIOBUZZ v26-27.1 (ref «Field Reset Guide BIOBUZZ v26-27.1»):
`a_flowers` «A · 4 POLLEN en cada FLOWER», `b_alliance` «B · 8 POLLEN en cada ALLIANCE AREA», `c_gardens` «C · 4 POLLEN en cada GARDEN, cargados hacia la ALLIANCE AREA», `d_nectar` «D · 5 NECTAR de su color en cada bandeja», `e_hives` «E · HIVES inclinadas en reversa y 3 NECTAR en la CELL levantada».
Each attempt has `field_reset {items:[{id,label,state}], complete, done_by, at}` (copied from template at attempt creation).
Action `field_reset {field, attempt, item?, state}`: without `item` sets all. Allowed: FTA, FIELD_SUPERVISOR, FTAA delegate.
**Banner rule change:** `LISTO_PARA_HANDOFF` requires both alliances READY **and** `field_reset.complete`.

### 9.4 Station flags
Stored per station: `not_arrived: bool` and `not_arrived_since: ts|null`.
Action `station_flag {field, attempt, station, flag: "NOT_ARRIVED"|"ARRIVED"}` (FTA, FTAA delegate).
Status order (§4.1 updated): `NO_PARTICIPA` > `NOT_ARRIVED` > `ISSUE` > `READY` > `PENDING`. NOT_ARRIVED counts as not ready.
Alerts add `NOT_ARRIVED_LONG` (> 120 s).

### 9.5 MATCH timer
Attempt adds `match_started_at: ts|null` and `match_ended_at`. Set by FTC Live (`match_state STARTED/POSTED/ABORTED`, system) or manually: action `match_start {field}` / `match_end {field}` (FTA, HR). `match_end` and `ownership ROBOTS_RELEASED` end the MATCH in play, even with the next one already loaded.
Event settings: `match_timing {auto_s:30, transition_s:8, teleop_s:120}` (Competition Manual TU09 §10.1, table 9-1) and `timer_mode: "PHASE"|"ELAPSED"` (default PHASE). Clients compute phase from `server_time - match_started_at`: AUTO 0–30 s, TRANSICIÓN 30–38 s, TELEOP 38–158 s (countdown 2:00→0:00, cues at 1:00 «FLOWER Ownership Unlocked» and 0:20), then FIN.

### 9.6 Field-level alerts (derived) `fields[].alerts[]`
- `OTHER_FIELD_IN_MATCH`: another field has `match_started_at` and no `match_ended_at`.
- `SOURCE_MISMATCH`: last FTC Live MATCH_LOAD for this field (label or teams) ≠ current attempt. Payload `fields[].ftclive_loaded: {label, teams}|null`.
- `CYCLE_LONG`: time since current attempt `created_at` > 2 × `metrics.cycle_avg_s` (needs ≥ 3 cycles).
- `HANDOFF_SLOW`: banner LISTO_PARA_HANDOFF for > 60 s.
- `HR_LONG`: owner HEAD_REFEREE for > 6 min without ROBOTS_RELEASED.
`hr_previous_match` (field view) is true when the HR owns the FIELD, a newer MATCH is current, and the handed-off MATCH is over (ended, FTC Live state COMMITTED/POSTED/ABORTED, or started at least `match_timing` auto + transition + teleop ago). Then `ownership HANDOFF` is accepted for the current MATCH without a TAKE_BACK, adds an OVERRIDE note to the timeline, and keeps `owner: HEAD_REFEREE`. While the handed-off MATCH is still in play, HANDOFF returns 409. Loading a MATCH never changes the owner.

`ownership HANDOFF` returns **409 `{"error":"…","confirm":"OTHER_FIELD_IN_MATCH"}`** when `OTHER_FIELD_IN_MATCH` applies, unless `data.confirm == true` (confirmation, not interlock). Audited.

### 9.7 Schedule
`fields[].schedule: {state:"ON_TIME"|"DELAYED"|"AHEAD"|"UNKNOWN", delta_min:int|null, scheduled_at:ts|null, source:"NEXUS"|"MANUAL"|null}`. ON_TIME when |delta| ≤ 2 min.
Source NEXUS: scheduled start of the current attempt label from Nexus `times.scheduledStartTime` (new `SourceEvent::Schedule{matches:[{label, scheduled_ms:Option<i64>, estimated_ms:Option<i64>}]}`), compared to `match_started_at` or now. Fallback MANUAL: event settings `schedule_manual {quals_start: "HH:MM" local, cycle_min: f64}` → scheduled = start + (match_number−1)·cycle (match_number parsed from label `Q12` → 12).

### 9.8 Event settings + FTA tools
Action `event_settings {links?:{scoring_url, nexus_url}, timer_mode?, match_timing?, schedule_manual?}` (FTA only; URLs must be http/https, ≤ 300). Snapshot top-level `settings` (all roles see `links` and `timer_mode`).
- `attempt_edit {field, attempt, label?, teams?}` FTA: corrects current MATCH; keeps items; audited.
- Snapshot for FTA adds `fields[].timeline` (last 50, as today) and `fields[].metrics {matches_today, cycle_avg_s, last_cycle_s}`.
- `POST /api/v1/backup` (FTA) → `{path}`: writes a verified backup to `DIR/backups/<mode>-<UTC>.sqlite3` (same method as CLI `backup`).
- FTA acts for FTAA: already allowed (FTA can do every action).

> v2.2 note: the server CSP is now `default-src 'self'; img-src 'self' blob:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'` so the QR can be shown from a blob URL.

## 10. v0.2 · Pace of the cycle (ADR-004)
Additive. The cycle goes from the START of one MATCH to the START of the next one of the event, in five parts: `REVIEW`, `RESET`, `ENTRY`, `CHECKLIST`, `START`.

### 10.1 `GET /api/v1/cycle/{id}`
FTA only; every other role gets **403**. Nothing of it is in the snapshot of any role. Times are Unix ms. The web asks every 2 s.
```jsonc
{
  "now": 1798677027847, "revision": 41,
  "usual_ms": 505000 | null,        // median cycle of the day, breaks aside
  "fields": [{"id": "f1", "name": "FIELD 1", "cycle": { … } | null}],   // running now; null before the first MATCH
  "rows": [ { … } ],                // closed cycles, oldest first, same shape
  "summary": {                      // only cycles with mode TARGETS
    "cycles": 26, "over_plan_ms": 3101000,
    "parts": [{"part": "REVIEW", "measured": 26, "late": 19, "over_ms": 0, "over_median_ms": null, "over_max_ms": null}, …],
    "reasons": {"REFEREES": 3, "NONE": 16}
  }
}
```
One cycle:
| Field | Meaning |
|---|---|
| `mode` | `TARGETS` measured against the plan · `TIMES` no targets (practice, playoffs, no plan, MATCH out of order) · `WAITING` another FIELD goes first · `BREAK` · `ABORTED` · `NO_DATA` FTC Live not connected |
| `after`, `label` | MATCH that began the cycle and the next one (`null` while unknown) |
| `began`, `started`, `plan`, `due`, `estimate` | first START of `after`; START of `label`; planned cycle in ms; START that can be asked for; expected START |
| `missing`, `reset_unmarked` | first part still open; all ready but nobody marked the reset |
| `rest_until` | end of the T406 rest of a team of the next MATCH |
| `alarm` | the expected START is more than 3 min after `due` |
| `restarted`, `score_changed` | `after` was started again / its score was committed again after posting |
| `parts[]` | `{part, state, begin, end, limit, target, times_today, in_a_row, reason, attempt, field}`; `state` ∈ `PENDING`, `RUNNING`, `LATE`, `DONE`, `DONE_LATE`, `NO_DATA`; late from `limit` on |

### 10.2 Actions
| kind | data | rule |
|---|---|---|
| `teams_in` | `{field, attempt, on:bool}` | FTA or the FTAA of that FIELD; current attempt. The first tap keeps its time; `false` clears it |
| `delay_reason` | `{field, attempt, part, reason\|null}` | FTA only; any attempt of the event. `reason` ∈ `REFEREES`, `SCORING`, `SYSTEM`, `FIELD`, `ROBOT`, `OTHER` |

### 10.3 Changes to earlier sections
- `current.teams_in_at: ts|null`, only for FTA and FTAA.
- `CYCLE_LONG`, `HANDOFF_SLOW` and `HR_LONG` (§9.6) are sent only to the FTA, and only while the cycle cannot be measured (no plan or no FTC Live).
- A `MATCH_COMMIT` after `POSTED` is a score change: the MATCH stays `POSTED`.
- §9.7: the planned time comes from Nexus, then from FTC Live, then from `schedule_manual`. If Nexus did not give them, the app asks FTC Live for the times of the loaded MATCH and the next one (`matches/{n}/`, `scheduledTime`), if at least 10 of its 30 requests per 5 minutes are left.
- When FTC Live reconnects with several unplayed MATCHES in its active list, the app keeps the one it already had loaded or that was aborted.
- FTC Live sends `MATCH_LOAD` of an aborted MATCH, but nothing when it starts again and the next one, loaded before the ABORT, is the loaded one once more. On that `STARTED` the app makes it `current` again, with the marks it had.
- A mistake in `sources.json` turns off only that source and shows as its `ERROR`; invalid JSON turns off both and shows the line. The values of the file are never shown.
