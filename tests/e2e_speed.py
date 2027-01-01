"""Checklist marks feel instant on slow Wi-Fi: the tap shows before the server answers, rapid taps
are queued (none dropped), a 409 from another device is retried, and the monitor follows."""
import json
import os
import socket
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent


with socket.socket() as sock:
    sock.bind(("127.0.0.1", 0))
    PORT = sock.getsockname()[1]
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

        state["event"] = act("create", name="Regional Demo (DEMO)", season="2026-2027 BIOBUZZ", timezone="America/Monterrey")["event"]
        state["rev"] = 0
        keys = {role: act("user", name=name, role=role)["key"] for role, name in
                [("FTAA", "Ana"), ("HR", "Carlos"), ("VIEWER", "TV FIELD 1"), ("FIELD_SUPERVISOR", "Marco")]}
        act("field", name="FIELD 1")
        act("field", name="FIELD 2")
        snap = call(f"/api/v1/event/{state['event']}", key=fta)
        f1, f2 = snap["fields"][0]["id"], snap["fields"][1]["id"]
        ana = next(u for u in call("/api/v1/users", key=fta) if u["name"] == "Ana")["id"]
        act("delegate", field=f1, actor=ana)
        act("ownership", field=f1, action="CONFIRM_FTA")
        a1 = act("attempt", field=f1, label="Q12", teams=["70103", "70106", "70105", "70107"])["attempt"]
        act("attempt", field=f2, label="Q11", teams=["70101", "70102", None, "70104"])
        for item in ["cables", "hubs", "preload", "ds"]:
            act("check_item", field=f1, attempt=a1, station=0, item=item, state="OK")
        act("station_flag", field=f1, attempt=a1, station=1, flag="NOT_ARRIVED")
        act("station_issue", field=f1, attempt=a1, station=3, category="CSA", text="DS no ve al RC")

        # Long poll: an unchanged poll waits and answers the moment an action lands.
        import threading, gzip as _gzip
        def raw(path, key, extra=None):
            headers = {"Origin": BASE, "Authorization": f"Bearer {key}", **(extra or {})}
            try:
                with urlopen(Request(BASE + path, headers=headers), timeout=10) as r:
                    return r.status, {k.lower(): v for k, v in r.headers.items()}, r.read()
            except HTTPError as e:
                return e.code, {k.lower(): v for k, v in e.headers.items()}, b""
        snap0 = call(f"/api/v1/event/{state['event']}", key=fta)
        since = f"{snap0['revision']}:{snap0['external_revision']}"
        got = {}
        def waiter():
            t0 = time.time(); st, _, _ = raw(f"/api/v1/event/{state['event']}?since={since}&wait=3", fta)
            got["status"], got["t"] = st, time.time() - t0
        th = threading.Thread(target=waiter); th.start(); time.sleep(0.5)
        state["rev"] = snap0["revision"]
        act("check_item", key=keys["FTAA"], field=f1, attempt=a1, station=0, item="cables", state="NA")
        th.join()
        print(f"long poll woke by an action: {got['status']} after {got['t']*1000:.0f} ms (action at 500 ms)")
        assert got["status"] == 200 and got["t"] < 0.8, got
        snap1 = call(f"/api/v1/event/{state['event']}", key=fta)
        t0 = time.time(); st, _, _ = raw(f"/api/v1/event/{state['event']}?since={snap1['revision']}:{snap1['external_revision']}&wait=3", fta)
        t_idle = time.time() - t0
        print(f"long poll with no change: {st} after {t_idle:.2f} s")
        assert st == 304 and 2.8 < t_idle < 3.6, (st, t_idle)
        st, hdr, body = raw(f"/api/v1/event/{state['event']}", fta, {"Accept-Encoding": "gzip"})
        size = len(_gzip.decompress(body)) if hdr.get("content-encoding") == "gzip" else len(body)
        print(f"snapshot gzip: {hdr.get('content-encoding')} {len(body)} B (raw {size} B)")
        assert st == 200 and hdr.get("content-encoding") == "gzip" and len(body) < size / 3
        st, hdr, _ = raw("/icons/icon-512.png", fta, {"Accept-Encoding": "gzip"})
        assert st == 200 and "content-encoding" not in hdr, hdr  # images are not re-compressed

        errors = []
        with sync_playwright() as p:
            browser = p.chromium.launch()
            def page(key, path, size, name, latency=0):
                ctx = browser.new_context(locale="es-MX", viewport={"width": size[0], "height": size[1]})
                pg = ctx.new_page()
                if latency:
                    cdp = ctx.new_cdp_session(pg)
                    cdp.send("Network.emulateNetworkConditions", {"offline": False, "latency": latency, "downloadThroughput": -1, "uploadThroughput": -1})
                pg.on("console", lambda m, n=name: m.type == "error" and errors.append(f"{n}: {m.text}"))
                pg.on("pageerror", lambda e, n=name: errors.append(f"{n}: {e}"))
                pg.goto(f"{BASE}{path}#k={key}")
                pg.wait_for_timeout(1500)
                return pg
            LAT = 80  # ms per request, slow venue Wi-Fi
            mon = page(keys["VIEWER"], f"/monitor/{f1}", (1366, 768), "monitor", LAT)
            fs = page(keys["FIELD_SUPERVISOR"], "/fs", (390, 844), "fs", LAT)
            rows = fs.locator(".fscard").first.locator(".subrow")
            # 1) tap -> button green
            t0 = time.time(); rows.nth(0).locator(".b-ok").click()
            fs.locator(".fscard").first.locator(".subrow.ok").first.wait_for(timeout=3000)
            t_local = time.time() - t0
            mon.locator(".resetbar .steps i.ok").first.wait_for(timeout=5000)
            t_mon = time.time() - t0
            print(f"tap -> visible on phone: {t_local*1000:.0f} ms ; on monitor: {t_mon*1000:.0f} ms (latency {LAT} ms)")
            # 2) rapid taps B..E plus a concurrent change from another device (forces 409)
            for i in range(1, 5):
                rows.nth(i).locator(".b-ok").click(no_wait_after=True)
                if i == 2:
                    state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
                    act("check_item", key=keys["FTAA"], field=f1, attempt=a1, station=2, item="cables", state="OK")
            fs.wait_for_timeout(3000)
            snap = call(f"/api/v1/event/{state['event']}", key=fta)
            fr = next(f for f in snap["fields"] if f["id"] == f1)["current"]["field_reset"]
            states = [i["state"] for i in fr["items"]]
            print("server reset states after rapid taps:", states, "complete:", fr["complete"])
            ui_ok = fs.locator(".fscard").first.locator(".subrow.ok").count()
            print("phone shows OK rows:", ui_ok)
            mon_ok = mon.locator(".resetbar .steps i.ok").count()
            print("monitor shows OK steps:", mon_ok)
            # 5) TV clock: one step per second even when nothing changes (it used to freeze, then jump)
            clock = mon.locator(".clock .t").first
            seen, last = [], None
            for _ in range(60):
                v = clock.text_content()
                if v != last:
                    seen.append(v); last = v
                mon.wait_for_timeout(100)
            to_s = lambda v: int(v.split(":")[0]) * 60 + int(v.split(":")[1])
            clock_steps = {to_s(b) - to_s(a) for a, b in zip(seen, seen[1:])}
            print(f"TV clock over 6 s: {len(seen)} values, steps {sorted(clock_steps)}")
            # 3) a big button (Handoff a HR) racing another device: must save on its own, no error
            tab = page(keys["FTAA"], "/t", (390, 844), "ftaa", LAT)
            raced = {"done": False}
            def race(route):
                if not raced["done"]:
                    raced["done"] = True
                    state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
                    act("check_item", key=keys["FTAA"], field=f1, attempt=a1, station=2, item="hubs", state="OK")
                route.continue_()
            if tab.get_by_text("‹ Estaciones").count():
                tab.get_by_text("‹ Estaciones").first.click()  # the phone opens on the long checklist
            tab.route("**/api/v1/action", race)
            t0 = time.time(); tab.get_by_role("button", name="Handoff a HR").click()
            owner = None
            for _ in range(40):
                owner = next(f for f in call(f"/api/v1/event/{state['event']}", key=fta)["fields"] if f["id"] == f1)["owner"]
                if owner == "HEAD_REFEREE":
                    break
                tab.wait_for_timeout(100)  # lets Playwright serve the routed retry
            t_handoff = time.time() - t0
            toast_err = tab.locator(".toast.err").count() and tab.locator(".toast.err").is_visible()
            print(f"handoff with a concurrent change: owner={owner} in {t_handoff*1000:.0f} ms, raced={raced['done']}, error toast={bool(toast_err)}")
            # 4) a locked phone / hidden tab: timers frozen; coming back must refresh at once
            ctx = browser.new_context(locale="es-MX", viewport={"width": 1366, "height": 768})
            ctx.add_init_script("window.__realSetInterval = window.setInterval; window.setInterval = () => 0;")
            frozen = ctx.new_page()
            frozen.goto(f"{BASE}/monitor/{f1}#k={keys['VIEWER']}")
            frozen.get_by_text("HR TIENE EL FIELD").first.wait_for(timeout=5000)
            state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
            act("ownership", key=keys["HR"], field=f1, attempt=a1, action="ROBOTS_RELEASED")
            frozen.wait_for_timeout(1500)
            stale_still = frozen.get_by_text("HR TIENE EL FIELD").count() > 0
            t0 = time.time(); frozen.evaluate("window.dispatchEvent(new Event('focus'))")
            frozen.get_by_text("HR TIENE EL FIELD").first.wait_for(state="detached", timeout=3000)
            t_wake = time.time() - t0
            print(f"frozen page still old before wake: {stale_still}; refreshed {t_wake*1000:.0f} ms after coming back")
            browser.close()
        print("errors:", errors or "none")
        real_errors = [e for e in errors if "409 (Conflict)" not in e]  # the handled retry logs a 409
        assert t_local < 0.25, t_local
        assert clock_steps == {1} and len(seen) >= 5, (seen, clock_steps)
        assert stale_still and t_wake < 1.0, (stale_still, t_wake)
        assert raced["done"] and owner == "HEAD_REFEREE" and not toast_err, (owner, toast_err)
        assert states == ["OK"] * 5 and ui_ok == 5 and mon_ok == 5 and not real_errors, (states, ui_ok, mon_ok, real_errors)
        print("PASS")
    finally:
        proc.terminate()
        proc.wait(timeout=5)
