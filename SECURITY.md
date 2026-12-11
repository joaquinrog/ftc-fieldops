# Security policy

FTC FieldOps runs on an event LAN and hands out revocable keys by QR. If you find a way to read or change event data without the right key, to get the operator key, or to reach the server from outside the LAN it is bound to, please report it privately.

## Report a vulnerability

Use **Security → Report a vulnerability** on this repository (GitHub private vulnerability reporting). Do not open a public issue, and do not include real event data or keys in the report.

You should get an answer within 7 days. Fixes ship as a new release, and the advisory is published after the release.

## Supported versions

Only the latest release gets security fixes.

## Scope notes

- HTTP on an isolated event LAN is a documented decision ([ADR-002](docs/adr/ADR-002-lan-http-qr.md)): traffic is not encrypted. Reports that only say "it uses HTTP" are out of scope; ways around the Host/Origin checks or key handling are in scope.
- On Windows the data files rely on the permissions of the user's folder, not on 0600/0700 modes (see the README).

---

**Español:** reporta vulnerabilidades en privado desde **Security → Report a vulnerability**, no en un issue público, y sin datos reales ni llaves. Respondemos en 7 días como máximo.
