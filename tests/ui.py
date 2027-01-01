#!/usr/bin/env python3
"""End-to-end UI tests and screenshot capture for FTC FieldOps (API v2.2)."""

import argparse
import json
import socket
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parent.parent
SHOTS_DIR = ROOT / "tests" / "screenshots"

KEYS = {
    "fta": "fta" + "0" * 61,
    "ftaa": "ftaa" + "1" * 60,
    "fs": "fs" + "2" * 62,
    "hr": "hr" + "3" * 62,
    "viewer": "viewer" + "4" * 58,
}


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def start_mock(port: int, state: str = "pending", freeze: bool = False):
    cmd = [sys.executable, str(ROOT / "tests" / "mock_server.py"), "--port", str(port), "--state", state]
    if freeze:
        cmd.append("--freeze-time")
    proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    url = f"http://127.0.0.1:{port}"
    for _ in range(50):
        try:
            with urllib.request.urlopen(url + "/api/v1/health", timeout=0.5) as r:
                if r.status == 200:
                    return proc, url
        except Exception:
            time.sleep(0.1)
    raise RuntimeError("mock_server failed to start")


def set_scenario(url: str, name: str):
    req = urllib.request.Request(f"{url}/__scenario/{name}", data=b"{}", method="POST")
    with urllib.request.urlopen(req, timeout=2) as r:
        assert r.status == 200


def attach_error_collectors(page, errors: list):
    page.on("pageerror", lambda e: errors.append(f"pageerror: {e}"))
    page.on("console", lambda m: errors.append(f"console.{m.type}: {m.text}") if m.type == "error" else None)


