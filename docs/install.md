# Install FTC FieldOps

For a real event. To look around first, run `./fieldops try`: a simulated event, with nothing to set up. [Leer en español](install.es.md).

## Download

Download the package for the laptop that will run the server from the [latest release](https://github.com/joaquinrog/ftc-fieldops/releases/latest): Linux x86_64 or arm64, macOS arm64 (Apple silicon), or Windows x86_64. Packages are named `fieldops-VERSION-TARGET`: `x86_64-unknown-linux-gnu` is Linux x86_64, `aarch64-unknown-linux-gnu` Linux arm64, `aarch64-apple-darwin` macOS and `x86_64-pc-windows-msvc` Windows. Compare its SHA-256 with the one in `SHA256SUMS` from the same release (`sha256sum FILE` on Linux, `shasum -a 256 FILE` on macOS, `Get-FileHash FILE` on Windows) and unpack it. The package holds the `fieldops` binary (the web interface is inside it), `tools/event_setup.py`, `tools/sources.example.json`, the license, and these guides.

The binaries are not signed:
- **macOS:** the first time, run `xattr -d com.apple.quarantine ./fieldops`, or right-click it in Finder and choose Open.
- **Windows:** if SmartScreen stops it, choose "More info" → "Run anyway". Allow the firewall prompt only for private networks.

You also need Python 3.10 or newer for `tools/event_setup.py`. The Linux binaries need glibc 2.34 or newer (Ubuntu 22.04, Debian 12, Fedora 35 or later).

**Build from source** instead: Rust as pinned in `rust-toolchain.toml` and a C compiler (SQLite is built in). From the repository root, run `cargo build --release --locked`; the binary is `target/release/fieldops`.

## Quick start for your event

The commands below run from the unpacked package folder. When you build from source, run them from the repository root and use `target/release/fieldops` instead of `./fieldops`. `./fieldops --help` lists the commands.

Before you start, read [Network and spare laptop](network.md): which laptop to use, whom to ask, and the firewall. To practice with your own event, use `demo` instead of `real` in step 1, add `--mode demo` in step 2, and sign in with `demo.operator-key` in step 3. Demo and real data live in separate files.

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

2. Leave the server running. In another terminal, set `DATA` and `BASE` again as in step 1, and replace the sample name and time zone with your event's values. Use an IANA time zone identifier.

   Linux and macOS:

   ```sh
   python3 tools/event_setup.py --dir "$DATA" --base "$BASE" \
     --event "Example event" --timezone "America/Mexico_City" \
     --default-roles
   ```

   Windows (PowerShell):

   ```powershell
   py -3 tools\event_setup.py --dir $DATA --base $BASE --event "Example event" --timezone "America/Mexico_City" --default-roles
   ```

   `--event` and `--timezone` are required. `--default-roles` creates one profile per role: FTAA (every FIELD), Head Referee, Field Supervisor, CSA and one monitor per FIELD. Names are optional: without one, the profile is named after its role ("Head Referee", "Head Referee 2"…). To add more, use `--person "[Name:]ROLE[:FIELD]"`, for example `--person HR` or `--person "Ana:CSA"`. An `FTAA` profile with `*` instead of a FIELD covers every FIELD. An FTAA without a FIELD cannot hand off: the command warns, and the FTA assigns one in **People & QR** (each FIELD has one FTAA; assigning one replaces the previous). For one FIELD you can leave out `--fields`; for more, pass how many (`--fields 3` creates FIELD 1 to FIELD 3) or their names, comma-separated. Each name must end in its FTC Live FIELD number. The views adapt to however many FIELDs the event has. The playoff plan uses the manual's tables for 4, 6 or 8 ALLIANCES on one or two FIELDs; otherwise it plans nothing and waits for FTC Live to load each MATCH on its FIELD. It also waits for FTC Live for a final played only if required. MATCHES that FTC Live sends with `field 0` (the finals) go to FIELD 1; **Settings → MATCHES without a FIELD** picks another FIELD or "Don't assign". With a single FIELD they go there. Running the command again reuses what already exists.

3. Open the `BASE` address in the laptop's browser and sign in with the key from `real.operator-key`. Open `qr-cards.html` from the private directory and give each card only to its recipient. Both files are private and should have 0600 permissions. If a card is lost, revoke the profile from the FTA view.

Next: [connect FTC Live and Nexus](sources.md), if the event wants to, and know [what to do if something fails](operations.md).

## Roles and screens

| Role | Route | Use |
| --- | --- | --- |
| `FTA` | `/` | Manages events, FIELDs, profiles, and technical operations. |
| `FTAA` | `/t` | Checks the four stations, reports ISSUEs and does the Ready Handoff on their FIELDs. |
| `HR` | `/monitor` | The Head Referee sees when the FIELD is theirs, and marks when teams can collect their robots. |
| `FIELD_SUPERVISOR` | `/fs` | Confirms FIELD reset for each MATCH. |
| `CSA` | `/` | The Control System Advisor adds observations to the ISSUEs. |
| `VIEWER` | `/monitor`, `/monitor/{field}` | Read-only view. Use the second route to select a FIELD by ID. |

Each card has a revocable key for the event, and the key decides what that person can do. The operator key gives FTA access.

Only the FTA is required. If the Head Referee prefers not to use a phone, the handoff works the same and the FTA can tap **Robots released**. Two FTAAs on the same FIELD can use the same card on two phones.

## Language

The interface is in Spanish and English. It starts in the language of the browser. Every screen has an **ES | EN** switch; each device remembers its language and `?lang=en` in the URL forces it. Default checklists and server error messages are translated too. Notes, names and checklists you edit are shown as written.

## Set up with a coding agent

The steps above work by hand. If you use a coding agent that can run commands on this laptop (Claude Code, Codex, Gemini CLI or similar), you can paste this prompt instead. The agent follows this same page; the rules keep the access keys out of the chat, because everything the agent reads goes to its model provider.

```text
Set up FTC FieldOps on this laptop for my event. Follow docs/install.md and
docs/network.md in https://github.com/joaquinrog/ftc-fieldops, using the latest
release.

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
