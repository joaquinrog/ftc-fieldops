# ADR-003 · Read-only integrations (FTC Live, Nexus)

Date: November 27, 2026 · Status: accepted (authorized by the event's FTA)

## Decision
- **FTC Live:** a single WebSocket to `ws://<server>/api/v2/stream/?code=<event>`. On `MATCH_LOAD`, one REST GET brings the teams. It reconnects with exponential backoff and jitter (from 1 s to 30 s at most). It respects the limit documented in 2020: 30 requests every 5 minutes with a MATCH loaded. It never sends POST, PUT or DELETE. The key is optional, and used only if the Scorekeeper approves it.
- **Nexus:** GET `/event/{key}` and `/event/{key}/inspection` every 30 s or more, with the `Nexus-Api-Key` header. The FTA's screen credits Nexus with a link.
- Both have a switch in `DIR/sources.json` and report their state as OK/STALE/OFF/ERROR. If they fail, the UI shows STALE/UNKNOWN, never green.
- Keys live in a separate file with 0600 permissions (`key_file`). They never go in arguments, logs or commits.
- The FTC Live 26-27 endpoints were confirmed at an event with FTC Live v8.1.0 (November 2026).

## Consequences
If a source does not answer, the FTAA enters the MATCH by hand with the `attempt` action (source MANUAL). Nothing depends on the integrations.
