#!/usr/bin/env python3
"""Exercise the built, serverless demo under a GitHub Pages-style subpath."""

import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
from threading import Thread
import time

from playwright.sync_api import expect, sync_playwright


ROOT = Path(__file__).resolve().parents[1]
SHOTS = ROOT / "tests" / "screenshots"
PREFIX = "/ftc-fieldops/"


class StaticSite(SimpleHTTPRequestHandler):
    def translate_path(self, path):
        if not path.startswith(PREFIX):
            return str(Path(self.directory) / ".outside-demo")
        return super().translate_path("/" + path.removeprefix(PREFIX))

    def log_message(self, *_):
        pass


def run(browser, url):
    errors = []
    outside = []

    def open_page(width, height, locale, query=""):
        context = browser.new_context(viewport={"width": width, "height": height}, locale=locale)
        page = context.new_page()
        page.set_default_timeout(5000)

        def restrict(route):
            if route.request.url.startswith(url):
                route.continue_()
            else:
                outside.append(route.request.url)
                route.abort()

        page.route("**/*", restrict)
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.on("console", lambda msg: errors.append(msg.text) if msg.type == "error" else None)
        page.goto(url + query)
        return page

    desktop = open_page(1440, 900, "es-MX", "?lang=en")
    ftaa = desktop.frame_locator('iframe[data-role="FTAA"]')
    hr = desktop.frame_locator('iframe[data-role="HR"]')
    fta = desktop.frame_locator('iframe[data-role="FTA"]')
    expect(hr.locator(".fb")).to_contain_text("FTA has the FIELD")
    expect(fta.locator(".own-strip")).to_contain_text("FTA has the FIELD")
    pending = ftaa.locator(".tile.pending").filter(has_text="BLUE 2")
    expect(pending).to_be_visible()
    desktop.screenshot(path=SHOTS / "demo-1440x900.png")

    pending.click()
    ftaa.locator(".row:not(.ok) .b-ok").click()
    ftaa.get_by_role("button", name="‹ Stations").click()
    expect(ftaa.locator(".tile.ready").filter(has_text="BLUE 2")).to_be_visible()
    ftaa.locator(".handoff-btn").click()
    start = time.monotonic()
    expect(hr.locator(".fb")).to_contain_text("HR has the FIELD", timeout=2000)
    expect(fta.locator(".own-strip")).to_contain_text("HR has the FIELD", timeout=2000)
    assert time.monotonic() - start < 2, "handoff took over 2 s"

    desktop.get_by_role("button", name="ES", exact=True).click()
    expect(desktop.locator("html")).to_have_attribute("lang", "es")
    expect(hr.locator(".fb")).to_contain_text("HR tiene el FIELD")
    expect(fta.locator(".own-strip")).to_contain_text("HR tiene el FIELD")
    expect(ftaa.locator("html")).to_have_attribute("lang", "es")
    hr.get_by_role("button", name=re.compile("MATCH terminado")).click()
    start = time.monotonic()
    expect(fta.locator(".own-strip.ready")).to_contain_text("Listo para handoff", timeout=2000)
    expect(ftaa.locator(".handoff-btn")).to_be_visible(timeout=2000)
    assert time.monotonic() - start < 2, "release took over 2 s"
    assert desktop.evaluate("""async () => {
      const api = (route, key, body, since) => demoRequest({ route, key, body, since, wait: 0 });
      const event = 'event/fieldops-demo';
      const snap = await (await api(event, 'operator')).json();
      const good = { kind: 'scratch', event: snap.id, revision: snap.revision,
        request_id: 'demo-test-repeat', data: { text: 'Synthetic test' } };
      const first = await api('action', 'operator', good);
      const repeated = await api('action', 'operator', good);
      const unavailable = await api('qr/person-1', 'operator');
      return (await api('session', 'invalid')).status === 401
        && (await api('event/other', 'person-1')).status === 403
        && (await api('cycle/fieldops-demo', 'person-1')).status === 403
        && (await api(event, 'operator', null, snap.revision + ':1')).status === 200
        && (await api(event, 'operator', null, (snap.revision + 1) + ':1')).status === 304
        && first.status === 200 && repeated.status === 200 && (await first.text()) === (await repeated.text())
        && unavailable.status === 403 && (await unavailable.json()).error === 'No disponible en la demo web';
    }""")
    desktop.get_by_role("button", name="Empezar de nuevo").click()
    expect(ftaa.locator(".tile.pending").filter(has_text="BLUE 2")).to_be_visible()
    assert desktop.evaluate("window.localStorage.length === 0 && !document.cookie")

    phone = open_page(390, 844, "es-MX")
    expect(phone.locator("html")).to_have_attribute("lang", "es")
    expect(phone.locator('iframe[data-role="FTAA"]')).to_be_visible()
    expect(phone.locator('iframe[data-role="HR"]')).to_be_hidden()
    assert phone.evaluate("document.documentElement.scrollWidth === innerWidth")
    phone.screenshot(path=SHOTS / "demo-390x844.png")
    phone.get_by_role("button", name="Head Referee", exact=True).click()
    expect(phone.locator('iframe[data-role="FTAA"]')).to_be_hidden()
    expect(phone.frame_locator('iframe[data-role="HR"]').locator(".fb")).to_be_visible()
    phone.get_by_role("button", name="FTA", exact=True).click()
    expect(phone.frame_locator('iframe[data-role="FTA"]').locator(".own-strip")).to_be_visible()
    assert phone.evaluate("document.documentElement.scrollWidth === innerWidth")
    assert not outside, outside
    assert not errors, errors
    print("PASS: subpath, offline requests, handoff and release under 2 s, language, restart and 390 px layout")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("site", nargs="?", type=Path, default=ROOT / "target" / "demo-site")
    args = parser.parse_args()
    assert (args.site / "index.html").is_file(), "Build the demo with tools/build_demo.py first"
    SHOTS.mkdir(exist_ok=True)
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(StaticSite, directory=str(args.site))) as server:
        worker = Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                run(browser, f"http://127.0.0.1:{server.server_port}{PREFIX}")
        finally:
            server.shutdown()
            worker.join()


if __name__ == "__main__":
    main()
