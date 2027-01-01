"""End-to-end exercise against the release binary and a temporary store."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from urllib.error import HTTPError
from urllib.request import Request, urlopen

BINARY = "target/release/fieldops.exe" if os.name == "nt" else "target/release/fieldops"
FIXTURE = json.loads((Path(__file__).parent / "fixtures/event-v2.json").read_text(encoding="utf-8"))


def key_shape(value, path=()):
    """Collect keys and container kinds, merging array entries at each path."""
    if isinstance(value, dict):
        shape = {(path, "object")}
        for key, item in value.items():
            child = (*path, key)
            shape.add((child, "key"))
            shape.update(key_shape(item, child))
        return shape
    if isinstance(value, list):
        return {(path, "array")} | {
            entry for item in value for entry in key_shape(item, (*path, "[]"))
        }
    return set()


with tempfile.TemporaryDirectory() as folder:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    path = Path(folder)
    proc = None

    def call(route, payload=None, key=None, expected=200, raw=False):
        headers = {"Origin": base}
        if key:
            headers["Authorization"] = f"Bearer {key}"
        if payload is not None:
            headers["Content-Type"] = "application/json"
        request = Request(base + route, json.dumps(payload).encode() if payload is not None else None, headers)
        try:
            with urlopen(request, timeout=3) as response:
                assert response.status == expected
                if raw:
                    return response.headers, response.read()
                return json.load(response)
        except HTTPError as error:
            assert error.code == expected, (error.code, expected, route)
            if expected == 304:
                assert error.read() == b""
            if expected == 409:
                return json.load(error)
            return None

    def start(data_dir=folder, mode="demo", origin=None):
        args = [BINARY, data_dir, str(port), mode]
        if origin:
            args.append(origin)
        process = subprocess.Popen(args, stdout=subprocess.DEVNULL)
        for _ in range(60):
            if process.poll() is not None:
                raise RuntimeError("Server exited")
            if (Path(data_dir) / f"{mode}.operator-key").exists():
                try:
                    call("/api/v1/session", key=(Path(data_dir) / f"{mode}.operator-key").read_text(encoding="ascii").strip())
                    return process
                except OSError:
                    pass
            time.sleep(.05)
        process.terminate()
        raise RuntimeError("Server did not start")

    try:
        proc = start(origin=base)
        fta = (path / "demo.operator-key").read_text(encoding="ascii").strip()
        assert call("/api/v1/session", key=fta)["role"] == "FTA"

        def send(kind, revision, token=fta, event=None, expected=200, request=None, **data):
            payload = dict(kind=kind, event=event, revision=revision, request_id=request or os.urandom(12).hex(), data=data)
            return call("/api/v1/action", payload, token, expected)

        send("profile", None, season="2026-27 v1", references="Field Operations pp. 14–17", checklist="Verificar Driver Station")
        event = send("create", None, name="Evento sintético", profile="2026-27 v1", timezone="America/Monterrey")["event"]
        other = send("create", None, name="Segundo evento", season="2027-28", timezone="America/Monterrey")["event"]
        csa = send("user", None, event=event, name="CSA Norte", role="CSA")["key"]
        ftaa_invitation = send("user", None, event=event, name="FTAA Sur", role="FTAA")
        ftaa = ftaa_invitation["key"]
        hr_invitation = send("user", None, event=event, name="Head Referee", role="HR")
        hr = hr_invitation["key"]
        viewer = send("user", None, event=event, name="Monitor", role="VIEWER")["key"]
        fs = send("user", None, event=event, name="Field Supervisor", role="FIELD_SUPERVISOR")["key"]
        assert call("/api/v1/session", key=fs)["role"] == "FIELD_SUPERVISOR"
        assert call("/api/v1/session", key=hr)["role"] == "HR"
        assert call("/api/v1/session", key=viewer)["role"] == "VIEWER"
        assert call("/api/v1/events", key=csa)["events"][0]["id"] == event
        call(f"/api/v1/event/{other}", key=csa, expected=403)
        assert call(f"/api/v1/export/{event}", key=fta)["event"]["checklist"] == "Verificar Driver Station"
        send("field", 0, csa, event, 403, name="Denegado")
        send("field", 0, event=event, name="FIELD 1", request="field")
        send("field", 0, event=event, name="FIELD 1", request="field")
        send("field", 1, event=event, name="Distinto", request="field", expected=409)

        revision = 1

        def change(kind, token=fta, expected=200, **data):
            global revision
            result = send(kind, revision, token, event, expected, **data)
            if expected == 200:
                assert result["revision"] == revision + 1
                revision += 1
            return result

        def snapshot(key=fta):
            return call(f"/api/v1/event/{event}", key=key)

        change("field", name="FIELD 2")
        state = snapshot()
        assert state["checklists"] == FIXTURE["checklists"]
        assert state["fields"][0]["current"] is None
        field, field2 = (entry["id"] for entry in state["fields"])
        change("delegate", field=field, actor=ftaa_invitation["user"]["id"])
        change("ownership", field=field, action="CONFIRM_FTA")
        change("ownership", field=field2, action="CONFIRM_FTA")
        match = change("attempt", ftaa, field=field, label="Q12", teams=["001", "2", "3", "4"])["attempt"]
        match2 = change("attempt", ftaa, field=field2, label="Q13", teams=["001", "5", None, "6"])["attempt"]
        state = snapshot()
        assert state["fields"][0]["current"]["source"] == "MANUAL"
        assert len(snapshot(fs)["fields"]) == 2
        call(f"/api/v1/event/{other}", key=fs, expected=403)
        settings = FIXTURE["settings"]
        change("event_settings", fs, expected=403, **settings)
        change("event_settings", expected=400, links={"scoring_url": "javascript:alert(1)"})
        change("event_settings", **settings)
        assert snapshot(fs)["settings"] == settings
        assert snapshot()["fields"][0]["schedule"]["source"] == "MANUAL"
        assert state["fields"][1]["current"]["stations"][0]["alerts"] == []
        assert state["fields"][1]["current"]["stations"][1]["alerts"] == ["FIRST_TIME"]
        assert state["fields"][1]["current"]["stations"][2]["status"] == "NO_PARTICIPA"

        for item in state["checklists"]["long"]:
            change("session_check", ftaa, field=field, item=item["id"], state="OK")
        assert snapshot()["fields"][0]["session_check"]["done_by"] == "FTAA Sur"
        change("session_reset", ftaa, expected=403, field=field2)
        change("session_reset", ftaa, field=field)
        assert snapshot()["fields"][0]["session_check"]["complete"] is False
        change("session_check", fs, field=field2, item="no_maintenance", child="flowers_height", state="NA")
        change("session_reset", fs, field=field2)

        stale = dict(field=field, attempt=match2, station=0, item="cables", state="OK")
        change("check_item", ftaa, expected=409, **stale)
        stale["attempt"] = match
        change("check_item", hr, expected=403, **stale)
        change("check_item", viewer, expected=403, **stale)
        change("check_item", fs, expected=403, **stale)
        change("field_reset", ftaa, expected=403, field=field2, attempt=match2, state="OK")
        for station in range(4):
            for item in state["checklists"]["short"]:
                item_state = "NA" if item["id"] == "preload" else "OK"
                change("check_item", ftaa, field=field, attempt=match, station=station, item=item["id"], state=item_state)

        assert snapshot(viewer)["fields"][0]["banner"] == "FTA_OWNS"
        for item in state["checklists"]["reset"][:3]:
            change("field_reset", fs, field=field, attempt=match, item=item["id"], state="OK")
        reset = snapshot(viewer)["fields"][0]["current"]["field_reset"]
        assert not reset["complete"] and sum(item["state"] == "OK" for item in reset["items"]) == 3
        change("field_reset", fs, field=field, attempt=match, state="OK")
        assert snapshot(fs)["fields"][0]["current"]["field_reset"]["done_by"] == "Field Supervisor"
        flag = dict(field=field, attempt=match, station=0)
        change("station_flag", fs, expected=403, **flag, flag="NOT_ARRIVED")
        change("station_flag", ftaa, **flag, flag="NOT_ARRIVED")
        station = snapshot(viewer)["fields"][0]["current"]["stations"][0]
        assert station["status"] == "NOT_ARRIVED" and station["not_arrived_since"]
        change("station_flag", ftaa, **flag, flag="ARRIVED")
        assert snapshot(viewer)["fields"][0]["banner"] == "LISTO_PARA_HANDOFF"
        change("ownership", csa, expected=403, field=field, action="HANDOFF", attempt=match)
        change("ownership", hr, expected=403, field=field, action="HANDOFF", attempt=match)
        change("ownership", fs, expected=403, field=field, action="HANDOFF", attempt=match)
        change("match_start", hr, field=field2)
        running = snapshot(hr)["fields"]
        assert running[1]["current"]["match_started_at"]
        assert "OTHER_FIELD_IN_MATCH" in running[0]["alerts"]
        warning = change("ownership", ftaa, expected=409, field=field, action="HANDOFF", attempt=match)
        assert warning["confirm"] == "OTHER_FIELD_IN_MATCH" and warning["error"]
        assert snapshot()["revision"] == revision
        change("ownership", ftaa, field=field, action="HANDOFF", attempt=match, confirm=True)
        change("match_end", hr, field=field2)
        assert snapshot()["fields"][1]["current"]["match_ended_at"]
        assert snapshot(hr)["fields"][0]["owner"] == "HEAD_REFEREE"
        change("ownership", hr, expected=409, field=field, action="RETURN_ACCEPTED")
        change("ownership", field=field, action="REQUEST_RETURN")
        change("ownership", hr, field=field, action="RETURN_DECLINED")
        assert snapshot(hr)["fields"][0]["banner"] == "HR_OWNS"
        change("ownership", field=field, action="REQUEST_RETURN")
        change("ownership", hr, field=field, action="RETURN_ACCEPTED")
        assert snapshot(hr)["fields"][0]["owner"] == "FTA"
        change("ownership", field=field, action="HANDOFF", attempt=match)
        change("ownership", field=field, action="ROBOTS_RELEASED")

        issue_summary = {"category": "CSA", "text": "Gamepad sin respuesta"}
        issue = change("station_issue", ftaa, field=field2, attempt=match2, station=1, **issue_summary)["issue"]
        change("station_issue", ftaa, expected=400, field=field2, attempt=match2, station=None, **issue_summary)
        change("station_issue", ftaa, expected=400, field=field2, attempt=match2, station=1, text="Sin categoría")
        change("station_issue", fs, expected=403, field=field2, attempt=match2, station=1, **issue_summary)
        field_issue = change(
            "station_issue", fs, field=field2, attempt=match2,
            station=None, category="FIELD_DAMAGE", text="Daño en el FIELD",
        )["issue"]
        change("observe", csa, field=field2, issue=issue, text="Gamepad recuperado")
        change("scratch", text="Nota privada", team="5")
        change("scratch", hr, expected=403, text="Denegado", team="5")
        # The fixture includes both null and populated completion timestamps.
        for item in state["checklists"]["long"]:
            change("session_check", ftaa, field=field, item=item["id"], state="NA")
        state = snapshot()
        assert state["schema_version"] == 2 and state["mode"] == "DEMO"
        assert state["external"]["ftclive"]["state"] == state["external"]["nexus"]["state"] == "OFF"
        stations = state["fields"][1]["current"]["stations"]
        assert stations[1]["status"] == "ISSUE" and stations[1]["issue"] == issue_summary
        assert stations[1]["notes"][0]["text"] == "Nota privada"
        assert all(station["issue"] is None for index, station in enumerate(stations) if index != 1)
        assert state["fields"][1]["issues"][1]["category"] == "FIELD_DAMAGE"
        assert state["fields"][1]["issues"][1]["station"] is None
        displays = next(item for item in state["fields"][0]["session_check"]["items"] if item["id"] == "displays")
        assert displays["label"] == "Displays y tablets de scoring conectados"
        expected_shape, actual_shape = key_shape(FIXTURE), key_shape(state)
        # The real fixture contains the optional loaded MATCH. The offline smoke has
        # no FTC Live feed and verifies its null branch. Source dispatch is unit-tested.
        assert all(entry["ftclive_loaded"] is None for entry in state["fields"])
        expected_shape = {
            (path, kind) for path, kind in expected_shape
            if path[:3] != ("fields", "[]", "ftclive_loaded") or kind == "key" and len(path) == 3
        }
        assert actual_shape == expected_shape, (expected_shape - actual_shape, actual_shape - expected_shape)
        print("PASS: snapshot v2.2 key shape and default templates match fixture")
        for token in [hr, viewer, fs]:
            result = snapshot(token)
            assert "scratch" not in result
            entry = result["fields"][1]
            assert "timeline" not in entry and "attempts" not in entry
            assert "observations" not in entry["issues"][0] and "nexus_ref" not in entry["issues"][0]
            assert "notes" not in entry["current"]["stations"][1]
            assert entry["current"]["stations"][1]["issue"] == issue_summary
        assert "scratch" not in snapshot(csa)
        assert call(f"/api/v1/event/{other}", key=fta)["fields"] == []

        poll = f"/api/v1/event/{event}?since={revision}:{state['external_revision']}"
        call(poll, key=viewer, expected=304)
        call(poll, expected=401)
        different_external = f"/api/v1/event/{event}?since={revision}:{state['external_revision'] + 1}"
        assert call(different_external, key=viewer)["revision"] == revision
        for route in ["/", "/t", "/monitor", f"/monitor/{field}"]:
            headers, html = call(route, raw=True)
            assert "text/html" in headers["Content-Type"] and b"<html" in html
            assert "frame-ancestors 'none'" in headers["Content-Security-Policy"]
        for name in ["geist-sans-400", "geist-sans-500", "geist-sans-600", "commit-mono-400", "commit-mono-500"]:
            headers, font = call(f"/fonts/{name}.woff2", raw=True)
            assert headers["Content-Type"] == "font/woff2" and font.startswith(b"wOF2")
        call("/fonts/unknown.woff2", expected=404)
        qr_route = f"/api/v1/qr/{hr_invitation['user']['id']}"
        headers, svg = call(qr_route, key=fta, raw=True)
        assert headers["Content-Type"] == "image/svg+xml" and b"<svg " in svg and b"</svg>" in svg
        assert headers["Cache-Control"] == "no-store"
        call(qr_route, key=hr, expected=403)

        change("observe", csa, field=field2, issue=issue, text="Atención asignada", claim=True)
        change("resolve", field=field2, issue=issue)
        station = snapshot()["fields"][1]["current"]["stations"][1]
        assert station["status"] == "PENDING" and station["issue"] is None
        change("resolve", field=field2, issue=field_issue)
        # Python's JSON encoder escapes these Unicode characters, exercising the HTTP envelope as well.
        edited_template = {
            length: [
                {"id": f"item_{i}", "label": "🛠" * 80, "detail": "🛠" * 800, "ref": "🛠" * 200}
                for i in range(12)
            ]
            for length in ("short", "long")
        }
        for item in edited_template["long"]:
            item["children"] = [dict(child, id=f"child_{index}") for index, child in enumerate(edited_template["short"][:10])]
        change("checklist_template", **edited_template)
        edited_template["reset"] = FIXTURE["checklists"]["reset"]
        assert snapshot()["checklists"] == edited_template
        for request in [
            Request(base + "/api/v1/action", b"{}", {"Origin": "http://foreign.invalid", "Content-Type": "application/json"}),
            Request(base + "/", headers={"Host": "foreign.invalid"}),
        ]:
            try:
                urlopen(request, timeout=3)
                raise AssertionError("Request bypassed Host/Origin guard")
            except HTTPError as error:
                assert error.code == 403
        call("/api/v1/action", {"large": "x" * (17 * 1024)}, key=fta, expected=413)
        def race(name):
            try:
                send("field", 0, event=other, name=name)
                return 200
            except AssertionError as error:
                assert error.args[0][0] == 409, error
                return 409
        with ThreadPoolExecutor(max_workers=2) as pool:
            assert sorted(pool.map(race, ["A", "B"])) == [200, 409]
        assert len(call(f"/api/v1/event/{other}", key=fta)["fields"]) == 1
        call(f"/api/v1/bundle/{event}", key=csa, expected=403)
        # The pace of the cycle never leaves the FTA's screen.
        for role_key in (csa, ftaa, hr, viewer, fs):
            call(f"/api/v1/cycle/{event}", key=role_key, expected=403)
        pace = call(f"/api/v1/cycle/{event}", key=fta)
        assert [f["name"] for f in pace["fields"]] == [f["name"] for f in call(f"/api/v1/event/{event}", key=fta)["fields"]]
        assert pace["rows"] == [] and pace["summary"]["cycles"] == 0
        assert call(f"/api/v1/bundle/{event}", key=fta)["mode"] == "DEMO"
        assert call(f"/api/v1/export/{event}", key=fta)["event"]["scratch"][0]["text"] == "Nota privada"
        call("/api/v1/backup", {}, key=fs, expected=403)
        backup = Path(call("/api/v1/backup", {}, key=fta)["path"])
        assert backup.parent.resolve() == (path / "backups").resolve() and backup.name.startswith("demo-")
        assert backup.is_file()
        if os.name == "posix":
            assert backup.stat().st_mode & 0o777 == 0o600
        subprocess.run([BINARY, "backup", folder, "demo", str(path / "cli.sqlite3")], check=True)
        proc.terminate()
        proc.wait(timeout=5)
        proc = start()
        state = call(f"/api/v1/event/{event}", key=fta)
        assert state["revision"] == revision and state["fields"][0]["owner"] == "FTA"
        assert state["checklists"] == edited_template
        current_poll = f"/api/v1/event/{event}?since={revision}:{state['external_revision']}"
        call(current_poll, key=hr, expected=304)
        send("revoke", None, actor=hr_invitation["user"]["id"])
        call(qr_route, key=fta, expected=404)
        call(current_poll, key=hr, expected=401)
        send("archive", revision, event=event)
        send("field", revision + 1, event=event, expected=409, name="Archivado")
        send("revoke", None, actor=call("/api/v1/session", key=csa)["actor"])
        call("/api/v1/session", key=csa, expected=401)
        proc.terminate()
        proc.wait(timeout=5)
        proc = None
        restored = path / "restored"
        restored.mkdir(mode=0o700)
        shutil.copyfile(backup, restored / "demo.sqlite3")
        shutil.copy2(path / "demo.operator-key", restored / "demo.operator-key")
        proc = start(str(restored))
        assert call(f"/api/v1/event/{event}", key=fta)["revision"] == revision
        proc.terminate()
        proc.wait(timeout=5)
        proc = start(folder, "real")
        real = (path / "real.operator-key").read_text(encoding="ascii").strip()
        assert call("/api/v1/events", key=real) == {"schema_version": 1, "mode": "REAL", "events": []}
        call("/api/v1/session", key=fta, expected=401)
        print("PASS: FTC FieldOps v2.2 field reset, FS permissions, flags, handoff confirmation, settings, backup and restore")
    finally:
        if proc is not None:
            proc.terminate()
            proc.wait(timeout=5)
