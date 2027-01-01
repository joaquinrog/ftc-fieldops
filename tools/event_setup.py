#!/usr/bin/env python3
"""Prepare the event on a running FTC FieldOps server: event, FIELDs, people with QR cards.

The server must already be running, e.g.:
  target/release/fieldops ~/fieldops-data 8765 real http://192.168.1.50:8765

Then (names are optional; without one, the profile is named after its role):
  python3 tools/event_setup.py --dir ~/fieldops-data --base http://192.168.1.50:8765 \
      --event "Regional Guadalajara" --timezone America/Mexico_City --fields 2 \
      --person "FTAA:*" --person HR --person FIELD_SUPERVISOR --person "Ana:CSA"

  or simply --default-roles: one FTAA for every FIELD, HR, Field Supervisor, CSA and one monitor per FIELD.

Writes <dir>/qr-cards.html (0600): one printable card per person with their QR. The keys never go to stdout.
Re-running is safe: it reuses the event and FIELDs that already exist and only creates missing people.
"""
import argparse
import html
import json
import os
import sys
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

ROLES = {"FTAA", "HR", "VIEWER", "FIELD_SUPERVISOR", "CSA"}
ROLE_LABEL = {"FTAA": "FTAA", "HR": "Head Referee", "VIEWER": "Monitor", "FIELD_SUPERVISOR": "Field Supervisor", "CSA": "CSA"}


def parse_person(spec, used):
    """"[Name:]ROLE[:FIELD]" -> [name, role, field?]; a missing name becomes the role label (+ FIELD)."""
    parts = [x.strip() for x in spec.split(":")]
    if parts and parts[0] in ROLES:
        role = parts[0]
        field = parts[1] if len(parts) > 1 else ""
        base = ROLE_LABEL[role] + (f" {field}" if field and field != "*" else "")
        name, n = base, 2
        while name in used:
            name, n = f"{base} {n}", n + 1
        parts = [name] + parts
    if len(parts) < 2 or parts[1] not in ROLES or not parts[0] or len(parts) > 3:
        return None
    used.add(parts[0])
    return parts


