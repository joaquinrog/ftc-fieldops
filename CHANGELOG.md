# Changelog

All notable changes are listed here. [Leer en español](CHANGELOG.es.md). Versions follow [Semantic Versioning](https://semver.org/); while the version is 0.x, the API and data format may still change between minor versions.

## [Unreleased]

## [0.2.0] - 2027-01-01

### Added
- **`fieldops try`**: a simulated event with one command, without Python or keys to copy. It plays by itself, listens only on your laptop, prints the links of five screens and deletes its data when it stops.
- **A live demo on the web**, with the FTAA's, the Head Referee's and the FTA's screens side by side. It runs in your browser: what you do there is not sent or saved.
- **Pace of the cycle**, for the FTA only. The FTA's screen splits the time from one START to the next into Review, Reset, Entry, Checklist and Start, compares each part with the event's schedule, and says what is missing and whom to ask. A part over its target turns red with how much and how many times it has happened today. It sounds once per MATCH, if the sound is on, only when the expected START becomes more than 3 minutes late.
- The T406 rest in Qualification counts: while a team of the next MATCH is still in its 5 minutes since its last score was posted, the screen shows the time left, and Reset, Entry, Checklist and Start are not late.
- "Teams on the FIELD", one tap on the FTAA's tablet that ends Entry. The first check of a station also ends it.
- The report has the pace per MATCH, the sums per part, the reasons the FTA marked, and a CSV.
- Without Nexus, the scheduled time of the next MATCH comes from FTC Live before it is loaded. It costs one request for each MATCH whose time is missing, and none when fewer than 10 of the 30 allowed every 5 minutes are left.
- API: `GET /api/v1/cycle/{id}` (FTA only) and the actions `teams_in` and `delay_reason`.

### Changed
- The interface starts in the language of the browser, Spanish or English. Before, the first visit was always in Spanish.
- The messages of `fieldops` and `event_setup.py`, and the printed QR cards, are in English and Spanish.
- Every public document is in English and Spanish. The README is shorter; installing, the network, the sources, backups and the cycle have their own page in `docs/`, which the packages include.
- The network guide has a section on the spare laptop: FTC Live's own backup server and FieldOps on the same machine, rehearsed with FTC Live v8.1.0.
- The alerts for a long cycle, a slow handoff and a long Head Referee turn are sent only to the FTA, and only when the cycle cannot be measured: no schedule or no FTC Live.

### Removed
- "Wrong station…" on the FTAA's tablet, with its bar on the FIELD monitor and its alert to the FTA. In FTC a team is assigned an ALLIANCE AREA, not a place inside it (Competition Manual TU09, 10.3.2). In the API, `move_to` and the flags `WRONG_STATION` and `CLEAR_WRONG` are gone; events saved with them still open.

### Fixed
- After reconnecting right after an ABORT, with the next MATCH already loaded, FieldOps moved on to that next MATCH. Now it goes back to the aborted one.
- When an aborted MATCH starts again, FTC Live goes back to the next MATCH that was already loaded without sending a notice, and FieldOps never showed it. Now it returns with its checklist.
- A mistake in `sources.json` turned every source off without saying why. Now a mistake in one section stops only that source, and its status says what is wrong. If the file is not valid JSON, both stop and say the line. If it is not an object, both say so.
- A score changed after posting is no longer rejected; the MATCH stays posted.
- After losing the connection with FTC Live while a MATCH was in play and the next one was loaded, FieldOps created both MATCHES again: the checklist and the FIELD reset of the next MATCH started over. Now both keep their data, and a MATCH missed while offline is added behind the loaded one.
- A MATCH that FTC Live starts again gets the time of its new START even when its ABORT was lost while offline and the next MATCH is loaded.
- "MATCH finished" on the Head Referee's phone (and the `match_end` action) ends the MATCH in play. With the next MATCH already loaded it left the MATCH in play open until FTC Live posted it.
- A MATCH that was already played said "READY FOR HANDOFF" from the release of the robots until the next one was loaded, which with one FIELD was every time. Now it only says who has the FIELD.
- On phones, the team numbers no longer spill out of the Head Referee's card, and the "On time" label has its margin.

## [0.1.1] - 2026-12-19

### Fixed
- An FTAA created in People & QR had no FIELD: the tablet still showed FIELD 1 and let them check robots, and the handoff failed with "Your role can't do that". Now People & QR assigns FIELDs to an FTAA when creating it and in the people list, the tablet of an FTAA without a FIELD says so, the server answers "You are not assigned to this FIELD", and `event_setup.py` warns about an FTAA without a FIELD. The QR of a new person now opens right after "Create and show QR".
- The FTAA can hand off the new MATCH when the Head Referee kept the FIELD after the previous one ended (no "robots released"). Before, the tablet hid "Handoff to HR" and the server answered 409, so the FTAA had to take the FIELD back first. The handoff is allowed only once the handed-off MATCH is over (ended, posted, committed or aborted in FTC Live, or started longer ago than a MATCH lasts); the timeline records an OVERRIDE note. The view adds `hr_previous_match`.

## [0.1.0] - 2026-12-11

First public release. FTC FieldOps was used at two FIRST Tech Challenge regionals in Mexico before this release.

### Added
- Local-first server (Rust, Axum, SQLite) with the web interface embedded in one binary, for Linux (x86_64, arm64), macOS (arm64) and Windows (x86_64).
- Roles with revocable QR keys: FTA, FTAA, Head Referee, Field Supervisor, CSA and read-only monitors.
- Per-MATCH technical readiness checklist ("Ready Check"), FIELD reset A–E, Ready Handoff and ISSUEs with photos.
- One or more FIELDs; playoff planning from the game manual's tables for one or two FIELDs.
- Optional read-only data from FTC Live (MATCH load and state, Test Matches) and Nexus (queue, inspection, schedule).
- Spanish and English interface, switchable per device.
- Verified SQLite backups every 15 minutes, plus a `fieldops backup` command.
- `tools/event_setup.py` to create the event, FIELDs, profiles and printable QR cards.
- Setup by hand or with a coding agent: the README has a prompt with rules that keep the access keys out of the chat. `fieldops --help` lists the commands.

### Fixed
- A COMMIT or POST from FTC Live that arrives after the next MATCH is loaded now updates the right MATCH; it was dropped before. A replay of the loaded MATCH starts over.

[Unreleased]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/joaquinrog/ftc-fieldops/releases/tag/v0.1.0
