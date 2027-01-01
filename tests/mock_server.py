#!/usr/bin/env python3
"""Stdlib mock server for FTC FieldOps (API v2.2) UI development, Playwright tests, and screenshots."""

import argparse
import copy
import datetime as dt
import hashlib
import json
import mimetypes
import os
import sys
import threading
import urllib.parse
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEB_DIR = ROOT / "web"
FIXTURE_PATH = ROOT / "tests" / "fixtures" / "ui-mock.json"

CSP_HEADER = "default-src 'self'; img-src 'self' blob:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'"

STATION_NAMES = ["RED 1", "RED 2", "BLUE 1", "BLUE 2"]

# Deterministic 64-char keys per role prefix
ROLE_KEYS = {
    "fta": "fta" + "0" * 61,
    "ftaa": "ftaa" + "1" * 60,
    "fs": "fs" + "2" * 62,
    "hr": "hr" + "3" * 62,
    "viewer": "viewer" + "4" * 58,
    "csa": "csa" + "5" * 61,
}

DEFAULT_USERS = [
    {"id": "u_ana", "name": "Ana", "role": "FTAA", "event": "evt_demo", "field": "f1"},
    {"id": "u_luis", "name": "Luis", "role": "FTAA", "event": "evt_demo", "field": "f2"},
    {"id": "u_marco", "name": "Marco", "role": "FIELD_SUPERVISOR", "event": "evt_demo", "field": None},
    {"id": "u_carlos", "name": "Carlos", "role": "HR", "event": "evt_demo", "field": None},
    {"id": "u_tv1", "name": "TV FIELD 1", "role": "VIEWER", "event": "evt_demo", "field": "f1"},
    {"id": "u_tv2", "name": "TV FIELD 2", "role": "VIEWER", "event": "evt_demo", "field": "f2"},
]


def parse_iso(ts: str) -> dt.datetime:
    return dt.datetime.fromisoformat(ts.replace("Z", "+00:00"))


def fmt_iso(d: dt.datetime) -> str:
    return d.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


def make_svg_qr(url: str) -> str:
    """Generate a deterministic, crisp 25x25 SVG QR-like matrix for testing/mocking."""
    seed = int(hashlib.sha256(url.encode("utf-8")).hexdigest()[:8], 16)
    cells = []
    size = 25
    for r in range(size):
        for c in range(size):
            finder = (r < 7 and c < 7) or (r < 7 and c > 17) or (r > 17 and c < 7)
            if finder:
                rr = r % 18
                cc = c % 18
                dark = (rr in (0, 6) or cc in (0, 6)) or (2 <= rr <= 4 and 2 <= cc <= 4)
            else:
                seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF
                dark = (seed % 3 == 0)
            if dark:
                cells.append(f'<rect x="{c + 2}" y="{r + 2}" width="1" height="1" fill="#000"/>')
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size + 4} {size + 4}" '
        f'width="220" height="220" shape-rendering="crispEdges">'
        f'<rect width="{size + 4}" height="{size + 4}" fill="#fff"/>'
        + "".join(cells)
        + "</svg>"
    )


