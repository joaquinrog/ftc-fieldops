"""Exercise a built FieldOps binary over loopback with a temporary store."""

import argparse
from contextlib import closing
import json
import os
import re
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
from urllib.error import HTTPError, URLError
from urllib.request import ProxyHandler, Request, build_opener
from uuid import uuid4


def wait_for_server(process, call, key_path):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"Server exited with status {process.returncode}")
        try:
            key = key_path.read_text(encoding="ascii").strip()
            if len(key) == 64 and call("/api/v1/session", key)["role"] == "FTA":
                return key
        except (FileNotFoundError, URLError, TimeoutError):
            pass
        time.sleep(0.05)
    raise RuntimeError("Server readiness timed out")


def stop_server(process):
    if process.poll() is None:
        process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=5)


def check_backup(path):
    if not path.is_file():
        raise RuntimeError(f"Backup file is missing: {path}")
    with closing(sqlite3.connect(path)) as db:
        if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            raise RuntimeError(f"SQLite integrity check failed: {path}")


def exercise(binary, folder, stderr):
    data_dir = folder / "data"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    opener = build_opener(ProxyHandler({}))

    def call(route, key, payload=None):
        headers = {"Origin": base, "Authorization": f"Bearer {key}"}
        data = None
        if payload is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(payload).encode("utf-8")
        try:
            with opener.open(Request(base + route, data, headers), timeout=3) as response:
                return json.load(response)
        except HTTPError as error:
            with error:
                raise RuntimeError(f"HTTP {error.code} on {route}") from None

    process = subprocess.Popen(
        [str(binary), str(data_dir), str(port), "demo", base],
        stdout=subprocess.DEVNULL,
        stderr=stderr,
    )
    try:
        operator = wait_for_server(process, call, data_dir / "demo.operator-key")

        def action(kind, revision=None, event=None, key=operator, **data):
            return call("/api/v1/action", key, {
                "kind": kind,
                "event": event,
                "revision": revision,
                "request_id": uuid4().hex,
                "data": data,
            })

        for _ in range(2):
            assert call("/api/v1/events", operator)["events"] == []
            time.sleep(0.6)

        event = action(
            "create", name="Binary smoke", season="BIOBUZZ", timezone="America/Monterrey",
        )["event"]
        action("field", 0, event, name="FIELD 1")
        field = call(f"/api/v1/event/{event}", operator)["fields"][0]["id"]
        ftaa = action("user", event=event, name="Smoke FTAA", role="FTAA")
        action("delegate", 1, event, field=field, actor=ftaa["user"]["id"])
        attempt = action(
            "attempt", 2, event, ftaa["key"], field=field, label="Q1", teams=["1", "2", "3", "4"],
        )["attempt"]
        action(
            "check_item", 3, event, ftaa["key"], field=field, attempt=attempt,
            station=0, item="cables", state="OK",
        )
        action(
            "station_issue", 4, event, ftaa["key"], field=field, attempt=attempt,
            station=1, category="CSA", text="Synthetic gamepad issue",
        )
        backup = Path(call("/api/v1/backup", operator, {})["path"])
        # samefile: on Windows the server reports a canonical \\?\C:\... path.
        if not os.path.samefile(backup.parent, data_dir / "backups"):
            raise RuntimeError("HTTP backup is outside the temporary backup directory")
        check_backup(backup)
    finally:
        stop_server(process)

    output = folder / "cli.sqlite3"
    result = subprocess.run(
        [str(binary), "backup", str(data_dir), "demo", str(output)],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=15,
    )
    if result.returncode != 0:
        raise RuntimeError(f"Backup CLI exited with status {result.returncode}: {result.stderr.strip()}")
    if "Respaldo verificado" not in result.stdout:
        raise RuntimeError("Backup CLI did not confirm verification")
    check_backup(output)


def exercise_try(binary, folder, stderr):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, TMPDIR=str(folder), TMP=str(folder), TEMP=str(folder))
    before = set(folder.iterdir())
    output = folder / "try.stdout"
    with output.open("wb") as stdout:
        process = subprocess.Popen([str(binary), "try", str(port)], stdout=stdout, stderr=stderr, env=env)
        try:
            base = f"http://127.0.0.1:{port}"
            opener = build_opener(ProxyHandler({}))
            def get(route, key, status=200):
                try:
                    with opener.open(Request(base + "/api/v1/" + route, headers={
                        "Authorization": f"Bearer {key}",
                    }), timeout=3) as response:
                        assert response.status == status
                        return json.load(response)
                except HTTPError as error:
                    with error:
                        assert error.code == status, (route, error.code, status)

            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                assert process.poll() is None, "fieldops try exited before printing its links"
                keys = re.findall(re.escape(base) + r"/#k=([0-9a-f]{64})", output.read_text(encoding="utf-8"))
                if len(keys) == 5:
                    break
                time.sleep(0.05)
            assert len(keys) == len(set(keys)) == 5
            sessions = {}
            for key in keys:
                session = get("session", key)
                assert session["mode"] == "DEMO" and session["simulated"]
                sessions[session["role"]] = key
            assert set(sessions) == {"FTA", "FTAA", "HR", "FIELD_SUPERVISOR", "VIEWER"}
            key = sessions["FTA"]
            events = get("events", key)["events"]
            assert len(events) == 1
            event = events[0]["id"]
            get(f"cycle/{event}", sessions["FTAA"], 403)
            deadline = time.monotonic() + 50
            while time.monotonic() < deadline:
                view = get(f"event/{event}", key)
                current = view["fields"][0]["current"]
                assert view["mode"] == "DEMO" and view["external"]["ftclive"]["state"] == "OK"
                assert view["external"]["nexus"]["state"] == "OFF"
                assert [s["team"] for s in current["stations"]] == ["70101", "70102", "70103", "70104"]
                if current["match_state"] == "STARTED":
                    break
                time.sleep(0.5)
            else:
                raise AssertionError("Q1 never reached STARTED")
        finally:
            stop_server(process)
    if sys.platform.startswith("linux") or sys.platform == "darwin":
        assert process.returncode == 0, process.returncode
        assert set(folder.iterdir()) == before | {output}, "fieldops try left data after SIGTERM"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile() as stderr:
        try:
            exercise(args.binary.resolve(), Path(folder).resolve(), stderr)
            exercise_try(args.binary.resolve(), Path(folder).resolve(), stderr)
        except Exception as error:
            size = stderr.seek(0, 2)
            stderr.seek(max(0, size - 4096))
            tail = stderr.read().decode("utf-8", errors="replace").strip()
            print(f"FAIL: {error}\nServer stderr tail:\n{tail or '(empty)'}", file=sys.stderr)
            return 1
    print("PASS: empty demo, binary workflow, HTTP and CLI backups, try links, START and cleanup")
    return 0


if __name__ == "__main__":
    sys.exit(main())
