import base64
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from io import StringIO
import json
import os
from pathlib import Path
import stat
import tempfile
import threading
import unittest
from unittest.mock import patch

from tools import ftcevents


FIXTURES = Path(__file__).parent / "fixtures" / "ftcevents"
CREDS = "fixture-user:synthetic-fta-token"
AUTH = "Basic " + base64.b64encode(CREDS.encode()).decode()
TEAMS = "/v2.0/2026/teams?eventCode=FAKE"
SCHEDULE = "/v2.0/2026/schedule/FAKE?tournamentLevel=qual"
HYBRID = "/v2.0/2026/schedule/FAKE/qual/hybrid"


class FakeEventsHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append((self.path, self.headers.get("Authorization")))
        status, body, headers = self.server.responses.get(self.path, (404, b"", {}))
        self.send_response(status)
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


class FtcEventsTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.credentials = self.root / "credentials"
        self.credentials.touch(mode=0o600)
        self.credentials.write_text(CREDS + "\n", encoding="utf-8")
        self.output = self.root / "cache.json"

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), FakeEventsHandler)
        self.addCleanup(self.server.server_close)
        self.server.requests = []
        self.server.responses = {
            url: (200, (FIXTURES / name).read_bytes(), {})
            for url, name in [(TEAMS, "teams.json"), (SCHEDULE, "schedule.json"), (HYBRID, "hybrid.json")]
        }
        thread = threading.Thread(target=self.server.serve_forever, kwargs={"poll_interval": 0.01})
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(self.server.shutdown)
        patcher = patch.object(ftcevents, "API_BASE", f"http://127.0.0.1:{self.server.server_port}/v2.0")
        patcher.start()
        self.addCleanup(patcher.stop)

    def run_cli(self, *args):
        stdout, stderr = StringIO(), StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            status = ftcevents.main(list(args))
        for secret in [CREDS, CREDS.split(":")[1], AUTH]:
            self.assertTrue(secret not in stdout.getvalue() and secret not in stderr.getvalue())
        return status, stdout.getvalue(), stderr.getvalue()

    def fetch(self, *, output=None):
        return self.run_cli(
            "fetch", "--season", "2026", "--event", "FAKE",
            "--creds", str(self.credentials), "--out", str(output or self.output),
        )

    def read_cache(self):
        return json.loads(self.output.read_text(encoding="utf-8"))

    def test_fetch_and_show(self):
        self.output.touch(mode=0o644)
        status, _, stderr = self.fetch()
        self.assertEqual(status, 0, stderr)
        self.assertEqual([path for path, _ in self.server.requests], [TEAMS, SCHEDULE, HYBRID])
        self.assertTrue(all(header == AUTH for _, header in self.server.requests))
        if os.name == "posix":
            self.assertEqual(stat.S_IMODE(self.output.stat().st_mode), 0o600)
        cache = self.read_cache()
        self.assertEqual(set(cache), {"fetched_at", "season", "event", "teams", "schedule"})
        self.assertEqual((cache["season"], cache["event"]), (2026, "FAKE"))
        self.assertIsNotNone(datetime.fromisoformat(cache["fetched_at"]).utcoffset())
        self.assertEqual(cache["teams"], [
            {"number": 900001, "name": "Norte", "city": "Ciudad Norte"},
            {"number": 900002, "name": "Sur", "city": "Ciudad Sur"},
        ])
        self.assertEqual(cache["schedule"], [
            {"label": "Q1", "start": "2026-11-28T11:30:00", "red": [900001, 900003], "blue": [900002, 900004]},
            {"label": "Q2", "start": "2026-11-28T11:35:00", "red": [900002], "blue": [900001]},
            {"label": "Q3", "start": "2026-11-28T11:40:00", "red": [], "blue": []},
        ])
        status, summary, _ = self.run_cli("show", "--cache", str(self.output))
        self.assertEqual(status, 0)
        self.assertIn("Equipos: 2", summary)
        self.assertIn("2026-11-28T11:30:00", summary)
        self.assertIn("2026-11-28T11:40:00", summary)
        self.assertEqual(len(self.server.requests), 3)

    def test_refuses_insecure_permissions_and_malformed_credentials_before_network(self):
        if os.name == "posix":
            self.credentials.chmod(0o640)
            status, _, error = self.fetch()
            self.assertEqual(status, 1)
            self.assertIn("0600", error)
            self.credentials.chmod(0o600)
        self.credentials.write_text(CREDS + "\nsecond line\n", encoding="utf-8")
        self.assertEqual(self.fetch()[0], 1)
        self.assertFalse(self.output.exists())
        self.assertEqual(self.server.requests, [])

    def test_refuses_non_regular_credentials(self):
        with self.assertRaisesRegex(ftcevents.CacheError, "debe ser regular"):
            ftcevents.authorization(self.root)

    def test_refuses_to_overwrite_credentials(self):
        self.assertEqual(self.fetch(output=self.credentials)[0], 1)
        self.assertTrue(self.credentials.read_text(encoding="utf-8").strip() == CREDS)
        self.assertEqual(self.server.requests, [])

    def test_transport_errors_do_not_echo_credentials_or_overwrite_cache(self):
        self.output.write_text("existing cache", encoding="utf-8")
        self.server.responses[TEAMS] = (401, (CREDS + AUTH).encode(), {})
        status, _, error = self.fetch()
        self.assertEqual(status, 1)
        self.assertIn("401", error)
        self.assertEqual(self.output.read_text(encoding="utf-8"), "existing cache")
        self.assertEqual(len(self.server.requests), 1)
        with self.assertRaises(ftcevents.CacheError) as caught:
            ftcevents.fetch_cache(2026, "FAKE", self.credentials, self.output)
        self.assertTrue(CREDS not in str(caught.exception) and AUTH not in str(caught.exception))
        self.assertIsNone(caught.exception.__cause__)

    def test_redirect_is_not_followed(self):
        self.server.responses[TEAMS] = (302, b"", {"Location": "/redirected"})
        self.assertEqual(self.fetch()[0], 1)
        self.assertEqual([path for path, _ in self.server.requests], [TEAMS])

    def test_hybrid_is_optional_and_empty_schedule_has_no_invented_time(self):
        self.server.responses[HYBRID] = (404, b"", {})
        self.server.responses[SCHEDULE] = (200, b'{"schedule": null}', {})
        self.assertEqual(self.fetch()[0], 0)
        self.assertEqual(self.read_cache()["schedule"], [])
        status, summary, _ = self.run_cli("show", "--cache", str(self.output))
        self.assertEqual(status, 0)
        self.assertIn("Sin horarios de Qualification", summary)

    def test_fetches_roster_pages_within_request_budget(self):
        for page in range(1, 4):
            path = TEAMS if page == 1 else f"{TEAMS}&page={page}"
            body = {"teams": [{"teamNumber": 900000 + page, "nameShort": f"Equipo {page}", "city": None}],
                    "pageCurrent": page, "pageTotal": 3}
            self.server.responses[path] = (200, json.dumps(body).encode(), {})
        self.assertEqual(self.fetch()[0], 0)
        self.assertEqual([entry["number"] for entry in self.read_cache()["teams"]], [900001, 900002, 900003])
        self.assertEqual(len(self.server.requests), 5)

    def test_uses_final_request_for_schedule_when_roster_has_four_pages(self):
        for page in range(1, 5):
            path = TEAMS if page == 1 else f"{TEAMS}&page={page}"
            body = {"teams": [{"teamNumber": 900000 + page}], "pageCurrent": page, "pageTotal": 4}
            self.server.responses[path] = (200, json.dumps(body).encode(), {})
        self.assertEqual(self.fetch()[0], 0)
        self.assertEqual(len(self.read_cache()["teams"]), 4)
        self.assertEqual(len(self.server.requests), 5)
        self.assertEqual(self.server.requests[-1][0], SCHEDULE)

    def test_missing_match_time_and_teams_stay_unknown(self):
        self.server.responses[SCHEDULE] = (200, b'{"schedule": [{"matchNumber": 5}]}', {})
        self.server.responses[HYBRID] = (503, b"", {})
        self.assertEqual(self.fetch()[0], 0)
        self.assertEqual(self.read_cache()["schedule"], [{"label": "Q5", "start": None, "red": [], "blue": []}])

    def test_refuses_partial_roster_that_cannot_fit_request_budget(self):
        self.server.responses[TEAMS] = (200, b'{"teams": [], "pageCurrent": 1, "pageTotal": 5}', {})
        status, _, error = self.fetch()
        self.assertEqual(status, 1)
        self.assertIn("5", error)
        self.assertFalse(self.output.exists())
        self.assertEqual(len(self.server.requests), 1)


if __name__ == "__main__":
    unittest.main()
