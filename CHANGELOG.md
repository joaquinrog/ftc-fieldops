# Changelog

All notable changes are listed here. Versions follow [Semantic Versioning](https://semver.org/); while the version is 0.x, the API and data format may still change between minor versions.

## [Unreleased]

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

[Unreleased]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/joaquinrog/ftc-fieldops/releases/tag/v0.1.0