class MockState:
    def __init__(self, initial_scenario: str = "pending", freeze_time: bool = False):
        self.lock = threading.Lock()
        self.cycle = {"now": 0, "fields": [], "rows": [], "usual_ms": None, "summary": None}
        self.actions = []
        self.cycle_requests = []
        self.base_fixture = json.loads(FIXTURE_PATH.read_text(encoding="utf-8"))
        self.freeze_time = freeze_time
        self.base_wall = dt.datetime.now(dt.timezone.utc)
        self.base_sim = parse_iso(self.base_fixture["server_time"])
        self.scenario = initial_scenario
        self.build = "mock-1"  # x-ready-check-build; tests change it to simulate a server update
        self.data = {}
        self.users = []
        self.seen_requests = {}
        self.fail_polls = False
        self.load_scenario(initial_scenario)

    def now(self) -> dt.datetime:
        if self.freeze_time:
            return self.base_sim
        delta = dt.datetime.now(dt.timezone.utc) - self.base_wall
        return self.base_sim + delta

    def now_iso(self) -> str:
        return fmt_iso(self.now())

    def load_scenario(self, name: str):
        self.scenario = name
        self.data = copy.deepcopy(self.base_fixture)
        self.users = copy.deepcopy(DEFAULT_USERS)
        self.seen_requests = {}
        self.fail_polls = (name == "stale")
        self.base_wall = dt.datetime.now(dt.timezone.utc)
        self.base_sim = parse_iso(self.base_fixture["server_time"])

        f1 = self.data["fields"][0]
        if name == "ready":
            # Mockup 3: All 4 stations READY, field reset complete, schedule ON_TIME
            f1["current"]["created_at"] = "2026-11-28T22:57:09.000Z"  # 05:02
            f1["schedule"] = {"state": "ON_TIME", "delta_min": 0, "scheduled_at": "2026-11-28T23:02:00.000Z", "source": "NEXUS"}
            f1["issues"] = []
            for st in f1["current"]["stations"]:
                st["not_arrived"] = False
                st["not_arrived_since"] = None
                st["alerts"] = []
                for it in st["items"]:
                    it["state"] = "OK"
            for it in f1["current"]["field_reset"]["items"]:
                it["state"] = "OK"
            f1["current"]["field_reset"]["done_by"] = "Field Supervisor"
            f1["current"]["field_reset"]["at"] = "2026-11-28T23:02:00.000Z"

        elif name == "fs_home":
            # Mockup 10: FIELD 2 shows Q13 with 5/5 reset
            f2 = self.data["fields"][1]
            f2["current"]["label"] = "Q13"
            f2["current"]["match_state"] = None
            f2["current"]["match_started_at"] = None

        elif name == "session_open":
            # Session start: long checklist 3/6 incomplete (for mockup 11 + FTAA auto-open test)
            sc = f1["session_check"]
            sc["items"][1]["state"] = "PENDING"
            sc["items"][1]["children"][1]["state"] = "PENDING"
            sc["items"][1]["children"][2]["state"] = "PENDING"
            sc["items"][2]["state"] = "PENDING"
            sc["items"][2]["children"][0]["state"] = "PENDING"
            sc["items"][2]["children"][1]["state"] = "PENDING"
            sc["items"][5]["state"] = "PENDING"
            sc["done_by"] = None
            sc["at"] = None

        self.recompute()

    def recompute(self):
        now_dt = self.now()
        self.data["server_time"] = fmt_iso(now_dt)
        fields = self.data["fields"]

        # Check which fields are currently in match
        in_match_ids = {
            f["id"]
            for f in fields
            if f.get("current")
            and f["current"].get("match_started_at")
            and not f["current"].get("match_ended_at")
        }

        for f in fields:
            # Session check derivation
            sc = f.get("session_check")
            if sc:
                for item in sc["items"]:
                    children = item.get("children") or []
                    if children:
                        states = [c["state"] for c in children]
                        if all(s == "NA" for s in states):
                            item["state"] = "NA"
                        elif all(s in ("OK", "NA") for s in states):
                            item["state"] = "OK"
                        else:
                            item["state"] = "PENDING"
                sc["complete"] = all(i["state"] in ("OK", "NA") for i in sc["items"])

            cur = f.get("current")
            open_issues = [iss for iss in f.get("issues", []) if not iss.get("closed")]
            if cur:
                fr = cur.get("field_reset")
                if fr:
                    fr["complete"] = all(i["state"] in ("OK", "NA") for i in fr["items"])
                for idx, st in enumerate(cur["stations"]):
                    st["station"] = STATION_NAMES[idx]
                    # Find open issue on this attempt + station
                    st_issue = next(
                        (
                            iss
                            for iss in open_issues
                            if iss.get("attempt") == cur["id"] and iss.get("station") == idx
                        ),
                        None,
                    )
                    if st_issue:
                        first_obs = (st_issue.get("observations") or [{}])[0]
                        st["issue"] = {
                            "category": st_issue.get("category", "OTHER"),
                            "text": first_obs.get("text", ""),
                        }
                        st["issue_since"] = first_obs.get("at")
                    else:
                        st["issue"] = None
                        st["issue_since"] = None

                    # Status order (§9.4): NO_PARTICIPA > NOT_ARRIVED > ISSUE > READY > PENDING
                    if st.get("bypass") or not st.get("team"):
                        st["status"] = "NO_PARTICIPA"
                    elif st.get("not_arrived"):
                        st["status"] = "NOT_ARRIVED"
                    elif st["issue"] is not None:
                        st["status"] = "ISSUE"
                    elif all(it["state"] in ("OK", "NA") for it in st["items"]):
                        st["status"] = "READY"
                    else:
                        st["status"] = "PENDING"

                    fp = next((it["label"] for it in st["items"] if it["state"] == "PENDING"), None)
                    st["first_pending"] = fp if st["status"] != "NO_PARTICIPA" else None

                    # Recompute dynamic alerts while preserving FIRST_TIME / UNINSPECTED
                    alerts = [a for a in st.get("alerts", []) if a in ("FIRST_TIME", "UNINSPECTED")]
                    if st.get("notes"):
                        alerts.append("NOTE")
                    if st["issue_since"]:
                        if (now_dt - parse_iso(st["issue_since"])).total_seconds() > 120:
                            alerts.append("TRIAGE_LONG")
                    if st.get("not_arrived") and st.get("not_arrived_since"):
                        if (now_dt - parse_iso(st["not_arrived_since"])).total_seconds() > 120:
                            alerts.append("NOT_ARRIVED_LONG")
                    st["alerts"] = alerts

                red_ready = all(cur["stations"][i]["status"] in ("READY", "NO_PARTICIPA") for i in (0, 1))
                blue_ready = all(cur["stations"][i]["status"] in ("READY", "NO_PARTICIPA") for i in (2, 3))
                f["alliances"] = {
                    "red": "READY" if red_ready else "PENDING",
                    "blue": "READY" if blue_ready else "PENDING",
                }
            else:
                f["alliances"] = {"red": "PENDING", "blue": "PENDING"}

            # Banner (§4.1 + §9.3)
            reset_ok = bool(cur and cur.get("field_reset", {}).get("complete"))
            if f["owner"] == "HEAD_REFEREE":
                f["banner"] = "RETURN_REQ" if f.get("return_requested") else "HR_OWNS"
            elif f["owner"] == "FTA":
                if cur and f["alliances"]["red"] == "READY" and f["alliances"]["blue"] == "READY" and reset_ok:
                    f["banner"] = "LISTO_PARA_HANDOFF"
                else:
                    f["banner"] = "FTA_OWNS"
            else:
                f["banner"] = "UNKNOWN"

            # Field-level alerts (§9.6)
            f_alerts = []
            if any(oid != f["id"] for oid in in_match_ids):
                f_alerts.append("OTHER_FIELD_IN_MATCH")
            f["alerts"] = f_alerts

    def auth(self, header: str):
        if not header or not header.startswith("Bearer "):
            return None
        key = header[7:].strip()
        if len(key) < 16:
            return None
        if key.startswith("fta") and not key.startswith("ftaa"):
            return {"actor": "operator", "name": "FTA", "role": "FTA", "mode": self.data["mode"]}
        if key.startswith("ftaa"):
            return {"actor": "u_ana", "name": "Ana", "role": "FTAA", "mode": self.data["mode"]}
        if key.startswith("fs"):
            return {"actor": "u_marco", "name": "Marco", "role": "FIELD_SUPERVISOR", "mode": self.data["mode"]}
        if key.startswith("hr"):
            return {"actor": "u_carlos", "name": "Carlos", "role": "HR", "mode": self.data["mode"]}
        if key.startswith("viewer"):
            return {"actor": "u_tv1", "name": "TV FIELD 1", "role": "VIEWER", "mode": self.data["mode"]}
        if key.startswith("csa"):
            return {"actor": "u_csa", "name": "CSA", "role": "CSA", "mode": self.data["mode"]}
        return None

    def view_for_role(self, role: str) -> dict:
        self.recompute()
        snap = copy.deepcopy(self.data)
        if role != "FTA":
            snap.pop("scratch", None)
        if role in ("VIEWER", "HR", "FIELD_SUPERVISOR"):
            for f in snap["fields"]:
                if f.get("current"):
                    for st in f["current"]["stations"]:
                        st.pop("notes", None)
                if role in ("VIEWER", "HR"):
                    for iss in f.get("issues", []):
                        iss.pop("observations", None)
                        iss.pop("nexus_ref", None)
        return snap

    def apply_action(self, actor: dict, body: dict):
        kind = body.get("kind")
        req_id = body.get("request_id")
        rev = body.get("revision")
        data = body.get("data") or {}

        if req_id and req_id in self.seen_requests:
            return 200, self.seen_requests[req_id]

        # Revision check for event-scoped actions
        if body.get("event") and rev is not None and rev != self.data["revision"]:
            return 409, {"error": "El estado cambió en otro dispositivo. Se recargó la vista."}

        role = actor["role"]
        fields_by_id = {f["id"]: f for f in self.data["fields"]}
        f = fields_by_id.get(data.get("field")) if data.get("field") else None
        now_s = self.now_iso()

        def bump(result=None):
            self.data["revision"] += 1
            self.recompute()
            res = result if result is not None else {"ok": True, "revision": self.data["revision"]}
            if req_id:
                self.seen_requests[req_id] = res
            return 200, res

        self.actions.append({"kind": kind, "role": role, "data": data})

        if kind == "teams_in":
            if role not in ("FTA", "FTAA"):
                return 403, {"error": "Acción fuera de tu rol"}
            f["current"]["teams_in_at"] = now_s if data["on"] else None
            return bump()

        if kind == "delay_reason":
            if role != "FTA":
                return 403, {"error": "Acción fuera de tu rol"}
            for entry in self.cycle["fields"]:
                for part in (entry["cycle"] or {"parts": []})["parts"]:
                    if part["part"] == data["part"] and part["attempt"] == data["attempt"]:
                        part["reason"] = data["reason"]
            return bump()

        if kind == "check_item":
            if role not in ("FTA", "FTAA"):
                return 403, {"error": "Sin permiso para marcar ítems."}
            cur = f["current"]
            if cur["id"] != data.get("attempt"):
                return 409, {"error": "El MATCH cambió. Recarga la vista."}
            st = cur["stations"][int(data["station"])]
            for it in st["items"]:
                if it["id"] == data["item"]:
                    it["state"] = data["state"]
                    it["by"] = actor["name"]
                    it["at"] = now_s
            return bump()

        if kind == "station_flag":
            if role not in ("FTA", "FTAA"):
                return 403, {"error": "Sin permiso para marcar estación."}
            st = f["current"]["stations"][int(data["station"])]
            flag = data.get("flag")
            if flag == "NOT_ARRIVED":
                st["not_arrived"] = True
                st["not_arrived_since"] = now_s
            elif flag == "ARRIVED":
                st["not_arrived"] = False
                st["not_arrived_since"] = None
            return bump()

        if kind == "station_bypass":
            if role != "FTA":
                return 403, {"error": "Solo el FTA puede marcar No participa."}
            st = f["current"]["stations"][int(data["station"])]
            st["bypass"] = bool(data.get("on"))
            return bump()

        if kind == "station_issue":
            if role not in ("FTA", "FTAA", "FIELD_SUPERVISOR"):
                return 403, {"error": "Sin permiso para reportar issues."}
            cat = data.get("category", "OTHER")
            st_idx = data.get("station")
            if role == "FIELD_SUPERVISOR" and (cat != "FIELD_DAMAGE" or st_idx is not None):
                return 403, {"error": "Field Supervisor solo reporta cancha dañada."}
            cur = f["current"]
            team = cur["stations"][int(st_idx)]["team"] if st_idx is not None and cur else None
            iss_id = f"iss_{len(f['issues']) + 1}_{self.data['revision']}"
            f["issues"].append(
                {
                    "id": iss_id,
                    "attempt": cur["id"] if cur else None,
                    "station": int(st_idx) if st_idx is not None else None,
                    "team": team,
                    "category": cat,
                    "nexus_ref": None,
                    "closed": False,
                    "assignee": None,
                    "observations": [
                        {
                            "actor": {"id": actor["actor"], "name": actor["name"], "role": role, "event": "evt_demo"},
                            "at": now_s,
                            "source": "MANUAL",
                            "text": data.get("text", ""),
                        }
                    ],
                }
            )
            f.setdefault("timeline", []).append(
                {"at": now_s, "actor": {"id": actor["actor"], "name": actor["name"], "role": role}, "text": f"ISSUE {cat} · {actor['name']}"}
            )
            return bump({"ok": True, "issue": iss_id, "revision": self.data["revision"] + 1})

        if kind == "observe":
            for iss in f.get("issues", []):
                if iss["id"] == data.get("issue"):
                    iss.setdefault("observations", []).append(
                        {
                            "actor": {"id": actor["actor"], "name": actor["name"], "role": role},
                            "at": now_s,
                            "source": "MANUAL",
                            "text": data.get("text", ""),
                        }
                    )
                    if data.get("claim"):
                        iss["assignee"] = {"id": actor["actor"], "name": data.get("assignee_name") or actor["name"], "role": role}
            return bump()

        if kind == "resolve":
            for iss in f.get("issues", []):
                if iss["id"] == data.get("issue"):
                    iss["closed"] = True
            return bump()

        if kind == "field_reset":
            if role not in ("FTA", "FIELD_SUPERVISOR", "FTAA"):
                return 403, {"error": "Sin permiso para reset del FIELD."}
            fr = f["current"]["field_reset"]
            item_id = data.get("item")
            state = data.get("state", "OK")
            for it in fr["items"]:
                if item_id is None or it["id"] == item_id:
                    it["state"] = state
            fr["complete"] = all(i["state"] in ("OK", "NA") for i in fr["items"])
            if fr["complete"]:
                fr["done_by"] = actor["name"]
                fr["at"] = now_s
            else:
                fr["done_by"] = None
                fr["at"] = None
            return bump()

        if kind == "session_check":
            if role not in ("FTA", "FIELD_SUPERVISOR", "FTAA"):
                return 403, {"error": "Sin permiso para checklist largo."}
            sc = f["session_check"]
            item_id = data.get("item")
            child_id = data.get("child")
            state = data.get("state", "OK")
            for it in sc["items"]:
                if it["id"] == item_id:
                    if child_id:
                        for ch in it.get("children") or []:
                            if ch["id"] == child_id:
                                ch["state"] = state
                    else:
                        it["state"] = state
                        for ch in it.get("children") or []:
                            ch["state"] = state
            sc["done_by"] = actor["name"]
            sc["at"] = now_s
            return bump()

        if kind == "session_reset":
            if role not in ("FTA", "FIELD_SUPERVISOR", "FTAA"):
                return 403, {"error": "Sin permiso."}
            sc = f["session_check"]
            for it in sc["items"]:
                it["state"] = "PENDING"
                for ch in it.get("children") or []:
                    ch["state"] = "PENDING"
            sc["done_by"] = None
            sc["at"] = None
            return bump()

        if kind == "ownership":
            act = data.get("action")
            if act == "HANDOFF":
                if role not in ("FTA", "FTAA"):
                    return 403, {"error": "Sin permiso para handoff."}
                if "OTHER_FIELD_IN_MATCH" in f.get("alerts", []) and not data.get("confirm"):
                    other = next((x for x in self.data["fields"] if x["id"] != f["id"] and x.get("current", {}).get("match_started_at") and not x.get("current", {}).get("match_ended_at")), None)
                    other_name = other["name"] if other else "El otro FIELD"
                    other_label = other["current"]["label"] if other and other.get("current") else "un MATCH"
                    return 409, {
                        "error": f"{other_name} sigue en MATCH ({other_label}). ¿Registrar handoff de todos modos?",
                        "confirm": "OTHER_FIELD_IN_MATCH",
                    }
                f["owner"] = "HEAD_REFEREE"
                f["return_requested"] = False
                if f.get("current"):
                    f["current"]["handoff_at"] = now_s
            elif act == "CONFIRM_FTA":
                f["owner"] = "FTA"
                f["return_requested"] = False
            elif act == "REQUEST_RETURN":
                f["return_requested"] = True
            elif act == "RETURN_ACCEPTED":
                f["owner"] = "FTA"
                f["return_requested"] = False
            elif act == "RETURN_DECLINED":
                f["return_requested"] = False
            elif act == "ROBOTS_RELEASED":
                f["owner"] = "FTA"
                f["return_requested"] = False
                if f.get("current"):
                    f["current"]["match_ended_at"] = now_s
                    f["current"]["match_state"] = "POSTED"
            f.setdefault("timeline", []).append(
                {"at": now_s, "actor": {"id": actor["actor"], "name": actor["name"], "role": role}, "text": f"{act} · {actor['name']}"}
            )
            return bump()

        if kind == "match_start":
            if role not in ("FTA", "HR"):
                return 403, {"error": "Solo FTA o Head Referee."}
            f["current"]["match_started_at"] = now_s
            f["current"]["match_ended_at"] = None
            f["current"]["match_state"] = "STARTED"
            return bump()

        if kind == "match_end":
            if role not in ("FTA", "HR"):
                return 403, {"error": "Solo FTA o Head Referee."}
            f["current"]["match_ended_at"] = now_s
            f["current"]["match_state"] = "POSTED"
            return bump()

        if kind == "attempt_edit":
            if role != "FTA":
                return 403, {"error": "Solo FTA puede corregir MATCH."}
            cur = f["current"]
            if data.get("label"):
                cur["label"] = data["label"]
            if isinstance(data.get("teams"), list) and len(data["teams"]) == 4:
                for i, t in enumerate(data["teams"]):
                    cur["stations"][i]["team"] = t or None
            return bump()

        if kind == "attempt":
            if role not in ("FTA", "FTAA"):
                return 403, {"error": "Sin permiso."}
            teams = data.get("teams") or [None, None, None, None]
            short = self.data["checklists"]["short"]
            reset_t = self.data["checklists"]["reset"]
            f["current"] = {
                "id": f"att_{self.data['revision'] + 1}",
                "label": data.get("label", "Q13"),
                "source": "MANUAL",
                "created_at": now_s,
                "match_state": None,
                "match_started_at": None,
                "match_ended_at": None,
                "field_reset": {
                    "items": [{"id": r["id"], "label": r["label"], "state": "PENDING"} for r in reset_t],
                    "complete": False,
                    "done_by": None,
                    "at": None,
                },
                "stations": [
                    {
                        "station": STATION_NAMES[i],
                        "team": teams[i] or None,
                        "items": [{"id": s["id"], "label": s["label"], "state": "PENDING"} for s in short],
                        "status": "PENDING" if teams[i] else "NO_PARTICIPA",
                        "first_pending": short[0]["label"] if teams[i] and short else None,
                        "issue_since": None,
                        "issue": None,
                        "not_arrived": False,
                        "not_arrived_since": None,
                        "alerts": [],
                        "notes": [],
                        "bypass": False,
                    }
                    for i in range(4)
                ],
            }
            return bump()

        if kind == "scratch":
            if role not in ("FTA", "FTAA"):
                return 403, {"error": "Sin permiso."}
            note = {
                "actor": {"id": actor["actor"], "name": actor["name"], "role": role, "event": "evt_demo"},
                "at": now_s,
                "source": "MANUAL",
                "text": data.get("text", ""),
                "team": data.get("team") or None,
            }
            self.data.setdefault("scratch", []).append(note)
            if note["team"]:
                for fld in self.data["fields"]:
                    if fld.get("current"):
                        for st in fld["current"]["stations"]:
                            if st.get("team") == note["team"]:
                                st.setdefault("notes", []).append({"at": now_s, "text": note["text"]})
            return bump()

        if kind == "event_settings":
            if role != "FTA":
                return 403, {"error": "Solo FTA puede cambiar ajustes."}
            s = self.data.setdefault("settings", {})
            if "links" in data:
                s["links"] = data["links"]
            if "timer_mode" in data:
                s["timer_mode"] = data["timer_mode"]
            if "match_timing" in data:
                s["match_timing"] = data["match_timing"]
            if "schedule_manual" in data:
                s["schedule_manual"] = data["schedule_manual"]
            return bump()

        if kind == "checklist_template":
            if role != "FTA":
                return 403, {"error": "Solo FTA puede editar checklists."}
            if "short" in data:
                self.data["checklists"]["short"] = data["short"]
            if "long" in data:
                self.data["checklists"]["long"] = data["long"]
            return bump()

        if kind == "user":
            if role != "FTA":
                return 403, {"error": "Solo FTA puede crear personas."}
            u_role = data.get("role", "FTAA")
            uid = f"u_{len(self.users) + 1}_{self.data['revision']}"
            self.users.append({"id": uid, "name": data.get("name", "Nuevo"), "role": u_role, "event": "evt_demo", "field": None})
            prefix = {"FTAA": "ftaa", "FIELD_SUPERVISOR": "fs", "HR": "hr", "VIEWER": "viewer", "CSA": "csa"}.get(u_role, "ftaa")
            fake_key = (prefix + hashlib.sha256(uid.encode()).hexdigest())[:64]
            return bump({"ok": True, "user": uid, "key": fake_key, "revision": self.data["revision"] + 1})

        if kind == "revoke":
            if role != "FTA":
                return 403, {"error": "Solo FTA puede revocar."}
            target = data.get("actor")
            self.users = [u for u in self.users if u["id"] != target]
            return bump()

        return 400, {"error": f"Acción no soportada en mock: {kind}"}


