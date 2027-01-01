# Contrato · API v2 de FTC FieldOps (primero se llamó Ready Check; fijado el 27-nov-2026)

El contrato entre el servidor y la interfaz web. Datos de ejemplo: `tests/fixtures/event-v2.json`. [Read in English](api-contract.md).
El código va en inglés; la interfaz, en español e inglés (`web/i18n.js`), y los términos de FIRST se quedan en inglés: FIELD, MATCH, Head Referee, etc. El servidor manda sus textos en español y la interfaz los traduce.

## 1. Roles y acceso
| Rol (JSON) | Quién | Qué puede hacer |
|---|---|---|
| `FTA` | operador | todo |
| `FTAA` | tablet del FTA Assistant | `check_item`, `session_check`, `station_issue`, `observe`, `resolve`, `ownership` (solo si es el delegado de ese FIELD; si no, **403 "No estás asignado a este FIELD…"**) |
| `HR` | Head Referee (nuevo) | solo `ownership` con `action` ∈ {`RETURN_ACCEPTED`,`RETURN_DECLINED`} |
| `CSA` | sin cambios | `observe` |
| `VIEWER` | monitores del FIELD | solo lectura |

- Cada llave son 64 caracteres hex y se manda como `Authorization: Bearer <key>`. Las llaves son por persona, limitadas a un evento y revocables (`revoke`, ya existía).
- Entrada por QR: URL `http://<host>:<port>/#k=<key>`. La app web lee `#k=`, lo guarda en `localStorage["fta.key"]` y quita el fragmento con `history.replaceState`. Alternativa: pegar la llave en un campo.
- `GET /api/v1/qr/{user}` (solo FTA) → QR de esa URL en `image/svg+xml`. La llave se vuelve a calcular como la invitación: `hash("fta invitation:{operator_key}:{request_id}")`, donde `request_id` es el del renglón de `audit` (`kind='user'`) que creó a ese usuario. Usuario revocado → 404. El origen de la URL = el origen configurado en el servidor.

## 2. Arranque del servidor y red (ADR-002)
`fieldops DIR PORT demo|real [ORIGIN]`, donde ORIGIN puede ser `http://<lan-ip>:<port>` (se permite HTTP) o `https://…` (como antes).
- Con ORIGIN `http://IP:PORT`, el servidor escucha en esa IP (no en 0.0.0.0); sin ORIGIN, en `127.0.0.1`.
- Se mantiene la guarda de Host/Origin (Host debe ser igual a la autoridad del origen; un POST debe traer el mismo Origin).
- Fuentes: `DIR/sources.json` (ver `src/sources/mod.rs::SourcesConfig`). Si falta → OFF.

## 3. Rutas
| Ruta | Entrega |
|---|---|
| `/`, `/t`, `/fs`, `/monitor`, `/monitor/{field_id}` | `web/index.html` (SPA; JS decide la vista con `location.pathname`) |
| `/app.js`, `/style.css` | `web/app.js`, `web/style.css` |
| `/fonts/{name}.woff2` | `web/fonts/` (solo: `geist-sans-400`, `geist-sans-500`, `geist-sans-600`, `commit-mono-400`, `commit-mono-500`) |
| `GET /api/v1/session` | sin cambios; `role` puede ser `HR` |
| `GET /api/v1/events` | sin cambios |
| `GET /api/v1/event/{id}?since=R:E` | snapshot v2 (§4); **304 Not Modified, sin cuerpo** cuando `revision == R` y `external_revision == E` (§7) |
| `POST /api/v1/action` | §5 |
| `GET /api/v1/qr/{user}` | §1 |
| `GET /api/v1/cycle/{id}` | §10, solo FTA |
| `GET /api/v1/users`, `/health`, `/bundle`, `/export`, `/profiles` | sin cambios |

