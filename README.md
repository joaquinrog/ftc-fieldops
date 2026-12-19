# FTC FieldOps

FTC FieldOps is a local-first web app for FIRST Technical Advisors at FIRST Tech Challenge events. It tracks technical readiness, FIELD reset, and ISSUEs on the event LAN, with optional read-only data from FTC Live and Nexus. [Leer la guía completa en español](README.es.md).

| FTA view | FTAA phone | FIELD monitor |
| --- | --- | --- |
| ![FTA view](docs/img/fta.png) | ![FTAA phone](docs/img/ftaa.png) | ![FIELD monitor](docs/img/monitor.png) |

<sub>Screenshots with fictional teams.</sub>

## What it is and what it is not

FieldOps keeps a local record of checklists, per-MATCH FIELD reset, Ready Handoff, and ISSUEs. The server uses Rust, Axum, and SQLite. The binary includes the web interface.

Technical readiness recorded here does not confer official READY status. FieldOps never replaces FTC Live, Nexus, or official inspection. It never starts or stops official MATCHES. Integrations are read-only, and the app never acts as an interlock. If it fails, the event continues with official systems.

Unconfirmed external data is treated as `UNKNOWN`, and expired source health is shown as `STALE`, without a green indicator. A disabled source appears as `OFF`, and a failure may appear as `ERROR`.

## Roles and routes

| Role | Route | Use |
| --- | --- | --- |
| `FTA` | `/` | Manages events, FIELDs, profiles, and technical operations. |
| `FTAA` | `/t` | Runs checklists and logs ISSUEs on assigned FIELDs. |
| `HR` | `/monitor` | The Head Referee records local MATCH signals and permission to collect robots. |
| `FIELD_SUPERVISOR` | `/fs` | Confirms FIELD reset for each MATCH. |
| `CSA` | `/` | The Control System Advisor has permission to record observations. |
| `VIEWER` | `/monitor`, `/monitor/{field}` | Read-only view. Use the second route to select a FIELD by ID. |

Each profile QR contains a revocable key scoped to the event. The operator key gives FTA access.

## Install

