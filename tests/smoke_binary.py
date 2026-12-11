"""Exercise a built FieldOps binary over loopback with a temporary store."""

import argparse
from contextlib import closing
import json
import os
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile() as stderr:
        try:
            exercise(args.binary.resolve(), Path(folder).resolve(), stderr)
        except Exception as error:
            size = stderr.seek(0, 2)
            stderr.seek(max(0, size - 4096))
            tail = stderr.read().decode("utf-8", errors="replace").strip()
            print(f"FAIL: {error}\nServer stderr tail:\n{tail or '(empty)'}", file=sys.stderr)
            return 1
    print("PASS: FieldOps binary workflow, HTTP backup and CLI backup")
    return 0


if __name__ == "__main__":
    sys.exit(main())