La capa web son exactamente estos archivos: `web/index.html`, `web/app.js`, `web/style.css`, `web/fonts/*.woff2` (los 5 de arriba). Nada más: sin paso de compilación, sin CDN y sin `<script>`/`<style>`/`style=""` en línea (CSP `default-src 'self'`). Cambiar `el.style.x` desde JS sí se puede.

## 4. Snapshot `GET /api/v1/event/{id}` (schema_version 2)
Todo lo marcado como *derivado* lo calcula el servidor al leer (`Event::view`); nunca se guarda.
```jsonc
{
  "schema_version": 2,
  "mode": "DEMO" | "REAL",
  "id": "…", "name": "…", "season": "…", "timezone": "America/Monterrey",
  "revision": 41,                 // revisión guardada del evento
  "external_revision": 7,         // derivado: sube cuando cambia el estado externo, la fila o la inspección
  "server_time": "2026-11-28T17:02:11.120Z",   // derivado, para relojes sin desfase
  "checklists": {                 // guardado; lo edita el FTA con checklist_template
    "short": [{"id":"cables","label":"Cables, seguridad y sin enredos","detail":"…"|null,"ref":"…"|null}, …],
    "long":  [{"id":"field_reset","label":"FIELD reseteado","detail":null,"ref":null}, …]
  },
  "fields": [{
    "id": "f1", "name": "FIELD 1",
    "owner": "UNKNOWN" | "FTA" | "HEAD_REFEREE",
    "return_requested": false,
    "hr_previous_match": false,                            // derivado; ver 9.6
    "delegate": {"id":"…","name":"Ana","role":"FTAA"} | null,
    "banner": "UNKNOWN" | "FTA_OWNS" | "LISTO_PARA_HANDOFF" | "HR_OWNS" | "RETURN_REQ",   // derivado
    "alliances": {"red": "READY" | "PENDING", "blue": "READY" | "PENDING"},             // derivado
    "session_check": {            // guardado; checklist LARGO por FIELD
      "items": [{"id":"field_reset","label":"…","state":"OK"|"NA"|"PENDING"}],
      "complete": false,          // derivado: todo OK/NA
      "done_by": "Ana" | null, "at": "…" | null
    },
    "current": {                  // = último intento, o null si no hay
      "id": "…", "label": "Q12", "source": "MANUAL" | "FTC_LIVE",
      "created_at": "…",
      "match_state": null | "STARTED" | "ABORTED" | "COMMITTED" | "POSTED",
      "stations": [               // siempre 4, en orden RED 1, RED 2, BLUE 1, BLUE 2
        {
          "station": "RED 1",     // etiqueta derivada
          "team": "70101" | null,
          "items": [{"id":"cables","label":"…","state":"OK"|"NA"|"PENDING"}],  // uno por punto del checklist corto
          "status": "READY" | "PENDING" | "ISSUE" | "NO_PARTICIPA",          // derivado (§4.1)
          "first_pending": "LEDs Control y Expansion Hub" | null,             // derivado: etiqueta del primer punto PENDING
          "issue_since": "…" | null,  // derivado: opened_at del ISSUE abierto en esta estación
          "issue": {"category":"CSA","text":"DS no ve al RC"} | null,  // derivado: ISSUE abierto en esta estación; lo ven todos los roles
          "alerts": ["FIRST_TIME","UNINSPECTED","NOTE","TRIAGE_LONG"],        // derivado (§4.2)
          "notes": [{"at":"…","text":"…"}],   // derivado: notas con este equipo; no se mandan a VIEWER/HR
          "bypass": false          // guardado
        }, …
      ]
    },
    "issues": [ … ]               // VIEWER/HR: sin observations ni nexus_ref
  }],
  "external": {                   // derivado de SourcesHandle
    "ftclive": {"state":"OK"|"STALE"|"OFF"|"ERROR","as_of":"…"|null,"detail":null},
    "nexus":   {"state":"…","as_of":null,"detail":null,
                "now_queuing": "Q14" | null, "on_deck": ["Q15"]}
  },
  "scratch": [ … ]                // solo FTA; cada nota puede llevar "team"
}
```
El historial `attempts[]` ya no se manda a los clientes (solo `current`); la exportación sigue trayendo todo.