def run_functional_suite(engine_name: str, engine):
    print(f"=== Running functional suite on {engine_name} ===", flush=True)
    port = free_port()
    proc, url = start_mock(port, state="pending", freeze=False)
    errors = []
    try:
        browser = engine.launch(headless=True)

        # The first visit is in the language of the browser; the choice and the URL win over it.
        for locale, button in (("en-US", "Sign in"), ("es-419", "Entrar"), ("fr-FR", "Sign in")):
            first_ctx = browser.new_context(locale=locale)
            first = first_ctx.new_page()
            first.goto(url)
            expect(first.get_by_role("button", name=button)).to_be_visible()
            first_ctx.close()

        # Language choice updates the 390px login and survives reload.
        lang_ctx = browser.new_context(locale="es-MX", viewport={"width": 390, "height": 844})
        login = lang_ctx.new_page()
        attach_error_collectors(login, errors)
        login.goto(url)
        expect(login.get_by_role("button", name="Entrar")).to_be_visible()
        login.get_by_role("button", name="EN", exact=True).click(timeout=3000)
        expect(login.get_by_role("button", name="Sign in")).to_be_visible()
        expect(login.get_by_label("Access key")).to_be_visible()
        login.reload()
        expect(login.get_by_role("button", name="Sign in")).to_be_visible()
        assert login.evaluate("document.documentElement.scrollWidth <= innerWidth")
        login.goto(f"{url}/?lang=es")
        expect(login.get_by_role("button", name="Entrar")).to_be_visible()

        login.goto(f"{url}/?lang=en#k={KEYS['hr']}")
        expect(login.get_by_role("button", name="EN", exact=True)).to_have_attribute("aria-pressed", "true")
        expect(login.get_by_role("button", name="Full screen")).to_be_visible()
        assert login.evaluate("""() => document.documentElement.scrollWidth <= innerWidth &&
            [...document.querySelectorAll('button')].every(b => b.scrollWidth <= b.clientWidth)""")
        login.get_by_role("button", name="ES", exact=True).click()
        expect(login.get_by_role("button", name="Pantalla completa")).to_be_visible()
        assert not errors, f"Console/CSP/page errors while switching languages: {errors}"
        login.goto(f"{url}/?lang=en#k={KEYS['fta']}")
        expect(login.get_by_role("button", name="Settings")).to_be_visible()
        expect(login.get_by_role("button", name="EN", exact=True)).to_be_in_viewport()
        assert login.evaluate("document.documentElement.scrollWidth <= innerWidth")
        # Server texts (default checklists) follow the language; edited or free text does not change.
        login.goto(f"{url}/fs?lang=en#k={KEYS['fs']}")
        expect(login.get_by_text("A · 4 POLLEN on each FLOWER").first).to_be_visible(timeout=5000)
        expect(login.get_by_text("A · 4 POLLEN en cada FLOWER")).to_have_count(0)
        login.goto(f"{url}/t?lang=en#k={KEYS['ftaa']}")
        expect(login.get_by_text("Control and Expansion Hub LEDs").first).to_be_visible(timeout=5000)
        lang_ctx.close()

        # Server updated while pages are open: people get a reload button, monitors reload alone.
        upd_ctx = browser.new_context(locale="es-MX", viewport={"width": 390, "height": 844})
        upd = upd_ctx.new_page()
        attach_error_collectors(upd, errors)
        upd.goto(f"{url}/?lang=es#k={KEYS['fta']}")
        expect(upd.get_by_role("button", name="Ajustes")).to_be_visible(timeout=5000)
        expect(upd.locator(".update-bar")).to_have_count(0)
        # A Nexus queue left behind (Q8 while FTC Live is at Q12): the FTA is told; the delay
        # (actual vs published schedule) stays.
        expect(upd.get_by_text("+4 min de retraso (Nexus)").first).to_be_attached(timeout=5000)
        urllib.request.urlopen(urllib.request.Request(f"{url}/__nexus_queue/Qualification_8", data=b"{}", method="POST"), timeout=3)
        expect(upd.get_by_text("Nexus · fila desfasada: está en Q8 y FTC Live ya va en Q12.", exact=False).first).to_be_attached(timeout=8000)
        expect(upd.get_by_text("+4 min de retraso (Nexus)").first).to_be_attached()
        # A source problem (here Nexus in ERROR) is spelled out; its old queue no longer counts.
        urllib.request.urlopen(urllib.request.Request(f"{url}/__nexus_problem", data=b"{}", method="POST"), timeout=3)
        expect(upd.get_by_text("Nexus · ERROR: La fuente rechazó la autorización HTTP.").first).to_be_attached(timeout=8000)
        expect(upd.get_by_text("fila desfasada", exact=False)).to_have_count(0)
        urllib.request.urlopen(urllib.request.Request(f"{url}/__build/mock-2", data=b"{}", method="POST"), timeout=3)
        expect(upd.get_by_text("Hay una versión nueva de FTC FieldOps.")).to_be_visible(timeout=8000)
        upd.get_by_role("button", name="Recargar").click()
        expect(upd.get_by_role("button", name="Ajustes")).to_be_visible(timeout=5000)
        upd.wait_for_timeout(1500)
        expect(upd.locator(".update-bar")).to_have_count(0)
        tv = upd_ctx.new_page()
        attach_error_collectors(tv, errors)
        tv.goto(f"{url}/monitor/f1#k={KEYS['viewer']}")
        expect(tv.get_by_text("Q12")).to_be_visible(timeout=5000)
        urllib.request.urlopen(urllib.request.Request(f"{url}/__build/mock-3", data=b"{}", method="POST"), timeout=3)
        expect(tv.locator(".update-bar")).to_be_visible(timeout=8000)
        expect(tv.locator(".update-bar")).to_have_count(0, timeout=8000)  # reloaded by itself
        expect(tv.get_by_text("Q12")).to_be_visible(timeout=5000)
        upd_ctx.close()

        # 1. Monitor context (VIEWER via #k=) + DEMO badge visible
        mon_ctx = browser.new_context(locale="es-MX", viewport={"width": 1920, "height": 1080})
        mon = mon_ctx.new_page()
        attach_error_collectors(mon, errors)
        mon.goto(f"{url}/monitor/f1#k={KEYS['viewer']}")
        expect(mon.get_by_text("Q12")).to_be_visible(timeout=5000)
        expect(mon.locator(".mon-top .demo")).to_have_text("DEMO")
        assert "#k=" not in mon.url, f"Hash not stripped: {mon.url}"
        assert mon.evaluate("localStorage.getItem('fta.key')") == KEYS["viewer"]

        # 1b. FTAA with incomplete session_check opens long checklist first
        set_scenario(url, "session_open")
        sess_ctx = browser.new_context(locale="es-MX", viewport={"width": 820, "height": 1180})
        sess_pg = sess_ctx.new_page()
        attach_error_collectors(sess_pg, errors)
        sess_pg.goto(f"{url}/#k={KEYS['ftaa']}")
        expect(sess_pg).to_have_url(f"{url}/t", timeout=5000)
        expect(sess_pg.get_by_text("Sin mantenimiento pendiente")).to_be_visible(timeout=3000)
        sess_pg.get_by_role("button", name="‹ Estaciones").click()
        expect(sess_pg.get_by_text("70105")).to_be_visible(timeout=3000)
        sess_ctx.close()
        set_scenario(url, "pending")

        # 2. Tablet FTAA context (#k= routes to /t)
        tab_ctx = browser.new_context(locale="es-MX", viewport={"width": 820, "height": 1180})
        tab = tab_ctx.new_page()
        attach_error_collectors(tab, errors)
        tab.goto(f"{url}/#k={KEYS['ftaa']}")
        expect(tab).to_have_url(f"{url}/t", timeout=5000)
        expect(tab.get_by_text("70105")).to_be_visible()

        # Check touch targets >= 48px on tablet
        small_btns = tab.evaluate("""() => {
            return [...document.querySelectorAll('button')].filter(b => {
                const r = b.getBoundingClientRect();
                return r.width > 0 && r.height > 0 && r.height < 48;
            }).map(b => ({text: b.textContent.trim(), h: b.getBoundingClientRect().height}));
        }""")
        assert not small_btns, f"Buttons < 48px on tablet: {small_btns}"

        # Tablet opens BLUE 1 (70105) and marks remaining 3 items OK -> monitor reflects LISTO in <= 2s
        tab.get_by_text("70105").click()
        expect(tab.get_by_text("LEDs Control y Expansion Hub")).to_be_visible()
        # Mark LEDs, Precarga, DS Readiness OK
        for item_label in ["LEDs Control y Expansion Hub", "Precarga", "DS Readiness"]:
            row = tab.locator(".row", has_text=item_label)
            row.get_by_role("button", name="OK", exact=True).click()
            expect(row).to_have_class(re_class("ok"), timeout=3000)

        # Monitor in other context must reflect BLUE 1 LISTO within 2s
        blue1_mon = mon.locator(".st", has_text="70105")
        expect(blue1_mon.get_by_text("LISTO")).to_be_visible(timeout=2000)

        # 3. NOT_ARRIVED toggle from tablet -> monitor reflects NO HA LLEGADO
        tab.get_by_role("button", name="Robot no ha llegado").click()
        expect(blue1_mon.get_by_text("NO HA LLEGADO")).to_be_visible(timeout=2000)
        tab.get_by_role("button", name="Ya llegó el robot").click()
        expect(blue1_mon.get_by_text("LISTO")).to_be_visible(timeout=2000)

        # 4. ISSUE with category from tablet -> monitor shows ISSUE with category
        tab.get_by_role("button", name="Reportar ISSUE").click()
        tab.locator(".itype", has_text="Eléctrico / corto").click()
        tab.get_by_label("Descripción del issue").fill("Cable suelto en batería")
        tab.get_by_role("button", name="Reportar ISSUE · Eléctrico / corto").click()
        expect(blue1_mon).to_have_class(re_class("issue"), timeout=2500)
        expect(blue1_mon.get_by_text("Eléctrico / corto · Cable suelto en batería")).to_be_visible(timeout=2500)

        # 5. Field Supervisor "Todo OK" -> monitor reset bar turns green
        fs_ctx = browser.new_context(locale="es-MX", viewport={"width": 820, "height": 1180})
        fs = fs_ctx.new_page()
        attach_error_collectors(fs, errors)
        fs.goto(f"{url}/#k={KEYS['fs']}")
        expect(fs).to_have_url(f"{url}/fs", timeout=5000)
        f1_card = fs.locator(".fscard", has_text="FIELD 1")
        f1_card.get_by_role("button", name="Todo OK").click()
        expect(mon.locator(".resetbar.yes")).to_be_visible(timeout=2500)

        # 6. FTA HANDOFF confirm modal (409 OTHER_FIELD_IN_MATCH)
        fta_ctx = browser.new_context(locale="es-MX", viewport={"width": 1920, "height": 1080})
        fta = fta_ctx.new_page()
        attach_error_collectors(fta, errors)
        fta.goto(f"{url}/#k={KEYS['fta']}")
        expect(fta.get_by_text("FIELD 1", exact=True)).to_be_visible(timeout=5000)
        f1_col = fta.locator(".fcol", has_text="FIELD 1")
        f1_col.get_by_role("button", name="Handoff hecho").click()
        expect(fta.get_by_text("FIELD 2 sigue en MATCH")).to_be_visible(timeout=3000)
        fta.get_by_role("button", name="Sí, registrar handoff").click()
        expect(f1_col.get_by_text("HR tiene el FIELD")).to_be_visible(timeout=3000)

        # Check QR <img> (blob URL) loads cleanly in Personas y QR tab (no CSP errors!)
        fta.get_by_role("button", name="Personas y QR").click()
        expect(fta.locator(".qr img")).to_be_visible(timeout=3000)
        assert fta.locator(".qr img").get_attribute("src").startswith("blob:")

        # 7. STALE when mock server stops (> 5 s)
        proc.terminate()
        proc.wait(timeout=5)
        proc = None
        expect(mon.locator(".banner.stale")).to_be_visible(timeout=8000)
        expect(mon.get_by_text("SIN CONEXIÓN · dato de hace")).to_be_visible(timeout=2000)

        browser.close()
        # Filter out expected network-failed console errors only AFTER server was killed?
        # Wait: fetch() failure when server stops does not emit pageerror; console error on net::ERR_CONNECTION_REFUSED is expected during STALE test.
        non_stale_errors = [e for e in errors if "ERR_CONNECTION_REFUSED" not in e and "Failed to load resource" not in e and "Load failed" not in e]
        assert not non_stale_errors, f"Console/CSP/page errors in {engine_name}: {non_stale_errors}"
        print(f"PASS [{engine_name}]: all functional checks passed, zero CSP/JS errors.", flush=True)
    finally:
        if proc:
            proc.terminate()
            proc.wait(timeout=5)


