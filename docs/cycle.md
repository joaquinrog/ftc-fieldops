# Pace of the cycle

New in 0.2.0. Rehearsed against FTC Live v8.1.0 with one and two FIELDs; not used at an event yet. [Leer en español](cycle.es.md).

## The five parts

With FTC Live connected, the FTA's screen shows live which part holds the next START. A cycle goes from the START of one MATCH to the START of the next:

| Part | Begins with | Ends with | Who |
| --- | --- | --- | --- |
| Review | End of the MATCH | The Head Referee's "MATCH finished" or the posted score, whichever comes first | Head Referee |
| Reset | FIELD free | "FIELD reset" | Field Supervisor |
| Entry | FIELD free | "Teams on the FIELD" or the first check of a station, whichever comes first | Queuing |
| Checklist | Teams on the FIELD | Four stations ready | FTAA |
| Start | Everything ready | START | FTAA for the handoff, then the Head Referee |

- **Targets are for Qualification and come from the event's schedule:** Nexus, then FTC Live, then the one typed in **Settings**. Practice, playoffs, MATCHES out of order and events without a schedule show times only. With one FIELD the planned cycle is split among the parts; with two or more, a part is late only when it also threatens the planned START. Start is never late before the MATCH's scheduled time.
- **Red** shows how far a part went over its target and how many times it has happened today. The FTA can mark why. Parts are named after a task, never a person.
- **The FTA's screen sounds once per MATCH**, when the expected START becomes more than 3 minutes late. It has to be open, not muted, and tapped once before: browsers ask for that tap.
- **T406:** in Qualification, each team gets 5 minutes from when the score of its previous MATCH is posted. Until then Reset, Entry, Checklist and Start are not late. It is information, not an interlock.
- **Without FTC Live it shows "no data"**, never red.

Only the FTA gets this. The FIELD monitor and the other roles do not receive it. The report adds it up per MATCH and exports a CSV; it is as good as the taps, so check the data before drawing conclusions. The rules are in [ADR-004](adr/ADR-004-cycle-pace.md).