### 4.1 Estado de la estación (derivado, gana el primero que se cumpla)
1. `bypass == true` o `team == null` → `NO_PARTICIPA`
2. ISSUE abierto en este intento y estación → `ISSUE`
3. todos los puntos en `OK` o `NA` → `READY`
4. si no, `PENDING`

Una ALLIANCE está `READY` cuando sus dos estaciones ∈ {READY, NO_PARTICIPA}.
Banner: dueño `HEAD_REFEREE` → `RETURN_REQ` si `return_requested`, si no `HR_OWNS`; dueño `FTA` → `LISTO_PARA_HANDOFF` si las dos ALLIANCES están READY (y `current` no es null), si no `FTA_OWNS`; dueño `UNKNOWN` → `UNKNOWN`. **Solo informa; ninguna transición es automática.**

### 4.2 Alertas (derivadas)
- `FIRST_TIME`: el equipo no aparece en ningún intento anterior de este evento.
- `UNINSPECTED`: el equipo está en la última lista `Inspection.uninspected` de Nexus (solo con nexus en OK/STALE).
- `NOTE`: al menos una nota con este equipo.
- `TRIAGE_LONG`: ISSUE abierto en esta estación desde hace > 120 s (server_time − issue_since).

La interfaz también muestra STALE por su cuenta: si la última consulta buena tiene > 5 s, el monitor se pone gris y dice **SIN CONEXIÓN · dato de hace N s**.

## 5. Acciones `POST /api/v1/action`
El sobre no cambia: `{kind, event, revision, request_id, data}`; revisión optimista de `revision` e idempotencia como antes.
`kind` nuevos o con cambios:
| kind | data | regla |
|---|---|---|
| `attempt` | `{field, label, teams:[4], source?}` | como antes; `source` es `MANUAL` por omisión; solo el actor del sistema puede mandar `FTC_LIVE`. Los puntos empiezan como copias PENDING del checklist corto vigente. Al reconectar, el actor del sistema agrega `in_play: true` a un MATCH que sigue en juego con el siguiente ya cargado: se agrega solo si falta y nunca pasa a ser `current`. |
| `check_item` | `{field, attempt, station:0-3, item, state:"OK"\|"NA"\|"PENDING"}` | el intento debe ser el actual; si no, 409 |
| `station_issue` | `{field, attempt, station, category, text}` | crea un ISSUE (igual que `exception` con estación). `category` ∈ `REINSPECTION` (RI) \| `FIELD_DAMAGE` \| `ELECTRICAL` \| `CSA` \| `OTHER`; `station` puede ser null solo con `FIELD_DAMAGE`. El JSON del ISSUE gana `category` (los de v1 quedan en `OTHER`). `resolve` lo cierra. |
| `station_bypass` | `{field, attempt, station, on:bool}` | solo FTA. Registra una observación. |
| `session_check` | `{field, item, state}` | pone done_by/at cuando se completa |
| `session_reset` | `{field}` | FTA o delegado del FIELD: todos los puntos largos vuelven a PENDING (después de una pausa) |
| `checklist_template` | `{short:[{id,label,detail?,ref?}], long:[…igual]}` | solo FTA; de 1 a 12 puntos cada uno, id `[a-z0-9_]{1,32}`, label ≤ 80, detail ≤ 800, ref ≤ 200. Se aplica a los intentos nuevos y al siguiente session_reset. |
| `scratch` | `{text, team?}` | `team` opcional, ≤ 32 |
| `match_state` | `{field, label, state}` | solo el actor del sistema (FTC Live) |
| `ownership` | como antes | + el rol HR puede mandar RETURN_ACCEPTED / RETURN_DECLINED |
`readiness` y `exception` siguen funcionando por compatibilidad con v1.

