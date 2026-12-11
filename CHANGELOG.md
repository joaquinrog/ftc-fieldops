# Changelog

All notable changes are listed here. Versions follow [Semantic Versioning](https://semver.org/); while the version is 0.x, the API and data format may still change between minor versions.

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

[0.1.0]: https://github.com/joaquinrog/ftc-fieldops/releases/tag/v0.1.0
