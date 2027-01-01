"""UI against the real release binary (not the mock): every role renders, no console/CSP errors,
FTAA marks propagate to the monitor in <= 2 s. Screenshots go to tests/screenshots/real/."""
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
SHOTS = ROOT / "tests" / "screenshots" / "real"
SHOTS.mkdir(parents=True, exist_ok=True)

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
        tv2 = act("user", name="TV FIELD 2", role="VIEWER")["key"]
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

        errors = []
        with sync_playwright() as p:
            browser = p.chromium.launch()

            def page(key, path, size, name):
                ctx = browser.new_context(locale="es-MX", viewport={"width": size[0], "height": size[1]})
                pg = ctx.new_page()
                pg.on("console", lambda m, n=name: m.type == "error" and errors.append(f"{n}: {m.text}"))
                pg.on("pageerror", lambda e, n=name: errors.append(f"{n}: {e}"))
                pg.goto(f"{BASE}{path}#k={key}")
                pg.wait_for_timeout(1500)
                return pg

            mon = page(keys["VIEWER"], f"/monitor/{f1}", (1920, 1080), "monitor")
            mon.screenshot(path=str(SHOTS / "monitor-f1.png"))
            # A TV opened from its QR lands on /monitor and must show the FIELD in its name.
            tv = page(tv2, "/monitor", (1366, 768), "tv2")
            shown = tv.locator(".mon-top .field").inner_text()
            assert shown == "FIELD 2", f"TV FIELD 2 showed {shown!r}"
            print("TV FIELD 2 on /monitor shows:", shown)
            tab = page(keys["FTAA"], "/t", (820, 1180), "ftaa")
            tab.screenshot(path=str(SHOTS / "ftaa-grid.png"))
            fs = page(keys["FIELD_SUPERVISOR"], "/fs", (820, 1180), "fs")
            fs.screenshot(path=str(SHOTS / "fs.png"))
            hr = page(keys["HR"], "/monitor", (390, 844), "hr")
            hr.screenshot(path=str(SHOTS / "hr.png"))
            ftav = page(fta, "/", (1920, 1080), "fta")
            ftav.screenshot(path=str(SHOTS / "fta.png"))

            # propagation: mark via API as the FTAA, the monitor must show it within 2 s
            before = mon.inner_text("body")
            t0 = time.time()
            for item in ["cables", "hubs", "preload", "ds"]:
                act("check_item", key=keys["FTAA"], field=f1, attempt=a1, station=2, item=item, state="OK")
            seen = False
            while time.time() - t0 < 2.0:
                txt = mon.inner_text("body")
                if txt != before and "LEDs Control" not in txt.split("BLUE 1")[1].split("BLUE 2")[0]:
                    seen = True
                    break
                mon.wait_for_timeout(100)
            mon.screenshot(path=str(SHOTS / "monitor-f1-after.png"))
            # The FTAA can mark the Field Reset A-E from the tablet when the Field Supervisor is not around.
            if tab.get_by_text("‹ Estaciones").count():
                tab.get_by_text("‹ Estaciones").first.click()  # the tablet opens on the long checklist
            tab.locator(".fscard .parent .b-ok").click()
            mon.locator(".resetbar.yes").wait_for(timeout=3000)
            print("FTAA reset A-E -> monitor:", mon.locator(".resetbar").inner_text().split("\n")[0])
            # The FTAA hands the FIELD to the HR from the tablet; the monitor banner follows.
            tab.get_by_role("button", name="Handoff a HR").click()
            mon.locator(".banner.hr").wait_for(timeout=3000)
            print("FTAA handoff -> monitor:", mon.locator(".banner").inner_text().split("\n")[0])
            owner = lambda: next(f for f in call(f"/api/v1/event/{state['event']}", key=fta)["fields"] if f["id"] == f1)["owner"]
            def wait_owner(want):
                for _ in range(30):
                    if owner() == want:
                        return True
                    time.sleep(0.1)
                return False
            # HR: one button, "MATCH terminado · ya pueden recoger robots", gives the FIELD back.
            hr.locator(".release-btn").first.click()
            assert wait_owner("FTA"), owner()
            print("HR 'MATCH terminado' -> owner FTA")
            # Override: handoff again, then the FTAA takes the FIELD back without the HR.
            tab.get_by_role("button", name="Handoff a HR").click()
            assert wait_owner("HEAD_REFEREE"), owner()
            tab.once("dialog", lambda d: d.accept())
            tab.get_by_role("button", name="Recuperar FIELD").click()
            assert wait_owner("FTA"), owner()
            print("FTAA override 'Recuperar FIELD' -> owner FTA")

            # FIELD problem from the FTAA phone: quick pick -> TV chip + FTA alert
            if tab.get_by_text("‹ Estaciones").count():
                tab.get_by_text("‹ Estaciones").first.click()
            tab.get_by_role("button", name="⚠ Problema de cancha").click()
            tab.get_by_role("button", name="Hive descalibrado").click()
            tab.get_by_role("button", name="Alta · Si no se arregla, no se puede jugar").click()
            tab.get_by_role("button", name="Reportar problema de cancha").click()
            tab.locator(".fp-note", has_text="Hive descalibrado").wait_for(timeout=4000)
            ftav.locator(".fp-row", has_text="Hive descalibrado").wait_for(timeout=4000)
            assert mon.get_by_text("Hive descalibrado").count() == 0, "the TV must not show FIELD problems"
            tab.locator(".prio-tag.high").first.wait_for(timeout=4000)
            ftav.locator(".pill", has_text="ALTA · Cancha: Hive descalibrado").first.wait_for(timeout=4000)
            ftav.locator(".fp-row .prio.low").first.click()  # the FTA reclassifies it
            tab.locator(".prio-tag.low").first.wait_for(timeout=4000)
            print("field problem -> FTAA note + FTA row, not on TV; priority ALTA -> BAJA by FTA")

            # Photo on that FIELD problem from the FTAA phone; FTA sees it; TV/HR cannot open it.
            from PIL import Image
            jpg = SHOTS / "issue-photo.jpg"
            Image.new("RGB", (3000, 2000), (200, 120, 30)).save(jpg, "JPEG", quality=90)
            tab.locator(".fp-note input[type=file]").first.set_input_files(str(jpg))
            ftav.locator(".fp-row img.thumb").first.wait_for(timeout=15000)
            size = ftav.locator(".fp-row img.thumb").first.evaluate("i => [i.naturalWidth, i.naturalHeight]")
            assert size == [2560, 1707], size  # long side 2560, not shrunk further
            snap = call(f"/api/v1/event/{state['event']}", key=fta)
            fp = next(i for f in snap["fields"] for i in f["issues"] if i["category"] == "FIELD_DAMAGE" and i.get("photos"))
            pid = fp["photos"][0]["id"]
            def status(path, key, body=None, ctype=None):
                headers = {"Authorization": f"Bearer {key}", "Origin": BASE}
                if ctype: headers["Content-Type"] = ctype
                try:
                    with urlopen(Request(BASE + path, data=body, headers=headers), timeout=10) as r:
                        return r.status
                except HTTPError as e:
                    return e.code
            photo_path = f"/api/v1/photo/{state['event']}/{pid}"
            assert status(photo_path, fta) == 200 and status(photo_path, keys["FTAA"]) == 200
            assert status(photo_path, keys["VIEWER"]) == 403 and status(photo_path, keys["HR"]) == 403
            assert status(f"/api/v1/photo/{state['event']}/..%2F..%2Fetc%2Fpasswd", fta) in (400, 404)
            assert status("/api/v1/photo", keys["FTAA"], b"not a jpeg", "image/jpeg") == 400
            assert status("/api/v1/photo", keys["HR"], jpg.read_bytes(), "image/jpeg") == 403
            assert status("/api/v1/photo", fta, b"\xff\xd8\xff" + b"0" * (13 * 1024 * 1024), "image/jpeg") == 413
            print("photo: FTAA uploaded 2560 px, FTA+FTAA open it, TV/HR 403, junk/oversize rejected")

            # FTA reports a team in the pits (with a photo); the FTAA sees it when the team plays.
            state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
            act("attempt", field=f2, label="P5", teams=["70108", "70102", None, "70104"])
            act("attempt", field=f2, label="P6", teams=["70101", "70102", None, "70104"])  # 70108 back to the pits
            snap = call(f"/api/v1/event/{state['event']}", key=fta)
            playing = {s["team"] for f in snap["fields"] for s in (f.get("current") or {}).get("stations", []) if s["team"]}
            pit_team = next(t for t in snap["teams"] if t not in playing)
            ftav.get_by_role("button", name="⚠ Reportar robot").click()
            ftav.get_by_label("Número de equipo").fill("70124")  # not in the event: nothing to pick
            assert ftav.locator(".team-btn").count() == 0
            ftav.get_by_label("Número de equipo").fill("")
            ftav.locator(".team-btn", has_text=pit_team).first.click()
            ftav.locator(".team-chosen", has_text=f"{pit_team} · en pits").wait_for(timeout=2000)
            ftav.locator(".itype", has_text="Reinspección").click()
            ftav.locator(".photo-hint", has_text="Recomendado para reinspección").wait_for(timeout=3000)
            ftav.locator(".itype", has_text="Eléctrico").click()
            assert ftav.locator(".photo-hint").count() == 0, "only reinspection suggests a photo"
            ftav.locator(".photo-pick input[type=file]").set_input_files(str(jpg))
            ftav.get_by_role("button", name="Reportar ISSUE · Eléctrico / corto").click()
            for _ in range(60):
                pit = call(f"/api/v1/event/{state['event']}", key=fta).get("pit_issues") or []
                if pit and pit[0].get("photos"):
                    break
                ftav.wait_for_timeout(200)
            assert pit and pit[0]["team"] == pit_team and pit[0]["photos"], pit
            state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
            act("attempt", field=f1, label="Q99", teams=[pit_team, "70109", "70110", "70111"])
            if tab.get_by_text("‹ Estaciones").count():
                tab.get_by_text("‹ Estaciones").first.click()
            tab.locator(".chip.warn", has_text="1 ISSUE antes").first.wait_for(timeout=5000)
            print(f"FTA picks {pit_team} from the event list (pits) -> FTAA history chip when it plays")
            ftav.get_by_role("button", name="Reporte", exact=True).click()
            ftav.locator(".issue-li", has_text=pit_team).filter(has_text="Pits").first.wait_for(timeout=5000)
            assert "[object" not in ftav.inner_text(".report"), "report lists must render as elements"
            ftav.get_by_role("button", name="FIELDs", exact=True).click()
            print("the pit ISSUE is in the FTA report")

            # One FTAA profile for both FIELDs: the phone picks FIELD 2 and swaps a practice fill-in.
            state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
            solo = act("user", name="FTAA", role="FTAA")["key"]
            solo_id = next(u for u in call("/api/v1/users", key=fta) if u["name"] == "FTAA")["id"]
            act("delegate", field=f1, actor=solo_id)
            act("delegate", field=f2, actor=solo_id)
            act("attempt", field=f2, label="P3", teams=["70112", "70113", "70114", "70115"])
            one = page(solo, "/t", (390, 844), "ftaa-solo")
            if one.get_by_text("‹ Estaciones").count():
                one.get_by_text("‹ Estaciones").first.click()
            one.locator(".field-pick button", has_text="FIELD 2").click()
            one.locator(".app-bar .title", has_text="FIELD 2").wait_for(timeout=3000)
            if one.get_by_text("‹ Estaciones").count():
                one.get_by_text("‹ Estaciones").first.click()
            one.locator(".tile").nth(1).click()
            one.get_by_role("button", name="Cambiar equipo (práctica) · 70113").click()
            one.get_by_label("Número de equipo nuevo").fill("70116")
            one.get_by_role("button", name="Cambiar", exact=True).click()
            for _ in range(30):
                snap = call(f"/api/v1/event/{state['event']}", key=fta)
                team = next(f for f in snap["fields"] if f["id"] == f2)["current"]["stations"][1]["team"]
                if team == "70116":
                    break
                time.sleep(0.1)
            assert team == "70116", team
            print("single FTAA on FIELD 2 swapped P3 RED 2 ->", team)
            one.get_by_text("FTC Live tenía 70113").first.wait_for(timeout=3000)
            print("station shows the fill-in (antes 70113)")

            # Field lesson: an FTAA created in People & QR had no FIELD; the tablet let them check
            # robots and the handoff failed with «Acción fuera de tu rol».
            def delegate_of(field_id):
                snap = call(f"/api/v1/event/{state['event']}", key=fta)
                return (next(f for f in snap["fields"] if f["id"] == field_id)["delegate"] or {}).get("name")

            state["rev"] = call(f"/api/v1/event/{state['event']}", key=fta)["revision"]
            nico = act("user", name="Nico", role="FTAA")
            mt = page(nico["key"], "/t", (390, 844), "ftaa-unassigned")
            mt.get_by_text("No tienes FIELD asignado.").wait_for(timeout=3000)
            assert mt.locator(".handoff-btn").count() == 0
            mt.screenshot(path=str(SHOTS / "ftaa-unassigned.png"))
            print("FTAA without a FIELD sees the notice, no handoff button")
            ftav.reload()  # Nico came from the API; the FTA page loads the people list on sign-in
            ftav.get_by_role("button", name="Personas y QR", exact=True).click()
            row = ftav.locator(".utable tr", has_text="Nico")
            row.get_by_text("sin FIELD: no puede hacer handoff").wait_for(timeout=3000)
            row.locator(".field-assign button", has_text="FIELD 1").click()
            for _ in range(30):
                if delegate_of(f1) == "Nico":
                    break
                time.sleep(0.1)
            assert delegate_of(f1) == "Nico", delegate_of(f1)
            ftav.locator(".admin").screenshot(path=str(SHOTS / "people-field-assign.png"))
            # The tablet polls: it leaves the notice for FIELD 1 (long checklist first, as on sign-in).
            mt.get_by_text("No tienes FIELD asignado.").wait_for(state="detached", timeout=5000)
            if mt.get_by_text("‹ Estaciones").count():
                mt.get_by_text("‹ Estaciones").first.click()
            mt.locator(".app-bar .title", has_text="FIELD 1").wait_for(timeout=3000)
            mt.locator(".handoff-btn").click()
            for _ in range(30):
                snap = call(f"/api/v1/event/{state['event']}", key=fta)
                if snap["fields"][0]["owner"] == "HEAD_REFEREE":
                    break
                time.sleep(0.1)
            assert snap["fields"][0]["owner"] == "HEAD_REFEREE", snap["fields"][0]["owner"]
            print("FTA assigned FIELD 1 to Nico in People & QR -> Nico's handoff works")

            # Creating an FTAA in People & QR assigns the FIELDs picked there and opens its QR.
            ftav.get_by_label("Nombre de la persona (opcional)").fill("Lu")
            form = ftav.locator(".admin-form")
            # Every FIELD has an FTAA: nothing is preselected and each button names who it replaces.
            assert form.locator(".seg button.on", has_text="FIELD").count() == 0
            form.locator(".seg button", has_text="FIELD 2 · reemplaza a FTAA").click()
            form.get_by_role("button", name="Crear y ver QR").click()
            ftav.locator(".qr-title", has_text="Lu").wait_for(timeout=5000)
            for _ in range(30):
                if delegate_of(f2) == "Lu":
                    break
                time.sleep(0.1)
            assert delegate_of(f2) == "Lu" and delegate_of(f1) == "Nico", (delegate_of(f1), delegate_of(f2))
            print("new FTAA Lu created with FIELD 2; its QR opens")
            browser.close()

        print("console/page errors:", errors or "none")
        print("propagation <= 2 s:", "PASS" if seen else "FAIL", f"({time.time() - t0:.2f}s)")
        assert not errors, errors
        assert seen, "monitor did not reflect FTAA marks within 2 s"
        print("PASS: UI renders every role against the real backend")
    finally:
        proc.terminate()
        proc.wait(timeout=5)