Actor del sistema: id `system:ftclive`, rol FTA, nunca tiene llave; se usa solo dentro del servidor, con `Store::system_action`.

## 6. Interfaz de las fuentes
En `src/sources/mod.rs`:
`load_config(&Path) -> SourcesConfig`, `spawn(SourcesConfig, mpsc::Sender<SourceEvent>) -> SourcesHandle`, `SourcesHandle::status() -> Value`, más las variantes de `SourceEvent` como están declaradas.
El servidor asigna `field: Some(n)` → el FIELD del evento cuyo nombre termina en ` n` (p. ej. "FIELD 1").

## 7. Sincronización
Los clientes consultan cada 1 s con `?since=<revision>:<external_revision>`; el servidor contesta 304 si las dos son iguales. (Formato: `since=41:7`.)

## 8. Textos predeterminados de los checklists (v2.1, 27-nov, de la revisión del FTA)
Los puntos llevan `detail` (detrás de «+ Detalles») y `ref` (fuente). Se guardan en español; sus versiones en inglés están en `web/i18n.js`. Predeterminados:
- corto `cables` «Cables, seguridad y sin enredos» · detail: busca problemas obvios de seguridad, enredos o cables desconectados · ref: Field Operations Guide v26-27.1 p. 15, paso 5.
- corto `hubs` «LEDs Control y Expansion Hub» · detail: OK = verde fijo con parpadeos azules cada ~5 s (n.º de parpadeos = dirección del Hub, de fábrica 2), en Control Hub y Expansion Hub si existe. No listo: azul fijo (espera comunicación con el DS; > 30 s ver troubleshooting), azul parpadeando (keep alive perdido), naranja parpadeando (batería < 7 V o Expansion Hub solo con USB). N/A solo si no aplica (p. ej. sin Expansion Hub: evalúa el Control Hub). · ref: Field Operations Guide v26-27.1 p. 15, paso 6; FTC Control System Troubleshooting Guide (2026-09-29) p. 70 «LED Blink Codes».
- corto `preload` «Precarga» · detail: cuando aplica, confirmar que precargaron los scoring elements permitidos; N/A si el equipo no precarga · ref: Field Operations Guide v26-27.1 p. 15, paso 7.
- corto `ds` «DS Readiness» · detail: botón INIT/Start con fondo verde y play blanco (DS app ≥ 11.0) si: 1) DS conectado a RC con el mismo número de equipo, 2) al menos un gamepad conectado y registrado, 3) OpMode seleccionado e inicializado, 4) timer de 30 s activado (solo autónomo). Sin la señal, revisar a mano gamepads, play y timer. · ref: Field Operations Guide v26-27.1 p. 16.
- largo `displays` la etiqueta cambia a «Displays y tablets de scoring conectados» · detail: lo revisa el FTAA en el FIELD; el Scorekeeper se queda en su computadora cuidando el flujo.

## 9. v2.2 (27-nov) · Field Supervisor, flujo del MATCH, alternativas, horario, herramientas del FTA
Todo lo de abajo se suma; los clientes v2.1 siguen funcionando.

### 9.1 Rol `FIELD_SUPERVISOR` (JSON `"FIELD_SUPERVISOR"`)
Puede: `session_check`, `session_reset`, `field_reset`, y `station_issue` solo con `category: FIELD_DAMAGE` y `station: null`. Ve los dos FIELDs (sin notas). No puede tocar estaciones ni ownership.

