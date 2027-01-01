use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cycle;

pub type Failure = (u16, &'static str);
pub const BAD: Failure = (400, "Datos inválidos");
pub const DENIED: Failure = (403, "Acción fuera de tu rol");
pub const NOT_DELEGATE: Failure = (403, "No estás asignado a este FIELD. Pide al FTA que te asigne en Personas y QR");
pub const MISSING: Failure = (404, "Registro no encontrado");
pub const CONFLICT: Failure = (409, "El estado cambió. Revisa la cancha y vuelve a intentar");
pub const HANDOFF_CONFIRMATION: Failure = (409, "Otro FIELD sigue en MATCH. Confirma el handoff");
pub const FTC_LIVE_ACTOR: &str = "system:ftclive";
pub const INTERNAL: Failure = (500, "Error del almacenamiento local");

#[derive(Clone, Serialize, Deserialize)]
pub struct Actor {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub event: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Role { Fta, Ftaa, Hr, Csa, Viewer, FieldSupervisor }

impl Actor {
    pub fn allows(&self, action: &Action) -> bool {
        if (action.kind == "match_state" || action.kind == "playoff_plan"
            || (action.kind == "attempt" && action.data["source"] == "FTC_LIVE"))
            && self.id != FTC_LIVE_ACTOR
        {
            return false;
        }
        match self.role {
            Role::Fta => true,
            Role::Ftaa => matches!(
                action.kind.as_str(),
                "attempt" | "attempt_edit" | "readiness" | "exception" | "check_item" | "station_issue"
                    | "session_check" | "session_reset" | "observe" | "resolve" | "ownership" | "photo_add"
                    | "field_reset" | "station_flag" | "teams_in"
            ),
            Role::Hr => matches!(action.kind.as_str(), "match_start" | "match_end")
                || (action.kind == "ownership"
                    && matches!(action.data["action"].as_str(), Some("RETURN_ACCEPTED" | "RETURN_DECLINED" | "ROBOTS_RELEASED"))),
            Role::FieldSupervisor => match action.kind.as_str() {
                "session_check" | "session_reset" | "field_reset" => true,
                "station_issue" => action.data["category"] == "FIELD_DAMAGE"
                    && action.data.get("station") == Some(&Value::Null),
                _ => false,
            },
            Role::Csa => action.kind == "observe",
            Role::Viewer => false,
        }
    }
}

pub struct ViewContext {
    pub mode: String,
    pub external: Value,
    pub external_revision: u64,
    pub uninspected: Vec<String>,
    pub now: String,
    pub schedule: Vec<ScheduledMatch>,
    /// Since when FTC Live is connected without a cut (Unix ms).
    pub ftclive_since: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ScheduledMatch {
    pub label: String,
    pub scheduled_ms: Option<i64>,
    pub estimated_ms: Option<i64>,
    #[serde(default)]
    pub teams: Vec<String>,
    /// "NEXUS" | "FTC_LIVE". When both exist for a label, NEXUS entries come first (decision E7).
    #[serde(default = "nexus_source")]
    pub source: String,
}

fn nexus_source() -> String { "NEXUS".into() }

#[derive(Serialize, Deserialize)]
pub struct Action {
    pub kind: String,
    pub event: Option<String>,
    pub revision: Option<u64>,
    pub request_id: String,
    pub data: Value,
}

#[derive(Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub name: String,
    pub season: String,
    pub timezone: String,
    pub references: String,
    pub checklist: String,
    pub archived: bool,
    pub revision: u64,
    pub fields: Vec<Field>,
    pub scratch: Vec<Observation>,
    /// ISSUEs the FTA reports for a team that is not on a FIELD (pits); they follow the team.
    #[serde(default)]
    pit_issues: Vec<Issue>,
    #[serde(default)]
    checklists: Checklists,
    #[serde(default)]
    settings: EventSettings,
}

#[derive(Serialize, Deserialize)]
pub struct Field {
    id: String,
    name: String,
    owner: Owner,
    delegate: Option<Actor>,
    return_requested: bool,
    attempts: Vec<Attempt>,
    issues: Vec<Issue>,
    timeline: Vec<Observation>,
    #[serde(default)]
    session_check: SessionCheck,
    #[serde(default)]
    ftclive_loaded: Option<LoadedMatch>,
    #[serde(default)]
    handoff_ready_at: Option<String>,
    /// Attempt id of the last HANDOFF, while the HR owns the FIELD.
    #[serde(default)]
    handed_off: Option<String>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Owner { Unknown, Fta, HeadReferee }

#[derive(Serialize, Deserialize)]
struct Attempt {
    id: String,
    label: String,
    stations: [Station; 4],
    #[serde(default)]
    source: AttemptSource,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    match_state: Option<MatchState>,
    // Write order is unambiguous even if different FIELDs load within the same millisecond.
    #[serde(default)]
    created_revision: u64,
    #[serde(default = "SessionCheck::field_reset")]
    field_reset: SessionCheck,
    #[serde(default)]
    match_started_at: Option<String>,
    #[serde(default)]
    match_ended_at: Option<String>,
    /// Its run is over or on its way: it is not handed off again unless it is loaded or aborted.
    #[serde(default)]
    played: bool,
    #[serde(flatten)]
    times: CycleTimes,
}

/// Moments of a MATCH that the cycle pace needs. Missing in events recorded before v0.2.0.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct CycleTimes {
    /// Planned START as the source had it when the MATCH was loaded or started.
    scheduled_ms: Option<i64>,
    /// First START, kept when the MATCH is started again.
    first_started_at: Option<String>,
    /// The FIELD was free after this MATCH: the HR's tap or the first POST, whichever came first.
    free_at: Option<String>,
    /// First MATCH_POST of this run.
    posted_at: Option<String>,
    /// Last MATCH_COMMIT received after the POST: the score was edited.
    score_changed_at: Option<String>,
    teams_in_at: Option<String>,
    first_check_at: Option<String>,
    /// The four stations are ready (or take no part) since this moment.
    ready_at: Option<String>,
    handoff_at: Option<String>,
    /// Why a part of the cycle was late, as marked by the FTA.
    delay_reasons: BTreeMap<CyclePart, DelayReason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CyclePart { Review, Reset, Entry, Checklist, Start }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DelayReason { Referees, Scoring, System, Field, Robot, Other }

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct LoadedMatch {
    label: String,
    teams: [Option<String>; 4],
}

impl Attempt {
    fn matches(&self, load: &LoadedMatch) -> bool {
        // A practice fill-in still counts as the MATCH FTC Live loaded (no false mismatch,
        // and a re-sent MATCH keeps the swap instead of starting over).
        self.label == load.label && self.stations.iter().zip(&load.teams)
            .all(|(station, team)| station.team == *team || station.flags.swapped_from == *team)
    }

    fn in_match(&self) -> bool {
        self.match_started_at.is_some() && self.match_ended_at.is_none()
    }

    fn waits_handoff(&self) -> bool { self.field_reset.complete() && !self.played }

    fn start(&mut self, at: &str) {
        if self.match_started_at.is_none()
            && self.match_ended_at.as_deref().is_none_or(|end| at <= end)
        {
            self.match_started_at = Some(at.into());
            self.times.first_started_at.get_or_insert_with(|| at.into());
        }
    }

    /// This MATCH as the pace of the cycle sees it.
    fn pace(&self, field: usize) -> cycle::Match {
        let ms = |moment: &Option<String>| moment.as_deref().and_then(utc_millis);
        let times = &self.times;
        let last_start = ms(&self.match_started_at);
        cycle::Match {
            field,
            attempt: self.id.clone(),
            label: self.label.clone(),
            number: qualification_number(&self.label),
            teams: self.stations.iter().filter_map(|station| station.team.clone()).collect(),
            scheduled: times.scheduled_ms,
            first_start: ms(&times.first_started_at).or(last_start),
            last_start: last_start.filter(|_| !matches!(self.match_state, Some(MatchState::Aborted))),
            free: ms(&times.free_at),
            posted: ms(&times.posted_at),
            reset: ms(&self.field_reset.at),
            teams_in: ms(&times.teams_in_at),
            first_check: ms(&times.first_check_at),
            ready: ms(&times.ready_at),
            handoff: ms(&times.handoff_at),
            score_changed: times.score_changed_at.is_some(),
            reasons: times.delay_reasons.clone(),
        }
    }

    /// The HR lets the teams collect their robots. A tap before the MATCH is over frees nothing.
    fn release(&mut self, at: &str, play_ms: i64) {
        const EARLY_MS: i64 = 20_000;
        let started = self.match_started_at.as_deref().and_then(utc_millis);
        if started.zip(utc_millis(at)).is_some_and(|(start, now)| now >= start + play_ms - EARLY_MS) {
            self.times.free_at.get_or_insert_with(|| at.into());
        }
    }

    /// Keeps the first check of a robot until the START; undoing the only one forgets it.
    fn note_check(&mut self, at: &str) {
        if self.match_started_at.is_some() { return; }
        if self.stations.iter().flat_map(|station| &station.items).any(|item| item.state != ItemState::Pending) {
            self.times.first_check_at.get_or_insert_with(|| at.into());
        } else {
            self.times.first_check_at = None;
        }
    }

    fn end(&mut self, at: &str) {
        if self.match_ended_at.is_none()
            && self.match_started_at.as_deref().is_none_or(|start| at >= start)
        {
            self.match_ended_at = Some(at.into());
        }
    }
}

#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum AttemptSource {
    #[default]
    Manual,
    FtcLive,
    /// A playoff MATCH placed on its FIELD by the bracket (Competition Manual table 13-5)
    /// before FTC Live loads it: no teams until the load fills them in.
    Planned,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum MatchState { Started, Aborted, Committed, Posted }

#[derive(Serialize, Deserialize)]
#[serde(from = "StoredStation")]
struct Station {
    team: Option<String>,
    check: Option<Observation>,
    items: Vec<ChecklistItem>,
    bypass: bool,
    #[serde(flatten)]
    flags: StationFlags,
}

#[derive(Deserialize)]
struct StoredStation {
    team: Option<String>,
    check: Option<Observation>,
    #[serde(default)]
    items: Option<Vec<ChecklistItem>>,
    #[serde(default)]
    bypass: bool,
    #[serde(flatten)]
    flags: StationFlags,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StationFlags {
    not_arrived: bool,
    not_arrived_since: Option<String>,
    /// Practice fill-in: the team FTC Live scheduled here before the FTAA swapped it.
    swapped_from: Option<String>,
}

impl StationFlags {
    fn update(&mut self, data: &Value, at: &str) -> Result<(), Failure> {
        match data["flag"].as_str() {
            Some("NOT_ARRIVED") => {
                self.not_arrived = true;
                self.not_arrived_since.get_or_insert_with(|| at.into());
            }
            Some("ARRIVED") => {
                self.not_arrived = false;
                self.not_arrived_since = None;
            }
            _ => return Err(BAD),
        }
        Ok(())
    }
}

impl From<StoredStation> for Station {
    fn from(stored: StoredStation) -> Self {
        let items = stored.items.unwrap_or_else(|| {
            let mut items = pending_items(&Checklists::short_defaults());
            if stored.check.as_ref().is_some_and(|check| check.text == "CHECK_OK") {
                for item in &mut items {
                    item.state = ItemState::Ok;
                }
            }
            items
        });
        Self { team: stored.team, check: stored.check, items, bypass: stored.bypass, flags: stored.flags }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct TemplateItem {
    id: String,
    label: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default, rename = "ref")]
    reference: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<TemplateItem>,
}

impl TemplateItem {
    fn new(id: &str, label: &str, detail: Option<&str>, reference: Option<&str>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: detail.map(str::to_owned),
            reference: reference.map(str::to_owned),
            children: vec![],
        }
    }

    fn with_children(mut self, children: Vec<Self>) -> Self {
        self.children = children;
        self
    }
}

#[derive(Serialize, Deserialize)]
struct Checklists {
    short: Vec<TemplateItem>,
    long: Vec<TemplateItem>,
    #[serde(default = "Checklists::reset_defaults")]
    reset: Vec<TemplateItem>,
}

impl Checklists {
    fn short_defaults() -> Vec<TemplateItem> {
        vec![
            TemplateItem::new(
                "cables",
                "Cables, seguridad y sin enredos",
                Some("Busca problemas obvios de seguridad, enredos o cables desconectados."),
                Some("Field Operations Guide v26-27.1 p. 15, paso 5"),
            ),
            TemplateItem::new(
                "hubs",
                "LEDs Control y Expansion Hub",
                Some(concat!(
                    "OK = verde fijo con parpadeos azules cada ~5 s (n.º de parpadeos = dirección del Hub, ",
                    "de fábrica 2), en Control Hub y Expansion Hub si existe. ",
                    "No listo: azul fijo, azul parpadeando o naranja parpadeando. N/A solo si no aplica.",
                )),
                Some(concat!(
                    "Field Operations Guide v26-27.1 p. 15, paso 6; ",
                    "FTC Control System Troubleshooting Guide (2026-09-29) p. 70",
                )),
            ),
            TemplateItem::new(
                "preload",
                "Precarga",
                Some("Cuando aplica, confirmar que precargaron los scoring elements permitidos; N/A si el equipo no precarga."),
                Some("Field Operations Guide v26-27.1 p. 15, paso 7"),
            ),
            TemplateItem::new(
                "ds",
                "DS Readiness",
                Some(concat!(
                    "Botón INIT/Start verde con play blanco si: DS conectado al RC del mismo equipo, ",
                    "gamepad registrado, OpMode inicializado y timer de 30 s (solo autónomo).",
                )),
                Some("Field Operations Guide v26-27.1 p. 16"),
            ),
        ]
    }

    fn long_defaults() -> Vec<TemplateItem> {
        const RESET_GUIDE: &str = "Field Reset Guide BIOBUZZ v26-27.1";
        const ACCEPTANCE: &str = "Field Acceptance Checklist v26-27.3";
        const OPS: &str = "Field Operations Guide v26-27.1";
        vec![
            TemplateItem::new(
                "field_reset_session", "FIELD montado y reseteado",
                Some("Completa los pasos A–E del Field Reset."), Some(RESET_GUIDE),
            ).with_children(Self::reset_defaults()),
            TemplateItem::new(
                "no_maintenance", "Sin mantenimiento pendiente",
                Some("Revisa la calibración, la altura y el estado de los componentes."), Some(ACCEPTANCE),
            ).with_children(vec![
                TemplateItem::new("hives_calibrated", "HIVES calibradas (Field Acceptance Checklist 2.2–2.7)", None, None),
                TemplateItem::new("flowers_height", "FLOWERS a 21.5 ± 0.25 in del piso", None, None),
                TemplateItem::new("no_damage", "Ningún componente dañado o flojo", None, None),
            ]),
            TemplateItem::new(
                "elements", "Scoring elements completos",
                Some("Revisa la cantidad y ubicación de POLLEN y NECTAR."), Some(RESET_GUIDE),
            ).with_children(vec![
                TemplateItem::new("pollen_count", "POLLEN completo (FLOWERS, ALLIANCE AREAS, GARDENS)", None, None),
                TemplateItem::new("nectar_count", "NECTAR: 5 por bandeja + 3 por HIVE", None, None),
            ]),
            TemplateItem::new(
                "apriltags", "AprilTags y elementos en posición",
                Some("Verifica que los AprilTags estén colocados y los elementos en su posición."), Some(ACCEPTANCE),
            ),
            TemplateItem::new(
                "displays", "Displays y tablets de scoring conectados",
                Some("Lo revisa el FTAA en el FIELD; el Scorekeeper se queda en su computadora."), Some(OPS),
            ),
            TemplateItem::new(
                "ftaa_present", "FTAA asignado presente",
                Some("Confirma la presencia del FTAA asignado al FIELD."), Some(OPS),
            ),
        ]
    }

    fn reset_defaults() -> Vec<TemplateItem> {
        let guide = Some("Field Reset Guide BIOBUZZ v26-27.1");
        vec![
            TemplateItem::new("a_flowers", "A · 4 POLLEN en cada FLOWER", Some("Cuenta 4 POLLEN por FLOWER."), guide),
            TemplateItem::new("b_alliance", "B · 8 POLLEN en cada ALLIANCE AREA", Some("Cuenta 8 POLLEN por ALLIANCE AREA."), guide),
            TemplateItem::new("c_gardens", "C · 4 POLLEN en cada GARDEN, cargados hacia la ALLIANCE AREA", Some("Verifica la orientación hacia la ALLIANCE AREA."), guide),
            TemplateItem::new("d_nectar", "D · 5 NECTAR de su color en cada bandeja", Some("Verifica el color y cuenta 5 NECTAR por bandeja."), guide),
            TemplateItem::new("e_hives", "E · HIVES inclinadas en reversa y 3 NECTAR en la CELL levantada", Some("Verifica la inclinación y cuenta 3 NECTAR por CELL levantada."), guide),
        ]
    }
}

impl Default for Checklists {
    fn default() -> Self {
        Self {
            short: Self::short_defaults(), long: Self::long_defaults(), reset: Self::reset_defaults(),
        }
    }
}

fn optional_template_text(data: &Value, field: &str, max: usize) -> Result<Option<String>, Failure> {
    let value = optional(data, field, max * 4)?;
    if value.chars().count() > max {
        return Err(BAD);
    }
    Ok((!value.is_empty()).then_some(value))
}

fn validate_template(
    value: &Value, count: std::ops::RangeInclusive<usize>, allow_children: bool,
) -> Result<Vec<TemplateItem>, Failure> {
    let items = value.as_array().filter(|items| count.contains(&items.len())).ok_or(BAD)?;
    let mut ids = HashSet::new();
    items.iter().map(|item| {
        let id = item["id"].as_str().ok_or(BAD)?;
        if id.is_empty() || id.len() > 32
            || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || !ids.insert(id)
        {
            return Err(BAD);
        }
        let label = text(item, "label", 320)?;
        if label.chars().count() > 80 {
            return Err(BAD);
        }
        Ok(TemplateItem {
            id: id.into(), label,
            detail: optional_template_text(item, "detail", 800)?,
            reference: optional_template_text(item, "ref", 200)?,
            children: match item.get("children") {
                Some(children) if allow_children => validate_template(children, 0..=10, false)?,
                Some(_) => return Err(BAD),
                None => vec![],
            },
        })
    }).collect()
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum ItemState { Ok, Na, Pending }

#[derive(Serialize, Deserialize)]
struct ChecklistItem {
    id: String,
    label: String,
    state: ItemState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<ChecklistItem>,
}

impl ChecklistItem {
    fn set(&mut self, state: ItemState) {
        self.state = state;
        for child in &mut self.children {
            child.state = state;
        }
    }

    fn set_child(&mut self, id: &str, state: ItemState) -> Result<(), Failure> {
        self.children.iter_mut().find(|item| item.id == id).ok_or(MISSING)?.state = state;
        self.state = if first_pending(&self.children).is_some() {
            ItemState::Pending
        } else if self.children.iter().all(|item| item.state == ItemState::Na) {
            ItemState::Na
        } else {
            ItemState::Ok
        };
        Ok(())
    }
}

fn pending_items(template: &[TemplateItem]) -> Vec<ChecklistItem> {
    template.iter().map(|item| ChecklistItem {
        id: item.id.clone(), label: item.label.clone(), state: ItemState::Pending,
        children: pending_items(&item.children),
    }).collect()
}

fn first_pending(items: &[ChecklistItem]) -> Option<&str> {
    items.iter().find(|item| item.state == ItemState::Pending).map(|item| item.label.as_str())
}

fn set_item(items: &mut [ChecklistItem], data: &Value) -> Result<(), Failure> {
    let id = text(data, "item", 32)?;
    let state = serde_json::from_value(data["state"].clone()).map_err(|_| BAD)?;
    items.iter_mut().find(|item| item.id == id).ok_or(MISSING)?.state = state;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct SessionCheck {
    items: Vec<ChecklistItem>,
    done_by: Option<String>,
    at: Option<String>,
}

impl Default for SessionCheck {
    fn default() -> Self {
        Self::new(&Checklists::long_defaults())
    }
}

impl SessionCheck {
    fn new(template: &[TemplateItem]) -> Self {
        Self { items: pending_items(template), done_by: None, at: None }
    }

    fn field_reset() -> Self {
        Self::new(&Checklists::reset_defaults())
    }

    fn view(&self) -> Value {
        json!({"items":self.items,"complete":self.complete(),"done_by":self.done_by,"at":self.at})
    }

    fn complete(&self) -> bool {
        first_pending(&self.items).is_none()
    }

    fn update(&mut self, data: &Value, actor: &Actor, at: &str, allow_all: bool) -> Result<(), Failure> {
        let was_complete = self.complete();
        let state = serde_json::from_value(data["state"].clone()).map_err(|_| BAD)?;
        if allow_all && data["item"].is_null() {
            for item in &mut self.items {
                item.set(state);
            }
        } else {
            let id = text(data, "item", 32)?;
            let item = self.items.iter_mut().find(|item| item.id == id).ok_or(MISSING)?;
            if !allow_all && !data["child"].is_null() {
                item.set_child(&text(data, "child", 32)?, state)?;
            } else {
                item.set(state);
            }
        }
        if !self.complete() {
            self.done_by = None;
            self.at = None;
        } else if !was_complete {
            self.done_by = Some(actor.name.clone());
            self.at = Some(at.into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum IssueCategory {
    Reinspection,
    FieldDamage,
    Electrical,
    Csa,
    #[default]
    Other,
}

#[derive(Serialize, Deserialize)]
struct Issue {
    #[serde(default)]
    category: IssueCategory,
    id: String,
    attempt: String,
    station: Option<usize>,
    team: Option<String>,
    nexus_ref: Option<String>,
    closed: bool,
    assignee: Option<Actor>,
    observations: Vec<Observation>,
    /// Photos stored only on this laptop (`<dir>/photos/<id>.jpg`).
    #[serde(default)]
    photos: Vec<Photo>,
    /// FIELD problems only: HIGH = can't play until fixed, MEDIUM = fix between MATCHES, LOW = fix on a break.
    #[serde(default)]
    priority: Option<Priority>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Priority { High, Medium, Low }

fn priority(data: &Value) -> Result<Option<Priority>, Failure> {
    match data.get("priority") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone()).map(Some).map_err(|_| BAD),
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Photo {
    id: String,
    at: String,
    by: String,
}

/// The pseudo FIELD id for pit ISSUEs (teams not on a loaded MATCH).
const PITS: &str = "PITS";

/// A photo id is 32 lowercase hex chars: never a path.
pub fn valid_photo_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Serialize, Deserialize)]
pub struct Observation {
    pub actor: Actor,
    pub at: String,
    pub source: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
}

pub fn text(data: &Value, field: &str, max: usize) -> Result<String, Failure> {
    let value = data[field].as_str().ok_or(BAD)?.trim();
    if value.is_empty() || value.len() > max || value.contains('\0') {
        return Err(BAD);
    }
    Ok(value.to_owned())
}

fn optional(data: &Value, field: &str, max: usize) -> Result<String, Failure> {
    if data[field].is_null() || data[field] == "" { return Ok(String::new()); }
    text(data, field, max)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct EventSettings {
    links: EventLinks,
    timer_mode: TimerMode,
    match_timing: MatchTiming,
    schedule_manual: Option<ManualSchedule>,
    /// FIELD number for MATCHES FTC Live sends with field 0 (finals do). `null`: leave them out.
    unassigned_field: Option<u32>,
}

impl Default for EventSettings {
    fn default() -> Self {
        Self {
            links: EventLinks::default(),
            timer_mode: TimerMode::default(),
            match_timing: MatchTiming::default(),
            schedule_manual: None,
            unassigned_field: Some(1),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct EventLinks {
    scoring_url: Option<String>,
    nexus_url: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum TimerMode {
    #[default]
    Phase,
    Elapsed,
}

#[derive(Clone, Serialize, Deserialize)]
struct MatchTiming {
    auto_s: u32,
    transition_s: u32,
    teleop_s: u32,
}

impl Default for MatchTiming {
    fn default() -> Self {
        Self { auto_s: 30, transition_s: 8, teleop_s: 120 }
    }
}

impl MatchTiming {
    fn play_ms(&self) -> i64 {
        i64::from(self.auto_s + self.transition_s + self.teleop_s) * 1000
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct ManualSchedule {
    quals_start: String,
    cycle_min: f64,
}

impl ManualSchedule {
    /// Planned START of Qualification `number` on the local day of `day_of`.
    fn start_of(&self, number: u32, day_of: i64, zone: &LocalZone) -> Option<i64> {
        let elapsed = f64::from(number.checked_sub(1)?) * self.cycle_min * 60_000.0;
        let midnight = (day_of + zone.offset(day_of)).div_euclid(DAY_MS) * DAY_MS;
        let local = midnight.checked_add(parse_clock(&self.quals_start)? * 60_000)?
            .checked_add(elapsed.round() as i64)?;
        zone.local_to_utc(local)
    }
}

impl EventSettings {
    fn edited(&self, data: &Value) -> Result<Self, Failure> {
        let mut settings = self.clone();
        if let Some(links) = data.get("links") {
            if !links.is_object() {
                return Err(BAD);
            }
            if let Some(value) = links.get("scoring_url") {
                settings.links.scoring_url = event_link(value)?;
            }
            if let Some(value) = links.get("nexus_url") {
                settings.links.nexus_url = event_link(value)?;
            }
        }
        if let Some(mode) = data.get("timer_mode") {
            settings.timer_mode = serde_json::from_value(mode.clone()).map_err(|_| BAD)?;
        }
        if let Some(timing) = data.get("match_timing") {
            let timing: MatchTiming = serde_json::from_value(timing.clone()).map_err(|_| BAD)?;
            if timing.auto_s == 0 || timing.teleop_s == 0 {
                return Err(BAD);
            }
            settings.match_timing = timing;
        }
        if let Some(manual) = data.get("schedule_manual") {
            let schedule: Option<ManualSchedule> = serde_json::from_value(manual.clone()).map_err(|_| BAD)?;
            if schedule.as_ref().is_some_and(|schedule| {
                parse_clock(&schedule.quals_start).is_none()
                    || !schedule.cycle_min.is_finite()
                    || schedule.cycle_min <= 0.0
            }) {
                return Err(BAD);
            }
            settings.schedule_manual = schedule;
        }
        if let Some(field) = data.get("unassigned_field") {
            settings.unassigned_field = match field {
                Value::Null => None,
                field => Some(field.as_u64().filter(|n| (1..=99).contains(n)).ok_or(BAD)? as u32),
            };
        }
        Ok(settings)
    }
}

fn event_link(value: &Value) -> Result<Option<String>, Failure> {
    if value.is_null() || value == "" {
        return Ok(None);
    }
    let url = value.as_str().map(str::trim).filter(|url| url.len() <= 300).ok_or(BAD)?;
    // A bare host such as "192.168.1.37" is what people type for the Scoring System.
    let url = if url.contains("://") { url.to_string() } else { format!("http://{url}") };
    if !crate::valid_event_url(&url) { return Err(BAD); }
    Ok(Some(url))
}

fn parse_clock(value: &str) -> Option<i64> {
    let (hour, minute) = value.split_once(':')?;
    if hour.len() != 2 || minute.len() != 2 || !value.bytes().all(|b| b == b':' || b.is_ascii_digit()) {
        return None;
    }
    let (hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn match_teams(data: &Value) -> Result<[Option<String>; 4], Failure> {
    let teams = data.as_array().filter(|teams| teams.len() == 4).ok_or(BAD)?;
    let mut parsed = [None, None, None, None];
    for (team, entry) in teams.iter().zip(&mut parsed) {
        *entry = match team {
            Value::Null => None,
            Value::String(team) if !team.trim().is_empty() && team.len() <= 32 => {
                Some(team.trim().to_owned())
            }
            _ => return Err(BAD),
        };
    }
    Ok(parsed)
}

impl Event {
    /// Who may open a photo: the FTA, or the FTAA delegated to the FIELD whose ISSUE holds it.
    pub fn photo_visible_to(&self, photo: &str, actor: &Actor) -> bool {
        if self.pit_issues.iter().any(|issue| issue.photos.iter().any(|x| x.id == photo)) {
            return actor.role == Role::Fta || (actor.role == Role::Ftaa
                && self.fields.iter().any(|f| f.delegate.as_ref().is_some_and(|d| d.id == actor.id)));
        }
        self.fields.iter().find(|field| field.issues.iter().any(|issue| issue.photos.iter().any(|x| x.id == photo)))
            .is_some_and(|field| actor.role == Role::Fta
                || (actor.role == Role::Ftaa && field.delegate.as_ref().is_some_and(|d| d.id == actor.id)))
    }

    pub(crate) fn has_legacy_attempts(&self) -> bool {
        self.fields.iter().any(|field| field.attempts.iter().any(|attempt| attempt.created_revision == 0))
    }

    pub(crate) fn restore_attempt_metadata(&mut self, metadata: &HashMap<String, (String, u64)>) {
        for attempt in self.fields.iter_mut().flat_map(|field| &mut field.attempts) {
            if attempt.created_revision == 0
                && let Some((at, revision)) = metadata.get(&attempt.id)
            {
                attempt.created_at.clone_from(at);
                attempt.created_revision = *revision;
            }
        }
    }

    /// Pace of the cycle, for the FTA only: the running one of each FIELD, the closed ones and their sums.
    pub fn cycle(&self, ctx: &ViewContext) -> Value {
        let Some(now) = utc_millis(&ctx.now) else { return json!({"fields":[],"rows":[]}) };
        self.with_pace(ctx, now, |pace| {
            let rows = cycle::history(pace);
            let fields: Vec<_> = self.fields.iter().zip(cycle::live(pace))
                .map(|(field, cycle)| json!({"id":field.id,"name":field.name,"cycle":cycle})).collect();
            json!({
                "now":now,"revision":self.revision,"fields":fields,"usual_ms":cycle::usual(pace, &rows),
                "summary":cycle::summary(&rows),"rows":rows,
            })
        })
    }

    fn with_pace<T>(&self, ctx: &ViewContext, now: i64, answer: impl Fn(&cycle::Event) -> T) -> T {
        let zone = LocalZone::load(&self.timezone);
        let manual = self.settings.schedule_manual.as_ref();
        // One time per Qualification MATCH; NEXUS entries come first (decision E7).
        let mut known: BTreeMap<u32, i64> = BTreeMap::new();
        for entry in &ctx.schedule {
            if let Some((number, ms)) = qualification_number(&entry.label).zip(entry.scheduled_ms) {
                known.entry(number).or_insert(ms);
            }
        }
        let by_hand = |number: u32, moment: i64| manual?.start_of(number, moment, zone.as_ref()?);
        let mut matches = vec![];
        for (index, field) in self.fields.iter().enumerate() {
            let mut of_field: Vec<cycle::Match> = vec![];
            for attempt in &field.attempts {
                let mut one = attempt.pace(index);
                if let Some(number) = one.number {
                    one.scheduled = known.get(&number).copied().or(one.scheduled)
                        .or_else(|| by_hand(number, one.first_start.unwrap_or(now)));
                }
                // Loaded again before it was played, or after an ABORT: the same MATCH goes on.
                if let Some(position) = of_field.iter().rposition(|old| old.label == one.label && old.last_start.is_none()) {
                    let old = of_field.remove(position);
                    // The cycle before it ended at its first START, with the marks made until then.
                    if old.first_start.is_some() {
                        let reasons = old.reasons.into_iter().chain(one.reasons).collect();
                        one = cycle::Match {
                            first_start: old.first_start, reset: old.reset, teams_in: old.teams_in,
                            first_check: old.first_check, ready: old.ready, handoff: old.handoff, reasons, ..one
                        };
                    }
                }
                of_field.push(one);
            }
            matches.extend(of_field);
        }
        let gaps: Vec<i64> = known.iter().filter_map(|(number, ms)| Some(known.get(&(number + 1))? - ms)).collect();
        answer(&cycle::Event {
            matches: &matches,
            fields: self.fields.len(),
            play: self.settings.match_timing.play_ms(),
            now,
            connected_since: ctx.ftclive_since,
            planned: &|number| known.get(&number).copied().or_else(|| by_hand(number, now)),
            // Two gaps cannot tell the usual one from a break.
            usual_gap: if gaps.len() < 3 { None } else { cycle::median(gaps) },
            day: &|ms| (ms + zone.as_ref().map_or(0, |zone| zone.offset(ms))).div_euclid(DAY_MS),
        })
    }

    pub fn view(&self, role: Role, ctx: &ViewContext) -> Value {
        let mut first_seen = HashMap::new();
        for field in &self.fields {
            for (index, attempt) in field.attempts.iter().enumerate() {
                let order = (attempt.created_revision, index);
                for team in attempt.stations.iter().filter_map(|station| station.team.as_deref()) {
                    let first = first_seen.entry(team).or_insert(order);
                    *first = (*first).min(order);
                }
            }
        }

        let mut notes_by_team: HashMap<&str, Vec<&Observation>> = HashMap::new();
        for observation in &self.scratch {
            if let Some(team) = observation.team.as_deref() {
                notes_by_team.entry(team).or_default().push(observation);
            }
        }
        // Every ISSUE a team had, on any FIELD, so the FTAA sees it again at the next MATCH.
        let mut history_by_team: HashMap<&str, Vec<Value>> = HashMap::new();
        for field in &self.fields {
            for issue in &field.issues {
                let (Some(team), Some(first)) = (issue.team.as_deref(), issue.observations.first()) else { continue };
                let label = field.attempts.iter().find(|attempt| attempt.id == issue.attempt)
                    .map(|attempt| attempt.label.as_str());
                history_by_team.entry(team).or_default().push(json!({
                    "attempt": issue.attempt, "label": label, "field": field.name,
                    "category": issue.category, "text": first.text, "at": first.at, "closed": issue.closed,
                    "photos": issue.photos.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
                }));
            }
        }
        for issue in &self.pit_issues {
            let (Some(team), Some(first)) = (issue.team.as_deref(), issue.observations.first()) else { continue };
            history_by_team.entry(team).or_default().push(json!({
                "attempt": issue.attempt, "label": null, "field": "Pits",
                "category": issue.category, "text": first.text, "at": first.at, "closed": issue.closed,
                "photos": issue.photos.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
            }));
        }
        let uninspected = if matches!(ctx.external["nexus"]["state"].as_str(), Some("OK" | "STALE")) {
            ctx.uninspected.iter().map(String::as_str).collect()
        } else {
            HashSet::new()
        };

        let zone = LocalZone::load(&self.timezone);
        let active_fields = self.fields.iter()
            .filter(|field| field.attempts.last().is_some_and(Attempt::in_match))
            .count();
        let info = ViewInfo {
            first_seen,
            notes_by_team,
            history_by_team,
            uninspected,
            now: utc_millis(&ctx.now),
            play_ms: self.settings.match_timing.play_ms(),
            show_details: !matches!(role, Role::Hr | Role::Viewer | Role::FieldSupervisor),
            show_fta_tools: role == Role::Fta,
            active_fields,
            zone: zone.as_ref(),
            schedule: &ctx.schedule,
            manual_schedule: self.settings.schedule_manual.as_ref(),
        };
        // The pace replaces the older alerts; they stay for when there is no plan or no FTC Live.
        let paced = utc_millis(&ctx.now).filter(|_| role == Role::Fta).map(|now| self.with_pace(ctx, now, |pace| {
            cycle::live(pace).iter().map(|cycle| cycle.as_ref().is_some_and(cycle::Cycle::replaces_alerts)).collect::<Vec<_>>()
        })).unwrap_or_default();
        let fields: Vec<_> = self.fields.iter().enumerate().map(|(index, field)| {
            let mut view = field.view(&info);
            if role == Role::Fta && !paced.get(index).is_some_and(|paced| *paced) {
                let slow = field.slow_alerts(&info, view["banner"].as_str().unwrap_or(""));
                view["alerts"].as_array_mut().into_iter().for_each(|alerts| alerts.extend(slow.iter().map(|alert| json!(alert))));
            }
            if matches!(role, Role::Fta | Role::Ftaa) && let Some(attempt) = field.attempts.last() {
                view["current"]["teams_in_at"] = json!(attempt.times.teams_in_at);
            }
            view
        }).collect();
        let mut view = json!({
            "schema_version": 2,
            "mode": ctx.mode,
            "id": self.id,
            "name": self.name,
            "season": self.season,
            "timezone": self.timezone,
            "revision": self.revision,
            "external_revision": ctx.external_revision,
            "server_time": ctx.now,
            "checklists": self.checklists,
            "settings": self.settings,
            "fields": fields,
            "external": ctx.external,
        });
        if role == Role::Fta {
            // Event teams for «Reportar robot»: Nexus schedule plus every team seen on a FIELD.
            let mut teams: Vec<&str> = ctx.schedule.iter().flat_map(|m| m.teams.iter().map(String::as_str))
                .chain(self.fields.iter().flat_map(|f| f.attempts.iter())
                    .flat_map(|a| a.stations.iter().filter_map(|s| s.team.as_deref())))
                .collect();
            // FTC Live writes "0" for an empty station: not a team.
            teams.retain(|team| team.parse::<u32>().is_ok_and(|n| n > 0));
            teams.sort_by_key(|team| (team.len(), *team));
            teams.dedup();
            view["teams"] = json!(teams);
            view["scratch"] = json!(self.scratch);
            view["pit_issues"] = json!(self.pit_issues.iter().map(|issue| issue.view(true)).collect::<Vec<_>>());
        }
        view
    }

    pub fn create(id: String, data: &Value) -> Result<Self, Failure> {
        let mut event = Self {
            id, name: String::new(), season: String::new(), timezone: String::new(),
            references: String::new(), checklist: String::new(), archived: false,
            revision: 0, fields: vec![], scratch: vec![], pit_issues: vec![], checklists: Checklists::default(),
            settings: EventSettings::default(),
        };
        event.configure(data)?;
        Ok(event)
    }

    fn configure(&mut self, data: &Value) -> Result<(), Failure> {
        self.name = text(data, "name", 120)?;
        self.season = text(data, "season", 80)?;
        let zone = text(data, "timezone", 80)?;
        if !valid_timezone(&zone) { return Err(BAD); }
        self.timezone = zone;
        self.references = optional(data, "references", 1200)?;
        self.checklist = optional(data, "checklist", 1200)?;
        Ok(())
    }

    fn playoff_alliance_count(&self) -> Option<u32> {
        let mut quals = std::collections::BTreeSet::new();
        for attempt in self.fields.iter().flat_map(|f| &f.attempts) {
            if attempt.source == AttemptSource::FtcLive && same_match_label(&attempt.label, &format!("Q{}",
                attempt.label.trim_start_matches(|c: char| !c.is_ascii_digit())))
            {
                quals.extend(attempt.stations.iter().filter_map(|s| s.team.clone()));
            }
        }
        playoff_alliances(quals.len())
    }

    /// FIELD number for a MATCH that FTC Live sent with field 0 (finals do): the event's only
    /// FIELD, otherwise the one chosen in Ajustes (FIELD 1 by default) if it exists.
    pub fn field_for_unassigned(&self) -> Option<u32> {
        let numbered = self.numbered_fields();
        if let [only] = numbered.as_slice() { return Some(*only); }
        self.settings.unassigned_field.filter(|n| numbered.contains(n))
    }

    /// FTC Live numbers of the FIELDS this event has ("FIELD 1" → 1).
    fn numbered_fields(&self) -> Vec<u32> {
        self.fields.iter().filter_map(Field::number).collect()
    }

    /// FIELD of a bracket MATCH: the only FIELD, or the 2-FIELD tables. Any other count has
    /// no table, so nothing is planned and every MATCH waits for FTC Live's own FIELD.
    fn bracket_field(&self, alliances: u32, number: u32) -> Option<u32> {
        match self.numbered_fields().as_slice() {
            [only] => playoff_field(alliances, number).map(|_| *only),
            [_, _] => playoff_field(alliances, number),
            _ => None,
        }
    }

    /// Once FTC Live has loaded a playoff MATCH, each FIELD that finished its MATCH gets the
    /// next bracket MATCH for that FIELD, without teams, until FTC Live loads it.
    /// Returns whether anything was planned.
    fn plan_playoffs(&mut self, id: &str, at: &str) -> bool {
        let started = self.fields.iter().flat_map(|f| &f.attempts)
            .any(|a| a.source == AttemptSource::FtcLive && playoff_number(&a.label).is_some());
        if !started { return false; }
        let Some(alliances) = self.playoff_alliance_count() else { return false };
        let numbers: Vec<Vec<u32>> = self.fields.iter()
            .map(|f| f.attempts.iter().filter_map(|a| playoff_number(&a.label)).collect()).collect();
        let anywhere: std::collections::BTreeSet<u32> = numbers.iter().flatten().copied().collect();
        let targets: Vec<Option<u32>> = (1..=20).map(|m| self.bracket_field(alliances, m)).collect();
        let mut planned = false;
        for (index, field) in self.fields.iter_mut().enumerate() {
            let Some(number) = field.number() else { continue };
            if let Some(last) = field.attempts.last() {
                let finished = matches!(last.match_state, Some(MatchState::Committed | MatchState::Posted));
                if last.source == AttemptSource::Planned || (playoff_number(&last.label).is_some() && !finished) {
                    continue;
                }
            }
            let after = numbers[index].iter().copied().max().unwrap_or(0);
            let Some(next) = (after + 1..=20)
                .find(|m| targets[*m as usize - 1] == Some(number) && !anywhere.contains(m))
            else { continue };
            field.attempts.push(Attempt {
                id: format!("{id}-{index}"), label: format!("M{next}"),
                stations: std::array::from_fn(|_| Station {
                    team: None, check: None, items: pending_items(&self.checklists.short),
                    bypass: false, flags: StationFlags::default(),
                }),
                source: AttemptSource::Planned, created_at: at.into(), match_state: None,
                created_revision: self.revision + 1,
                field_reset: SessionCheck::new(&self.checklists.reset),
                match_started_at: None, match_ended_at: None, played: false, times: CycleTimes::default(),
            });
            field.handoff_ready_at = None;
            planned = true;
        }
        planned
    }

    pub fn apply(&mut self, action: &Action, actor: &Actor, at: &str, id: String, delegate: Option<Actor>) -> Result<Value, Failure> {
        if !actor.allows(action) { return Err(DENIED); }
        if self.archived || action.revision != Some(self.revision) { return Err(CONFLICT); }
        let p = &action.data;
        let note = |text| Observation {
            actor: actor.clone(), at: at.into(), source: "MANUAL".into(), text, team: None,
        };
        let result = match action.kind.as_str() {
            "configure" => { self.configure(p)?; json!({}) }
            "archive" => { self.archived = true; json!({}) }
            "event_settings" => { self.settings = self.settings.edited(p)?; json!({}) }
            "scratch" => {
                let team = optional(p, "team", 32)?;
                self.scratch.push(Observation {
                    team: (!team.is_empty()).then_some(team),
                    ..note(text(p, "text", 3000)?)
                });
                json!({})
            }
            // FTA reports any team by number: on a loaded MATCH it lands on that station,
            // otherwise it is a pit ISSUE that shows in the team's history.
            "team_issue" => {
                if actor.role != Role::Fta { return Err(DENIED); }
                let team = text(p, "team", 32)?;
                let category: IssueCategory = serde_json::from_value(p["category"].clone()).map_err(|_| BAD)?;
                if category == IssueCategory::FieldDamage { return Err(BAD); }
                let observation = note(text(p, "text", 1000)?);
                let place = self.fields.iter().enumerate().find_map(|(fi, field)| {
                    let attempt = field.attempts.last()?;
                    let index = attempt.stations.iter().position(|s| s.team.as_deref() == Some(team.as_str()))?;
                    Some((fi, attempt.id.clone(), index))
                });
                let issue = |attempt: String, station| Issue {
                    id: id.clone(), attempt, station, team: Some(team.clone()), category, nexus_ref: None,
                    closed: false, assignee: None, observations: vec![observation], photos: Vec::new(),
                    priority: None,
                };
                if let Some((fi, attempt, index)) = place {
                    let field = &mut self.fields[fi];
                    field.issues.push(issue(attempt, Some(index)));
                    json!({"issue": id, "field": field.id})
                } else {
                    if self.pit_issues.len() >= 500 { return Err(BAD); }
                    self.pit_issues.push(issue(String::new(), None));
                    json!({"issue": id, "field": PITS})
                }
            }
            "photo_add" | "resolve" if p["field"] == PITS => {
                if actor.role != Role::Fta { return Err(DENIED); }
                let issue_id = text(p, "issue", 80)?;
                let issue = self.pit_issues.iter_mut().find(|i| i.id == issue_id).ok_or(MISSING)?;
                if action.kind == "resolve" {
                    if issue.closed { return Err(MISSING); }
                    issue.closed = true;
                    issue.observations.push(note("Excepción cerrada".into()));
                } else {
                    let photo = text(p, "photo", 40)?;
                    if !valid_photo_id(&photo) || issue.photos.len() >= 20 { return Err(BAD); }
                    if !issue.photos.iter().any(|x| x.id == photo) {
                        issue.photos.push(Photo { id: photo, at: at.into(), by: actor.name.clone() });
                    }
                }
                json!({})
            }
            "playoff_plan" => {
                if !self.plan_playoffs(&id, at) { return Err(CONFLICT); }
                json!({})
            }
            "checklist_template" => {
                let short = validate_template(&p["short"], 1..=12, false)?;
                let long = validate_template(&p["long"], 1..=12, true)?;
                self.checklists.short = short;
                self.checklists.long = long;
                json!({})
            }
            "field" => {
                if self.fields.len() >= 64 { return Err(BAD); }
                self.fields.push(Field {
                    id, name: text(p, "name", 100)?, owner: Owner::Unknown,
                    delegate: None, return_requested: false, attempts: vec![], issues: vec![], timeline: vec![],
                    session_check: SessionCheck::new(&self.checklists.long),
                    ftclive_loaded: None, handoff_ready_at: None, handed_off: None,
                });
                json!({})
            }
            kind => {
                let field_id = text(p, "field", 80)?;
                let handoff_needs_confirmation = kind == "ownership" && p["action"] == "HANDOFF"
                    && p["confirm"] != true && self.fields.iter().any(|field| {
                        field.id != field_id && field.attempts.last().is_some_and(Attempt::in_match)
                    });
                let play_ms = self.settings.match_timing.play_ms();
                let field = self.fields.iter_mut().find(|f| f.id == field_id).ok_or(MISSING)?;
                let result = match kind {
                    "delegate" => {
                        field.delegate = delegate;
                        field.timeline.push(note(format!("DELEGATE: {}", field.delegate.as_ref().map(|a| a.name.as_str()).unwrap_or("FTA"))));
                        json!({})
                    }
                    "session_check" => {
                        field.session_check.update(p, actor, at, false)?;
                        json!({})
                    }
                    "session_reset" => {
                        if actor.role != Role::FieldSupervisor {
                            field.require_fta_or_delegate(actor)?;
                        }
                        field.session_check = SessionCheck::new(&self.checklists.long);
                        json!({})
                    }
                    "attempt" => {
                        let source = if p.get("source").is_none() {
                            AttemptSource::Manual
                        } else {
                            serde_json::from_value(p["source"].clone()).map_err(|_| BAD)?
                        };
                        let mut loaded = LoadedMatch { label: text(p, "label", 80)?, teams: match_teams(&p["teams"])? };
                        if source == AttemptSource::FtcLive && let Some(choices) = p["choices"].as_array() {
                            let choices = choices.iter().map(|entry| Ok(LoadedMatch {
                                label: text(entry, "label", 80)?, teams: match_teams(&entry["teams"])?,
                            })).collect::<Result<Vec<_>, Failure>>()?;
                            loaded = field.loaded_among(choices, at).unwrap_or(loaded);
                        }
                        // On (re)connect FTC Live also lists the MATCH still in play or in review while
                        // the next one is loaded. The app adds it only if it missed it, and right behind
                        // the loaded one, which stays current with its checklist.
                        let in_play = source == AttemptSource::FtcLive && p["in_play"] == true;
                        let times = CycleTimes { scheduled_ms: p["scheduled_ms"].as_i64(), ..CycleTimes::default() };
                        if in_play && let Some(known) = field.attempts.iter().rfind(|attempt| attempt.label == loaded.label) {
                            return Ok(json!({"attempt":known.id}));
                        }
                        let duplicate = if source == AttemptSource::FtcLive && !in_play {
                            // Loaded again after its run: a replay, which waits for its handoff.
                            let (id, replay) = field.attempts.last_mut().filter(|attempt| attempt.matches(&loaded))
                                .map(|attempt| (attempt.id.clone(), std::mem::take(&mut attempt.played))).unzip();
                            if replay == Some(false) && field.ftclive_loaded.as_ref() == Some(&loaded) {
                                return Ok(json!({"attempt":id}));
                            }
                            field.ftclive_loaded = Some(LoadedMatch {
                                label: loaded.label.clone(), teams: loaded.teams.clone(),
                            });
                            id
                        } else {
                            None
                        };
                        let planned = (source == AttemptSource::FtcLive && !in_play)
                            .then(|| field.attempts.last_mut())
                            .flatten()
                            .filter(|attempt| attempt.source == AttemptSource::Planned);
                        if let Some(id) = duplicate {
                            json!({"attempt":id})
                        } else if let Some(attempt) = planned {
                            // The planned playoff MATCH becomes the loaded one: same card, now with robots.
                            if attempt.label != loaded.label {
                                field.timeline.push(note(format!(
                                    "FTC Live cargó {} (se esperaba {})", loaded.label, attempt.label)));
                            }
                            attempt.label = loaded.label;
                            attempt.source = AttemptSource::FtcLive;
                            attempt.times = times;
                            for (station, team) in attempt.stations.iter_mut().zip(loaded.teams) {
                                *station = Station {
                                    team, check: None, items: pending_items(&self.checklists.short),
                                    bypass: false, flags: StationFlags::default(),
                                };
                            }
                            json!({"attempt":attempt.id})
                        } else {
                            let stations = loaded.teams.map(|team| Station {
                                team, check: None, items: pending_items(&self.checklists.short),
                                bypass: false, flags: StationFlags::default(),
                            });
                            let attempt = Attempt {
                                id: id.clone(), label: loaded.label, stations,
                                source, created_at: at.into(), match_state: None,
                                created_revision: self.revision + 1,
                                field_reset: SessionCheck::new(&self.checklists.reset),
                                match_started_at: None, match_ended_at: None, played: false, times,
                            };
                            if in_play {
                                field.attempts.insert(field.attempts.len().saturating_sub(1), attempt);
                            } else {
                                field.attempts.push(attempt);
                                field.handoff_ready_at = None;
                            }
                            json!({"attempt":id})
                        }
                    }
                    "attempt_edit" if actor.role == Role::Ftaa => {
                        // Practice fill-ins: the FTAA of this FIELD swaps a team number. Only in
                        // practice, never the MATCH label; the swapped station starts its checklist over.
                        field.require_fta_or_delegate(actor)?;
                        if p.get("label").is_some() { return Err(DENIED); }
                        let teams = match_teams(&p["teams"])?;
                        let short = &self.checklists.short;
                        let attempt = field.current_attempt(p)?;
                        if !is_practice_label(&attempt.label) { return Err(DENIED); }
                        let mut changes = Vec::new();
                        for (index, (station, team)) in attempt.stations.iter_mut().zip(teams).enumerate() {
                            if station.team != team {
                                changes.push(format!("{} {} → {}", STATION_LABELS[index],
                                    station.team.as_deref().unwrap_or("—"), team.as_deref().unwrap_or("—")));
                                let original = station.flags.swapped_from.take().or_else(|| station.team.take());
                                let swapped_from = original.filter(|original| Some(original) != team.as_ref());
                                *station = Station {
                                    team, check: None, items: pending_items(short),
                                    bypass: false, flags: StationFlags { swapped_from, ..StationFlags::default() },
                                };
                            }
                        }
                        if !changes.is_empty() {
                            let label = attempt.label.clone();
                            field.timeline.push(note(format!("Equipo cambiado en {label} (práctica): {}", changes.join(", "))));
                        }
                        json!({})
                    }
                    "attempt_edit" => {
                        let attempt = field.current_attempt(p)?;
                        let label = p.get("label").map(|_| text(p, "label", 80)).transpose()?;
                        let teams = p.get("teams").map(match_teams).transpose()?;
                        if let Some(label) = label {
                            attempt.label = label;
                        }
                        if let Some(teams) = teams {
                            for (station, team) in attempt.stations.iter_mut().zip(teams) {
                                station.team = team;
                            }
                        }
                        field.timeline.push(note("MATCH corregido".into()));
                        json!({})
                    }
                    "field_reset" => {
                        if actor.role != Role::FieldSupervisor {
                            field.require_fta_or_delegate(actor)?;
                        }
                        field.current_attempt(p)?.field_reset.update(p, actor, at, true)?;
                        json!({})
                    }
                    "station_flag" => {
                        field.require_fta_or_delegate(actor)?;
                        let index = station_index(p)?;
                        field.current_attempt(p)?.stations[index].flags.update(p, at)?;
                        json!({})
                    }
                    "match_start" | "match_end" => {
                        let last = field.attempts.len().checked_sub(1).ok_or(CONFLICT)?;
                        if kind == "match_start" {
                            field.attempts[last].start(at);
                        } else {
                            let index = field.match_in_play().unwrap_or(last);
                            field.attempts[index].end(at);
                        }
                        field.timeline.push(note(if kind == "match_start" {
                            "Inicio de MATCH registrado"
                        } else {
                            "Fin de MATCH registrado"
                        }.into()));
                        json!({})
                    }
                    "match_state" => {
                        use MatchState::{Aborted, Committed, Posted, Started};

                        let label = text(p, "label", 80)?;
                        let index = field.attempts.iter().rposition(|attempt| attempt.label == label)
                            .ok_or(CONFLICT)?;
                        let is_current = index + 1 == field.attempts.len();
                        let attempt = &mut field.attempts[index];
                        let mut state = serde_json::from_value(p["state"].clone()).map_err(|_| BAD)?;
                        let observed_at = p["at_ms"].as_i64().and_then(utc_string);
                        let observed_at = observed_at.as_deref().unwrap_or(at);
                        // Editing a posted score sends COMMIT and POST again: the MATCH stays posted.
                        if matches!((attempt.match_state, state), (Some(Posted), Committed))
                            && attempt.times.posted_at.as_deref().is_some_and(|posted| observed_at > posted)
                        {
                            attempt.times.score_changed_at = Some(observed_at.into());
                            state = Posted;
                        }
                        // A run only moves forward (STARTED < COMMITTED < POSTED; ABORTED ends it), so a
                        // late COMMIT/POST can land on an older MATCH. A new STARTED on the current attempt,
                        // later than its end, is a replay or a re-run of the same label: it starts over.
                        // So does one on an older attempt still STARTED: its ABORT was lost while offline.
                        let restart = matches!(state, Started)
                            && (matches!(attempt.match_state, Some(Started)) || is_current && attempt.match_state.is_some())
                            && attempt.match_ended_at.as_deref().is_none_or(|end| observed_at > end);
                        if restart {
                            attempt.match_started_at = None;
                            attempt.match_ended_at = None;
                            attempt.times.free_at = None;
                            attempt.times.posted_at = None;
                            attempt.times.score_changed_at = None;
                        } else {
                            match (attempt.match_state, state) {
                                (Some(Aborted), Started | Committed | Posted)
                                | (Some(Committed), Started | Aborted)
                                | (Some(Posted), Started | Aborted | Committed) => return Err(CONFLICT),
                                _ => {}
                            }
                        }
                        match state {
                            Started => attempt.start(observed_at),
                            Posted => {
                                attempt.end(observed_at);
                                attempt.times.posted_at.get_or_insert_with(|| observed_at.into());
                                attempt.times.free_at.get_or_insert_with(|| observed_at.into());
                            }
                            Aborted => attempt.end(observed_at),
                            Committed => {}
                        }
                        attempt.match_state = Some(state);
                        attempt.played = !matches!(state, Aborted);
                        if let Some(ms) = p["scheduled_ms"].as_i64() { attempt.times.scheduled_ms = Some(ms); }
                        if is_current && matches!(state, Started) { field.bring_back_next(&label); }
                        json!({})
                    }
                    "teams_in" => {
                        field.require_fta_or_delegate(actor)?;
                        let on = p["on"].as_bool().ok_or(BAD)?;
                        let times = &mut field.current_attempt(p)?.times;
                        if on { times.teams_in_at.get_or_insert_with(|| at.into()); } else { times.teams_in_at = None; }
                        json!({})
                    }
                    "delay_reason" => {
                        if actor.role != Role::Fta { return Err(DENIED); }
                        let attempt_id = text(p, "attempt", 80)?;
                        let part: CyclePart = serde_json::from_value(p["part"].clone()).map_err(|_| BAD)?;
                        let reason: Option<DelayReason> = serde_json::from_value(p["reason"].clone()).map_err(|_| BAD)?;
                        let reasons = &mut field.attempts.iter_mut().find(|attempt| attempt.id == attempt_id)
                            .ok_or(MISSING)?.times.delay_reasons;
                        match reason {
                            Some(reason) => reasons.insert(part, reason),
                            None => reasons.remove(&part),
                        };
                        json!({})
                    }
                    "check_item" | "station_bypass" => {
                        let attempt = field.current_attempt(p)?;
                        let station = station_index(p)?;
                        let entry = &mut attempt.stations[station];
                        if kind == "check_item" {
                            set_item(&mut entry.items, p)?;
                            attempt.note_check(at);
                        } else {
                            let on = p["on"].as_bool().ok_or(BAD)?;
                            entry.bypass = on;
                            let description = if on { "NO PARTICIPA" } else { "Participación restablecida" };
                            let observation = format!("{} · {} · {}", attempt.label, STATION_LABELS[station], description);
                            field.timeline.push(note(observation));
                        }
                        json!({})
                    }
                    "readiness" | "exception" | "station_issue" => {
                        let attempt = field.current_attempt(p)?;
                        let category = if kind == "station_issue" {
                            serde_json::from_value(p["category"].clone()).map_err(|_| BAD)?
                        } else {
                            IssueCategory::Other
                        };
                        let field_level = (kind == "exception" && p["station"].is_null())
                            || (category == IssueCategory::FieldDamage && p.get("station") == Some(&Value::Null));
                        let station = if field_level { None } else { Some(station_index(p)?) };
                        let team = station.map(|n| attempt.stations[n].team.clone().ok_or(BAD)).transpose()?;
                        if kind == "readiness" {
                            let status = text(p, "status", 24)?;
                            if !["CHECK_OK", "UNKNOWN"].contains(&status.as_str()) { return Err(BAD); }
                            let entry = &mut attempt.stations[station.ok_or(BAD)?];
                            let state = if status == "CHECK_OK" { ItemState::Ok } else { ItemState::Pending };
                            for item in &mut entry.items {
                                item.state = state;
                            }
                            entry.check = Some(note(status));
                            attempt.note_check(at);
                            json!({})
                        } else {
                            let observation = note(text(p, "text", 1000)?);
                            let nexus_ref = optional(p, "nexus_ref", 160)?;
                            if kind == "exception" && let Some(index) = station {
                                let entry = &mut attempt.stations[index];
                                for item in &mut entry.items {
                                    item.state = ItemState::Pending;
                                }
                                entry.check = Some(note("UNKNOWN".into()));
                            }
                            let issue = Issue {
                                id: id.clone(), attempt: attempt.id.clone(), station, team, category,
                                nexus_ref: (!nexus_ref.is_empty()).then_some(nexus_ref),
                                closed: false, assignee: None, observations: vec![observation],
                                photos: Vec::new(),
                                priority: if category == IssueCategory::FieldDamage { priority(p)? } else { None },
                            };
                            field.issues.push(issue);
                            json!({"issue": id})
                        }
                    }
                    "issue_priority" => {
                        if actor.role != Role::Fta { return Err(DENIED); }
                        let issue_id = text(p, "issue", 80)?;
                        let issue = field.issues.iter_mut().find(|i| i.id == issue_id).ok_or(MISSING)?;
                        if issue.category != IssueCategory::FieldDamage { return Err(BAD); }
                        issue.priority = priority(p)?;
                        let label = match issue.priority {
                            Some(Priority::High) => "ALTA", Some(Priority::Medium) => "MEDIA",
                            Some(Priority::Low) => "BAJA", None => "sin clasificar",
                        };
                        let summary = issue.observations.first().map(|n| n.text.clone()).unwrap_or_default();
                        field.timeline.push(note(format!("Prioridad de cancha: {label} · {summary}")));
                        json!({})
                    }
                    "photo_add" => {
                        field.require_fta_or_delegate(actor)?;
                        let photo = text(p, "photo", 40)?;
                        if !valid_photo_id(&photo) { return Err(BAD); }
                        let issue_id = text(p, "issue", 80)?;
                        let issue = field.issues.iter_mut().find(|i| i.id == issue_id).ok_or(MISSING)?;
                        if issue.photos.len() >= 20 { return Err(BAD); }
                        if !issue.photos.iter().any(|x| x.id == photo) {
                            issue.photos.push(Photo { id: photo, at: at.into(), by: actor.name.clone() });
                        }
                        json!({})
                    }
                    "observe" | "resolve" => {
                        let issue_id = text(p, "issue", 80)?;
                        let issue = field.issues.iter_mut().find(|i| i.id == issue_id && !i.closed).ok_or(MISSING)?;
                        if kind == "resolve" {
                            issue.closed = true;
                            issue.observations.push(note("Excepción cerrada".into()));
                        } else {
                            let observation = text(p, "text", 1000)?;
                            if p["claim"] == true {
                                if issue.assignee.as_ref().is_some_and(|a| a.id != actor.id) && actor.role != Role::Fta {
                                    return Err(CONFLICT);
                                }
                                issue.assignee = Some(actor.clone());
                            }
                            issue.observations.push(note(observation));
                        }
                        json!({})
                    }
                    "ownership" => {
                        if actor.role != Role::Hr {
                            field.require_fta_or_delegate(actor)?;
                        }
                        let transition = text(p, "action", 40)?;
                        if transition == "HANDOFF" && p["attempt"].as_str() != field.attempts.last().map(|a| a.id.as_str()) {
                            return Err(CONFLICT);
                        }
                        match transition.as_str() {
                            "CONFIRM_FTA" if field.owner == Owner::Unknown => field.owner = Owner::Fta,
                            "HANDOFF" if (field.owner != Owner::HeadReferee || field.hr_holds_previous_match(utc_millis(at), play_ms))
                                && !field.attempts.is_empty() => {
                                if handoff_needs_confirmation {
                                    return Err(HANDOFF_CONFIRMATION);
                                }
                                if field.owner == Owner::HeadReferee {
                                    let previous = field.attempts.iter()
                                        .find(|attempt| Some(attempt.id.as_str()) == field.handed_off.as_deref())
                                        .map_or("MATCH anterior", |attempt| attempt.label.as_str());
                                    let text = format!("OVERRIDE: el HR seguía con el FIELD de {previous}; FIELD retomado para el handoff");
                                    field.timeline.push(note(text));
                                }
                                field.owner = Owner::HeadReferee;
                                field.return_requested = false;
                                field.handed_off = field.attempts.last().map(|attempt| attempt.id.clone());
                                if let Some(attempt) = field.attempts.last_mut() {
                                    attempt.times.handoff_at = Some(at.into());
                                    attempt.played &= attempt.source != AttemptSource::Manual;
                                }
                            }
                            "REQUEST_RETURN" if field.owner == Owner::HeadReferee && !field.return_requested => field.return_requested = true,
                            "RETURN_ACCEPTED" if field.owner == Owner::HeadReferee && field.return_requested => field.owner = Owner::Fta,
                            "RETURN_DECLINED" if field.owner == Owner::HeadReferee && field.return_requested => field.return_requested = false,
                            "ROBOTS_RELEASED" if field.owner == Owner::HeadReferee => {
                                // "MATCH terminado, ya pueden recoger robots": closes the MATCH if still open.
                                let in_play = field.match_in_play();
                                if let Some(index) = in_play {
                                    field.attempts[index].end(at);
                                }
                                let handed_off = field.handed_off.as_deref();
                                if let Some(index) = in_play.or_else(|| field.attempts.iter().position(|attempt| Some(attempt.id.as_str()) == handed_off)) {
                                    let attempt = &mut field.attempts[index];
                                    attempt.release(at, play_ms);
                                    // By hand, this tap is the only sign that the MATCH was played.
                                    attempt.played |= attempt.source == AttemptSource::Manual;
                                }
                                field.owner = Owner::Fta;
                            }
                            // Override: the FTA side takes the FIELD back without waiting for the HR.
                            "TAKE_BACK" if actor.role != Role::Hr && field.owner == Owner::HeadReferee => field.owner = Owner::Fta,
                            "TAKE_BACK" if actor.role == Role::Hr => return Err(DENIED),
                            _ => return Err(CONFLICT),
                        }
                        if field.owner == Owner::Fta {
                            field.return_requested = false;
                            field.handed_off = None;
                        }
                        field.timeline.push(note(if transition == "TAKE_BACK" {
                            "OVERRIDE: FIELD recuperado sin esperar al HR".into()
                        } else {
                            transition
                        }));
                        json!({})
                    }
                    _ => return Err(BAD),
                };
                field.refresh_handoff(at);
                result
            }
        };
        self.revision += 1;
        Ok(result)
    }
}

const STATION_LABELS: [&str; 4] = ["RED 1", "RED 2", "BLUE 1", "BLUE 2"];

struct ViewInfo<'a> {
    first_seen: HashMap<&'a str, (u64, usize)>,
    notes_by_team: HashMap<&'a str, Vec<&'a Observation>>,
    history_by_team: HashMap<&'a str, Vec<Value>>,
    uninspected: HashSet<&'a str>,
    now: Option<i64>,
    play_ms: i64,
    show_details: bool,
    show_fta_tools: bool,
    active_fields: usize,
    zone: Option<&'a LocalZone>,
    schedule: &'a [ScheduledMatch],
    manual_schedule: Option<&'a ManualSchedule>,
}

impl Field {
    fn current_attempt(&mut self, data: &Value) -> Result<&mut Attempt, Failure> {
        let id = text(data, "attempt", 80)?;
        self.attempts.last_mut().filter(|attempt| attempt.id == id).ok_or(CONFLICT)
    }

    /// The MATCH in play. FTC Live loads the next one seconds after a START, so it may not be the
    /// last attempt: look back as far as the MATCH handed off to the HR, and no further.
    fn match_in_play(&self) -> Option<usize> {
        let first = self.handed_off.as_deref()
            .and_then(|id| self.attempts.iter().position(|attempt| attempt.id == id))
            .unwrap_or(self.attempts.len().saturating_sub(1));
        (first..self.attempts.len()).rfind(|&index| self.attempts[index].in_match())
    }

    /// On (re)connect FTC Live may list several unplayed MATCHES without saying which one is loaded.
    /// One the app saw running is unplayed again, so it was aborted (or is a replay) and is the loaded
    /// one; otherwise the MATCH the app already had, if it is still listed.
    fn loaded_among(&mut self, mut choices: Vec<LoadedMatch>, at: &str) -> Option<LoadedMatch> {
        let current = self.attempts.last()?.label.clone();
        let ran = choices.iter().enumerate().rev().filter(|(_, choice)| choice.label != current).find_map(|(index, choice)| {
            let attempt = self.attempts.iter_mut().rfind(|attempt| attempt.label == choice.label)?;
            match attempt.match_state? {
                // The ABORT arrived, and later another MATCH was loaded.
                MatchState::Aborted => None,
                MatchState::Started => {
                    attempt.end(at);
                    attempt.match_state = Some(MatchState::Aborted);
                    Some(index)
                }
                MatchState::Committed | MatchState::Posted => Some(index),
            }
        });
        let index = ran.or_else(|| choices.iter().position(|choice| choice.label == current))?;
        Some(choices.swap_remove(index))
    }

    /// FTC Live loads an aborted MATCH again and, when it starts, goes back to the next one that was
    /// already loaded without a new notice. That one returns with its checklist.
    fn bring_back_next(&mut self, started: &str) {
        let Some(position) = self.attempts.len().checked_sub(2) else { return };
        let next = &self.attempts[position];
        let ran_before = self.attempts[..position].iter()
            .any(|attempt| attempt.label == started && matches!(attempt.match_state, Some(MatchState::Aborted)));
        if !ran_before || next.source != AttemptSource::FtcLive || next.label == started
            || next.match_state.is_some() || next.match_started_at.is_some() { return; }
        let next = self.attempts.remove(position);
        let teams = std::array::from_fn(|index| next.stations[index].team.clone());
        self.ftclive_loaded = Some(LoadedMatch { label: next.label.clone(), teams });
        self.handoff_ready_at = None;
        self.attempts.push(next);
    }

    fn require_fta_or_delegate(&self, actor: &Actor) -> Result<(), Failure> {
        if actor.role == Role::Fta || self.delegate.as_ref().is_some_and(|a| a.id == actor.id) {
            Ok(())
        } else if actor.role == Role::Ftaa {
            Err(NOT_DELEGATE)
        } else {
            Err(DENIED)
        }
    }

    pub(crate) fn source_field_id(&self, number: u32) -> Option<&str> {
        (self.number() == Some(number)).then_some(self.id.as_str())
    }

    /// FTC Live FIELD number taken from the name's last word ("FIELD 3" → 3, "Cancha 12" → 12).
    pub(crate) fn number(&self) -> Option<u32> {
        let last = self.name.trim().rsplit(' ').next()?;
        last.parse().ok().filter(|n| *n > 0 && last.bytes().all(|b| b.is_ascii_digit()))
    }

    fn station_issue(&self, attempt: &Attempt, index: usize) -> Option<&Issue> {
        self.issues.iter().find(|issue| {
            !issue.closed && issue.attempt == attempt.id && issue.station == Some(index)
        })
    }

    /// The HR still holds the FIELD for a MATCH that is over (committed, posted, aborted, ended
    /// by the HR, or started longer ago than the MATCH lasts) while another MATCH is loaded: the
    /// HR skipped «robots released». The FTA side may then hand off the current MATCH directly.
    /// While the handed-off MATCH is in play, the FIELD stays the HR's (FTC Live loads the next
    /// MATCH seconds after a START). The time rule covers a COMMIT that never arrives.
    fn hr_holds_previous_match(&self, now: Option<i64>, play_ms: i64) -> bool {
        let (Some(handed), Some(current)) = (self.handed_off.as_deref(), self.attempts.last()) else { return false };
        let played = |attempt: &Attempt| attempt.match_started_at.as_deref().and_then(utc_millis)
            .zip(now).is_some_and(|(start, now)| now - start >= play_ms);
        let over = |attempt: &Attempt| !attempt.in_match() || played(attempt)
            || matches!(attempt.match_state, Some(MatchState::Committed | MatchState::Posted | MatchState::Aborted));
        self.owner == Owner::HeadReferee && handed != current.id
            && self.attempts.iter().find(|attempt| attempt.id == handed).is_none_or(over)
    }

    fn refresh_handoff(&mut self, at: &str) {
        let ready = self.attempts.last().is_some_and(|attempt| {
            attempt.stations.iter().enumerate().all(|(index, station)| {
                station_ready(station.status(self.station_issue(attempt, index), attempt.source == AttemptSource::Planned))
            })
        });
        if let Some(attempt) = self.attempts.last_mut().filter(|attempt| attempt.match_started_at.is_none()) {
            if ready { attempt.times.ready_at.get_or_insert_with(|| at.into()); } else { attempt.times.ready_at = None; }
        }
        if ready && self.owner == Owner::Fta && self.attempts.last().is_some_and(Attempt::waits_handoff) {
            self.handoff_ready_at.get_or_insert_with(|| at.into());
        } else {
            self.handoff_ready_at = None;
        }
    }

    fn view(&self, info: &ViewInfo<'_>) -> Value {
        let (current, red_ready, blue_ready) = self.attempts.last().map_or(
            (Value::Null, false, false),
            |attempt| {
                let order = (attempt.created_revision, self.attempts.len() - 1);
                let stations: [(_, _); 4] = std::array::from_fn(|index| {
                    attempt.stations[index].view(index, self.station_issue(attempt, index), order, info,
                        attempt.source == AttemptSource::Planned)
                });
                let ready = |alliance: &[(&str, Value)]| {
                    alliance.iter().all(|(status, _)| station_ready(status))
                };
                let [red_ready, blue_ready] = [ready(&stations[..2]), ready(&stations[2..])];
                let current = json!({
                    "id": attempt.id,
                    "label": attempt.label,
                    "source": attempt.source,
                    "created_at": attempt.created_at,
                    "match_state": attempt.match_state,
                    "match_started_at": attempt.match_started_at,
                    "match_ended_at": attempt.match_ended_at,
                    "field_reset": attempt.field_reset.view(),
                    "stations": stations.map(|(_, view)| view),
                });
                (current, red_ready, blue_ready)
            },
        );
        let banner = match self.owner {
            Owner::Unknown => "UNKNOWN",
            Owner::Fta if red_ready && blue_ready
                && self.attempts.last().is_some_and(Attempt::waits_handoff) => "LISTO_PARA_HANDOFF",
            Owner::Fta => "FTA_OWNS",
            Owner::HeadReferee if self.return_requested => "RETURN_REQ",
            Owner::HeadReferee => "HR_OWNS",
        };
        let issues: Vec<_> = self.issues.iter().map(|issue| issue.view(info.show_details)).collect();
        let metrics = self.metrics(info.now, info.zone);
        let mut view = json!({
            "id": self.id,
            "name": self.name,
            "owner": self.owner,
            "return_requested": self.return_requested,
            "hr_previous_match": self.hr_holds_previous_match(info.now, info.play_ms),
            "delegate": self.delegate,
            "banner": banner,
            "alliances": {
                "red": if red_ready { "READY" } else { "PENDING" },
                "blue": if blue_ready { "READY" } else { "PENDING" },
            },
            "session_check": self.session_check.view(),
            "current": current,
            "issues": issues,
            "alerts": self.alerts(info),
            "ftclive_loaded": self.ftclive_loaded,
            "schedule": schedule_view(self.attempts.last(), info),
        });
        if info.show_fta_tools {
            view["timeline"] = json!(&self.timeline[self.timeline.len().saturating_sub(50)..]);
            view["metrics"] = json!(metrics);
        }
        view
    }

    fn metrics(&self, now: Option<i64>, zone: Option<&LocalZone>) -> FieldMetrics {
        let Some(now) = now else { return FieldMetrics::default() };
        let local_day = |ms: i64| {
            let offset = zone.map_or(0, |zone| zone.offset(ms));
            (ms + offset).div_euclid(DAY_MS)
        };
        let today = local_day(now);
        let matches_today = self.attempts.iter().filter(|attempt| {
            attempt.match_started_at.as_deref().and_then(utc_millis).is_some_and(|ms| local_day(ms) == today)
        }).count();
        let mut total = 0.0;
        let mut cycles = 0;
        let mut last_cycle_s = None;
        for interval in self.attempts.windows(2) {
            let from = utc_millis(&interval[0].created_at);
            let to = utc_millis(&interval[1].created_at);
            if let Some((from, to)) = from.zip(to)
                && to > from && local_day(from) == today && local_day(to) == today
            {
                let seconds = (to - from) as f64 / 1000.0;
                total += seconds;
                cycles += 1;
                last_cycle_s = Some(seconds);
            }
        }
        FieldMetrics {
            matches_today,
            cycle_avg_s: (cycles > 0).then(|| total / cycles as f64),
            last_cycle_s,
            cycles,
        }
    }

    fn alerts(&self, info: &ViewInfo<'_>) -> Vec<&'static str> {
        let mut alerts = Vec::new();
        let current = self.attempts.last();
        let active_here = usize::from(current.is_some_and(Attempt::in_match));
        if info.active_fields > active_here {
            alerts.push("OTHER_FIELD_IN_MATCH");
        }
        if let Some(loaded) = &self.ftclive_loaded
            && !current.is_some_and(|attempt| attempt.matches(loaded) || attempt.source == AttemptSource::Planned)
        {
            alerts.push("SOURCE_MISMATCH");
        }
        alerts
    }

    /// Fixed thresholds from v0.1, for the FTA when the cycle cannot be measured against a plan.
    fn slow_alerts(&self, info: &ViewInfo<'_>, banner: &str) -> Vec<&'static str> {
        let mut alerts = Vec::new();
        let current = self.attempts.last();
        let metrics = self.metrics(info.now, info.zone);
        let age = |at: Option<&str>| {
            info.now.zip(at.and_then(utc_millis)).map(|(now, at)| now - at)
        };
        if metrics.cycles >= 3
            && let Some((elapsed, avg)) = age(current.map(|attempt| attempt.created_at.as_str())).zip(metrics.cycle_avg_s)
            && elapsed as f64 > avg * 2_000.0
        {
            alerts.push("CYCLE_LONG");
        }
        if banner == "LISTO_PARA_HANDOFF" && age(self.handoff_ready_at.as_deref()).is_some_and(|ms| ms > 60_000) {
            alerts.push("HANDOFF_SLOW");
        }
        if self.owner == Owner::HeadReferee
            && age(self.timeline.iter().rev().find(|entry| entry.text == "HANDOFF").map(|entry| entry.at.as_str()))
                .is_some_and(|ms| ms > 360_000)
        {
            alerts.push("HR_LONG");
        }
        alerts
    }
}

#[derive(Default, Serialize)]
struct FieldMetrics {
    matches_today: usize,
    cycle_avg_s: Option<f64>,
    last_cycle_s: Option<f64>,
    #[serde(skip)]
    cycles: usize,
}

fn station_ready(status: &str) -> bool {
    matches!(status, "READY" | "NO_PARTICIPA")
}

fn is_practice_label(label: &str) -> bool {
    same_match_label(label, &format!("P{}", label.trim_start_matches(|c: char| !c.is_ascii_digit())))
}

/// FTC Live says "P1" / "Q12" and Nexus says "Practice 1" / "Qualification 12" for the same MATCH.
/// "M3" → 3 (FTC Live names playoff MATCHES M1, M2…).
fn playoff_number(label: &str) -> Option<u32> {
    let rest = label.trim().strip_prefix(['M', 'm'])?;
    rest.parse::<u32>().ok().filter(|n| *n > 0 && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// FIELD of each bracket MATCH, per Competition Manual tables 13-4/13-5/13-6 (2 FIELDS).
/// The "if required" final is left to FTC Live.
fn playoff_field(alliances: u32, number: u32) -> Option<u32> {
    let alternating = |last: u32, finals: &[u32]| {
        if (1..=last).contains(&number) { Some(2 - number % 2) }
        else if finals.contains(&number) { Some(1) } else { None }
    };
    match alliances {
        4 => (1..=6).contains(&number).then_some(1),
        6 => alternating(9, &[10]),
        8 => alternating(12, &[13, 14]),
        _ => None,
    }
}

/// Number of playoff ALLIANCES from the teams that played Qualification (table 13-2).
fn playoff_alliances(teams: usize) -> Option<u32> {
    match teams {
        4..=10 => Some(2),
        11..=20 => Some(4),
        21..=40 => Some(6),
        41..=64 => Some(8),
        _ => None,
    }
}

fn same_match_label(a: &str, b: &str) -> bool {
    canonical_label(a) == canonical_label(b)
}

fn canonical_label(label: &str) -> String {
    let label = label.trim().to_ascii_lowercase();
    let digits = label.trim_start_matches(|c: char| !c.is_ascii_digit());
    let prefix = label[..label.len() - digits.len()].trim();
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        let number = digits.trim_start_matches('0');
        match prefix {
            "p" | "practice" => return format!("p{number}"),
            "q" | "qual" | "qualification" => return format!("q{number}"),
            _ => {}
        }
    }
    label
}

/// "Q12" or "Qualification 12" → 12.
pub(crate) fn qualification_number(label: &str) -> Option<u32> {
    canonical_label(label).strip_prefix('q')?.parse().ok().filter(|number| *number > 0)
}

/// Planned START from the sources, and which one gave it. NEXUS entries come first (decision E7).
pub fn planned_start(schedule: &[ScheduledMatch], label: &str) -> Option<(i64, &'static str)> {
    let entry = schedule.iter()
        .find(|entry| same_match_label(&entry.label, label) && entry.scheduled_ms.is_some_and(|ms| utc_string(ms).is_some()))?;
    Some((entry.scheduled_ms?, if entry.source == "FTC_LIVE" { "FTC_LIVE" } else { "NEXUS" }))
}

fn schedule_view(attempt: Option<&Attempt>, info: &ViewInfo<'_>) -> Value {
    let known = attempt.and_then(|attempt| {
        let actual = attempt.match_started_at.as_deref().and_then(utc_millis).or(info.now)?;
        if let Some((scheduled, source)) = planned_start(info.schedule, &attempt.label) {
            return Some((actual, scheduled, source));
        }
        let number: u32 = attempt.label.strip_prefix('Q')?.parse().ok()?;
        Some((actual, info.manual_schedule?.start_of(number, actual, info.zone?)?, "MANUAL"))
    });
    let Some((actual, scheduled, source)) = known else {
        return json!({"state":"UNKNOWN","delta_min":null,"scheduled_at":null,"source":null});
    };
    let delta = actual - scheduled;
    let state = match delta {
        ms if ms > 120_000 => "DELAYED",
        ms if ms < -120_000 => "AHEAD",
        _ => "ON_TIME",
    };
    json!({
        "state":state,"delta_min":(delta as f64 / 60_000.0).round() as i64,
        "scheduled_at":utc_string(scheduled),"source":source,
    })
}

impl Issue {
    fn view(&self, show_details: bool) -> Value {
        let mut view = json!({
            "id": self.id,
            "category": self.category,
            "attempt": self.attempt,
            "station": self.station,
            "team": self.team,
            "closed": self.closed,
            "assignee": self.assignee,
            "priority": self.priority,
        });
        if show_details {
            view["observations"] = json!(self.observations);
            view["nexus_ref"] = json!(self.nexus_ref);
            view["photos"] = json!(self.photos);
        }
        view
    }
}

impl Station {
    fn status(&self, issue: Option<&Issue>, planned: bool) -> &'static str {
        if planned && self.team.is_none() {
            "WAITING"
        } else if self.bypass || self.team.is_none() {
            "NO_PARTICIPA"
        } else if self.flags.not_arrived {
            "NOT_ARRIVED"
        } else if issue.is_some() {
            "ISSUE"
        } else if first_pending(&self.items).is_none() {
            "READY"
        } else {
            "PENDING"
        }
    }

    fn view(
        &self, index: usize, issue: Option<&Issue>, order: (u64, usize), info: &ViewInfo<'_>, planned: bool,
    ) -> (&'static str, Value) {
        let status = self.status(issue, planned);
        let pending = if matches!(status, "NO_PARTICIPA" | "WAITING") { None } else { first_pending(&self.items) };
        let opening = issue.and_then(|issue| {
            issue.observations.first().map(|note| (issue.category, note))
        });
        let issue_since = opening.map(|(_, note)| note.at.as_str());
        let issue_summary = opening.map(|(category, note)| json!({"category":category,"text":note.text}));
        let mut alerts = Vec::new();
        let mut notes = &[][..];
        if let Some(team) = self.team.as_deref() {
            if info.first_seen.get(team) == Some(&order) {
                alerts.push("FIRST_TIME");
            }
            if info.uninspected.contains(team) {
                alerts.push("UNINSPECTED");
            }
            if let Some(team_notes) = info.notes_by_team.get(team) {
                alerts.push("NOTE");
                notes = team_notes.as_slice();
            }
        }
        if let Some((now, since)) = info.now.zip(issue_since.and_then(utc_millis))
            && now - since > 120_000
        {
            alerts.push("TRIAGE_LONG");
        }
        if self.flags.not_arrived
            && let Some((now, since)) = info.now.zip(self.flags.not_arrived_since.as_deref().and_then(utc_millis))
            && now - since > 120_000
        {
            alerts.push("NOT_ARRIVED_LONG");
        }
        let mut view = json!({
            "station": STATION_LABELS[index],
            "team": self.team,
            "swapped_from": self.flags.swapped_from,
            "items": self.items,
            "status": status,
            "first_pending": pending,
            "issue_since": issue_since,
            "issue": issue_summary,
            "alerts": alerts,
            "bypass": self.bypass,
            "not_arrived": self.flags.not_arrived,
            "not_arrived_since": self.flags.not_arrived_since,
        });
        if info.show_details {
            view["notes"] = json!(notes.iter().map(|note| {
                json!({"at":note.at,"text":note.text})
            }).collect::<Vec<_>>());
            view["history"] = json!(self.team.as_deref()
                .and_then(|team| info.history_by_team.get(team)).cloned().unwrap_or_default());
        }
        (status, view)
    }
}

fn station_index(data: &Value) -> Result<usize, Failure> {
    match data["station"].as_u64() {
        Some(index @ 0..=3) => Ok(index as usize),
        _ => Err(BAD),
    }
}

// SQLite writes UTC timestamps in this format. The absolute epoch is immaterial for elapsed time.
pub(crate) fn utc_millis(value: &str) -> Option<i64> {
    let (date, time) = value.strip_suffix('Z')?.split_once('T')?;
    let (year, date) = date.split_once('-')?;
    let (month, day) = date.split_once('-')?;
    let year: i64 = year.parse().ok()?;
    let month: usize = month.parse().ok()?;
    let day: i64 = day.parse().ok()?;
    let (hour, time) = time.split_once(':')?;
    let (minute, time) = time.split_once(':')?;
    let (second, fraction) = time.split_once('.').unwrap_or((time, ""));
    let (hour, minute, second): (i64, i64, i64) = (
        hour.parse().ok()?, minute.parse().ok()?, second.parse().ok()?,
    );
    let month_offsets = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    if !(1..=9999).contains(&year) || !(1..=31).contains(&day)
        || !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..60).contains(&second)
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let offset = month_offsets.get(month.checked_sub(1)?)?;
    let prior_year = year - 1;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = prior_year * 365 + prior_year / 4 - prior_year / 100 + prior_year / 400
        + offset + day + i64::from(leap && month > 2);
    let millis = fraction.bytes().chain(b"000".iter().copied()).take(3)
        .fold(0, |ms, digit| ms * 10 + i64::from(digit - b'0'));
    Some((days - 719_163) * DAY_MS + ((hour * 60 + minute) * 60 + second) * 1000 + millis)
}

const DAY_MS: i64 = 86_400_000;

pub(crate) fn utc_string(ms: i64) -> Option<String> {
    let days_since_epoch = ms.div_euclid(DAY_MS);
    if !(-719_162..=2_932_896).contains(&days_since_epoch) {
        return None;
    }
    let ordinal = days_since_epoch + 719_162;
    let start_of_year = |year: i64| {
        let previous = year - 1;
        previous * 365 + previous / 4 - previous / 100 + previous / 400
    };
    let mut year = ordinal / 365 + 1;
    while start_of_year(year) > ordinal {
        year -= 1;
    }
    let mut day = ordinal - start_of_year(year) + 1;
    let mut month = 1;
    let february = if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) { 29 } else { 28 };
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if day <= length {
            break;
        }
        day -= length;
        month += 1;
    }
    let time = ms.rem_euclid(DAY_MS);
    let (hour, minute, second, millis) = (
        time / 3_600_000, time / 60_000 % 60, time / 1_000 % 60, time % 1_000,
    );
    Some(format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z"))
}

/// The host's IANA database: `$TZDIR`, else `/usr/share/zoneinfo` (Linux and macOS).
fn zoneinfo_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("TZDIR").map(std::path::PathBuf::from)
        .or_else(|| Some("/usr/share/zoneinfo".into()))
        .filter(|dir| dir.is_dir())
}

fn safe_zone_name(zone: &str) -> bool {
    zone.split('/').all(|part| !part.is_empty() && part != "." && part != ".."
        && part.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+')))
}

/// The zone must exist in the zoneinfo database or, on Windows (no zoneinfo), in the
/// system ICU.
fn valid_timezone(zone: &str) -> bool {
    safe_zone_name(zone) && match zoneinfo_dir() {
        Some(dir) => dir.join(zone).is_file(),
        None => system_zone_known(zone),
    }
}

#[cfg(windows)]
fn system_zone_known(zone: &str) -> bool { icu::known(zone) }

#[cfg(not(windows))]
fn system_zone_known(_: &str) -> bool { true }

#[cfg(windows)]
fn icu_zone(timezone: &str) -> Option<LocalZone> {
    (zoneinfo_dir().is_none() && safe_zone_name(timezone) && icu::known(timezone))
        .then(|| LocalZone::Icu(timezone.to_owned()))
}

#[cfg(not(windows))]
fn icu_zone(_: &str) -> Option<LocalZone> { None }

/// Windows has no zoneinfo but ships ICU with the IANA zones (icu.dll, Windows 10 1903+).
#[cfg(windows)]
mod icu {
    use std::ffi::{c_char, c_void};

    const GREGORIAN: i32 = 1;
    const ZONE_OFFSET: i32 = 15;
    const DST_OFFSET: i32 = 16;

    // raw-dylib: links against icu.dll without an import library.
    #[link(name = "icu", kind = "raw-dylib")]
    unsafe extern "C" {
        fn ucal_open(zone: *const u16, len: i32, locale: *const c_char, kind: i32, status: *mut i32) -> *mut c_void;
        fn ucal_close(calendar: *mut c_void);
        fn ucal_setMillis(calendar: *mut c_void, millis: f64, status: *mut i32);
        fn ucal_get(calendar: *const c_void, field: i32, status: *mut i32) -> i32;
        fn ucal_getCanonicalTimeZoneID(
            id: *const u16, len: i32, result: *mut u16, capacity: i32, is_system: *mut i8, status: *mut i32,
        ) -> i32;
    }

    fn utf16(zone: &str) -> Vec<u16> { zone.encode_utf16().collect() }

    pub(super) fn known(zone: &str) -> bool {
        let id = utf16(zone);
        let mut canonical = [0u16; 128];
        let (mut system, mut status) = (0i8, 0i32);
        // SAFETY: both buffers are valid for the lengths passed; ICU writes at most `capacity` units.
        unsafe {
            ucal_getCanonicalTimeZoneID(
                id.as_ptr(), id.len() as i32, canonical.as_mut_ptr(), canonical.len() as i32, &mut system, &mut status,
            );
        }
        status <= 0 && system != 0
    }

    /// Milliseconds east of UTC at `utc` (ms since the epoch), DST included.
    pub(super) fn offset(zone: &str, utc: i64) -> Option<i64> {
        let id = utf16(zone);
        let mut status = 0i32;
        // SAFETY: `id` is valid for its length, the locale is NUL-terminated, and the
        // calendar is closed before returning.
        unsafe {
            let calendar = ucal_open(id.as_ptr(), id.len() as i32, c"en".as_ptr(), GREGORIAN, &mut status);
            if calendar.is_null() { return None; }
            ucal_setMillis(calendar, utc as f64, &mut status);
            let zone_ms = ucal_get(calendar, ZONE_OFFSET, &mut status);
            let dst_ms = ucal_get(calendar, DST_OFFSET, &mut status);
            ucal_close(calendar);
            (status <= 0).then(|| i64::from(zone_ms) + i64::from(dst_ms))
        }
    }
}

// The host's zoneinfo is already the source used to validate event timezones.
enum LocalZone {
    Tzif(Tzif),
    #[cfg(windows)]
    Icu(String),
}

impl LocalZone {
    fn load(timezone: &str) -> Option<Self> {
        Tzif::load(timezone).map(Self::Tzif).or_else(|| icu_zone(timezone))
    }

    fn offset(&self, utc: i64) -> i64 {
        match self {
            Self::Tzif(zone) => zone.offset(utc),
            #[cfg(windows)]
            Self::Icu(zone) => icu::offset(zone, utc).unwrap_or(0),
        }
    }

    fn local_to_utc(&self, local: i64) -> Option<i64> {
        match self {
            Self::Tzif(zone) => zone.local_to_utc(local),
            // The offsets a day either side cover any transition near `local`.
            #[cfg(windows)]
            Self::Icu(_) => [local.saturating_sub(DAY_MS), local.saturating_add(DAY_MS)].into_iter()
                .map(|at| self.offset(at))
                .filter_map(|offset| {
                    let utc = local.checked_sub(offset)?;
                    (self.offset(utc) == offset && utc_string(utc).is_some()).then_some(utc)
                })
                .min(),
        }
    }
}

struct Tzif {
    initial_offset: i64,
    transitions: Vec<(i64, i64)>,
}

impl Tzif {
    fn load(timezone: &str) -> Option<Self> {
        if !safe_zone_name(timezone) {
            return None;
        }
        let file = std::fs::read(zoneinfo_dir()?.join(timezone)).ok()?;
        let counts = |header: &[u8]| -> Option<[usize; 6]> {
            if !header.starts_with(b"TZif") {
                return None;
            }
            let mut sizes = [0; 6];
            for (slot, bytes) in sizes.iter_mut().zip(header.get(20..44)?.chunks_exact(4)) {
                *slot = u32::from_be_bytes(bytes.try_into().ok()?) as usize;
            }
            Some(sizes)
        };
        let parse_block = |header: &[u8], width| -> Option<Self> {
            let [_, _, _, transitions, types, _] = counts(header)?;
            let idx_start = 44 + transitions * width;
            let indices = header.get(idx_start..idx_start + transitions)?;
            let meta = header.get(idx_start + transitions..idx_start + transitions + types * 6)?;
            let offset = |index: usize| -> Option<i64> {
                let bytes = meta.get(index * 6..index * 6 + 4)?;
                Some(i64::from(i32::from_be_bytes(bytes.try_into().ok()?)) * 1_000)
            };
            let mut entries = Vec::with_capacity(indices.len());
            for (bytes, index) in header[44..idx_start].chunks_exact(width).zip(indices) {
                let time = if width == 8 {
                    i64::from_be_bytes(bytes.try_into().ok()?)
                } else {
                    i64::from(i32::from_be_bytes(bytes.try_into().ok()?))
                };
                entries.push((time.saturating_mul(1_000), offset(usize::from(*index))?));
            }
            Some(Self { initial_offset: offset(0)?, transitions: entries })
        };
        if file.get(4) == Some(&0) {
            return parse_block(&file, 4);
        }
        let [utc, standard, leaps, transitions, types, names] = counts(&file)?;
        let next = 44 + transitions * 5 + types * 6 + names + leaps * 8 + standard + utc;
        parse_block(file.get(next..)?, 8)
    }

    fn offset(&self, utc: i64) -> i64 {
        let index = self.transitions.partition_point(|(at, _)| *at <= utc);
        index.checked_sub(1).map_or(self.initial_offset, |i| self.transitions[i].1)
    }

    fn local_to_utc(&self, local: i64) -> Option<i64> {
        // Choose the first occurrence of a folded local time and reject nonexistent local times.
        std::iter::once(self.initial_offset).chain(self.transitions.iter().map(|(_, offset)| *offset))
            .filter_map(|offset| {
                let utc = local.checked_sub(offset)?;
                (self.offset(utc) == offset && utc_string(utc).is_some()).then_some(utc)
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "2026-11-27T23:59:40.500Z";

    #[test]
    fn timezone_names_are_checked_without_path_tricks() {
        for bad in ["", "/UTC", "America/", "../etc/passwd", "America/./Mexico_City", "America\\Mexico_City", "Amé/x"] {
            assert!(!safe_zone_name(bad), "{bad}");
        }
        for good in ["UTC", "America/Mexico_City", "America/Argentina/Buenos_Aires", "Etc/GMT+6"] {
            assert!(safe_zone_name(good), "{good}");
        }
        if zoneinfo_dir().is_some() || cfg!(windows) {
            assert!(valid_timezone("America/Monterrey"));
            assert!(!valid_timezone("America/Nowhere"));
        }
    }

    fn actor(role: Role) -> Actor {
        Actor { id: "user".into(), name: "Ana".into(), role, event: None }
    }

    fn apply(
        event: &mut Event, role: Role, kind: &str, id: &str, data: Value,
    ) -> Result<Value, Failure> {
        let action = Action {
            kind: kind.into(), event: Some(event.id.clone()), revision: Some(event.revision),
            request_id: id.into(), data,
        };
        event.apply(&action, &actor(role), AT, id.into(), None)
    }

    fn event_with_attempt() -> Event {
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Monterrey"
        })).unwrap();
        apply(&mut event, Role::Fta, "field", "f1", json!({"name":"FIELD 1"})).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m1", json!({
            "field":"f1", "label":"Q1", "teams":["001","002","003",null]
        })).unwrap();
        event
    }

    fn source_match_event() -> Event {
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Monterrey"
        })).unwrap();
        apply(&mut event, Role::Fta, "field", "f1", json!({"name":"FIELD 1"})).unwrap();
        event
    }

    fn source_match_action(event: &mut Event, kind: &str, data: Value) -> Result<Value, Failure> {
        let id = format!("source-{}", event.revision);
        let action = Action {
            kind: kind.into(), event: Some(event.id.clone()), revision: Some(event.revision),
            request_id: id.clone(), data,
        };
        let system = Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) };
        event.apply(&action, &system, AT, id, None)
    }

    fn load_match(event: &mut Event, label: &str, first_team: &str) {
        source_match_action(event, "attempt", json!({
            "field":"f1", "label":label, "source":"FTC_LIVE",
            "teams":[first_team,"70102","70103","70104"]
        })).unwrap();
    }

    fn set_match_state(event: &mut Event, label: &str, state: &str) -> Result<Value, Failure> {
        let at_ms = 1_800_000_000_000 + event.revision as i64 * 1000;
        source_match_action(event, "match_state", json!({
            "field":"f1", "label":label, "state":state, "at_ms":at_ms
        }))
    }

    #[test]
    fn match_state_updates_previous_match_without_touching_current_match() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        load_match(&mut event, "Q2", "70105");
        let current = serde_json::to_value(&event.fields[0].attempts[1]).unwrap();

        set_match_state(&mut event, "Q1", "COMMITTED").unwrap();
        set_match_state(&mut event, "Q1", "POSTED").unwrap();

        let attempts = &event.fields[0].attempts;
        assert!(matches!(attempts[0].match_state, Some(MatchState::Posted)));
        assert!(attempts[0].match_ended_at.is_some());
        assert_eq!(serde_json::to_value(&attempts[1]).unwrap(), current);
    }

    #[test]
    fn match_state_updates_latest_attempt_with_repeated_label() {
        let mut event = source_match_event();
        for team in ["70101", "70105", "70106"] {
            load_match(&mut event, "T-1", team);
        }
        load_match(&mut event, "T-2", "70107");

        set_match_state(&mut event, "T-1", "COMMITTED").unwrap();

        let attempts = &event.fields[0].attempts;
        assert!(attempts[0].match_state.is_none());
        assert!(attempts[1].match_state.is_none());
        assert!(matches!(attempts[2].match_state, Some(MatchState::Committed)));
        assert!(attempts[3].match_state.is_none());
    }

    #[test]
    fn a_commit_after_the_post_is_a_score_change_and_the_match_stays_posted() {
        // Measured with FTC Live 8.1.0: editing a posted score sends COMMIT and POST again.
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        for state in ["STARTED", "COMMITTED", "POSTED"] { set_match_state(&mut event, "Q1", state).unwrap(); }
        let posted = event.fields[0].attempts[0].times.posted_at.clone();
        assert_eq!(posted, event.fields[0].attempts[0].match_ended_at);

        set_match_state(&mut event, "Q1", "COMMITTED").unwrap();
        let attempt = &event.fields[0].attempts[0];
        assert!(matches!(attempt.match_state, Some(MatchState::Posted)));
        assert!(attempt.times.score_changed_at > posted);
        set_match_state(&mut event, "Q1", "POSTED").unwrap();
        assert_eq!(event.fields[0].attempts[0].times.posted_at, posted, "the first POST counts");

        // A COMMIT older than the POST is a late notice, not a change.
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        set_match_state(&mut event, "Q1", "POSTED").unwrap();
        let before = serde_json::to_value(&event.fields[0].attempts[0]).unwrap();
        assert_eq!(source_match_action(&mut event, "match_state", json!({
            "field":"f1", "label":"Q1", "state":"COMMITTED", "at_ms":1_800_000_000_000_i64
        })), Err(CONFLICT));
        assert_eq!(serde_json::to_value(&event.fields[0].attempts[0]).unwrap(), before);
    }

    #[test]
    fn match_state_replays_interleaved_matches_to_completion() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        load_match(&mut event, "Q2", "70105");
        for (label, state) in [
            ("Q2", "STARTED"), ("Q1", "COMMITTED"), ("Q1", "POSTED"),
            ("Q2", "COMMITTED"), ("Q2", "POSTED"),
        ] {
            set_match_state(&mut event, label, state).unwrap();
        }

        for attempt in &event.fields[0].attempts {
            assert!(matches!(attempt.match_state, Some(MatchState::Posted)));
            let start = attempt.match_started_at.as_ref().unwrap();
            let end = attempt.match_ended_at.as_ref().unwrap();
            assert!(end > start);
        }
    }

    #[test]
    fn match_state_replay_of_posted_current_match_starts_over() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        for state in ["STARTED", "COMMITTED", "POSTED"] { set_match_state(&mut event, "Q1", state).unwrap(); }
        // Replay: FTC Live loads the same MATCH again (same attempt) and starts it.
        assert!(event.fields[0].attempts[0].played);
        load_match(&mut event, "Q1", "70101");
        assert_eq!(event.fields[0].attempts.len(), 1);
        assert!(!event.fields[0].attempts[0].played, "the replay waits for its handoff");
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        assert!(event.fields[0].attempts[0].in_match());
        set_match_state(&mut event, "Q1", "POSTED").unwrap();
        assert!(matches!(event.fields[0].attempts[0].match_state, Some(MatchState::Posted)));

        // Once another MATCH is loaded, a STARTED for Q1 is stale.
        load_match(&mut event, "Q2", "70105");
        assert_eq!(set_match_state(&mut event, "Q1", "STARTED"), Err(CONFLICT));
    }

    #[test]
    fn match_state_rejects_unknown_label() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        assert_eq!(set_match_state(&mut event, "Q2", "POSTED"), Err(CONFLICT));
    }

    #[test]
    fn match_state_aborted_attempt_only_restarts_while_current() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        set_match_state(&mut event, "Q1", "ABORTED").unwrap();
        assert_eq!(set_match_state(&mut event, "Q1", "POSTED"), Err(CONFLICT));

        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        assert!(event.fields[0].attempts[0].in_match());
        set_match_state(&mut event, "Q1", "ABORTED").unwrap();
        load_match(&mut event, "Q2", "70105");

        assert_eq!(set_match_state(&mut event, "Q1", "STARTED"), Err(CONFLICT));
        assert!(matches!(event.fields[0].attempts[0].match_state, Some(MatchState::Aborted)));
    }

    /// What the app does on (re)connect when FTC Live has `in_play` still open and `loaded` next.
    fn reconnect(event: &mut Event, in_play: (&str, &str), loaded: (&str, &str)) {
        load_match(event, loaded.0, loaded.1);
        source_match_action(event, "attempt", json!({
            "field":"f1", "label":in_play.0, "source":"FTC_LIVE", "in_play":true,
            "teams":[in_play.1,"70102","70103","70104"]
        })).unwrap();
    }

    fn labels(event: &Event) -> Vec<&str> {
        event.fields[0].attempts.iter().map(|attempt| attempt.label.as_str()).collect()
    }

    fn check_cables(event: &mut Event) {
        let attempt = event.fields[0].attempts.last().unwrap().id.clone();
        apply(event, Role::Fta, "check_item", "c1", json!({
            "field":"f1","attempt":attempt,"station":0,"item":"cables","state":"OK"
        })).unwrap();
    }

    #[test]
    fn a_reconnect_keeps_the_match_in_play_and_the_next_one_as_they_were() {
        // Field lesson (19-dic): the connection came back with Q28 in play and Q29 loaded; both
        // were created again and the checklist of Q29 started over.
        for seen in [&["STARTED"][..], &["STARTED", "COMMITTED"], &["STARTED", "POSTED"], &[]] {
            let mut event = source_match_event();
            load_match(&mut event, "Q28", "70101");
            for state in seen { set_match_state(&mut event, "Q28", state).unwrap(); }
            load_match(&mut event, "Q29", "70105");
            check_cables(&mut event);
            let before = serde_json::to_value(&event).unwrap();
            reconnect(&mut event, ("Q28", "70101"), ("Q29", "70105"));
            // The FTA corrected a team of Q28: it is still the same MATCH.
            reconnect(&mut event, ("Q28", "70109"), ("Q29", "70105"));
            assert_eq!(serde_json::to_value(&event).unwrap(), before, "after {seen:?}");
        }
    }

    #[test]
    fn a_reconnect_adds_the_matches_the_app_missed_and_ends_on_the_loaded_one() {
        let mut event = source_match_event();
        load_match(&mut event, "Q27", "70101");
        set_match_state(&mut event, "Q27", "STARTED").unwrap();
        reconnect(&mut event, ("Q28", "70105"), ("Q29", "70106"));
        assert_eq!(labels(&event), ["Q27", "Q28", "Q29"]);
        assert_eq!(event.fields[0].ftclive_loaded.as_ref().unwrap().label, "Q29");
        set_match_state(&mut event, "Q28", "POSTED").unwrap();
        assert!(matches!(event.fields[0].attempts[1].match_state, Some(MatchState::Posted)));
    }

    #[test]
    fn a_reconnect_keeps_the_match_the_fta_created_by_hand_as_the_current_one() {
        // Offline since Q27: the app missed Q28 and the FTA created Q29 to keep checking robots.
        let mut event = source_match_event();
        load_match(&mut event, "Q27", "70101");
        apply(&mut event, Role::Fta, "attempt", "m29", json!({
            "field":"f1","label":"Q29","teams":["70106","70102","70103","70104"]
        })).unwrap();
        check_cables(&mut event);
        let q29 = serde_json::to_value(event.fields[0].attempts.last().unwrap()).unwrap();
        reconnect(&mut event, ("Q28", "70105"), ("Q29", "70106"));
        assert_eq!(labels(&event), ["Q27", "Q28", "Q29"]);
        assert_eq!(serde_json::to_value(event.fields[0].attempts.last().unwrap()).unwrap(), q29);
    }

    /// What the app does on (re)connect when FTC Live lists several MATCHES of the FIELD, all unplayed.
    fn reconnect_unplayed(event: &mut Event, matches: &[(&str, &str)]) {
        let choices: Vec<Value> = matches.iter()
            .map(|(label, team)| json!({"label":label,"teams":[team,"70102","70103","70104"]})).collect();
        let mut data = choices.last().unwrap().clone();
        data["field"] = json!("f1");
        data["source"] = json!("FTC_LIVE");
        data["choices"] = json!(choices);
        source_match_action(event, "attempt", data).unwrap();
    }

    #[test]
    fn a_reconnect_after_a_lost_abort_returns_to_the_aborted_match() {
        // F19, seen with FTC Live 8.1.0: Q1 is aborted with Q2 loaded while the app is offline. FTC Live
        // loads Q1 again, but its active list shows both unplayed and does not say which one is loaded.
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        load_match(&mut event, "Q2", "70105");
        reconnect_unplayed(&mut event, &[("Q1", "70101"), ("Q2", "70105")]);
        assert_eq!(labels(&event), ["Q1", "Q2", "Q1"], "as when the ABORT and its LOAD arrive");
        assert!(matches!(event.fields[0].attempts[0].match_state, Some(MatchState::Aborted)));
        assert!(event.fields[0].attempts[2].match_state.is_none());

        // Another reconnect before the START stays on Q1.
        let before = serde_json::to_value(&event).unwrap();
        reconnect_unplayed(&mut event, &[("Q1", "70101"), ("Q2", "70105")]);
        assert_eq!(serde_json::to_value(&event).unwrap(), before);
    }

    #[test]
    fn a_reconnect_with_several_unplayed_matches_keeps_the_one_the_app_had() {
        // The scorekeeper left the aborted Q1 for later and loaded Q2: Q2 stays, with its checklist.
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        set_match_state(&mut event, "Q1", "ABORTED").unwrap();
        load_match(&mut event, "Q2", "70105");
        check_cables(&mut event);
        let before = serde_json::to_value(&event).unwrap();
        reconnect_unplayed(&mut event, &[("Q1", "70101"), ("Q2", "70105"), ("Q3", "70106")]);
        assert_eq!(serde_json::to_value(&event).unwrap(), before);

        // With nothing known, the last one of the list, as before.
        let mut event = source_match_event();
        reconnect_unplayed(&mut event, &[("Q1", "70101"), ("Q2", "70105")]);
        assert_eq!(labels(&event), ["Q2"]);
    }

    /// Seconds after the START used by the tests of the cycle.
    fn moment(seconds: i64) -> String { utc_string(1_800_000_000_000 + seconds * 1000).unwrap() }

    fn act_at(event: &mut Event, role: Role, kind: &str, seconds: i64, data: Value) -> Result<Value, Failure> {
        let id = format!("at-{}", event.revision);
        let action = Action {
            kind: kind.into(), event: Some(event.id.clone()), revision: Some(event.revision), request_id: id.clone(), data,
        };
        event.apply(&action, &actor(role), &moment(seconds), id, None)
    }

    fn state_at(event: &mut Event, label: &str, state: &str, seconds: i64) {
        source_match_action(event, "match_state", json!({
            "field":"f1", "label":label, "state":state, "at_ms":1_800_000_000_000 + seconds * 1000
        })).unwrap();
    }

    fn hand_off_and_start(event: &mut Event) {
        let attempt = event.fields[0].attempts.last().unwrap().id.clone();
        act_at(event, Role::Fta, "ownership", -20, json!({"field":"f1","attempt":attempt,"action":"HANDOFF"})).unwrap();
        state_at(event, "Q1", "STARTED", 0);
    }

    #[test]
    fn the_field_is_free_with_the_hr_tap_or_the_score_whichever_comes_first() {
        let free = |event: &Event| event.fields[0].attempts[0].times.free_at.clone();
        let release = |event: &mut Event, seconds| {
            act_at(event, Role::Hr, "ownership", seconds, json!({"field":"f1","action":"ROBOTS_RELEASED"})).unwrap();
        };
        let started = || {
            let mut event = source_match_event();
            load_match(&mut event, "Q1", "70101");
            hand_off_and_start(&mut event);
            event
        };
        let mut event = started();
        assert_eq!(event.fields[0].attempts[0].times.handoff_at, Some(moment(-20)));
        load_match(&mut event, "Q2", "70105");
        release(&mut event, 200);
        state_at(&mut event, "Q1", "POSTED", 230);
        assert_eq!(free(&event), Some(moment(200)));
        assert_eq!(event.fields[0].attempts[0].times.posted_at, Some(moment(230)), "T406 counts from the score");
        assert_eq!(event.fields[0].attempts[1].times, CycleTimes::default());

        let mut event = started();
        state_at(&mut event, "Q1", "POSTED", 230);
        release(&mut event, 250);
        assert_eq!(free(&event), Some(moment(230)));

        // A tap during the MATCH frees nothing: the score will.
        let mut event = started();
        release(&mut event, 60);
        assert_eq!(free(&event), None);
        state_at(&mut event, "Q1", "POSTED", 230);
        assert_eq!(free(&event), Some(moment(230)));
    }

    #[test]
    fn a_restarted_match_keeps_its_first_start_and_the_last_one() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        state_at(&mut event, "Q1", "STARTED", 0);
        state_at(&mut event, "Q1", "ABORTED", 90);
        state_at(&mut event, "Q1", "STARTED", 300);
        let attempt = &event.fields[0].attempts[0];
        assert_eq!(attempt.times.first_started_at, Some(moment(0)));
        assert_eq!(attempt.match_started_at, Some(moment(300)));
        assert_eq!((&attempt.times.free_at, &attempt.times.posted_at), (&None, &None));
    }

    #[test]
    fn the_attempt_keeps_the_first_check_and_when_the_four_stations_were_ready() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        let attempt = event.fields[0].attempts[0].id.clone();
        let check = |event: &mut Event, seconds, station: usize, item: &str, state: &str| {
            act_at(event, Role::Fta, "check_item", seconds, json!({
                "field":"f1","attempt":attempt,"station":station,"item":item,"state":state
            })).unwrap();
        };
        let items: Vec<String> = event.fields[0].attempts[0].stations[0].items.iter().map(|item| item.id.clone()).collect();
        check(&mut event, 10, 0, &items[0], "OK");
        check(&mut event, 11, 0, &items[0], "PENDING");
        assert_eq!(event.fields[0].attempts[0].times.first_check_at, None, "an undone tap is not a check");
        for station in 0..4 {
            for item in &items { check(&mut event, 20 + station as i64, station, item, "OK"); }
        }
        let times = event.fields[0].attempts[0].times.clone();
        assert_eq!((times.first_check_at, times.ready_at), (Some(moment(20)), Some(moment(23))));
        check(&mut event, 30, 2, &items[0], "PENDING");
        assert_eq!(event.fields[0].attempts[0].times.ready_at, None);
    }

    #[test]
    fn only_the_ftaa_of_the_field_or_the_fta_marks_the_teams_in_and_it_can_be_undone() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        let attempt = event.fields[0].attempts[0].id.clone();
        let teams_in = |on: bool| json!({"field":"f1","attempt":attempt,"on":on});
        for role in [Role::Hr, Role::Csa, Role::Viewer, Role::FieldSupervisor] {
            assert_eq!(act_at(&mut event, role, "teams_in", 5, teams_in(true)), Err(DENIED));
        }
        assert_eq!(act_at(&mut event, Role::Ftaa, "teams_in", 5, teams_in(true)), Err(NOT_DELEGATE));
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        act_at(&mut event, Role::Ftaa, "teams_in", 5, teams_in(true)).unwrap();
        act_at(&mut event, Role::Ftaa, "teams_in", 9, teams_in(true)).unwrap();
        assert_eq!(event.fields[0].attempts[0].times.teams_in_at, Some(moment(5)), "the first tap counts");
        act_at(&mut event, Role::Ftaa, "teams_in", 12, teams_in(false)).unwrap();
        assert_eq!(event.fields[0].attempts[0].times.teams_in_at, None);
        act_at(&mut event, Role::Fta, "teams_in", 15, teams_in(true)).unwrap();
        assert_eq!(event.fields[0].attempts[0].times.teams_in_at, Some(moment(15)));
        assert_eq!(act_at(&mut event, Role::Fta, "teams_in", 16, json!({"field":"f1","attempt":"other","on":true})), Err(CONFLICT));
        assert_eq!(act_at(&mut event, Role::Fta, "teams_in", 16, json!({"field":"f1","attempt":attempt})), Err(BAD));
    }

    #[test]
    fn only_the_fta_marks_the_reason_of_a_delay_even_for_a_finished_match() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        let attempt = event.fields[0].attempts[0].id.clone();
        load_match(&mut event, "Q2", "70105");
        let reason = |part: &str, reason: Value| json!({"field":"f1","attempt":attempt,"part":part,"reason":reason});
        for role in [Role::Ftaa, Role::Hr, Role::Csa, Role::Viewer, Role::FieldSupervisor] {
            assert_eq!(act_at(&mut event, role, "delay_reason", 5, reason("REVIEW", json!("REFEREES"))), Err(DENIED));
        }
        act_at(&mut event, Role::Fta, "delay_reason", 5, reason("REVIEW", json!("REFEREES"))).unwrap();
        act_at(&mut event, Role::Fta, "delay_reason", 5, reason("START", json!("OTHER"))).unwrap();
        act_at(&mut event, Role::Fta, "delay_reason", 5, reason("START", Value::Null)).unwrap();
        assert_eq!(event.fields[0].attempts[0].times.delay_reasons, BTreeMap::from([(CyclePart::Review, DelayReason::Referees)]));
        assert_eq!(act_at(&mut event, Role::Fta, "delay_reason", 5, reason("REVIEW", json!("someone"))), Err(BAD));
        assert_eq!(act_at(&mut event, Role::Fta, "delay_reason", 5, reason("LUNCH", json!("OTHER"))), Err(BAD));
    }

    #[test]
    fn the_planned_start_is_kept_with_the_match() {
        // The report must be able to compare with the plan after the event, without Nexus.
        let mut event = source_match_event();
        source_match_action(&mut event, "attempt", json!({
            "field":"f1","label":"Q1","source":"FTC_LIVE","scheduled_ms":1_800_000_000_000_i64,
            "teams":["70101","70102","70103","70104"]
        })).unwrap();
        assert_eq!(event.fields[0].attempts[0].times.scheduled_ms, Some(1_800_000_000_000));
        // The plan arrived or changed after the load.
        source_match_action(&mut event, "match_state", json!({
            "field":"f1","label":"Q1","state":"STARTED","at_ms":1_800_000_060_000_i64,"scheduled_ms":1_800_000_030_000_i64
        })).unwrap();
        source_match_action(&mut event, "match_state", json!({
            "field":"f1","label":"Q1","state":"POSTED","at_ms":1_800_000_260_000_i64
        })).unwrap();
        assert_eq!(event.fields[0].attempts[0].times.scheduled_ms, Some(1_800_000_030_000));
    }

    /// The event at `seconds`, with FTC Live connected all along and the plan from Nexus.
    fn pace_context(seconds: i64, plan: &[(&str, i64)]) -> ViewContext {
        ViewContext {
            schedule: plan.iter().map(|(label, at)| ScheduledMatch {
                label: label.to_string(), scheduled_ms: Some(1_800_000_000_000 + at * 1000), estimated_ms: None,
                teams: vec![], source: "NEXUS".into(),
            }).collect(),
            ftclive_since: Some(1_700_000_000_000), ..context(&moment(seconds))
        }
    }

    const EIGHT_MINUTES: [(&str, i64); 5] = [
        ("Qualification 1", 0), ("Qualification 2", 480), ("Qualification 3", 960), ("Qualification 4", 1440), ("Qualification 5", 1920),
    ];

    #[test]
    fn the_pace_follows_the_marks_of_the_event() {
        let mut event = source_match_event();
        assert_eq!(event.cycle(&pace_context(0, &EIGHT_MINUTES))["fields"][0]["cycle"], Value::Null);
        load_match(&mut event, "Q1", "70101");
        hand_off_and_start(&mut event);
        // Nobody frees the FIELD: at 5:00 the review is late, and Q2 is not loaded yet.
        let pace = |event: &Event, seconds| event.cycle(&pace_context(seconds, &EIGHT_MINUTES))["fields"][0]["cycle"].clone();
        let cycle = pace(&event, 300);
        assert_eq!((&cycle["mode"], &cycle["missing"]), (&json!("TARGETS"), &json!("REVIEW")));
        assert_eq!((&cycle["after"], &cycle["label"]), (&json!("Q1"), &json!("Q2")));
        assert_eq!((&cycle["parts"][0]["state"], &cycle["parts"][0]["times_today"]), (&json!("LATE"), &json!(1)));
        act_at(&mut event, Role::Hr, "ownership", 301, json!({"field":"f1","action":"ROBOTS_RELEASED"})).unwrap();
        load_match(&mut event, "Q2", "70105");
        let attempt = event.fields[0].attempts[1].id.clone();
        act_at(&mut event, Role::FieldSupervisor, "field_reset", 360, json!({"field":"f1","attempt":attempt,"state":"OK"})).unwrap();
        assert_eq!(pace(&event, 365)["missing"], "ENTRY");
        act_at(&mut event, Role::Fta, "teams_in", 380, json!({"field":"f1","attempt":attempt,"on":true})).unwrap();
        assert_eq!(pace(&event, 385)["missing"], "CHECKLIST");
        // The reason marked by the FTA travels with its MATCH.
        let first = event.fields[0].attempts[0].id.clone();
        act_at(&mut event, Role::Fta, "delay_reason", 390, json!({"field":"f1","attempt":first,"part":"REVIEW","reason":"REFEREES"})).unwrap();
        state_at(&mut event, "Q2", "STARTED", 500);
        let answer = event.cycle(&pace_context(510, &EIGHT_MINUTES));
        assert_eq!(answer["rows"].as_array().unwrap().len(), 1);
        assert_eq!(answer["rows"][0]["parts"][0]["reason"], "REFEREES");
        assert_eq!(answer["summary"]["parts"][0], json!({
            "part":"REVIEW","measured":1,"late":1,"over_ms":63_838,"over_median_ms":63_838,"over_max_ms":63_838,
        }));
        assert_eq!(answer["summary"]["reasons"], json!({"REFEREES":1}));
        assert_eq!((&answer["summary"]["cycles"], &answer["summary"]["over_plan_ms"]), (&json!(1), &json!(20_000)));
        assert_eq!(answer["usual_ms"], 500_000);
    }

    #[test]
    fn the_report_keeps_the_plan_without_nexus() {
        let mut event = source_match_event();
        for (label, team, at) in [("Q1", "70101", 0), ("Q2", "70105", 480)] {
            source_match_action(&mut event, "attempt", json!({
                "field":"f1","label":label,"source":"FTC_LIVE","scheduled_ms":1_800_000_000_000_i64 + at * 1000,
                "teams":[team,"70102","70103","70104"]
            })).unwrap();
            state_at(&mut event, label, "STARTED", at + 5);
            state_at(&mut event, label, "POSTED", at + 200);
        }
        let ctx = ViewContext { ftclive_since: None, ..pace_context(90_000, &[]) };
        let answer = event.cycle(&ctx);
        assert_eq!((&answer["rows"][0]["mode"], &answer["rows"][0]["plan"]), (&json!("TARGETS"), &json!(480_000)));
    }

    #[test]
    fn a_restarted_match_brings_back_the_next_one_that_was_loaded() {
        // Seen with FTC Live 8.1.0: Q1 is aborted with Q2 loaded and it sends the LOAD of Q1. When Q1
        // starts again, Q2 is loaded once more, and no message says so.
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        state_at(&mut event, "Q1", "STARTED", 0);
        load_match(&mut event, "Q2", "70105");
        let next = event.fields[0].attempts[1].id.clone();
        act_at(&mut event, Role::Fta, "teams_in", 20, json!({"field":"f1","attempt":next,"on":true})).unwrap();
        state_at(&mut event, "Q1", "ABORTED", 60);
        load_match(&mut event, "Q1", "70101");
        assert_eq!(labels(&event), ["Q1", "Q2", "Q1"]);
        state_at(&mut event, "Q1", "STARTED", 300);
        assert_eq!(labels(&event), ["Q1", "Q1", "Q2"]);
        let field = &event.fields[0];
        assert_eq!((&field.attempts[2].id, &field.attempts[2].times.teams_in_at), (&next, &Some(moment(20))), "with its marks");
        assert_eq!(field.ftclive_loaded.as_ref().map(|loaded| loaded.label.as_str()), Some("Q2"));
        state_at(&mut event, "Q1", "POSTED", 480);
        assert!(matches!(event.fields[0].attempts[1].match_state, Some(MatchState::Posted)));

        // An aborted MATCH left for later does not come back when another one starts.
        let mut event = source_match_event();
        for label in ["Q1", "Q2"] {
            load_match(&mut event, label, "70101");
            state_at(&mut event, label, "STARTED", 0);
            state_at(&mut event, label, "ABORTED", 60);
        }
        state_at(&mut event, "Q2", "STARTED", 90);
        assert_eq!(labels(&event), ["Q1", "Q2"]);
    }

    #[test]
    fn an_abort_keeps_the_marks_of_the_cycle_before_it() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        hand_off_and_start(&mut event);
        state_at(&mut event, "Q1", "POSTED", 200);
        load_match(&mut event, "Q2", "70105");
        let attempt = event.fields[0].attempts[1].id.clone();
        act_at(&mut event, Role::FieldSupervisor, "field_reset", 230, json!({"field":"f1","attempt":attempt,"state":"OK"})).unwrap();
        act_at(&mut event, Role::Fta, "teams_in", 240, json!({"field":"f1","attempt":attempt,"on":true})).unwrap();
        act_at(&mut event, Role::Fta, "delay_reason", 245, json!({"field":"f1","attempt":attempt,"part":"RESET","reason":"FIELD"})).unwrap();
        state_at(&mut event, "Q2", "STARTED", 480);
        let row = |event: &Event| event.cycle(&pace_context(900, &EIGHT_MINUTES))["rows"][0]["parts"].clone();
        let before = row(&event);
        assert_eq!((&before[1]["state"], &before[1]["reason"]), (&json!("DONE"), &json!("FIELD")));
        load_match(&mut event, "Q3", "70109");
        state_at(&mut event, "Q2", "ABORTED", 500);
        load_match(&mut event, "Q2", "70105");
        state_at(&mut event, "Q2", "STARTED", 600);
        let mut after = row(&event);
        for part in 1..5 { after[part]["attempt"] = before[part]["attempt"].clone(); }
        assert_eq!(after, before);
    }

    #[test]
    fn an_aborted_match_loaded_again_is_one_match_with_two_starts() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        state_at(&mut event, "Q1", "STARTED", 0);
        load_match(&mut event, "Q2", "70105");
        state_at(&mut event, "Q1", "ABORTED", 60);
        load_match(&mut event, "Q1", "70101");
        let pace = |event: &Event, seconds| event.cycle(&pace_context(seconds, &EIGHT_MINUTES))["fields"][0]["cycle"].clone();
        assert_eq!(pace(&event, 200)["mode"], "ABORTED");
        state_at(&mut event, "Q1", "STARTED", 300);
        load_match(&mut event, "Q2", "70105");
        let cycle = pace(&event, 470);
        assert_eq!((&cycle["after"], &cycle["label"], &cycle["restarted"]), (&json!("Q1"), &json!("Q2"), &json!(true)));
        assert_eq!(cycle["began"], 1_800_000_000_000_i64);
        assert_eq!(cycle["parts"][0]["begin"], 1_800_000_000_000_i64 + (300 + 158) * 1000);
    }

    #[test]
    fn nobody_but_the_fta_receives_the_pace() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        hand_off_and_start(&mut event);
        load_match(&mut event, "Q2", "70105");
        let attempt = event.fields[0].attempts[1].id.clone();
        act_at(&mut event, Role::Fta, "teams_in", 400, json!({"field":"f1","attempt":attempt,"on":true})).unwrap();
        // An hour later, without a connection: every old alert would fire.
        let ctx = ViewContext { ftclive_since: None, ..pace_context(3600, &EIGHT_MINUTES) };
        for role in [Role::Ftaa, Role::Hr, Role::Csa, Role::Viewer, Role::FieldSupervisor] {
            let text = event.view(role, &ctx).to_string();
            for private in ["HR_LONG", "CYCLE_LONG", "HANDOFF_SLOW", "delay_reasons", "first_check_at", "free_at", "handoff_at", "scheduled_ms", "\"cycle"] {
                assert!(!text.contains(private), "{private}");
            }
            // The FTAA needs to know whether the tap is done.
            assert_eq!(text.contains("teams_in_at"), role == Role::Ftaa);
        }
        assert!(event.view(Role::Fta, &ctx)["fields"][0]["alerts"].to_string().contains("HR_LONG"));
        // With the plan and the connection, the pace replaces the old alerts.
        let field = event.view(Role::Fta, &pace_context(3600, &EIGHT_MINUTES))["fields"][0].clone();
        assert_eq!(field["alerts"], json!([]));
    }

    #[test]
    fn a_real_load_of_an_older_match_makes_it_current_again() {
        // The scorekeeper goes back to Q1, or FTC Live loads it again after an ABORT.
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        load_match(&mut event, "Q2", "70105");
        load_match(&mut event, "Q1", "70101");
        assert_eq!(labels(&event), ["Q1", "Q2", "Q1"]);
    }

    #[test]
    fn a_match_started_again_after_a_lost_abort_restarts_its_clock() {
        // Field lesson (19-dic): Q28 was started again while the laptop was offline, so its ABORT
        // never arrived and the next MATCH was already loaded.
        for ended_by_hr in [false, true] {
            let mut event = source_match_event();
            load_match(&mut event, "Q28", "70101");
            set_match_state(&mut event, "Q28", "STARTED").unwrap();
            if ended_by_hr {
                let start = event.fields[0].attempts[0].match_started_at.clone().unwrap();
                event.fields[0].attempts[0].end(&start);
            }
            load_match(&mut event, "Q29", "70105");
            let q29 = serde_json::to_value(&event.fields[0].attempts[1]).unwrap();
            let first = event.fields[0].attempts[0].match_started_at.clone();

            set_match_state(&mut event, "Q28", "STARTED").unwrap();

            let attempts = &event.fields[0].attempts;
            assert!(attempts[0].match_started_at > first, "the second run has its own START");
            assert!(attempts[0].in_match());
            assert_eq!(serde_json::to_value(&attempts[1]).unwrap(), q29);
            set_match_state(&mut event, "Q28", "POSTED").unwrap();
            assert!(!event.fields[0].attempts[0].in_match());
        }
    }

    #[test]
    fn a_repeated_start_notice_does_not_move_the_clock() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        let start = json!({"field":"f1","label":"Q1","state":"STARTED","at_ms":1_800_000_000_000_i64});
        source_match_action(&mut event, "match_state", start.clone()).unwrap();
        source_match_action(&mut event, "match_state", start.clone()).unwrap();
        load_match(&mut event, "Q2", "70105");
        source_match_action(&mut event, "match_state", start).unwrap();
        assert_eq!(event.fields[0].attempts[0].match_started_at, utc_string(1_800_000_000_000));
        assert!(event.fields[0].attempts[0].in_match());
    }

    #[test]
    fn session_children_complete_the_parent_and_parent_sets_every_child() {
        let mut event = event_with_attempt();
        let set = |event: &mut Event, child, state| apply(
            event, Role::Fta, "session_check", "check",
            json!({"field":"f1","item":"no_maintenance","child":child,"state":state}),
        );
        set(&mut event, None, "NA").unwrap();
        let saved = serde_json::to_value(&event).unwrap();
        let parent = &saved["fields"][0]["session_check"]["items"][1];
        assert_eq!(parent["children"][0]["state"], "NA");
        set(&mut event, Some("flowers_height"), "PENDING").unwrap();
        assert_eq!(serde_json::to_value(&event).unwrap()["fields"][0]["session_check"]["items"][1]["state"], "PENDING");
        set(&mut event, Some("flowers_height"), "OK").unwrap();
        assert_eq!(serde_json::to_value(&event).unwrap()["fields"][0]["session_check"]["items"][1]["state"], "OK");
    }

    #[test]
    fn running_other_field_requires_handoff_confirmation() {
        let mut event = event_with_attempt();
        apply(&mut event, Role::Fta, "field", "f2", json!({"name":"FIELD 2"})).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f2","label":"Q2","teams":[null,null,null,null]
        })).unwrap();
        apply(&mut event, Role::Fta, "match_start", "start", json!({"field":"f2"})).unwrap();
        let before = event.revision;
        let handoff = json!({"field":"f1","action":"HANDOFF","attempt":"m1"});
        assert_eq!(
            apply(&mut event, Role::Fta, "ownership", "handoff", handoff.clone()).unwrap_err().0, 409,
        );
        assert_eq!(event.revision, before);
        let mut confirmed = handoff;
        confirmed["confirm"] = json!(true);
        apply(&mut event, Role::Fta, "ownership", "handoff", confirmed).unwrap();
    }

    fn context(now: &str) -> ViewContext {
        ViewContext {
            mode: "DEMO".into(), external: json!({}), external_revision: 0, uninspected: vec![],
            now: now.into(), schedule: vec![], ftclive_since: None,
        }
    }

    #[test]
    fn station_flags_override_issues_and_report_age() {
        let mut event = event_with_attempt();
        let tag = |event: &mut Event, role, flag| apply(
            event, role, "station_flag", "flag", json!({
                "field":"f1","attempt":"m1","station":0,"flag":flag,
            }),
        );
        assert_eq!(tag(&mut event, Role::Ftaa, "NOT_ARRIVED"), Err(NOT_DELEGATE));
        assert_eq!(tag(&mut event, Role::FieldSupervisor, "NOT_ARRIVED"), Err(DENIED));
        apply(&mut event, Role::Fta, "station_issue", "issue", json!({
            "field":"f1","attempt":"m1","station":0,"category":"CSA","text":"Sin conexión",
        })).unwrap();
        tag(&mut event, Role::Fta, "NOT_ARRIVED").unwrap();
        // Gone in v0.2.0: FTC assigns the ALLIANCE AREA, not a place inside it.
        assert_eq!(tag(&mut event, Role::Fta, "WRONG_STATION"), Err(BAD));
        let ctx = context("2026-11-28T00:01:40.501Z");
        let station = |event: &Event| event.view(Role::Viewer, &ctx)["fields"][0]["current"]["stations"][0].clone();
        let entry = station(&event);
        assert_eq!(entry["status"], "NOT_ARRIVED");
        assert!(entry["alerts"].as_array().unwrap().contains(&json!("NOT_ARRIVED_LONG")));
        apply(&mut event, Role::Fta, "station_bypass", "bypass", json!({
            "field":"f1","attempt":"m1","station":0,"on":true,
        })).unwrap();
        assert_eq!(station(&event)["status"], "NO_PARTICIPA");
        tag(&mut event, Role::Fta, "ARRIVED").unwrap();
        assert!(station(&event)["not_arrived_since"].is_null());
        // An event saved by an older version with a destination still opens.
        let mut saved = serde_json::to_value(&event).unwrap();
        let old = &mut saved["fields"][0]["attempts"][0]["stations"][0];
        assert!(old.is_object());
        old["move_to"] = json!("BLUE 1");
        let opened: Event = serde_json::from_value(saved).unwrap();
        assert!(station(&opened)["move_to"].is_null());
    }

    #[test]
    fn photos_attach_to_an_issue_and_only_fta_or_that_ftaa_sees_them() {
        let mut event = event_with_attempt();
        let ftaa = actor(Role::Ftaa);
        let created = apply(&mut event, Role::Fta, "station_issue", "i1", json!({
            "field":"f1","attempt":"m1","station":0,"category":"CSA","text":"DS no ve al RC",
        })).unwrap();
        let issue = created["issue"].as_str().unwrap().to_owned();
        let photo = "0123456789abcdef0123456789abcdef";
        let add = json!({"field":"f1","issue":issue,"photo":photo});
        // Not this FIELD's FTAA yet.
        assert_eq!(apply(&mut event, Role::Ftaa, "photo_add", "p0", add.clone()), Err(NOT_DELEGATE));
        assert!(!event.photo_visible_to(photo, &ftaa));
        event.fields[0].delegate = Some(ftaa.clone());
        apply(&mut event, Role::Ftaa, "photo_add", "p1", add.clone()).unwrap();
        apply(&mut event, Role::Ftaa, "photo_add", "p2", add).unwrap(); // same photo twice: kept once
        assert_eq!(event.fields[0].issues[0].photos.len(), 1);
        assert!(event.photo_visible_to(photo, &ftaa) && event.photo_visible_to(photo, &actor(Role::Fta)));
        assert!(!event.photo_visible_to(photo, &actor(Role::Hr)) && !event.photo_visible_to(photo, &actor(Role::Viewer)));
        assert!(!event.photo_visible_to("ffffffffffffffffffffffffffffffff", &actor(Role::Fta)));
        // Ids are never paths.
        let bad = json!({"field":"f1","issue":issue,"photo":"../../etc/passwd"});
        assert_eq!(apply(&mut event, Role::Fta, "photo_add", "p3", bad), Err(BAD));
        // FTA and FTAA views carry the photo list; the TV does not.
        assert_eq!(event.view(Role::Ftaa, &context(AT))["fields"][0]["issues"][0]["photos"][0]["id"], photo);
        assert!(event.view(Role::Viewer, &context(AT))["fields"][0]["issues"][0].get("photos").is_none());
    }

    #[test]
    fn fta_reports_a_team_on_the_field_or_in_the_pits_and_it_follows_the_team() {
        let mut event = event_with_attempt();
        let report = |team: &str| json!({"team":team,"category":"ELECTRICAL","text":"Cable pelado"});
        assert_eq!(apply(&mut event, Role::Ftaa, "team_issue", "x", report("002")), Err(DENIED));
        // 002 plays RED 2 in the loaded MATCH: the ISSUE lands on that station.
        let on_field = apply(&mut event, Role::Fta, "team_issue", "a", report("002")).unwrap();
        assert_eq!(on_field["field"], "f1");
        let view = event.view(Role::Ftaa, &context(AT));
        assert_eq!(view["fields"][0]["current"]["stations"][1]["status"], "ISSUE");
        // 777 is in the pits: a pit ISSUE, with a photo, that shows when 777 plays.
        let pit = apply(&mut event, Role::Fta, "team_issue", "b", report("777")).unwrap();
        assert_eq!(pit["field"], "PITS");
        let photo = "abcdefabcdefabcdefabcdefabcdefab";
        let add = json!({"field":"PITS","issue":pit["issue"],"photo":photo});
        assert_eq!(apply(&mut event, Role::Ftaa, "photo_add", "p0", add.clone()), Err(DENIED));
        apply(&mut event, Role::Fta, "photo_add", "p1", add).unwrap();
        assert_eq!(event.view(Role::Fta, &context(AT))["pit_issues"][0]["photos"][0]["id"], photo);
        assert!(event.view(Role::Ftaa, &context(AT)).get("pit_issues").is_none());
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f1","label":"Q2","teams":["777","005","006","008"]
        })).unwrap();
        let view = event.view(Role::Ftaa, &context(AT));
        let history = &view["fields"][0]["current"]["stations"][0]["history"];
        assert_eq!(history[0]["field"], "Pits");
        assert_eq!(history[0]["text"], "Cable pelado");
        assert_eq!(history[0]["photos"][0], photo);
        let ftaa = actor(Role::Ftaa);
        assert!(!event.photo_visible_to(photo, &ftaa));
        event.fields[0].delegate = Some(ftaa.clone());
        assert!(event.photo_visible_to(photo, &ftaa) && !event.photo_visible_to(photo, &actor(Role::Hr)));
        apply(&mut event, Role::Fta, "resolve", "r", json!({"field":"PITS","issue":pit["issue"]})).unwrap();
        assert_eq!(event.view(Role::Fta, &context(AT))["pit_issues"][0]["closed"], true);
    }

    #[test]
    fn field_problems_carry_a_priority_the_fta_can_change() {
        let mut event = event_with_attempt();
        let made = apply(&mut event, Role::FieldSupervisor, "station_issue", "fp", json!({
            "field":"f1","attempt":"m1","station":null,"category":"FIELD_DAMAGE","text":"Hive descalibrado","priority":"MEDIUM",
        })).unwrap();
        let issue = made["issue"].clone();
        let view = |event: &Event| event.view(Role::Ftaa, &context(AT))["fields"][0]["issues"][0]["priority"].clone();
        assert_eq!(view(&event), "MEDIUM");
        let set = |prio: Value| json!({"field":"f1","issue":issue,"priority":prio});
        assert_eq!(apply(&mut event, Role::Ftaa, "issue_priority", "x", set(json!("HIGH"))), Err(DENIED));
        apply(&mut event, Role::Fta, "issue_priority", "h", set(json!("HIGH"))).unwrap();
        assert_eq!(view(&event), "HIGH");
        assert!(event.fields[0].timeline.last().unwrap().text.contains("ALTA"));
        assert_eq!(apply(&mut event, Role::Fta, "issue_priority", "b", set(json!("URGENTE"))), Err(BAD));
        apply(&mut event, Role::Fta, "issue_priority", "n", set(Value::Null)).unwrap();
        assert_eq!(view(&event), Value::Null);
        // A robot ISSUE has no FIELD priority.
        let robot = apply(&mut event, Role::Fta, "station_issue", "r", json!({
            "field":"f1","attempt":"m1","station":0,"category":"CSA","text":"DS","priority":"HIGH",
        })).unwrap();
        assert_eq!(event.view(Role::Fta, &context(AT))["fields"][0]["issues"][1]["priority"], Value::Null);
        let bad = json!({"field":"f1","issue":robot["issue"],"priority":"LOW"});
        assert_eq!(apply(&mut event, Role::Fta, "issue_priority", "rb", bad), Err(BAD));
    }

    #[test]
    fn the_fta_gets_the_event_team_list_from_the_schedule_and_the_fields() {
        let event = event_with_attempt();
        let mut ctx = context(AT);
        ctx.schedule = vec![ScheduledMatch {
            label: "Qualification 1".into(), scheduled_ms: None, estimated_ms: None,
            teams: vec!["70101".into(), "9".into(), "001".into(), "0".into()], source: "NEXUS".into(),
        }];
        assert_eq!(event.view(Role::Fta, &ctx)["teams"], json!(["9", "001", "002", "003", "70101"]));
        assert!(event.view(Role::Ftaa, &ctx).get("teams").is_none());
    }

    #[test]
    fn a_team_brings_its_issue_history_to_the_next_match() {
        let mut event = event_with_attempt();
        apply(&mut event, Role::Fta, "station_issue", "i1", json!({
            "field":"f1","attempt":"m1","station":0,"category":"CSA","text":"DS no ve al RC",
        })).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f1","label":"Q5","teams":["009","001","003",null]
        })).unwrap();
        let view = event.view(Role::Ftaa, &context(AT));
        let history = &view["fields"][0]["current"]["stations"][1]["history"];
        assert_eq!(history[0]["label"], "Q1");
        assert_eq!(history[0]["text"], "DS no ve al RC");
        assert_eq!(history[0]["category"], "CSA");
        assert_eq!(view["fields"][0]["current"]["stations"][0]["history"], json!([]));
        // The HR and the TV do not get the details.
        let hr = event.view(Role::Hr, &context(AT));
        assert!(hr["fields"][0]["current"]["stations"][1].get("history").is_none());
    }

    #[test]
    fn hr_releases_robots_with_one_button_and_fta_side_can_take_the_field_back() {
        let mut event = event_with_attempt();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        let own = |event: &mut Event, role, id: &str, action: &str| apply(event, role, "ownership", id,
            json!({"field":"f1","attempt":"m1","action":action}));
        own(&mut event, Role::Ftaa, "h1", "HANDOFF").unwrap();
        apply(&mut event, Role::Hr, "match_start", "s1", json!({"field":"f1"})).unwrap();
        // HR: "MATCH terminado, ya pueden recoger robots" ends the MATCH and returns the FIELD.
        own(&mut event, Role::Hr, "r1", "ROBOTS_RELEASED").unwrap();
        assert!(event.fields[0].owner == Owner::Fta);
        assert!(event.fields[0].attempts[0].match_ended_at.is_some());
        // Override: the FTAA takes the FIELD back without the HR accepting.
        own(&mut event, Role::Ftaa, "h2", "HANDOFF").unwrap();
        assert_eq!(own(&mut event, Role::Hr, "t0", "TAKE_BACK"), Err(DENIED));
        own(&mut event, Role::Ftaa, "t1", "TAKE_BACK").unwrap();
        assert!(event.fields[0].owner == Owner::Fta);
        assert!(event.fields[0].timeline.last().unwrap().text.contains("OVERRIDE"));
        // Taking back a FIELD the FTA side already has is a conflict, not a silent no-op.
        assert_eq!(own(&mut event, Role::Fta, "t2", "TAKE_BACK"), Err(CONFLICT));
    }

    /// Q1 handed off and in play, with Q2 already loaded: what FTC Live does seconds after a START.
    fn hr_plays_q1_with_q2_loaded() -> Event {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        let q1 = event.fields[0].attempts[0].id.clone();
        apply(&mut event, Role::Fta, "ownership", "h1", json!({"field":"f1","attempt":q1,"action":"HANDOFF"})).unwrap();
        apply(&mut event, Role::Hr, "match_start", "s1", json!({"field":"f1"})).unwrap();
        load_match(&mut event, "Q2", "70105");
        event
    }

    #[test]
    fn the_hr_ends_the_match_in_play_even_with_the_next_one_loaded() {
        // Field lesson (19-dic): 21 of 33 «MATCH terminado» came with the next MATCH already loaded.
        for (kind, data) in [
            ("ownership", json!({"field":"f1","action":"ROBOTS_RELEASED"})),
            ("match_end", json!({"field":"f1"})),
        ] {
            let mut event = hr_plays_q1_with_q2_loaded();
            let q2 = serde_json::to_value(&event.fields[0].attempts[1]).unwrap();
            apply(&mut event, Role::Hr, kind, "r1", data).unwrap();
            let attempts = &event.fields[0].attempts;
            assert_eq!(attempts[0].match_ended_at.as_deref(), Some(AT), "{kind}: Q1 was in play");
            assert_eq!(serde_json::to_value(&attempts[1]).unwrap(), q2, "{kind}: Q2 has not been played");
        }
    }

    #[test]
    fn the_hr_never_ends_a_match_older_than_the_handed_off_one() {
        // P1 stayed open (its POST was lost); Q1 is over and Q2 is loaded: nothing left to end.
        let mut event = source_match_event();
        load_match(&mut event, "P1", "70109");
        set_match_state(&mut event, "P1", "STARTED").unwrap();
        load_match(&mut event, "Q1", "70101");
        let q1 = event.fields[0].attempts[1].id.clone();
        apply(&mut event, Role::Fta, "ownership", "h1", json!({"field":"f1","attempt":q1,"action":"HANDOFF"})).unwrap();
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        load_match(&mut event, "Q2", "70105");
        set_match_state(&mut event, "Q1", "POSTED").unwrap();
        let before = serde_json::to_value(&event.fields[0].attempts).unwrap();
        apply(&mut event, Role::Hr, "ownership", "r1", json!({"field":"f1","action":"ROBOTS_RELEASED"})).unwrap();
        assert!(event.fields[0].owner == Owner::Fta);
        assert_eq!(serde_json::to_value(&event.fields[0].attempts).unwrap(), before);
    }

    #[test]
    fn the_hr_ends_the_newer_match_when_the_handed_off_one_stayed_open() {
        // Q1 never got its end and Q2 started without a handoff in the app: the HR means Q2.
        let mut event = hr_plays_q1_with_q2_loaded();
        set_match_state(&mut event, "Q2", "STARTED").unwrap();
        event.fields[0].attempts[1].match_started_at = Some(AT.into());
        apply(&mut event, Role::Hr, "ownership", "r1", json!({"field":"f1","action":"ROBOTS_RELEASED"})).unwrap();
        assert_eq!(event.fields[0].attempts[1].match_ended_at.as_deref(), Some(AT));
        assert!(event.fields[0].attempts[0].in_match());
    }

    #[test]
    fn an_ftaa_must_be_assigned_to_the_field_to_hand_off() {
        // Field lesson: an FTAA created in Admin had no FIELD; the tablet let them check robots
        // and the handoff failed with «Acción fuera de tu rol».
        let mut event = event_with_attempt();
        let handoff = json!({"field":"f1","attempt":"m1","action":"HANDOFF"});
        assert_eq!(apply(&mut event, Role::Ftaa, "ownership", "h1", handoff.clone()), Err(NOT_DELEGATE));
        assert!(event.fields[0].owner != Owner::HeadReferee);
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        apply(&mut event, Role::Ftaa, "ownership", "h2", handoff).unwrap();
        assert!(event.fields[0].owner == Owner::HeadReferee);
    }

    #[test]
    fn ftaa_hands_off_the_next_match_when_the_hr_kept_a_finished_one() {
        // Field lesson: the HR skipped «robots released», the next MATCH was loaded and the FIELD
        // stayed with the HR; the FTAA had to take it back before every handoff.
        let mut event = event_with_attempt();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        let own = |event: &mut Event, role, id: &str, attempt: &str, action: &str| apply(event, role, "ownership", id,
            json!({"field":"f1","attempt":attempt,"action":action}));
        let next = |event: &mut Event, id: &str, label: &str| apply(event, Role::Fta, "attempt", id, json!({
            "field":"f1", "label":label, "teams":["004","005","006","007"]
        }));
        let stale = |event: &Event| event.view(Role::Ftaa, &context(AT))["fields"][0]["hr_previous_match"].clone();
        own(&mut event, Role::Ftaa, "h1", "m1", "HANDOFF").unwrap();
        apply(&mut event, Role::Hr, "match_start", "s1", json!({"field":"f1"})).unwrap();
        apply(&mut event, Role::Hr, "match_end", "e1", json!({"field":"f1"})).unwrap();
        next(&mut event, "m2", "Q2").unwrap();
        // The FIELD is still the HR's; the FTAA may hand off Q2 without taking it back first.
        assert!(event.fields[0].owner == Owner::HeadReferee);
        assert_eq!(stale(&event), json!(true));
        own(&mut event, Role::Ftaa, "h2", "m2", "HANDOFF").unwrap();
        assert!(event.fields[0].owner == Owner::HeadReferee);
        assert_eq!(event.fields[0].handed_off.as_deref(), Some("m2"));
        assert_eq!(stale(&event), json!(false));
        let texts: Vec<_> = event.fields[0].timeline.iter().rev().take(2).map(|entry| entry.text.as_str()).collect();
        assert_eq!(texts[0], "HANDOFF");
        assert!(texts[1].starts_with("OVERRIDE") && texts[1].contains("Q1"), "{texts:?}");
        // Handing off the same MATCH twice is still a conflict.
        assert_eq!(own(&mut event, Role::Ftaa, "h3", "m2", "HANDOFF"), Err(CONFLICT));
        own(&mut event, Role::Hr, "r1", "m2", "ROBOTS_RELEASED").unwrap();
        assert!(event.fields[0].owner == Owner::Fta && event.fields[0].handed_off.is_none());
    }

    #[test]
    fn ftc_live_post_of_the_handed_off_match_opens_the_next_handoff() {
        // As at the event: START, the next MATCH loads at once, POSTED arrives for the older one.
        let mut event = source_match_event();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        load_match(&mut event, "Q1", "70101");
        let q1 = event.fields[0].attempts[0].id.clone();
        apply(&mut event, Role::Ftaa, "ownership", "h1", json!({"field":"f1","attempt":q1,"action":"HANDOFF"})).unwrap();
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        load_match(&mut event, "Q2", "70105");
        let q2 = event.fields[0].attempts[1].id.clone();
        let play_ms = event.settings.match_timing.play_ms();
        assert!(!event.fields[0].hr_holds_previous_match(utc_millis(AT), play_ms), "Q1 is in play");
        set_match_state(&mut event, "Q1", "POSTED").unwrap();
        assert!(event.fields[0].hr_holds_previous_match(utc_millis(AT), play_ms));
        apply(&mut event, Role::Ftaa, "ownership", "h2", json!({"field":"f1","attempt":q2,"action":"HANDOFF"})).unwrap();
        assert_eq!(event.fields[0].handed_off.as_deref(), Some(q2.as_str()));
    }

    #[test]
    fn the_hr_keeps_the_field_while_the_handed_off_match_is_in_play() {
        // FTC Live loads the next MATCH seconds after a START: that must not open a handoff.
        let mut event = event_with_attempt();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        apply(&mut event, Role::Ftaa, "ownership", "h1", json!({"field":"f1","attempt":"m1","action":"HANDOFF"})).unwrap();
        apply(&mut event, Role::Hr, "match_start", "s1", json!({"field":"f1"})).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f1", "label":"Q2", "teams":["004","005","006","007"]
        })).unwrap();
        assert_eq!(event.view(Role::Ftaa, &context(AT))["fields"][0]["hr_previous_match"], json!(false));
        assert_eq!(apply(&mut event, Role::Ftaa, "ownership", "h2",
            json!({"field":"f1","attempt":"m2","action":"HANDOFF"})), Err(CONFLICT));
        // The HR's release still works.
        apply(&mut event, Role::Hr, "ownership", "r1", json!({"field":"f1","attempt":"m2","action":"ROBOTS_RELEASED"})).unwrap();
        assert!(event.fields[0].owner == Owner::Fta);
    }

    #[test]
    fn handoff_opens_once_the_handed_off_match_has_run_its_time() {
        // No COMMIT from FTC Live and no «Fin de MATCH» from the HR: the MATCH is over once it
        // has run 30 + 8 + 120 s.
        let mut event = event_with_attempt();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        apply(&mut event, Role::Ftaa, "ownership", "h1", json!({"field":"f1","attempt":"m1","action":"HANDOFF"})).unwrap();
        apply(&mut event, Role::Hr, "match_start", "s1", json!({"field":"f1"})).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f1", "label":"Q2", "teams":["004","005","006","007"]
        })).unwrap();
        let handoff = |event: &mut Event, id: &str, at: &str| {
            let action = Action {
                kind: "ownership".into(), event: Some(event.id.clone()), revision: Some(event.revision),
                request_id: id.into(), data: json!({"field":"f1","attempt":"m2","action":"HANDOFF"}),
            };
            event.apply(&action, &actor(Role::Ftaa), at, id.into(), None)
        };
        let stale = |event: &Event, at: &str| event.view(Role::Ftaa, &context(at))["fields"][0]["hr_previous_match"].clone();
        // AT + 157.5 s: still in play.
        assert_eq!(stale(&event, "2026-11-28T00:02:18.000Z"), json!(false));
        assert_eq!(handoff(&mut event, "h2", "2026-11-28T00:02:18.000Z"), Err(CONFLICT));
        // AT + 158 s: over.
        assert_eq!(stale(&event, "2026-11-28T00:02:18.500Z"), json!(true));
        handoff(&mut event, "h3", "2026-11-28T00:02:18.500Z").unwrap();
        assert_eq!(event.fields[0].handed_off.as_deref(), Some("m2"));
    }

    #[test]
    fn a_handed_off_match_that_never_started_does_not_block_the_next_handoff() {
        // FTC Live loaded another MATCH before the handed-off one started (a reorder or replay).
        let mut event = event_with_attempt();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        apply(&mut event, Role::Ftaa, "ownership", "h1", json!({"field":"f1","attempt":"m1","action":"HANDOFF"})).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f1", "label":"Q2", "teams":["004","005","006","007"]
        })).unwrap();
        apply(&mut event, Role::Ftaa, "ownership", "h2", json!({"field":"f1","attempt":"m2","action":"HANDOFF"})).unwrap();
        let note = &event.fields[0].timeline.iter().rev().nth(1).unwrap().text;
        assert_eq!(note, "OVERRIDE: el HR seguía con el FIELD de Q1; FIELD retomado para el handoff");
    }

    #[test]
    fn ftaa_swaps_a_team_only_in_practice_and_that_station_starts_over() {
        let mut event = event_with_attempt();
        event.fields[0].delegate = Some(actor(Role::Ftaa));
        apply(&mut event, Role::Ftaa, "check_item", "ok", json!({
            "field":"f1","attempt":"m1","station":1,"item":"cables","state":"OK",
        })).unwrap();
        // Q1 is a qualification MATCH: only the FTA corrects it.
        let swap = json!({"field":"f1","attempt":"m1","teams":["001","099","003",null]});
        assert_eq!(apply(&mut event, Role::Ftaa, "attempt_edit", "q", swap), Err(DENIED));
        apply(&mut event, Role::Fta, "attempt", "p1", json!({
            "field":"f1","label":"P1","teams":["001","002","003",null]
        })).unwrap();
        apply(&mut event, Role::Ftaa, "check_item", "ok2", json!({
            "field":"f1","attempt":"p1","station":0,"item":"cables","state":"OK",
        })).unwrap();
        apply(&mut event, Role::Ftaa, "check_item", "ok3", json!({
            "field":"f1","attempt":"p1","station":1,"item":"cables","state":"OK",
        })).unwrap();
        // The FTAA may not rename the MATCH, even in practice.
        let rename = json!({"field":"f1","attempt":"p1","label":"Q9","teams":["001","002","003",null]});
        assert_eq!(apply(&mut event, Role::Ftaa, "attempt_edit", "r", rename), Err(DENIED));
        let swap = json!({"field":"f1","attempt":"p1","teams":["001","099","003",null]});
        apply(&mut event, Role::Ftaa, "attempt_edit", "s", swap).unwrap();
        let view = event.view(Role::Fta, &context(AT));
        let stations = &view["fields"][0]["current"]["stations"];
        assert_eq!(stations[1]["team"], "099");
        assert_eq!(stations[1]["items"][0]["state"], "PENDING", "a different robot starts its checklist over");
        assert_eq!(stations[0]["items"][0]["state"], "OK", "untouched stations keep their marks");
        assert!(event.fields[0].timeline.last().unwrap().text.contains("002 → 099"));
        assert_eq!(stations[1]["swapped_from"], "002");
        event.fields[0].ftclive_loaded = Some(LoadedMatch {
            label: "P1".into(), teams: [Some("001".into()), Some("002".into()), Some("003".into()), None],
        });
        let view = event.view(Role::Fta, &context(AT));
        assert!(!view["fields"][0]["alerts"].as_array().unwrap().iter().any(|a| a == "SOURCE_MISMATCH"),
            "a practice fill-in is not a mismatch with FTC Live");
        // Not the delegate of this FIELD: denied.
        event.fields[0].delegate = None;
        let swap = json!({"field":"f1","attempt":"p1","teams":["001","098","003",null]});
        assert_eq!(apply(&mut event, Role::Ftaa, "attempt_edit", "n", swap), Err(NOT_DELEGATE));
    }

    #[test]
    fn match_labels_from_ftc_live_and_nexus_are_the_same_match() {
        assert!(same_match_label("P1", "Practice 1"));
        assert!(same_match_label("Q12", "Qualification 12"));
        assert!(same_match_label("Q12", "Q12"));
        assert!(!same_match_label("P1", "Practice 11"));
        assert!(!same_match_label("P1", "Q1"));
        assert!(same_match_label("Final 1", "final 1"));
    }

    #[test]
    fn event_link_accepts_bare_host_and_rejects_other_schemes() {
        assert_eq!(event_link(&json!("192.168.1.37")), Ok(Some("http://192.168.1.37".into())));
        assert_eq!(event_link(&json!(" 192.168.1.37:8080/event/x/ ")), Ok(Some("http://192.168.1.37:8080/event/x/".into())));
        assert_eq!(event_link(&json!("https://ftc.nexus/")), Ok(Some("https://ftc.nexus/".into())));
        assert_eq!(event_link(&json!("")), Ok(None));
        assert_eq!(event_link(&json!("ftp://192.168.1.37")), Err(BAD));
        assert_eq!(event_link(&json!("javascript:alert(1)")), Err(BAD));
        assert_eq!(event_link(&json!("http://user:pw@192.168.1.37")), Err(BAD));
    }

    #[test]
    fn nexus_schedule_uses_start_of_match_and_manual_schedule_uses_local_time() {
        let mut event = event_with_attempt();
        let mut ctx = context("2026-11-28T17:02:00.000Z");
        let schedule = |event: &Event, ctx: &ViewContext| event.view(Role::Fta, ctx)["fields"][0]["schedule"].clone();
        assert_eq!(schedule(&event, &ctx)["state"], "UNKNOWN");
        let settings = json!({
            "schedule_manual":{"quals_start":"11:00","cycle_min":5.5},
            "links":{"scoring_url":"http://192.0.2.10/","nexus_url":"https://ftc.nexus/"},
            "timer_mode":"ELAPSED", "match_timing":{"auto_s":30,"transition_s":8,"teleop_s":120},
        });
        assert_eq!(apply(&mut event, Role::Hr, "event_settings", "settings", settings.clone()), Err(DENIED));
        apply(&mut event, Role::Fta, "event_settings", "settings", settings).unwrap();
        assert_eq!(schedule(&event, &ctx), json!({
            "state":"ON_TIME","delta_min":2,"scheduled_at":"2026-11-28T17:00:00.000Z","source":"MANUAL",
        }));
        let epoch = utc_millis("2026-11-28T16:58:00.000Z").unwrap();
        assert_eq!(utc_string(0).as_deref(), Some("1970-01-01T00:00:00.000Z"));
        ctx.schedule = vec![ScheduledMatch { label:"Q1".into(), scheduled_ms:Some(epoch), estimated_ms:None, teams:vec![], source:"NEXUS".into() }];
        assert_eq!(schedule(&event, &ctx), json!({
            "state":"DELAYED","delta_min":4,"scheduled_at":"2026-11-28T16:58:00.000Z","source":"NEXUS",
        }));
        event.fields[0].attempts[0].start("2026-11-28T16:54:00.000Z");
        assert_eq!(schedule(&event, &ctx)["state"], "AHEAD");
        assert_eq!(schedule(&event, &ctx)["delta_min"], -4);
        assert_eq!(event.view(Role::Viewer, &ctx)["settings"]["timer_mode"], "ELAPSED");
    }

    #[test]
    fn cycle_handoff_and_hr_alerts_use_observed_timestamps() {
        let mut event = event_with_attempt();
        for index in 2..=4 {
            apply(&mut event, Role::Fta, "attempt", &format!("m{index}"), json!({
                "field":"f1","label":format!("Q{index}"),"teams":[null,null,null,null],
            })).unwrap();
        }
        let first_at = utc_millis("2026-11-27T23:45:00.000Z").unwrap();
        for (index, attempt) in event.fields[0].attempts.iter_mut().enumerate() {
            attempt.created_at = utc_string(first_at + index as i64 * 60_000).unwrap();
        }
        event.fields[0].attempts[0].start("2026-11-27T23:45:15.000Z");
        apply(&mut event, Role::Fta, "ownership", "confirm", json!({
            "field":"f1","action":"CONFIRM_FTA",
        })).unwrap();
        apply(&mut event, Role::FieldSupervisor, "field_reset", "reset", json!({
            "field":"f1","attempt":"m4","state":"OK",
        })).unwrap();
        let now = context("2026-11-28T00:01:00.000Z");
        let view = event.view(Role::Fta, &now);
        let field = &view["fields"][0];
        assert_eq!(field["metrics"], json!({"matches_today":1,"cycle_avg_s":60.0,"last_cycle_s":60.0}));
        assert_eq!(field["alerts"], json!(["CYCLE_LONG","HANDOFF_SLOW"]));
        apply(&mut event, Role::Fta, "ownership", "handoff", json!({
            "field":"f1","attempt":"m4","action":"HANDOFF",
        })).unwrap();
        let late = context("2026-11-28T00:06:00.000Z");
        assert_eq!(event.view(Role::Fta, &late)["fields"][0]["alerts"], json!(["CYCLE_LONG","HR_LONG"]));
        let field = event.view(Role::FieldSupervisor, &late)["fields"][0].clone();
        assert_eq!(field["alerts"], json!([]), "the pace is only for the FTA");
        assert!(field.get("metrics").is_none() && field.get("timeline").is_none());
    }

    #[test]
    fn playoffs_place_each_bracket_match_on_its_field_until_ftc_live_loads_it() {
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Monterrey"
        })).unwrap();
        apply(&mut event, Role::Fta, "field", "f1", json!({"name":"FIELD 1"})).unwrap();
        apply(&mut event, Role::Fta, "field", "f2", json!({"name":"FIELD 2"})).unwrap();
        let system = Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) };
        let mut n = 0;
        let mut sys = |event: &mut Event, kind: &str, data: Value| {
            n += 1;
            let action = Action {
                kind: kind.into(), event: Some(event.id.clone()), revision: Some(event.revision),
                request_id: format!("s{n}"), data,
            };
            event.apply(&action, &system, AT, format!("s{n}"), None)
        };
        // 30 teams play Qualification -> 6 ALLIANCES (table 13-2).
        for q in 0..8 {
            let teams: Vec<String> = (0..4).map(|i| format!("{}", 100 + (q * 4 + i) % 30)).collect();
            let field = if q % 2 == 0 { "f1" } else { "f2" };
            sys(&mut event, "attempt", json!({"field":field,"label":format!("Q{}", q + 1),"teams":teams,"source":"FTC_LIVE"})).unwrap();
        }
        // No playoffs yet: nothing to plan.
        assert_eq!(sys(&mut event, "playoff_plan", json!({})).unwrap_err(), CONFLICT);
        sys(&mut event, "attempt", json!({"field":"f1","label":"M1","teams":["104","105","106","107"],"source":"FTC_LIVE"})).unwrap();
        sys(&mut event, "playoff_plan", json!({})).unwrap();
        let label = |event: &Event, f: usize| event.fields[f].attempts.last().unwrap().label.clone();
        assert_eq!((label(&event, 0), label(&event, 1)), ("M1".into(), "M2".into()));
        let view = event.view(Role::Fta, &context(AT));
        assert_eq!(view["fields"][1]["current"]["source"], "PLANNED");
        assert_eq!(view["fields"][1]["current"]["stations"][0]["status"], "WAITING");
        assert_eq!(view["fields"][1]["alerts"], json!([]), "no false 'MATCH distinto' while planned");
        // Only a FIELD that finished its MATCH moves on; repeated planning is a no-op.
        assert_eq!(sys(&mut event, "playoff_plan", json!({})).unwrap_err(), CONFLICT);
        sys(&mut event, "match_state", json!({"field":"f1","label":"M1","state":"COMMITTED"})).unwrap();
        sys(&mut event, "playoff_plan", json!({})).unwrap();
        assert_eq!(label(&event, 0), "M3");
        // FTC Live loads M2: the planned card gets its robots, same attempt.
        let planned_id = event.fields[1].attempts.last().unwrap().id.clone();
        let loaded = sys(&mut event, "attempt", json!({"field":"f2","label":"M2","teams":["101","102","103","108"],"source":"FTC_LIVE"})).unwrap();
        assert_eq!(loaded["attempt"], planned_id);
        let view = event.view(Role::Fta, &context(AT));
        assert_eq!(view["fields"][1]["current"]["stations"][0]["team"], "101");
        assert_eq!(view["fields"][1]["current"]["source"], "FTC_LIVE");
        // M3 (FIELD 1) ends before M2: FIELD 1 goes to M5, then FIELD 2 still gets M4.
        sys(&mut event, "attempt", json!({"field":"f1","label":"M3","teams":["101","102","104","105"],"source":"FTC_LIVE"})).unwrap();
        sys(&mut event, "match_state", json!({"field":"f1","label":"M3","state":"COMMITTED"})).unwrap();
        sys(&mut event, "playoff_plan", json!({})).unwrap();
        sys(&mut event, "match_state", json!({"field":"f2","label":"M2","state":"POSTED"})).unwrap();
        sys(&mut event, "playoff_plan", json!({})).unwrap();
        assert_eq!((label(&event, 0), label(&event, 1)), ("M5".into(), "M4".into()));
        // Finals (M10) are on FIELD 1; FIELD 2 has nothing after M8.
        assert_eq!(playoff_field(6, 9), Some(1));
        assert_eq!(playoff_field(6, 8), Some(2));
        assert_eq!(playoff_field(6, 10), Some(1));
        assert_eq!(playoff_field(6, 11), None);
        assert_eq!(playoff_number("M10"), Some(10));
        assert_eq!(playoff_number("Q1"), None);
        // FTC Live sends finals with field 0: they go to FIELD 1 by default, as in table 13-5.
        assert_eq!(event.field_for_unassigned(), Some(1));
        apply(&mut event, Role::Fta, "event_settings", "", json!({"unassigned_field":2})).unwrap();
        assert_eq!(event.field_for_unassigned(), Some(2));
        apply(&mut event, Role::Fta, "event_settings", "", json!({"unassigned_field":null})).unwrap();
        assert_eq!(event.field_for_unassigned(), None);
        apply(&mut event, Role::Fta, "event_settings", "", json!({"unassigned_field":7})).unwrap();
        assert_eq!(event.field_for_unassigned(), None, "FIELD 7 does not exist");
        assert!(apply(&mut event, Role::Fta, "event_settings", "", json!({"unassigned_field":0})).is_err());
    }

    #[test]
    fn single_field_event_routes_finals_even_without_qualification_seen() {
        // The app may start on day 2 with an empty database: no Qualification teams seen.
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Mexico_City"
        })).unwrap();
        apply(&mut event, Role::Fta, "field", "f1", json!({"name":"FIELD 1"})).unwrap();
        assert_eq!(event.field_for_unassigned(), Some(1));
        // The only FIELD takes them even when Ajustes points elsewhere or nowhere.
        apply(&mut event, Role::Fta, "event_settings", "", json!({"unassigned_field":null})).unwrap();
        assert_eq!(event.field_for_unassigned(), Some(1));
    }

    #[test]
    fn single_field_event_plays_every_bracket_match_on_its_only_field() {
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Chihuahua"
        })).unwrap();
        apply(&mut event, Role::Fta, "field", "f1", json!({"name":"FIELD 1"})).unwrap();
        let system = Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) };
        let mut n = 0;
        let mut sys = |event: &mut Event, kind: &str, data: Value| {
            n += 1;
            let action = Action {
                kind: kind.into(), event: Some(event.id.clone()), revision: Some(event.revision),
                request_id: format!("s{n}"), data,
            };
            event.apply(&action, &system, AT, format!("s{n}"), None)
        };
        // 24 teams -> 6 ALLIANCES; the 2-FIELD table would send even MATCHES to a FIELD 2 that does not exist.
        for q in 0..6 {
            let teams: Vec<String> = (0..4).map(|i| format!("{}", 200 + q * 4 + i)).collect();
            sys(&mut event, "attempt", json!({"field":"f1","label":format!("Q{}", q + 1),"teams":teams,"source":"FTC_LIVE"})).unwrap();
        }
        sys(&mut event, "attempt", json!({"field":"f1","label":"M1","teams":["200","201","202","203"],"source":"FTC_LIVE"})).unwrap();
        sys(&mut event, "match_state", json!({"field":"f1","label":"M1","state":"COMMITTED"})).unwrap();
        sys(&mut event, "playoff_plan", json!({})).unwrap();
        assert_eq!(event.fields[0].attempts.last().unwrap().label, "M2");
        assert_eq!(event.field_for_unassigned(), Some(1));
    }

    #[test]
    fn field_numbers_come_from_the_whole_last_word_of_the_name() {
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Mexico_City"
        })).unwrap();
        for (id, name) in [("a", "FIELD 1"), ("b", "FIELD 10"), ("c", "Cancha 3"), ("d", "Practice"), ("e", "FIELD 1a")] {
            apply(&mut event, Role::Fta, "field", id, json!({"name":name})).unwrap();
        }
        let numbers: Vec<_> = event.fields.iter().map(Field::number).collect();
        assert_eq!(numbers, [Some(1), Some(10), Some(3), None, None]);
        assert_eq!(event.fields[0].source_field_id(1), Some("a"));
        assert_eq!(event.fields[1].source_field_id(1), None);
        assert_eq!(event.fields[1].source_field_id(10), Some("b"));
    }

    #[test]
    fn three_field_event_plans_no_bracket_and_waits_for_ftc_live() {
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Mexico_City"
        })).unwrap();
        for (id, name) in [("f1", "FIELD 1"), ("f2", "FIELD 2"), ("f3", "FIELD 3")] {
            apply(&mut event, Role::Fta, "field", id, json!({"name":name})).unwrap();
        }
        let system = Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) };
        let mut n = 0;
        let mut sys = |event: &mut Event, kind: &str, data: Value| {
            n += 1;
            let action = Action {
                kind: kind.into(), event: Some(event.id.clone()), revision: Some(event.revision),
                request_id: format!("s{n}"), data,
            };
            event.apply(&action, &system, AT, format!("s{n}"), None)
        };
        for q in 0..6 {
            let field = ["f1", "f2", "f3"][q % 3];
            let teams: Vec<String> = (0..4).map(|i| format!("{}", 200 + q * 4 + i)).collect();
            sys(&mut event, "attempt", json!({"field":field,"label":format!("Q{}", q + 1),"teams":teams,"source":"FTC_LIVE"})).unwrap();
        }
        sys(&mut event, "attempt", json!({"field":"f3","label":"M1","teams":["200","201","202","203"],"source":"FTC_LIVE"})).unwrap();
        sys(&mut event, "match_state", json!({"field":"f3","label":"M1","state":"COMMITTED"})).unwrap();
        let _ = sys(&mut event, "playoff_plan", json!({}));
        assert!(event.fields.iter().flat_map(|f| &f.attempts).all(|a| a.source != AttemptSource::Planned));
        assert_eq!(event.fields[2].attempts.last().unwrap().label, "M1");
        // field 0 still goes to FIELD 1 by default, as on one or two FIELDs.
        assert_eq!(event.field_for_unassigned(), Some(1));
    }

    #[test]
    fn repeating_the_same_ftc_live_load_keeps_the_attempt_and_its_progress() {
        // After a restart the initial /matches/active/ read re-emits the loaded MATCH.
        let mut event = Event::create("evt".into(), &json!({
            "name":"Demo", "season":"BIOBUZZ", "timezone":"America/Monterrey"
        })).unwrap();
        apply(&mut event, Role::Fta, "field", "f1", json!({"name":"FIELD 1"})).unwrap();
        let system = Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) };
        let load = |event: &mut Event, id: &str| {
            let action = Action {
                kind:"attempt".into(), event:Some(event.id.clone()), revision:Some(event.revision),
                request_id:id.into(), data:json!({
                    "field":"f1","label":"P2","teams":["70110","70105","70106","70107"],"source":"FTC_LIVE",
                }),
            };
            event.apply(&action, &system, AT, id.into(), None).unwrap()
        };
        assert_eq!(load(&mut event, "a1")["attempt"], "a1");
        apply(&mut event, Role::Ftaa, "check_item", "ready", json!({
            "field":"f1","attempt":"a1","station":0,"item":"cables","state":"OK",
        })).unwrap();
        let before = serde_json::to_value(&event.fields[0].attempts).unwrap();
        assert_eq!(load(&mut event, "a2")["attempt"], "a1");
        // Even if the remembered FTC Live load was lost, the matching attempt is reused.
        event.fields[0].ftclive_loaded = None;
        assert_eq!(load(&mut event, "a3")["attempt"], "a1");
        assert_eq!(event.fields[0].attempts.len(), 1);
        assert_eq!(serde_json::to_value(&event.fields[0].attempts).unwrap(), before);
        let view = event.view(Role::Fta, &context(AT));
        assert_eq!(view["fields"][0]["current"]["stations"][0]["items"][0]["state"], "OK");
        assert_eq!(view["fields"][0]["alerts"], json!([]));
    }

    #[test]
    fn editing_an_attempt_keeps_checked_items_and_exposes_ftc_live_mismatch() {
        let mut event = event_with_attempt();
        let system = Actor { id: FTC_LIVE_ACTOR.into(), ..actor(Role::Fta) };
        let load = Action {
            kind:"attempt".into(), event:Some(event.id.clone()), revision:Some(event.revision),
            request_id:"load".into(), data:json!({
                "field":"f1","label":"Q1","teams":["001","002","003",null],"source":"FTC_LIVE",
            }),
        };
        let result = event.apply(&load, &system, AT, "not-used".into(), None).unwrap();
        assert_eq!(result["attempt"], "m1");
        assert_eq!(event.fields[0].attempts.len(), 1);
        apply(&mut event, Role::Ftaa, "check_item", "ready", json!({
            "field":"f1","attempt":"m1","station":0,"item":"cables","state":"OK",
        })).unwrap();
        let edit = json!({"field":"f1","attempt":"m1","label":"Q2","teams":["009","002","003",null]});
        assert_eq!(apply(&mut event, Role::Ftaa, "attempt_edit", "edit", edit.clone()), Err(NOT_DELEGATE));
        apply(&mut event, Role::Fta, "attempt_edit", "edit", edit).unwrap();
        let view = event.view(Role::Fta, &context(AT));
        let field = &view["fields"][0];
        assert_eq!(field["current"]["label"], "Q2");
        assert_eq!(field["current"]["stations"][0]["team"], "009");
        assert_eq!(field["current"]["stations"][0]["items"][0]["state"], "OK");
        assert_eq!(field["ftclive_loaded"]["label"], "Q1");
        assert_eq!(field["alerts"], json!(["SOURCE_MISMATCH"]));
    }

    #[test]
    fn status_precedence_and_ownership_banners() {
        let mut event = event_with_attempt();
        let ctx = ViewContext {
            mode: "DEMO".into(), external: json!({}), external_revision: 0, uninspected: vec![], now: AT.into(), schedule: vec![], ftclive_since: None,
        };
        let view = |event: &Event| event.view(Role::Fta, &ctx)["fields"][0].clone();
        let entry = view(&event);
        assert_eq!(entry["banner"], "UNKNOWN");
        assert_eq!(entry["current"]["stations"][3]["status"], "NO_PARTICIPA");
        assert_eq!(entry["current"]["stations"][3]["first_pending"], Value::Null);
        assert_eq!(entry["current"]["stations"][0]["status"], "PENDING");
        assert_eq!(entry["current"]["stations"][0]["first_pending"], "Cables, seguridad y sin enredos");

        apply(&mut event, Role::Fta, "ownership", "confirm", json!({
            "field":"f1", "action":"CONFIRM_FTA"
        })).unwrap();
        assert_eq!(view(&event)["banner"], "FTA_OWNS");
        for station in 0..3 {
            apply(&mut event, Role::Ftaa, "readiness", "ready", json!({
                "field":"f1", "attempt":"m1", "station":station, "status":"CHECK_OK"
            })).unwrap();
        }
        assert_eq!(view(&event)["alliances"], json!({"red":"READY","blue":"READY"}));
        assert_eq!(view(&event)["banner"], "FTA_OWNS");
        apply(&mut event, Role::FieldSupervisor, "field_reset", "reset", json!({
            "field":"f1","attempt":"m1","state":"OK",
        })).unwrap();
        assert_eq!(view(&event)["banner"], "LISTO_PARA_HANDOFF");
        assert_eq!(view(&event)["current"]["stations"][0]["status"], "READY");

        let issue = json!({"field":"f1","attempt":"m1","station":0,"category":"CSA","text":"DS sin respuesta"});
        let mut stale_issue = issue.clone();
        stale_issue["attempt"] = json!("old");
        assert_eq!(apply(&mut event, Role::Ftaa, "station_issue", "old", stale_issue), Err(CONFLICT));
        apply(&mut event, Role::Ftaa, "station_issue", "issue", issue).unwrap();
        assert_eq!(view(&event)["current"]["stations"][0]["status"], "ISSUE");
        assert_eq!(view(&event)["alliances"], json!({"red":"PENDING","blue":"READY"}));
        assert_eq!(apply(&mut event, Role::Ftaa, "station_bypass", "bypass", json!({
            "field":"f1","attempt":"m1","station":0,"on":true
        })), Err(DENIED));
        apply(&mut event, Role::Fta, "station_bypass", "bypass", json!({
            "field":"f1","attempt":"m1","station":0,"on":true
        })).unwrap();
        assert_eq!(view(&event)["current"]["stations"][0]["status"], "NO_PARTICIPA");
        assert_eq!(view(&event)["banner"], "LISTO_PARA_HANDOFF");
        apply(&mut event, Role::Fta, "ownership", "handoff", json!({
            "field":"f1","attempt":"m1","action":"HANDOFF"
        })).unwrap();
        assert_eq!(view(&event)["banner"], "HR_OWNS");
        apply(&mut event, Role::Fta, "ownership", "return", json!({
            "field":"f1","action":"REQUEST_RETURN"
        })).unwrap();
        assert_eq!(view(&event)["banner"], "RETURN_REQ");
    }

    #[test]
    fn a_match_already_played_is_not_ready_for_handoff() {
        let mut event = source_match_event();
        load_match(&mut event, "Q1", "70101");
        let banner = |event: &Event| event.view(Role::Fta, &context(AT))["fields"][0]["banner"].clone();
        let attempt = event.fields[0].attempts.last().unwrap().id.clone();
        for station in 0..4 {
            apply(&mut event, Role::Fta, "readiness", &format!("ready{station}"), json!({
                "field":"f1", "attempt":attempt, "station":station, "status":"CHECK_OK"
            })).unwrap();
        }
        apply(&mut event, Role::Fta, "field_reset", "reset", json!({"field":"f1","attempt":attempt,"state":"OK"})).unwrap();
        for action in ["CONFIRM_FTA", "HANDOFF"] {
            if action == "HANDOFF" { assert_eq!(banner(&event), "LISTO_PARA_HANDOFF"); }
            apply(&mut event, Role::Fta, "ownership", action, json!({"field":"f1","attempt":attempt,"action":action})).unwrap();
        }
        set_match_state(&mut event, "Q1", "STARTED").unwrap();
        apply(&mut event, Role::Hr, "ownership", "free", json!({"field":"f1","action":"ROBOTS_RELEASED"})).unwrap();
        for state in ["COMMITTED", "POSTED"] {
            assert_eq!(banner(&event), "FTA_OWNS", "before {state}");
            set_match_state(&mut event, "Q1", state).unwrap();
        }
        assert_eq!(banner(&event), "FTA_OWNS");
        load_match(&mut event, "Q1", "70101");
        assert_eq!(banner(&event), "LISTO_PARA_HANDOFF", "a replay is handed off again");
    }

    #[test]
    fn a_match_by_hand_is_over_when_the_robots_are_released() {
        let mut event = event_with_attempt();
        let banner = |event: &Event| event.view(Role::Fta, &context(AT))["fields"][0]["banner"].clone();
        for station in 0..3 {
            apply(&mut event, Role::Fta, "readiness", &format!("ready{station}"), json!({
                "field":"f1", "attempt":"m1", "station":station, "status":"CHECK_OK"
            })).unwrap();
        }
        apply(&mut event, Role::Fta, "field_reset", "reset", json!({"field":"f1","attempt":"m1","state":"OK"})).unwrap();
        let own = |event: &mut Event, action: &str| {
            apply(event, Role::Fta, "ownership", action, json!({"field":"f1","attempt":"m1","action":action})).unwrap();
        };
        own(&mut event, "CONFIRM_FTA");
        assert_eq!(banner(&event), "LISTO_PARA_HANDOFF");
        own(&mut event, "HANDOFF");
        own(&mut event, "ROBOTS_RELEASED");
        assert_eq!(banner(&event), "FTA_OWNS");
        // Released by mistake before the START: a second handoff and its return make it ready again.
        own(&mut event, "HANDOFF");
        own(&mut event, "TAKE_BACK");
        assert_eq!(banner(&event), "LISTO_PARA_HANDOFF");
    }

    #[test]
    fn checklist_templates_apply_to_new_attempts_and_reset_sessions() {
        let mut event = event_with_attempt();
        let template = json!({
            "short":[{"id":"ds2","label":"Driver Station lista"}],
            "long":[{"id":"field2","label":"FIELD revisado"}]
        });
        assert_eq!(
            apply(&mut event, Role::Ftaa, "checklist_template", "template", template.clone()),
            Err(DENIED)
        );
        apply(&mut event, Role::Fta, "checklist_template", "template", template).unwrap();
        assert_eq!(event.fields[0].attempts[0].stations[0].items.len(), 4);
        assert_eq!(event.fields[0].session_check.items.len(), 6);
        let field = json!({"field":"f1"});
        assert_eq!(apply(&mut event, Role::Ftaa, "session_reset", "reset", field.clone()), Err(NOT_DELEGATE));
        let delegate = actor(Role::Ftaa);
        event.fields[0].delegate = Some(delegate);
        apply(&mut event, Role::Ftaa, "session_reset", "reset", field).unwrap();

        let session = json!({"field":"f1","item":"field2","state":"NA"});
        assert_eq!(apply(&mut event, Role::Viewer, "session_check", "session", session.clone()), Err(DENIED));
        apply(&mut event, Role::Ftaa, "session_check", "session", session).unwrap();
        assert!(event.fields[0].session_check.complete());
        assert_eq!(event.fields[0].session_check.at.as_deref(), Some(AT));
        assert_eq!(event.fields[0].session_check.done_by.as_deref(), Some("Ana"));
        apply(&mut event, Role::Ftaa, "session_check", "pending", json!({
            "field":"f1","item":"field2","state":"PENDING"
        })).unwrap();
        assert!(event.fields[0].session_check.done_by.is_none());

        apply(&mut event, Role::Ftaa, "attempt", "m2", json!({
            "field":"f1","label":"Q2","teams":["001",null,null,null],"source":"MANUAL"
        })).unwrap();
        let mut item = json!({"field":"f1","attempt":"m1","station":0,"item":"ds2","state":"OK"});
        assert_eq!(apply(&mut event, Role::Ftaa, "check_item", "item", item.clone()), Err(CONFLICT));
        item["attempt"] = json!("m2");
        apply(&mut event, Role::Ftaa, "check_item", "item", item).unwrap();
        let items = &event.fields[0].attempts[1].stations[0].items;
        assert_eq!(items.len(), 1);
        assert!(first_pending(items).is_none());
    }

    #[test]
    fn checklist_template_preserves_optional_details_and_checks_character_limits() {
        let mut event = event_with_attempt();
        let template = json!({
            "short":[{"id":"tech","label":"Revisión","detail":"á".repeat(800),"ref":"ü".repeat(200)}],
            "long":[{"id":"field","label":"FIELD revisado"}]
        });
        for (key, length) in [("detail", 801), ("ref", 201)] {
            let mut invalid = template.clone();
            invalid["short"][0][key] = json!("á".repeat(length));
            assert_eq!(apply(&mut event, Role::Fta, "checklist_template", "template", invalid), Err(BAD));
        }
        apply(&mut event, Role::Fta, "checklist_template", "template", template.clone()).unwrap();
        let view = serde_json::to_value(&event).unwrap();
        assert_eq!(view["checklists"]["short"], template["short"]);
        assert_eq!(view["checklists"]["long"][0], json!({
            "id":"field","label":"FIELD revisado","detail":null,"ref":null
        }));
    }

    #[test]
    fn issue_category_is_required_and_only_field_damage_can_omit_the_station_number() {
        let mut event = event_with_attempt();
        let base = json!({"field":"f1","attempt":"m1","station":0,"text":"Revisión técnica"});
        assert_eq!(apply(&mut event, Role::Ftaa, "station_issue", "missing", base.clone()), Err(BAD));
        let mut invalid = base.clone();
        invalid["category"] = json!("UNSPECIFIED");
        assert_eq!(apply(&mut event, Role::Ftaa, "station_issue", "invalid", invalid), Err(BAD));

        for (index, category) in ["REINSPECTION", "ELECTRICAL", "CSA", "OTHER", "FIELD_DAMAGE"].into_iter().enumerate() {
            let id = format!("issue_{index}");
            let mut entry = base.clone();
            entry["category"] = json!(category);
            let issue = apply(&mut event, Role::Ftaa, "station_issue", &id, entry.clone()).unwrap();
            assert_eq!(issue["issue"], id);
            let snapshot = serde_json::to_value(&event).unwrap();
            assert_eq!(snapshot["fields"][0]["issues"][index]["category"], category);

            entry["station"] = Value::Null;
            let result = apply(&mut event, Role::Ftaa, "station_issue", "field_level", entry);
            if category == "FIELD_DAMAGE" {
                assert!(result.is_ok());
            } else {
                assert_eq!(result, Err(BAD));
            }
        }

        let ctx = ViewContext {
            mode: "DEMO".into(), external: json!({}), external_revision: 0, uninspected: vec![], now: AT.into(), schedule: vec![], ftclive_since: None,
        };
        let viewer = event.view(Role::Viewer, &ctx);
        let field = &viewer["fields"][0];
        assert_eq!(field["issues"][5]["station"], Value::Null);
        assert_eq!(field["issues"][5]["category"], "FIELD_DAMAGE");
        assert_eq!(field["current"]["stations"][0]["issue"], json!({
            "category":"REINSPECTION","text":"Revisión técnica"
        }));
        assert_eq!(field["current"]["stations"][1]["issue"], Value::Null);
    }

    #[test]
    fn head_referee_can_only_respond_to_pending_returns() {
        let mut event = event_with_attempt();
        let apply_ownership = |event: &mut Event, role, transition| {
            apply(event, role, "ownership", transition, json!({
                "field":"f1","action":transition,"attempt":"m1"
            }))
        };
        for transition in ["HANDOFF", "CONFIRM_FTA", "REQUEST_RETURN", "TAKE_BACK"] {
            assert_eq!(apply_ownership(&mut event, Role::Hr, transition), Err(DENIED));
        }
        assert_eq!(apply_ownership(&mut event, Role::Hr, "RETURN_ACCEPTED"), Err(CONFLICT));
        // 28-nov (FTA request): the HR releases robots, but only while the HR has the FIELD.
        assert_eq!(apply_ownership(&mut event, Role::Hr, "ROBOTS_RELEASED"), Err(CONFLICT));
        apply_ownership(&mut event, Role::Fta, "HANDOFF").unwrap();
        apply_ownership(&mut event, Role::Fta, "REQUEST_RETURN").unwrap();
        apply_ownership(&mut event, Role::Hr, "RETURN_DECLINED").unwrap();
        assert!(event.fields[0].owner == Owner::HeadReferee);
        assert!(!event.fields[0].return_requested);
        apply_ownership(&mut event, Role::Fta, "REQUEST_RETURN").unwrap();
        apply_ownership(&mut event, Role::Hr, "RETURN_ACCEPTED").unwrap();
        assert!(event.fields[0].owner == Owner::Fta);
    }

    #[test]
    fn legacy_exception_and_readiness_still_update_station() {
        let mut event = event_with_attempt();
        apply(&mut event, Role::Ftaa, "readiness", "ready", json!({
            "field":"f1","attempt":"m1","station":0,"status":"CHECK_OK"
        })).unwrap();
        apply(&mut event, Role::Ftaa, "exception", "issue", json!({
            "field":"f1","attempt":"m1","station":0,"text":"Gamepad sin respuesta"
        })).unwrap();
        apply(&mut event, Role::Ftaa, "resolve", "resolve", json!({"field":"f1","issue":"issue"})).unwrap();
        let ctx = ViewContext {
            mode: "DEMO".into(), external: json!({}), external_revision: 0, uninspected: vec![], now: AT.into(), schedule: vec![], ftclive_since: None,
        };
        assert_eq!(event.view(Role::Fta, &ctx)["fields"][0]["current"]["stations"][0]["status"], "PENDING");
    }

    #[test]
    fn alerts_use_event_history_and_strict_triage_threshold() {
        let mut event = event_with_attempt();
        apply(&mut event, Role::Fta, "field", "f2", json!({"name":"FIELD 2"})).unwrap();
        apply(&mut event, Role::Fta, "attempt", "m2", json!({
            "field":"f2","label":"Q2","teams":["001","009",null,null]
        })).unwrap();
        apply(&mut event, Role::Ftaa, "station_issue", "issue", json!({
            "field":"f2","attempt":"m2","station":1,"category":"CSA","text":"DS sin respuesta"
        })).unwrap();
        let note = json!({"team":"009","text":"Nota por equipo"});
        assert_eq!(apply(&mut event, Role::Hr, "scratch", "note", note.clone()), Err(DENIED));
        apply(&mut event, Role::Fta, "scratch", "note", note).unwrap();
        apply(&mut event, Role::Fta, "scratch", "untagged", json!({"text":"Sin equipo"})).unwrap();
        let mut ctx = ViewContext {
            mode: "DEMO".into(), external: json!({"nexus":{"state":"OK"}}), external_revision: 1,
            uninspected: vec!["009".into()], now: "2026-11-28T00:01:40.500Z".into(), schedule: vec![], ftclive_since: None,
        };
        let view = |ctx: &ViewContext| event.view(Role::Fta, ctx)["fields"][1]["current"]["stations"].clone();
        assert_eq!(view(&ctx)[0]["alerts"], json!([]));
        assert_eq!(view(&ctx)[1]["alerts"], json!(["FIRST_TIME","UNINSPECTED","NOTE"]));
        ctx.now = "2026-11-28T00:01:40.501Z".into();
        ctx.external["nexus"]["state"] = json!("STALE");
        assert_eq!(view(&ctx)[1]["alerts"], json!(["FIRST_TIME","UNINSPECTED","NOTE","TRIAGE_LONG"]));
        ctx.external["nexus"]["state"] = json!("ERROR");
        assert_eq!(view(&ctx)[1]["alerts"], json!(["FIRST_TIME","NOTE","TRIAGE_LONG"]));
        let guest = event.view(Role::Hr, &ctx);
        assert!(guest.get("scratch").is_none());
        assert!(guest["fields"][1]["current"]["stations"][1].get("notes").is_none());
        assert!(guest["fields"][1]["issues"][0].get("observations").is_none());
        assert!(guest["fields"][1]["issues"][0].get("nexus_ref").is_none());
    }
}