Download the package for the laptop that will run the server from the [latest release](https://github.com/joaquinrog/ftc-fieldops/releases/latest): Linux x86_64 or arm64, macOS arm64 (Apple silicon), or Windows x86_64. Packages are named `fieldops-VERSION-TARGET`: `x86_64-unknown-linux-gnu` is Linux x86_64, `aarch64-unknown-linux-gnu` Linux arm64, `aarch64-apple-darwin` macOS and `x86_64-pc-windows-msvc` Windows. Check it against `SHA256SUMS` from the same release (`sha256sum -c SHA256SUMS --ignore-missing`, or `Get-FileHash` on Windows) and unpack it. The package holds the `fieldops` binary (the web interface is inside it), `tools/event_setup.py`, `tools/sources.example.json`, the license, and this guide.

The binaries are not signed:
- **macOS:** the first time, run `xattr -d com.apple.quarantine ./fieldops`, or right-click it in Finder and choose Open.
- **Windows:** if SmartScreen stops it, choose "More info" → "Run anyway". Allow the firewall prompt only for private networks.

You also need Python 3.10 or newer for `tools/event_setup.py`. The Linux binaries need glibc 2.34 or newer (Ubuntu 22.04, Debian 12, Fedora 35 or later).

**Build from source** instead: Rust as pinned in `rust-toolchain.toml` and a C compiler (SQLite is built in). From the repository root, run `cargo build --release --locked`; the binary is `target/release/fieldops`.

## Set up with a coding agent

The steps above and the quick start below work by hand. If you use a coding agent that can run commands on this laptop (Claude Code, Codex, Gemini CLI or similar), you can paste this prompt instead. The agent follows this same guide; the rules keep the access keys out of the chat, because everything the agent reads goes to its model provider.

```text
Set up FTC FieldOps on this laptop for my event. Follow the "Install" and
"Quick start for your event" sections of the README in
https://github.com/joaquinrog/ftc-fieldops, using the latest release.

First ask me: the event name, its IANA time zone (e.g. America/Mexico_City),
how many FIELDs, and whether this is a real event or a demo.

Rules:
- Download only from that repository's Releases page and check the package
  against SHA256SUMS. If it does not match, stop and tell me.
- Keep the data in "fieldops-data" in my home folder. If it already exists,
  ask me before using it; never delete or overwrite it.
- Never open, print, copy or summarize *.operator-key or qr-cards.html: they
  hold the access keys. Give me their paths only.
- Ask me before using sudo, changing the firewall or installing anything.
- Find this laptop's IP address on the event network, show it to me and wait
  for my OK before you start the server.
- Start the server so it keeps running after you finish, and leave it running.
- At the end tell me the URL to open, the path of qr-cards.html, and how to
  stop the server.
```

Then do step 3 of the quick start yourself: sign in with the operator key and hand out the cards.

## Quick start for your event

The commands below run from the unpacked package folder. When you build from source, run them from the repository root and use `target/release/fieldops` instead of `./fieldops`. `./fieldops --help` lists the commands.

To try it first, use `demo` instead of `real` in step 1, add `--mode demo` in step 2, and sign in with `demo.operator-key` in step 3. Demo and real data live in separate files.

1. Choose a new private data directory and start the server. Replace `LAPTOP_IP` with the IP address of the event LAN interface: the Wi-Fi or Ethernet connected to the event network, not Docker or VPN interfaces (`ip -4 addr` on Linux, `ipconfig getifaddr en0` on macOS, `ipconfig` on Windows). The server runs in the foreground; Ctrl+C stops it cleanly.

   Linux and macOS:

   ```sh
   DATA="$HOME/fieldops-data"
   BASE="http://LAPTOP_IP:8765"
   install -d -m 0700 "$DATA"
   ./fieldops "$DATA" 8765 real "$BASE"
   ```

   Windows (PowerShell). Keep the data under your user folder (`%USERPROFILE%`): Windows does not use the 0600/0700 permissions that Linux and macOS get, so the folder's own access rules protect the keys. Time zones come from the ICU data built into Windows 10 version 1903 or later.

   ```powershell
   $DATA = "$env:USERPROFILE\fieldops-data"
   $BASE = "http://LAPTOP_IP:8765"
   .\fieldops.exe $DATA 8765 real $BASE
   ```

2. Leave the server running. In another terminal, use the same directory and origin, and replace the sample name and time zone with your event's values. Use an IANA time zone identifier.

   ```sh
   python3 tools/event_setup.py --dir "$DATA" --base "$BASE" \
     --event "Example event" --timezone "America/Mexico_City" \
     --default-roles
   ```

   `--event` and `--timezone` are required. `--default-roles` creates one profile per role: FTAA (every FIELD), Head Referee, Field Supervisor, CSA and one monitor per FIELD. Names are optional: without one, the profile is named after its role ("Head Referee", "Head Referee 2"…). To add more, use `--person "[Name:]ROLE[:FIELD]"`, for example `--person HR` or `--person "Ana:CSA"`. An `FTAA` profile with `*` instead of a FIELD covers every FIELD. An FTAA without a FIELD cannot hand off: the command warns, and the FTA assigns one in **People & QR** (each FIELD has one FTAA; assigning one replaces the previous). For one FIELD you can leave out `--fields`; for more, pass how many (`--fields 3` creates FIELD 1 to FIELD 3) or their names, comma-separated. Each name must end in its FTC Live FIELD number. The views adapt to however many FIELDs the event has. The playoff plan uses the manual's tables for one or two FIELDs; with three or more it plans nothing and waits for FTC Live to load each MATCH on its FIELD. MATCHES that FTC Live sends with `field 0` (the finals) go to FIELD 1; **Settings → MATCHES without a FIELD** picks another FIELD or "Don't assign". With a single FIELD they always go there. Running the command again reuses what already exists.

3. Open the origin on the laptop and sign in with the key from `real.operator-key`. Open `qr-cards.html` from the private directory and give each card only to its recipient. Both files are private and should have 0600 permissions. If a card is lost, revoke the profile from the FTA view.

## Language

The interface is in Spanish and English. Every screen has an **ES | EN** switch; each device remembers its language and `?lang=en` in the URL forces it. Default checklists and server error messages are translated too. Notes, names and checklists you edit are shown as written.

## Configure Nexus and FTC Live

Copy `tools/sources.example.json` to `$DATA/sources.json` and set its permissions to 0600. Edit the file and set `enabled` to `true` for each source you plan to use. The server reads the file at startup. Restart between MATCHES to apply changes.

- **Nexus.** Set `event_key` and set `key_file` to the absolute path of a file dedicated to the API key, with 0600 permissions. Use a local editor to save it. Never paste the key into chats, logs, or commands. The minimum `poll_seconds` interval is 30 seconds.
- **FTC Live.** Set `base_url` to the scoring server's origin without a trailing slash and `event_code` to the event code. `schedule` enables the optional schedule read. Use FIELD names ending in the number FTC Live sends, such as `FIELD 1`, and avoid using the same number across open events.

You can operate manually with the sources disabled or the file absent.

## Event network

We recommend a fixed IP outside the DHCP range, arranged with the LAN administrator. Connect the laptop by Ethernet when possible. If the origin changes, regenerate the cards. Restrict the firewall rule for port 8765 to the event LAN interface.

An HTTP origin with an explicit IP makes the server listen only on that IP. [ADR-002](docs/adr/ADR-002-lan-http-qr.md) accepts HTTP on an isolated LAN so devices can connect without installing a CA on each one. HTTP is unencrypted. Keys are revocable, and the app validates Host and Origin. Keep the app off public networks and the Internet.

## Backup and restore

The server attempts to create a verified SQLite backup in `$DATA/backups/` every 15 minutes. To create a copy on demand at a new private destination, run this command.

```sh
./fieldops backup "$DATA" real "$DATA/backup.sqlite3"
```

Keep `real.operator-key` with 0600 permissions. Photos are outside the SQLite database, but every backup in `$DATA/backups/` also keeps a copy in `$DATA/backups/photos/`: copying the whole `backups/` folder to a USB drive takes everything. The `fieldops backup` command copies only the database; in that case copy `photos/` separately.

To restore, create another 0700 directory. Copy the backup as `real.sqlite3`, the matching key as `real.operator-key`, and the photos into `photos/`. Start in `real` mode using the restored directory. Before switching operations, verify that you can sign in and that the expected event, revision, and photos are present. Keep the original directory. To roll back to an earlier version, use the pre-upgrade backup and its matching binary.

## Manual operation

If a source fails, the FTA or assigned FTAA can enter the MATCH manually in FieldOps. Confirm the schedule and official status in FTC Live and the queue in Nexus. If FieldOps stops responding, coordinate FIELD reset, technical readiness, and handoff verbally. The event continues with official systems.

## Field lessons

- **ALLIANCES in FTC Live.** Qualification used `team1/team2`, while playoffs used `seed/captain/pick1/pick2`. Two-team ALLIANCES were observed with `pick2 = -1`. Test a playoff payload before the event.
- **FIELD and stations.** FTC Live sent `field: 0` in a final. That value does not identify an actual FIELD. An empty station was also observed as `0`. Exclude it from the team list.
- **Active MATCH.** In the field trial, `/matches/` returned Qualification. `/matches/active/` restored loaded MATCHES, including playoffs, after a restart.
- **Late scoring.** Scorekeepers often commit or post a MATCH after loading the next one. FieldOps applies those late states to the right MATCH, and a replay of the loaded MATCH starts over.
- **Queue in Nexus.** Advance from Q1 with the queuing button, without skipping. Changing the status of a later MATCH leaves earlier MATCHES open. The backlog skewed the estimates.

## Tests

From the repository root. CI runs everything except the browser tests on Linux (x86_64 and arm64), macOS and Windows; the browser tests need Playwright for Python and its Chromium.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
python3 tests/smoke_binary.py target/release/fieldops   # any OS
python3 tests/smoke.py                                   # Linux and macOS
python3 tests/test_i18n.py
python3 -m tests.test_ftcevents
python3 tests/ui.py          # browser, mock server
python3 tests/e2e_real.py    # browser, real binary in demo mode
python3 tests/swipe.py       # browser
```

## Contributing and license

Contributions are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems privately as described in [SECURITY.md](SECURITY.md).

MIT. Third-party licenses are listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

FTC FieldOps is a community project, not affiliated with or endorsed by FIRST. FIRST®, FIRST Tech Challenge®, and FTC® are trademarks of FIRST.
