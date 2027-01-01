# Connect FTC Live and Nexus

Both are optional and read-only. Without them, the FTAA or the FTA enters each MATCH by hand. [Leer en español](sources.es.md).

## Set them up

Copy `tools/sources.example.json` to `$DATA/sources.json` and set its permissions to 0600. Edit the file and set `enabled` to `true` for each source you plan to use. The server reads the file at startup. Restart between MATCHES to apply changes.

- **Nexus.** Set `event_key` and set `key_file` to the absolute path of a file dedicated to the API key, with 0600 permissions. Use a local editor to save it. Never paste the key into chats, logs, or commands. The minimum `poll_seconds` interval is 30 seconds.
- **FTC Live.** Set `base_url` to the scoring server's origin without a trailing slash and `event_code` to the event code. `schedule` enables the optional schedule read. Use FIELD names ending in the number FTC Live sends, such as `FIELD 1`, and avoid using the same number across open events.

You can operate manually with the sources disabled or the file absent.

## What we saw at real events

- **ALLIANCES in FTC Live.** Qualification used `team1/team2`, while playoffs used `seed/captain/pick1/pick2`. Two-team ALLIANCES were observed with `pick2 = -1`. Test a playoff payload before the event.
- **FIELD and stations.** FTC Live sent `field: 0` in a final. That value does not identify an actual FIELD. An empty station was also observed as `0`. Exclude it from the team list.
- **Active MATCH.** In the field trial, `/matches/` returned Qualification. `/matches/active/` restored loaded MATCHES, including playoffs, after a restart. With a MATCH in play and the next one loaded, it lists both: FieldOps keeps the checklists it already has.
- **Late scoring.** Scorekeepers often commit or post a MATCH after loading the next one. FieldOps applies those late states to the right MATCH, and a replay of the loaded MATCH starts over.
- **Queue in Nexus.** Advance from Q1 with the queuing button, without skipping. Changing the status of a later MATCH leaves earlier MATCHES open. The backlog skewed the estimates.