### 9.2 Sub-checklists (checklist largo)
Los puntos de la plantilla pueden tener `children: [{id,label,detail?,ref?}]` (0–10). En `session_check.items[]` cada punto puede llevar `children: [{id,label,state}]`.
- `session_check {field, item, child?, state}`: sin `child`, pone el punto **y todos sus hijos** en `state`; con `child`, pone ese hijo y el padre se deriva: todos los hijos OK/NA → padre `OK` (o `NA` si todos son NA); algún PENDING → padre `PENDING`.
- Puntos largos predeterminados (ids estables): `field_reset_session` «FIELD montado y reseteado» (hijos = el reset A–E de abajo), `no_maintenance` «Sin mantenimiento pendiente» (hijos: `hives_calibrated` «HIVES calibradas (Field Acceptance Checklist 2.2–2.7)», `flowers_height` «FLOWERS a 21.5 ± 0.25 in del piso», `no_damage` «Ningún componente dañado o flojo»), `elements` «Scoring elements completos» (hijos: `pollen_count` «POLLEN completo (FLOWERS, ALLIANCE AREAS, GARDENS)», `nectar_count` «NECTAR: 5 por bandeja + 3 por HIVE»), `apriltags`, `displays`, `ftaa_present` como en v2.1. Cada punto largo lleva `detail`/`ref`.
  (Cambio de nombre: el id largo `field_reset` → `field_reset_session`; los snapshots v1/v2.1 conservan sus puntos guardados.)

### 9.3 Field Reset por MATCH (Field Supervisor)
Plantilla `checklists.reset: [{id,label,detail,ref}]`, predeterminada con la Field Reset Guide BIOBUZZ v26-27.1 (ref «Field Reset Guide BIOBUZZ v26-27.1»):
`a_flowers` «A · 4 POLLEN en cada FLOWER», `b_alliance` «B · 8 POLLEN en cada ALLIANCE AREA», `c_gardens` «C · 4 POLLEN en cada GARDEN, cargados hacia la ALLIANCE AREA», `d_nectar` «D · 5 NECTAR de su color en cada bandeja», `e_hives` «E · HIVES inclinadas en reversa y 3 NECTAR en la CELL levantada».
Cada intento tiene `field_reset {items:[{id,label,state}], complete, done_by, at}` (copiado de la plantilla al crear el intento).
Acción `field_reset {field, attempt, item?, state}`: sin `item` los pone todos. Permitido: FTA, FIELD_SUPERVISOR, FTAA delegado.
**Cambio de regla del banner:** `LISTO_PARA_HANDOFF` requiere las dos ALLIANCES READY **y** `field_reset.complete`.

### 9.4 Marcas de la estación
Se guardan por estación: `not_arrived: bool` y `not_arrived_since: ts|null`.
Acción `station_flag {field, attempt, station, flag: "NOT_ARRIVED"|"ARRIVED"}` (FTA, FTAA delegado).
Orden del estado (§4.1 actualizado): `NO_PARTICIPA` > `NOT_ARRIVED` > `ISSUE` > `READY` > `PENDING`. NOT_ARRIVED cuenta como no listo.
Alerta nueva: `NOT_ARRIVED_LONG` (> 120 s).

### 9.5 Reloj del MATCH
El intento gana `match_started_at: ts|null` y `match_ended_at`. Los pone FTC Live (`match_state STARTED/POSTED/ABORTED`, sistema) o una persona: acción `match_start {field}` / `match_end {field}` (FTA, HR). `match_end` y `ownership ROBOTS_RELEASED` terminan el MATCH en juego, aunque el siguiente ya esté cargado.
Ajustes del evento: `match_timing {auto_s:30, transition_s:8, teleop_s:120}` (Competition Manual TU09 §10.1, tabla 9-1) y `timer_mode: "PHASE"|"ELAPSED"` (PHASE por omisión). Los clientes calculan la fase con `server_time - match_started_at`: AUTO 0–30 s, TRANSICIÓN 30–38 s, TELEOP 38–158 s (cuenta regresiva 2:00→0:00, avisos en 1:00 «FLOWER Ownership Unlocked» y 0:20), y luego FIN.