def re_class(cls: str):
    import re
    return re.compile(rf"(^|\s){re.escape(cls)}(\s|$)")


def capture_all_screenshots():
    print("=== Capturing 17 screenshots at mockup device sizes ===", flush=True)
    SHOTS_DIR.mkdir(parents=True, exist_ok=True)
    port = free_port()
    proc, url = start_mock(port, state="pending", freeze=True)
    errors = []
    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)

            def snap(name: str, vp: tuple, fn):
                ctx = browser.new_context(locale="es-MX", viewport={"width": vp[0], "height": vp[1]})
                page = ctx.new_page()
                attach_error_collectors(page, errors)
                fn(page)
                page.wait_for_timeout(200)
                page.screenshot(path=str(SHOTS_DIR / f"{name}.png"))
                ctx.close()
                print(f"  saved {name}.png", flush=True)

            # 01-m-pending
            set_scenario(url, "pending")
            snap("01-m-pending", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/monitor/f1#k={KEYS['viewer']}"),
                expect(pg.get_by_text("Q12")).to_be_visible()
            ))

            # 03-m-ready
            set_scenario(url, "ready")
            snap("03-m-ready", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/monitor/f1#k={KEYS['viewer']}"),
                expect(pg.get_by_text("LISTO PARA HANDOFF")).to_be_visible()
            ))

            # 04-m-match
            set_scenario(url, "pending")
            snap("04-m-match", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/monitor/f2#k={KEYS['viewer']}"),
                expect(pg.get_by_text("TELEOP")).to_be_visible()
            ))

            # 05-m-stale
            set_scenario(url, "pending")
            def do_stale(pg):
                pg.goto(f"{url}/monitor/f1#k={KEYS['viewer']}")
                expect(pg.get_by_text("Q12")).to_be_visible()
                set_scenario(url, "stale")
                expect(pg.locator(".banner.stale")).to_be_visible(timeout=8000)
            snap("05-m-stale", (1920, 1080), do_stale)

            # 06-t-grid
            set_scenario(url, "pending")
            snap("06-t-grid", (820, 1180), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['ftaa']}"),
                expect(pg.get_by_text("70105")).to_be_visible()
            ))

            # 07-t-station
            snap("07-t-station", (820, 1180), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['ftaa']}"),
                expect(pg.get_by_text("70105")).to_be_visible(),
                pg.get_by_text("70105").click(),
                expect(pg.get_by_text("LEDs Control y Expansion Hub")).to_be_visible()
            ))

            # 08-t-detail
            snap("08-t-detail", (820, 1180), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['ftaa']}"),
                pg.get_by_text("70105").click(),
                pg.locator(".row", has_text="LEDs Control y Expansion Hub").get_by_role("button", name="+ Detalles").click(),
                expect(pg.get_by_text("Verde fijo con parpadeos azules")).to_be_visible()
            ))

            # 09-t-issue
            snap("09-t-issue", (820, 1180), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['ftaa']}"),
                pg.get_by_text("70107").click(),
                pg.get_by_role("button", name="Reportar ISSUE").click(),
                pg.get_by_label("Descripción del issue").fill("DS no ve al RC"),
                expect(pg.get_by_text("¿Qué tipo de issue es?")).to_be_visible()
            ))

            # 10-fs-home
            set_scenario(url, "fs_home")
            snap("10-fs-home", (820, 1180), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['fs']}"),
                expect(pg.get_by_text("FIELD 1")).to_be_visible()
            ))

            # 11-fs-long
            set_scenario(url, "session_open")
            snap("11-fs-long", (820, 1180), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['fs']}"),
                pg.get_by_role("button", name="Checklist largo").click(),
                expect(pg.get_by_text("Sin mantenimiento pendiente")).to_be_visible()
            ))
            set_scenario(url, "pending")

            # 12-p-hr
            snap("12-p-hr", (390, 844), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['hr']}"),
                expect(pg.get_by_text("Head Referee")).to_be_visible()
            ))

            # 13-p-login
            snap("13-p-login", (390, 844), lambda pg: (
                pg.goto(f"{url}/"),
                expect(pg.get_by_text("Escanea el QR que te dio el FTA.")).to_be_visible()
            ))

            # 14-f-main
            snap("14-f-main", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['fta']}"),
                expect(pg.get_by_text("Scratchpad")).to_be_visible()
            ))

            # 15-f-confirm
            snap("15-f-confirm", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['fta']}"),
                expect(pg.get_by_text("Scratchpad")).to_be_visible(),
                pg.locator(".fcol", has_text="FIELD 1").get_by_role("button", name="Handoff hecho").click(),
                expect(pg.get_by_text("FIELD 2 sigue en MATCH")).to_be_visible()
            ))

            # 16-f-settings
            snap("16-f-settings", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['fta']}"),
                pg.get_by_role("button", name="Ajustes").click(),
                expect(pg.get_by_text("Horario de respaldo")).to_be_visible()
            ))

            # 17-f-admin
            snap("17-f-admin", (1920, 1080), lambda pg: (
                pg.goto(f"{url}/#k={KEYS['fta']}"),
                pg.get_by_role("button", name="Personas y QR").click(),
                expect(pg.locator(".qr img")).to_be_visible()
            ))

            browser.close()
        non_stale = [e for e in errors if "503" not in e and "Failed to load resource" not in e]
        assert not non_stale, f"Errors during screenshots: {non_stale}"
        print("PASS: 17 screenshots captured with zero CSP/JS errors.", flush=True)
    finally:
        proc.terminate()
        proc.wait(timeout=5)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--no-screenshots", action="store_true")
    parser.add_argument("--only-screenshots", action="store_true")
    args = parser.parse_args()

    if not args.only_screenshots:
        with sync_playwright() as p:
            run_functional_suite("chromium", p.chromium)
            if Path(p.webkit.executable_path).exists():
                run_functional_suite("webkit", p.webkit)
            else:
                print("SKIP [webkit]: executable not installed.", flush=True)

    if not args.no_screenshots:
        capture_all_screenshots()


if __name__ == "__main__":
    main()
