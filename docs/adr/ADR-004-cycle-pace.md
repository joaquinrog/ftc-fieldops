# ADR-004 · Pace of the cycle: which part holds the next START

Date: December 30, 2026 · Status: accepted (the event's FTA, v0.2.0 plan)

## Context
The FTA could see that the event was late, but not why. The four time alerts of v0.1 had fixed thresholds and did not say whom to hurry. FTC Live gives the whole cycle in its report, without splitting what happens between the score and the next START.

## Decision
- **Five parts**, from one START to the next: Review, Reset, Entry, Checklist and Start. Each one answers only for its own time; starting late does not turn it red. Start counts from the scheduled time if everything was ready before: waiting for that time is not a delay.
- **The target is the event's plan:** the scheduled time from Nexus; without it, the one from FTC Live; last, the one in Settings. Without a plan there are no targets and no alerts, only times.
- **With one FIELD**, the plan minus the MATCH is shared out among the parts. **With two or more**, one FIELD is prepared while another plays: a part turns red only if it is over its usual time and already threatens the planned START.
- **The FIELD is free with whatever comes first:** the Head Referee's tap or the score.
- **It sounds once per MATCH**, and only if the expected START is more than 3 minutes late.
- **T406 rest** (5 minutes per team from its score, in Qualification): while it runs, Reset, Entry, Checklist and Start are not late. It is a notice, not a lock.
- **Fixed rules in a pure function** (`src/cycle.rs`), with no model and no clock: the same times always give the same answer, and a recorded event can be replayed.
- **Only the FTA receives it.** A separate route (`GET /api/v1/cycle/{id}`), 403 for every other role. Parts are named after a function, never after a person.
- **Without FTC Live there is no data:** no red and no sound. A part that only FTC Live can close (Review, Start) stays at "no data" if it began before reconnecting, because its notice may have been lost.

## Details that came up while building it
- With the teams already on the FIELD, a reset nobody marked holds nothing. With the four stations ready, that tap is what is missing.
- Entry does not turn red while the reset is still open.
- If only a mark of the next MATCH says that the FIELD was already free, the Review is not measured.
- The three older alerts (`CYCLE_LONG`, `HANDOFF_SLOW`, `HR_LONG`) stay only for the FTA, and only when the cycle cannot be measured against a plan.

## Consequences
- The FTAA gains one tap, "Teams on the FIELD". If nobody taps it, the first robot checked counts.
- Without Nexus, the app asks FTC Live for the time of the next MATCH: one more request per load, and none if fewer than 10 of the 30 allowed every 5 minutes are left.
- The usual time of each part came from the fast cycles of one event with one FIELD. More events need to be measured.
- The targets are worth what the taps are worth: marked late, measured late. The report says so.
- A usual cycle lasts 7:39 with one FIELD (the MATCH plus the usual times). With a plan shorter than 4:39, it sounds at the end of every MATCH, because the next START can no longer be less than 3 minutes late.
