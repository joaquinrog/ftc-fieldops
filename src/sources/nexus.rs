use std::{collections::BTreeMap, time::Duration};

use reqwest::{Client, StatusCode, Url, header::HeaderValue};
use serde::Deserialize;
use serde_json::Value;
use tokio::{
    sync::mpsc,
    time::{Instant, sleep_until},
};

use super::{
    Health, HttpFailure, NexusConfig, NexusTimes, ScheduledMatch, SourceEvent, base_url, endpoint, epoch_ms,
    get_json, http_client, read_key,
};

const DEFAULT_BASE: &str = "https://ftc.nexus/api/v1";

struct Poller {
    http: Client,
    event: Url,
    inspection: Url,
    key: HeaderValue,
    interval: Duration,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    now_queuing: Option<String>,
    matches: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    label: String,
    status: Option<String>,
    times: Option<Value>,
    #[serde(default, rename = "redTeams")]
    red_teams: Vec<Value>,
    #[serde(default, rename = "blueTeams")]
    blue_teams: Vec<Value>,
}

impl Match {
    fn into_scheduled(self) -> Option<ScheduledMatch> {
        if self.label.trim().is_empty() {
            return None;
        }
        let time = |key| self.times.as_ref()?.get(key).and_then(epoch_ms);
        Some(ScheduledMatch {
            scheduled_ms: time("scheduledStartTime"),
            estimated_ms: time("estimatedStartTime"),
            teams: self.red_teams.iter().chain(&self.blue_teams).filter_map(|team| match team {
                Value::String(team) => Some(team.trim().to_owned()),
                Value::Number(team) => Some(team.to_string()),
                _ => None,
            }).filter(|team| !team.is_empty() && team.len() <= 32).collect(),
            label: self.label,
        })
    }
}

#[derive(Deserialize)]
struct TeamInspection {
    inspected: bool,
}

// The documented response describes status per team. Recognize keyed maps and an
// explicit teams wrapper. Unknown entries must not become an empty success.
#[derive(Deserialize)]
#[serde(untagged)]
enum Inspection {
    Wrapped {
        teams: BTreeMap<String, TeamInspection>,
    },
    ByTeam(BTreeMap<String, TeamInspection>),
}

impl Poller {
    fn new(config: NexusConfig) -> Result<Self, &'static str> {
        let base = base_url(config.base_url.as_deref().unwrap_or(DEFAULT_BASE))?;
        let key = config.event_key.trim();
        if key.is_empty() {
            return Err("Falta la clave del evento de Nexus.");
        }
        let interval = Duration::from_secs(config.poll_seconds.unwrap_or(30).max(30));
        if Instant::now()
            .checked_add(interval.saturating_mul(2))
            .is_none()
        {
            return Err("El intervalo de Nexus está fuera de rango.");
        }
        Ok(Self {
            http: http_client()?,
            event: endpoint(&base, &["event", key])?,
            inspection: endpoint(&base, &["event", key, "inspection"])?,
            key: read_key(&config.key_file)?,
            interval,
        })
    }

    async fn poll(&self) -> Result<(Vec<SourceEvent>, Vec<ScheduledMatch>), HttpFailure> {
        let (event, inspection): (Result<Event, _>, Result<Inspection, _>) = tokio::join!(
            get_json(
                self.http
                    .get(self.event.clone())
                    .header("nexus-api-key", self.key.clone())
            ),
            get_json(
                self.http
                    .get(self.inspection.clone())
                    .header("nexus-api-key", self.key.clone())
            ),
        );
        // A hard failure on either endpoint takes precedence over a timeout on the other.
        // 404 = "Event has not started inspection in Nexus.": keep the schedule, skip inspection.
        let inspection = match inspection {
            Ok(inspection) => Ok(Some(inspection)),
            Err(HttpFailure::Status(StatusCode::NOT_FOUND)) => Ok(None),
            Err(error) => Err(error),
        };
        match (event, inspection) {
            (Ok(event), Ok(inspection)) => {
                let teams = match inspection {
                    Some(Inspection::ByTeam(teams) | Inspection::Wrapped { teams }) => Some(teams),
                    None => None,
                };
                if teams.iter().flat_map(|teams| teams.keys())
                    .any(|team| !team.parse::<u32>().is_ok_and(|number| number > 0))
                {
                    return Err(HttpFailure::InvalidResponse);
                }
                let mut events =
                    vec![
                        SourceEvent::Queue {
                            now_queuing: event.now_queuing.filter(|label| !label.trim().is_empty()),
                            on_deck: event
                                .matches
                                .iter()
                                .filter(|entry| {
                                    entry.status.as_deref().is_some_and(|status| {
                                        status.eq_ignore_ascii_case("On deck")
                                    }) && !entry.label.trim().is_empty()
                                })
                                .map(|entry| entry.label.clone())
                                .collect(),
                        },
                    ];
                if let Some(teams) = teams {
                    events.push(SourceEvent::Inspection {
                        uninspected: teams
                            .into_iter()
                            .filter_map(|(team, inspection)| (!inspection.inspected).then_some(team))
                            .collect(),
                    });
                }
                let schedule = event
                    .matches
                    .into_iter()
                    .filter_map(Match::into_scheduled)
                    .collect();
                Ok((events, schedule))
            }
            (Err(HttpFailure::Timeout), Err(other)) => Err(other),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }
}

pub(super) async fn run(config: NexusConfig, times: NexusTimes, health: &Health, tx: &mpsc::Sender<SourceEvent>) {
    let poller = match tokio::task::spawn_blocking(move || Poller::new(config)).await {
        Ok(Ok(poller)) => poller,
        Ok(Err(detail)) => return health.set("ERROR", Some(detail)),
        Err(_) => return health.set("ERROR", Some("No se pudo iniciar Nexus.")),
    };

    let mut last_schedule = None;
    loop {
        let next_poll = Instant::now() + poller.interval;
        match poller.poll().await {
            Ok((events, matches)) => {
                health.observe(
                    poller.interval.saturating_mul(2),
                    "Nexus lleva más de dos intervalos sin datos nuevos.",
                    None,
                );
                for event in events {
                    if tx.send(event).await.is_err() {
                        return;
                    }
                }
                if last_schedule.as_ref() != Some(&matches) {
                    last_schedule = Some(matches.clone());
                    times.set(&matches);
                    if tx
                        .send(SourceEvent::Schedule {
                            matches,
                            source: "NEXUS".into(),
                        })
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
            Err(HttpFailure::Timeout) => {
                // Let the last successful poll expire on its original deadline.
            }
            Err(error) => health.set("ERROR", Some(error.detail())),
        }
        sleep_until(next_poll).await;
    }
}