def field_names(spec: str) -> list[str]:
    """ "3" -> FIELD 1..3; otherwise a comma-separated list of names."""
    spec = spec.strip()
    if spec.isdigit():
        return [f"FIELD {n}" for n in range(1, int(spec) + 1)]
    return [f.strip() for f in spec.split(",") if f.strip()]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--dir", required=True, help="server data dir (holds <mode>.operator-key)")
    p.add_argument("--mode", default="real", choices=["real", "demo"])
    p.add_argument("--base", required=True, help="origin the server was started with, e.g. http://192.168.1.50:8765")
    p.add_argument("--event", required=True, help='event name as people know it, e.g. "Regional Guadalajara"')
    p.add_argument("--season", default="2026-2027 BIOBUZZ")
    p.add_argument("--timezone", required=True, help="IANA timezone of the venue, e.g. America/Mexico_City")
    p.add_argument("--fields", default="1",
                   help='how many FIELDs ("3" -> FIELD 1..3) or names, e.g. "FIELD 1,FIELD 2"; names must end in their FTC Live number')
    p.add_argument("--person", action="append", default=[],
                   help='"[Name:]ROLE[:FIELD name|*]"; without Name the profile is named after its role '
                        '(FIELD only for FTAA delegate; * = every FIELD)')
    p.add_argument("--default-roles", action="store_true",
                   help="add FTAA:*, HR, FIELD_SUPERVISOR, CSA and a VIEWER per FIELD")
    a = p.parse_args()

    keyfile = Path(a.dir) / f"{a.mode}.operator-key"
    if os.name == "posix" and keyfile.stat().st_mode & 0o077:
        sys.exit(f"Needs 0600 permissions / Debe tener permisos 0600: {keyfile}")
    op = keyfile.read_text(encoding="ascii").strip()
    base = a.base.rstrip("/")

    def call(route, payload=None, key=op, raw=False):
        headers = {"Origin": base, "Authorization": f"Bearer {key}"}
        data = None
        if payload is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(payload).encode()
        try:
            with urlopen(Request(base + route, data, headers), timeout=5) as r:
                return r.read().decode() if raw else json.load(r)
        except HTTPError as e:
            body = e.read().decode(errors="replace")[:200]
            sys.exit(f"Error {e.code} on / en {route}: {body}")

    events = call("/api/v1/events")["events"]
    event = next((e["id"] for e in events if e["name"] == a.event and not e["archived"]), None)
    rev = [None]

    def act(kind, **data):
        payload = {"kind": kind, "event": event, "revision": rev[0], "request_id": os.urandom(12).hex(), "data": data}
        r = call("/api/v1/action", payload)
        if "revision" in r:
            rev[0] = r["revision"]
        return r

    if not event:
        event = act("create", name=a.event, season=a.season, timezone=a.timezone)["event"]
        print(f"Event created / Evento creado: {a.event}")
    else:
        print(f"Existing event / Evento existente: {a.event}")
    snap = call(f"/api/v1/event/{event}")
    rev[0] = snap["revision"]
    have = {f["name"]: f["id"] for f in snap["fields"]}
    for name in field_names(a.fields):
        if name not in have:
            act("field", name=name)
            print(f"FIELD created / FIELD creado: {name}")
    snap = call(f"/api/v1/event/{event}")
    rev[0] = snap["revision"]
    fields = {f["name"]: f["id"] for f in snap["fields"]}

    existing = {u["name"]: u for u in call("/api/v1/users") if u.get("event") == event}
    specs = list(a.person)
    if a.default_roles:
        specs += ["FTAA:*", "HR", "FIELD_SUPERVISOR", "CSA"] + [f"VIEWER:{f}" for f in fields]
    cards = []
    ftaas = {}
    used = set()
    for spec in specs:
        parts = parse_person(spec, used)
        if not parts:
            sys.exit(f"Invalid / Inválido --person: {spec!r} (roles: {', '.join(sorted(ROLES))})")
        name, role = parts[0], parts[1]
        user = existing.get(name)
        if not user:
            user = act("user", name=name, role=role)["user"]
            print(f"Person created / Persona creada: {name} ({ROLE_LABEL[role]})")
        if role == "FTAA" and len(parts) > 2:
            # "*" = one FTAA profile for every FIELD; the phone picks the FIELD.
            targets = list(fields) if parts[2] == "*" else [parts[2]]
            for target in targets:
                fid = fields.get(target)
                if not fid:
                    sys.exit(f"No such FIELD / No existe el FIELD {target!r}")
                act("delegate", field=fid, actor=user["id"])
                print(f"  {name}: FTAA of / FTAA de {target}")
        if role == "FTAA":
            ftaas[user["id"]] = name
        svg = call(f"/api/v1/qr/{user['id']}", raw=True)
        where = ("all FIELDs / todos los FIELDs" if parts[2] == "*" else parts[2]) if len(parts) > 2 else ""
        cards.append((name, ROLE_LABEL[user["role"]], where, svg))

    # Each FIELD has one FTAA: a later spec (like --default-roles FTAA:*) replaces an earlier one.
    delegates = {(f.get("delegate") or {}).get("id") for f in call(f"/api/v1/event/{event}")["fields"]}
    for uid, name in ftaas.items():
        if uid not in delegates:
            print(f"WARNING: {name} (FTAA) has no FIELD and cannot hand off. Each FIELD has one FTAA. "
                  f"Use --person \"{name}:FTAA:FIELD 1\" or assign one in People & QR.\n"
                  f"  / AVISO: {name} (FTAA) no tiene FIELD y no podrá hacer handoff. Cada FIELD tiene un solo FTAA. "
                  f"Usa --person \"{name}:FTAA:FIELD 1\" o asígnalo en Personas y QR.")

    out = Path(a.dir) / "qr-cards.html"
    fd = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write("<!doctype html><meta charset=utf-8><title>QR FTC FieldOps</title><style>"
                "body{font-family:sans-serif;margin:16px}.c{display:inline-block;width:62mm;border:1px solid #000;"
                "padding:4mm;margin:3mm;text-align:center;page-break-inside:avoid}.c svg{width:50mm;height:50mm}"
                "h2{margin:2mm 0 0;font-size:16pt}p{margin:1mm 0;font-size:11pt}</style>"
                f"<p>{html.escape(a.event)} · {html.escape(base)} · Confidential: each QR is one person's key. If a card is lost, revoke it from the FTA view. / Confidencial: cada QR es la llave de una persona. Revocar desde la vista FTA si se pierde.</p>")
        for name, role, field, svg in cards:
            f.write(f"<div class=c>{svg}<h2>{html.escape(name)}</h2><p>{html.escape(role)} {html.escape(field)}</p></div>")
    print(f"QR cards / Tarjetas QR: {out} (0600)\nOpen it in a browser and print it. / Ábrelo en el navegador e imprime.")


if __name__ == "__main__":
    main()