### 9.6 Alertas del FIELD (derivadas) `fields[].alerts[]`
- `OTHER_FIELD_IN_MATCH`: otro FIELD tiene `match_started_at` y no `match_ended_at`.
- `SOURCE_MISMATCH`: el último MATCH_LOAD de FTC Live para este FIELD (etiqueta o equipos) ≠ intento actual. Datos: `fields[].ftclive_loaded: {label, teams}|null`.
- `CYCLE_LONG`: tiempo desde `created_at` del intento actual > 2 × `metrics.cycle_avg_s` (necesita ≥ 3 ciclos).
- `HANDOFF_SLOW`: banner LISTO_PARA_HANDOFF durante > 60 s.
- `HR_LONG`: dueño HEAD_REFEREE durante > 6 min sin ROBOTS_RELEASED.
`hr_previous_match` (vista del FIELD) es true cuando el HR tiene el FIELD, hay un MATCH más nuevo como actual y el MATCH entregado ya terminó (finalizado, en estado COMMITTED/POSTED/ABORTED de FTC Live, o arrancado hace al menos la suma de auto + transición + teleop de `match_timing`). Entonces `ownership HANDOFF` se acepta para el MATCH actual sin TAKE_BACK, agrega una nota de OVERRIDE a la bitácora y conserva `owner: HEAD_REFEREE`. Mientras el MATCH entregado siga en juego, HANDOFF contesta 409. Cargar un MATCH nunca cambia al dueño.

`ownership HANDOFF` contesta **409 `{"error":"…","confirm":"OTHER_FIELD_IN_MATCH"}`** cuando aplica `OTHER_FIELD_IN_MATCH`, salvo que `data.confirm == true` (confirmación, no interlock). Queda en la auditoría.

### 9.7 Horario
`fields[].schedule: {state:"ON_TIME"|"DELAYED"|"AHEAD"|"UNKNOWN", delta_min:int|null, scheduled_at:ts|null, source:"NEXUS"|"MANUAL"|null}`. ON_TIME cuando |delta| ≤ 2 min.
Fuente NEXUS: inicio programado de la etiqueta del intento actual según `times.scheduledStartTime` de Nexus (nuevo `SourceEvent::Schedule{matches:[{label, scheduled_ms:Option<i64>, estimated_ms:Option<i64>}]}`), comparado con `match_started_at` o con ahora. Alternativa MANUAL: ajuste del evento `schedule_manual {quals_start: "HH:MM" local, cycle_min: f64}` → programado = inicio + (match_number−1)·ciclo (match_number sale de la etiqueta `Q12` → 12).

### 9.8 Ajustes del evento y herramientas del FTA
Acción `event_settings {links?:{scoring_url, nexus_url}, timer_mode?, match_timing?, schedule_manual?}` (solo FTA; las URL deben ser http/https, ≤ 300). `settings` va en el primer nivel del snapshot (todos los roles ven `links` y `timer_mode`).
- `attempt_edit {field, attempt, label?, teams?}` FTA: corrige el MATCH actual; conserva los puntos; queda en la auditoría.
- El snapshot del FTA agrega `fields[].timeline` (los últimos 50) y `fields[].metrics {matches_today, cycle_avg_s, last_cycle_s}`.
- `POST /api/v1/backup` (FTA) → `{path}`: escribe un respaldo verificado en `DIR/backups/<mode>-<UTC>.sqlite3` (igual que el comando `backup`).
- El FTA actúa por el FTAA: ya estaba permitido (el FTA puede hacer todas las acciones).

> Nota de v2.2: la CSP del servidor ahora es `default-src 'self'; img-src 'self' blob:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'`, para mostrar el QR desde una URL blob.

## 10. v0.2 · Ritmo del ciclo (ADR-004)
Se suma a lo anterior. El ciclo va del START de un MATCH al START del siguiente del evento, en cinco partes: `REVIEW`, `RESET`, `ENTRY`, `CHECKLIST`, `START`.

