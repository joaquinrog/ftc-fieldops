# ADR-002 · HTTP on the LAN with one key per QR

Date: November 27, 2026 · Status: accepted (the event's FTA, Ready Check plan)
Replaces: the rule "LAN only behind an HTTPS proxy".

## Context
The FTAAs' tablets and the FIELD monitors have to reach the FTA's laptop on the isolated Wi-Fi of the event. They are a mix of iPhone, iPad and Android. HTTPS would need a CA installed on every device, and there was no time before that first event.

## Decision
- Plain HTTP on the isolated Wi-Fi of the event, listening only on the laptop's LAN address (`fieldops DIR PORT real http://IP:PORT`).
- One key per person, limited to the event and revocable from the FTA's screen. It is handed over as a QR with the address `http://IP:PORT/#k=<key>`. The fragment is never sent to the server and never reaches its logs.
- The Host/Origin check stays.

## Accepted risk
Anyone connected to that Wi-Fi could capture a key. Mitigation: it is a closed network; the data is not sensitive (checklist states, team numbers); no data about minors is stored; a key is revoked at once; the app is auxiliary and controls nothing; the port is opened only on that interface (a firewall change approved by the FTA).

## Consequences
- HTTPS on the LAN is left as an improvement (phase 2).
- If the app fails, the event goes on by voice: the app is not an interlock.
