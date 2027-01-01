#!/usr/bin/env python3
"""Robot to robot on the station screen, against the real release binary: swiping left/right,
the ‹ › arrows, the four station buttons and the arrow keys move in a circle
(BLUE 2 -> RED 1); vertical drags, short swipes and swipes over an open sheet do not."""
import json
import os
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.request import Request, urlopen

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
PORT = 8797
BASE = f"http://127.0.0.1:{PORT}"


def call(route, payload=None, key=None):
    headers = {"Origin": BASE, "Content-Type": "application/json"}
    if key:
        headers["Authorization"] = f"Bearer {key}"
    data = json.dumps(payload).encode() if payload is not None else None
    with urlopen(Request(BASE + route, data, headers), timeout=5) as response:
        return json.load(response)


with tempfile.TemporaryDirectory() as folder:
    proc = subprocess.Popen([str(ROOT / "target/release/fieldops"), folder, str(PORT), "demo"], stdout=subprocess.DEVNULL)
    try:
        keyfile = Path(folder) / "demo.operator-key"
        for _ in range(100):
            if keyfile.exists():
                try:
                    call("/api/v1/session", key=keyfile.read_text().strip())
                    break
                except OSError:
                    pass
            time.sleep(.05)
        fta = keyfile.read_text().strip()
        state = {"rev": None, "event": None}

        def act(kind, key=fta, **data):
            payload = {"kind": kind, "event": state["event"], "revision": state["rev"], "request_id": os.urandom(12).hex(), "data": data}
            result = call("/api/v1/action", payload, key)
            if "revision" in result:
                state["rev"] = result["revision"]
            return result

        state["event"] = act("create", name="Swipe Demo (DEMO)", season="2026-2027 BIOBUZZ", timezone="America/Mexico_City")["event"]
        state["rev"] = 0
        ftaa = act("user", name="Ana", role="FTAA")["key"]
        act("field", name="FIELD 1")
        f1 = call(f"/api/v1/event/{state['event']}", key=fta)["fields"][0]["id"]
        ana = next(u for u in call("/api/v1/users", key=fta) if u["name"] == "Ana")["id"]
        act("delegate", field=f1, actor=ana)
        act("attempt", field=f1, label="Q1", teams=["70101", "70102", "70103", "70104"])

        errors = []
        with sync_playwright() as p:
            browser = p.chromium.launch()
            ctx = browser.new_context(locale="es-MX", viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True)
            page = ctx.new_page()
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
            cdp = ctx.new_cdp_session(page)
            page.goto(f"{BASE}/#k={ftaa}")
            page.wait_for_selector(".tile, .app-bar")
            if page.locator(".tile").count() == 0:
                page.get_by_role("button", name="‹ Estaciones").click()
            page.locator(".tile").first.click()
            page.wait_for_selector(".station-nav")

            def where():
                return page.locator(".app-bar .title").inner_text().split()[0:2]

            def swipe(x0, x1, y0=500, y1=500):
                cdp.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": x0, "y": y0}]})
                for i in range(1, 6):
                    cdp.send("Input.dispatchTouchEvent", {"type": "touchMove", "touchPoints": [
                        {"x": x0 + (x1 - x0) * i / 5, "y": y0 + (y1 - y0) * i / 5}]})
                cdp.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
                page.wait_for_timeout(250)

            seen = [where()]
            for _ in range(4):
                swipe(320, 80)
                seen.append(where())
            assert seen == [["RED", "1"], ["RED", "2"], ["BLUE", "1"], ["BLUE", "2"], ["RED", "1"]], seen
            swipe(80, 320)
            assert where() == ["BLUE", "2"], where()
            swipe(200, 230, 300, 700)
            assert where() == ["BLUE", "2"], "a vertical drag changed robot"
            swipe(200, 240)
            assert where() == ["BLUE", "2"], "a short swipe changed robot"
            page.get_by_role("button", name="Siguiente robot").click()
            assert where() == ["RED", "1"], where()
            page.get_by_role("button", name="Robot anterior").click()
            assert where() == ["BLUE", "2"], where()
            page.locator(".nav-dot").nth(1).click()
            assert where() == ["RED", "2"], where()
            page.keyboard.press("ArrowLeft")
            assert where() == ["RED", "1"], where()
            page.get_by_role("button", name="Reportar ISSUE").click()
            page.wait_for_selector(".sheet")
            swipe(320, 80)
            assert where() == ["RED", "1"], "a swipe over the open sheet changed robot"
            assert not errors, errors
            browser.close()
        print("PASS: swipe, arrows, station buttons and keys move robot to robot in a circle")
    finally:
        proc.terminate()
        proc.wait()