### 10.1 `GET /api/v1/cycle/{id}`
Solo FTA; los demás roles reciben **403**. Nada de esto va en el snapshot de ningún rol. Las horas son ms de Unix. La web pregunta cada 2 s.
```jsonc
{
  "now": 1798677027847, "revision": 41,
  "usual_ms": 505000 | null,        // ciclo mediano del día, sin las pausas
  "fields": [{"id": "f1", "name": "FIELD 1", "cycle": { … } | null}],   // el que corre ahora; null antes del primer MATCH
  "rows": [ { … } ],                // ciclos cerrados, del más viejo al más nuevo, misma forma
  "summary": {                      // solo ciclos con mode TARGETS
    "cycles": 26, "over_plan_ms": 3101000,
    "parts": [{"part": "REVIEW", "measured": 26, "late": 19, "over_ms": 0, "over_median_ms": null, "over_max_ms": null}, …],
    "reasons": {"REFEREES": 3, "NONE": 16}
  }
}
```
Un ciclo:
| Campo | Qué significa |
|---|---|
| `mode` | `TARGETS` medido contra el plan · `TIMES` sin metas (práctica, playoffs, sin plan, MATCH fuera de orden) · `WAITING` otro FIELD va primero · `BREAK` · `ABORTED` · `NO_DATA` FTC Live sin conexión |
| `after`, `label` | MATCH que empezó el ciclo y el siguiente (`null` mientras no se sepa) |
| `began`, `started`, `plan`, `due`, `estimate` | primer START de `after`; START de `label`; ciclo planeado en ms; START que se puede pedir; START esperado |
| `missing`, `reset_unmarked` | primera parte que sigue abierta; todo listo pero nadie marcó el reset |
| `rest_until` | fin del descanso de T406 de un equipo del siguiente MATCH |
| `alarm` | el START esperado va más de 3 min después de `due` |
| `restarted`, `score_changed` | `after` volvió a arrancar / su marcador se confirmó otra vez después de publicarse |
| `parts[]` | `{part, state, begin, end, limit, target, times_today, in_a_row, reason, attempt, field}`; `state` ∈ `PENDING`, `RUNNING`, `LATE`, `DONE`, `DONE_LATE`, `NO_DATA`; va tarde a partir de `limit` |

### 10.2 Acciones
| kind | data | regla |
|---|---|---|
| `teams_in` | `{field, attempt, on:bool}` | FTA o el FTAA de ese FIELD; intento actual. El primer toque conserva su hora; `false` la borra |
| `delay_reason` | `{field, attempt, part, reason\|null}` | solo FTA; cualquier intento del evento. `reason` ∈ `REFEREES`, `SCORING`, `SYSTEM`, `FIELD`, `ROBOT`, `OTHER` |

### 10.3 Cambios a secciones anteriores
- `current.teams_in_at: ts|null`, solo para FTA y FTAA.
- `CYCLE_LONG`, `HANDOFF_SLOW` y `HR_LONG` (§9.6) se mandan solo al FTA, y solo mientras el ciclo no se pueda medir (sin plan o sin FTC Live).
- Un `MATCH_COMMIT` después de `POSTED` es un cambio de marcador: el MATCH sigue `POSTED`.
- §9.7: la hora planeada sale de Nexus, luego de FTC Live y al final de `schedule_manual`. Si Nexus no las dio, la app le pide a FTC Live la hora del MATCH cargado y la del siguiente (`matches/{n}/`, `scheduledTime`), si quedan al menos 10 de sus 30 consultas cada 5 minutos.
- Cuando FTC Live se reconecta con varios MATCHES sin jugar en su lista activa, la app conserva el que ya tenía cargado o el que se abortó.
- FTC Live manda `MATCH_LOAD` de un MATCH abortado, pero nada cuando vuelve a arrancar y el siguiente, cargado antes del ABORT, queda otra vez como el cargado. Con ese `STARTED`, la app lo vuelve a poner como `current`, con las marcas que tenía.
- Un error en `sources.json` apaga solo esa fuente y se muestra como su `ERROR`; un JSON inválido apaga las dos y muestra la línea. Los valores del archivo nunca se muestran.