def make_handler(state: MockState, origin: str):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):
            pass

        def send_common_headers(self, content_type: str):
            self.send_header("Content-Type", content_type)
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Security-Policy", CSP_HEADER)
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("X-Ready-Check-Build", state.build)

        def send_json(self, code: int, obj):
            raw = json.dumps(obj, ensure_ascii=False).encode("utf-8")
            self.send_response(code)
            self.send_common_headers("application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def send_file(self, path: Path, content_type: str):
            if not path.is_file():
                self.send_response(404)
                self.end_headers()
                return
            raw = path.read_bytes()
            self.send_response(200)
            self.send_common_headers(content_type)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self):
            parsed = urllib.parse.urlparse(self.path)
            path = parsed.path
            qs = urllib.parse.parse_qs(parsed.query)

            # SPA routes
            if path in ("/", "/t", "/fs", "/monitor") or path.startswith("/monitor/"):
                return self.send_file(WEB_DIR / "index.html", "text/html; charset=utf-8")
            if path in {"/app.js", "/i18n.js"}:
                return self.send_file(WEB_DIR / path.lstrip("/"), "application/javascript; charset=utf-8")
            if path == "/style.css":
                return self.send_file(WEB_DIR / "style.css", "text/css; charset=utf-8")
            if path == "/manifest.webmanifest":
                return self.send_file(WEB_DIR / "manifest.webmanifest", "application/manifest+json")
            if path.startswith("/fonts/"):
                fname = Path(path).name
                return self.send_file(WEB_DIR / "fonts" / fname, "font/woff2")

            if path == "/api/v1/health":
                return self.send_json(200, {"ok": True, "mode": state.data["mode"]})

            with state.lock:
                actor = state.auth(self.headers.get("Authorization", ""))
                if not actor:
                    return self.send_json(401, {"error": "Clave inválida o faltante."})

                if path == "/api/v1/session":
                    return self.send_json(200, actor)

                if path == "/api/v1/events":
                    return self.send_json(
                        200,
                        {"events": [{"id": state.data["id"], "name": state.data["name"], "archived": False}]},
                    )

                if path == "/api/v1/users":
                    if actor["role"] != "FTA":
                        return self.send_json(403, {"error": "Solo FTA."})
                    return self.send_json(200, state.users)

                if path.startswith("/api/v1/qr/"):
                    if actor["role"] != "FTA":
                        return self.send_json(403, {"error": "Solo FTA."})
                    uid = path.split("/")[-1]
                    u = next((x for x in state.users if x["id"] == uid), None)
                    if not u:
                        return self.send_json(404, {"error": "Usuario revocado o inexistente."})
                    prefix = {"FTAA": "ftaa", "FIELD_SUPERVISOR": "fs", "HR": "hr", "VIEWER": "viewer"}.get(u["role"], "ftaa")
                    k = ROLE_KEYS.get(prefix, ROLE_KEYS["ftaa"])
                    svg = make_svg_qr(f"{origin}/#k={k}").encode("utf-8")
                    self.send_response(200)
                    self.send_common_headers("image/svg+xml; charset=utf-8")
                    self.send_header("Content-Length", str(len(svg)))
                    self.end_headers()
                    self.wfile.write(svg)
                    return

                if path.startswith("/api/v1/cycle/"):
                    state.cycle_requests.append(actor["role"])
                    if actor["role"] != "FTA":
                        return self.send_json(403, {"error": "Acción fuera de tu rol"})
                    return self.send_json(200, state.cycle)

                if path.startswith("/api/v1/export/") and actor["role"] == "FTA":
                    event = {"name": state.data["name"], "scratch": state.data.get("scratch", []), "pit_issues": [], "fields": [
                        {"id": f["id"], "name": f["name"], "attempts": [], "issues": f.get("issues", [])} for f in state.data["fields"]]}
                    return self.send_json(200, {"schema_version": 1, "mode": state.data["mode"], "event": event})

                if path == "/__log":
                    return self.send_json(200, {"actions": state.actions, "cycle_requests": state.cycle_requests})

                if path.startswith("/api/v1/event/"):
                    if state.fail_polls:
                        return self.send_json(503, {"error": "Sin conexión (simulado)."})
                    since = (qs.get("since") or [None])[0]
                    cur_tag = f"{state.data['revision']}:{state.data['external_revision']}"
                    if since == cur_tag:
                        self.send_response(HTTPStatus.NOT_MODIFIED)
                        self.send_common_headers("application/json")
                        self.end_headers()
                        return
                    return self.send_json(200, state.view_for_role(actor["role"]))

            return self.send_json(404, {"error": "Ruta no encontrada."})

        def do_POST(self):
            parsed = urllib.parse.urlparse(self.path)
            path = parsed.path
            length = int(self.headers.get("Content-Length") or 0)
            raw = self.rfile.read(length) if length else b"{}"
            try:
                body = json.loads(raw.decode("utf-8"))
            except Exception:
                body = {}

            if path == "/__cycle":
                state.cycle = body
                return self.send_json(200, {"ok": True})

            if path == "/__nexus_problem":
                with state.lock:
                    state.data["external"]["nexus"].update(state="ERROR", detail="La fuente rechazó la autorización HTTP.")
                    state.data["external_revision"] += 1
                return self.send_json(200, {"ok": True})

            if path.startswith("/__nexus_queue/"):
                with state.lock:
                    state.data["external"]["nexus"]["now_queuing"] = path.split("/")[-1].replace("_", " ")
                    state.data["external_revision"] += 1
                return self.send_json(200, {"ok": True})

            if path.startswith("/__build/"):
                state.build = path.split("/")[-1]
                return self.send_json(200, {"ok": True})

            if path.startswith("/__scenario/"):
                name = path.split("/")[-1]
                with state.lock:
                    state.load_scenario(name)
                return self.send_json(200, {"ok": True, "scenario": name})

            with state.lock:
                actor = state.auth(self.headers.get("Authorization", ""))
                if not actor:
                    return self.send_json(401, {"error": "Clave inválida o faltante."})

                if path == "/api/v1/backup":
                    if actor["role"] != "FTA":
                        return self.send_json(403, {"error": "Solo FTA."})
                    ts = state.now_iso()
                    state.data.setdefault("settings", {})["last_backup_at"] = ts
                    state.data["revision"] += 1
                    return self.send_json(200, {"path": f"backups/demo-{ts.replace(':', '')}.sqlite3", "at": ts})

                if path == "/api/v1/action":
                    code, res = state.apply_action(actor, body)
                    return self.send_json(code, res)

            return self.send_json(404, {"error": "Ruta no encontrada."})

    return Handler


def main():
    parser = argparse.ArgumentParser(description="FTC FieldOps mock server (API v2.2)")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--state", default="pending", choices=["pending", "ready", "match", "stale", "fs_home", "session_open"])
    parser.add_argument("--freeze-time", action="store_true", help="Keep server_time frozen at fixture timestamp")
    args = parser.parse_args()

    origin = f"http://{args.host}:{args.port}"
    state = MockState(initial_scenario=args.state, freeze_time=args.freeze_time)
    server = ThreadingHTTPServer((args.host, args.port), make_handler(state, origin))
    print(f"Mock server listening on {origin} (state={args.state}, freeze={args.freeze_time})", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
