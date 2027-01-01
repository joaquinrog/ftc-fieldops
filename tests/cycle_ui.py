#!/usr/bin/env python3
"""Pace of the cycle on the screens (mock server): only the FTA sees it."""

import csv
import json
import urllib.request
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from ui import KEYS, ROOT, attach_error_collectors, free_port, set_scenario, start_mock

SHOTS = ROOT / "tests" / "screenshots"
PARTS = ["REVIEW", "RESET", "ENTRY", "CHECKLIST", "START"]
TARGET = {"REVIEW": 79, "RESET": 96, "ENTRY": 137, "CHECKLIST": 77, "START": 29}


def request(url, path, body=None, key=None):
    headers = {"Authorization": f"Bearer {key}"} if key else {}
    data = json.dumps(body).encode() if body is not None else None
    with urllib.request.urlopen(urllib.request.Request(url + path, data, headers), timeout=3) as r:
        return json.load(r)


def now_of(url):
    import datetime as dt
    text = request(url, "/api/v1/event/evt_demo", key=KEYS["fta"])["server_time"]
    return int(dt.datetime.fromisoformat(text.replace("Z", "+00:00")).timestamp() * 1000)


def part(kind, state="PENDING", begin=None, end=None, over=None, times=0, row=0, reason=None, attempt="att_x"):
    """`over`: how late it ended (or is) in seconds; without it the limit is its target."""
    limit = None
    if begin is not None:
        limit = begin + TARGET[kind] * 1000 if over is None else end - over * 1000
    return {"part": kind, "state": state, "begin": begin, "end": end, "limit": limit, "target": TARGET[kind] * 1000,
            "times_today": times, "in_a_row": row, "reason": reason, "attempt": attempt, "field": 0}


def cycle(now, parts, **extra):
    base = {"mode": "TARGETS", "field": 0, "after": "Q8", "label": "Q9", "parts": parts, "began": now - 600_000,
            "started": None, "plan": 480_000, "due": now - 120_000, "estimate": now + 111_000, "missing": None,
            "reset_unmarked": False, "rest_until": None, "alarm": False, "restarted": False, "score_changed": False}
    return {**base, **extra}


def put(url, first, second=None, rows=(), usual=505_000):
    request(url, "/__cycle", {"now": 0, "usual_ms": usual, "rows": list(rows), "summary": None, "fields": [
        {"id": "f1", "name": "FIELD 1", "cycle": first}, {"id": "f2", "name": "FIELD 2", "cycle": second}]})


def q9(now):
    """Q9 of a real event at 12:46, as in the plan: nobody starts, and the review was very slow."""
    s = lambda seconds: now - seconds * 1000
    return cycle(now, [
        part("REVIEW", "DONE_LATE", s(442), s(213), 150, 6, 2, attempt="att_q8"),
        part("RESET", "DONE", s(213), s(152)), part("ENTRY", "DONE", s(213), s(126)),
        part("CHECKLIST", "DONE_LATE", s(236), s(96), 63, 7, 1), part("START", "LATE", s(96), None, times=6, row=1),
    ], missing="START", due=now - 231_000, estimate=now)


def run(browser, url, errors):
    def open_page(role, path="/", size=(1440, 900), lang="es"):
        ctx = browser.new_context(viewport={"width": size[0], "height": size[1]}, timezone_id="America/Mexico_City")
        page = ctx.new_page()
        attach_error_collectors(page, errors)
        page.goto(f"{url}{path}?lang={lang}#k={KEYS[role]}")
        return page

    fits = "document.documentElement.scrollWidth <= innerWidth"
    whole = "[...document.querySelectorAll('.pace *, .teams-in')].every(e => e.scrollWidth <= e.clientWidth + 1)"

    # The strip sits above the stations and names what is missing and whom to ask.
    now = now_of(url)
    put(url, q9(now))
    fta = open_page("fta")
    strip = fta.locator(".fcol").first.locator(".pace")
    expect(strip).to_be_visible(timeout=5000)
    assert strip.evaluate("e => !!(e.compareDocumentPosition(e.parentElement.querySelector('.strow')) & 4)"), "above the stations"
    assert strip.locator(".pace-part .n").all_inner_texts() == ["Revisión", "Reset", "Entrada", "Checklist", "Arranque"]
    cells = strip.locator(".pace-part").all_inner_texts()
    assert "3:49" in cells[0] and "+2:30" in cells[0], cells
    assert "1:01" in cells[1] and "1:36" in cells[1] and "+" not in cells[1], cells
    expect(strip.locator(".pace-part.late")).to_have_count(3)
    expect(strip.locator(".pace-part.now")).to_contain_text("Arranque")
    expect(strip.locator(".pace-missing")).to_contain_text("falta el handoff del FTAA")
    expect(strip.locator(".pace-line")).to_contain_text("Q8 → Q9 · START estimado")
    expect(strip).to_contain_text("normal de hoy 8:25")
    expect(strip).to_contain_text("plan 8:00")
    expect(strip).to_contain_text("+3:5")  # the clock keeps running
    expect(fta.locator(".alertbar")).to_contain_text("Revisión +2:30 · 6ª vez hoy, 2 seguidas")
    expect(fta.locator(".alertbar")).to_contain_text("Checklist +1:03 · 7ª vez hoy")
    assert fta.evaluate(fits) and fta.evaluate(whole)
    fta.screenshot(path=str(SHOTS / "18-fta-cycle.png"))

    # One optional tap for the reason; tapping it again removes it.
    why = strip.locator(".pace-why")
    expect(why).to_contain_text("¿Por qué tardó Arranque?")
    why.get_by_role("button", name="Referees").click()
    expect(why.locator("button.on")).to_have_text("Referees", timeout=4000)
    sent = [a["data"] for a in request(url, "/__log", key=KEYS["fta"])["actions"] if a["kind"] == "delay_reason"]
    assert sent[-1] == {"field": "f1", "attempt": "att_x", "part": "START", "reason": "REFEREES"}, sent
    why.locator("button.on").click()
    expect(why.locator("button.on")).to_have_count(0, timeout=4000)
    # Another late part can be chosen.
    strip.locator(".pace-part").first.click()
    expect(why).to_contain_text("¿Por qué tardó Revisión?")
    why.get_by_role("button", name="Captura").click()
    expect(why.locator("button.on")).to_have_text("Captura", timeout=4000)
    sent = [a["data"] for a in request(url, "/__log", key=KEYS["fta"])["actions"] if a["kind"] == "delay_reason"]
    assert sent[-1] == {"field": "f1", "attempt": "att_q8", "part": "REVIEW", "reason": "SCORING"}, sent

    # A part turns red on the FTA's clock, without waiting for the next answer.
    now = now_of(url)
    put(url, cycle(now, [part("REVIEW", "RUNNING", now - 77_000)] + [part(p) for p in PARTS[1:]], missing="REVIEW"))
    expect(strip.locator(".pace-missing")).to_contain_text("pregúntale al HR", timeout=5000)
    expect(strip.locator(".pace-part.late")).to_have_count(1, timeout=6000)

    # The sound: once per MATCH.
    def beeped(times):
        for _ in range(60):
            if fta.evaluate("window.beeps") >= times:
                break
            fta.wait_for_timeout(100)
        assert fta.evaluate("window.beeps") == times

    fta.evaluate("window.beeps = 0; window.beep = () => { window.beeps += 1; }; null")
    put(url, {**q9(now_of(url)), "alarm": True})
    beeped(1)
    expect(strip).to_have_class("pace alarm")
    fta.wait_for_timeout(4500)
    assert fta.evaluate("window.beeps") == 1, "it repeated"
    put(url, {**q9(now_of(url)), "after": "Q9", "label": "Q10", "alarm": True})
    beeped(2)

    # Every other state says so, without red.
    pending = [part(p) for p in PARTS]
    for extra, text in [
        ({"mode": "NO_DATA", "parts": [part("REVIEW", "NO_DATA")] + pending[1:]}, "Sin FTC Live"),
        ({"mode": "BREAK"}, "Pausa en el horario"),
        ({"mode": "ABORTED"}, "Q8 abortado: falta volver a arrancarlo"),
        ({"mode": "WAITING"}, "Antes va otro FIELD"),
        ({"mode": "TIMES", "missing": "REVIEW"}, "Solo tiempos"),
        ({}, "Q8 en juego"),
        ({"missing": "RESET"}, "apura a Field Reset"),
        ({"missing": "RESET", "reset_unmarked": True}, "falta marcar «FIELD reseteado»"),
        ({"missing": "ENTRY"}, "apura a Queuing"),
        ({"missing": "CHECKLIST"}, "Falta checar"),
        ({"missing": "RESET", "rest_until": now_of(url) + 100_000}, "Descanso T406, faltan 1:"),
    ]:
        put(url, cycle(now_of(url), extra.pop("parts", pending), **extra))
        fta.evaluate("pollCycle(); null")  # do not wait for the next poll in each state
        expect(strip.locator(".pace-missing")).to_contain_text(text, timeout=5000)
        expect(strip.locator(".pace-part.late")).to_have_count(0)

    # After the START the FTA can still say why the last cycle was late.
    row = {**q9(now_of(url)), "started": now_of(url)}
    put(url, cycle(now_of(url), pending, after="Q9", label="Q10"), rows=[row])
    expect(why).to_contain_text("¿Por qué tardó Arranque de Q9?", timeout=5000)

    # The teams can also be marked from here.
    put(url, cycle(now_of(url), pending, missing="ENTRY"))
    strip.get_by_role("button", name="Equipos en cancha").click(timeout=5000)
    assert request(url, "/__log", key=KEYS["fta"])["actions"][-1]["data"]["on"] is True

    # English, and a phone.
    put(url, q9(now_of(url)), q9(now_of(url)))
    english = open_page("fta", size=(390, 844), lang="en")
    small = english.locator(".pace").first
    expect(small.locator(".pace-missing")).to_contain_text("handoff is missing", timeout=5000)
    assert small.locator(".pace-part .n").all_inner_texts() == ["Review", "Reset", "Entry", "Checklist", "Start"]
    assert english.evaluate(fits) and english.evaluate(whole)
    english.screenshot(path=str(SHOTS / "19-fta-cycle-phone.png"))

    # Nobody else: not on the FIELD monitor, not on the tablets, and they never ask for it.
    before = len(request(url, "/__log", key=KEYS["fta"])["cycle_requests"])
    for page in (fta, english):
        page.context.close()
    # The FTA opening a monitor on their laptop does not put it there either.
    others = [(role, path, open_page(role, path)) for role, path in [
        ("viewer", "/monitor/f1"), ("viewer", "/monitor"), ("hr", "/monitor"), ("ftaa", "/t"), ("fs", "/fs"), ("fta", "/monitor/f1")]]
    for role, path, page in others:
        expect(page.get_by_text("Q12").first).to_be_visible(timeout=5000)
    others[-1][2].wait_for_timeout(2500)  # longer than the poll of the pace
    for role, path, page in others:
        text = page.locator("body").inner_text()
        assert page.locator(".pace").count() == 0 and not any(w in text for w in ("Revisión +", "vez hoy", "Arranque")), (role, path)
        page.context.close()
    asked = request(url, "/__log", key=KEYS["fta"])["cycle_requests"]
    assert asked[before:] == [], asked[before:]

    # The FTAA's only new button (the FTA marked it above; start clean): once the MATCH is loaded, on a phone, and it can be undone.
    set_scenario(url, "pending")
    ftaa = open_page("ftaa", "/t", size=(390, 844))
    button = ftaa.locator(".teams-in button")
    expect(button).to_have_text("Equipos en cancha", timeout=5000)
    assert ftaa.evaluate(fits) and ftaa.evaluate(whole)
    assert button.bounding_box()["height"] >= 48
    ftaa.screenshot(path=str(SHOTS / "20-ftaa-teams-in.png"))
    button.click()
    expect(ftaa.locator(".teams-in")).to_contain_text("Equipos en cancha desde las", timeout=4000)
    sent = [a for a in request(url, "/__log", key=KEYS["fta"])["actions"] if a["kind"] == "teams_in"][-1]
    assert sent["role"] == "FTAA" and sent["data"]["on"] is True
    ftaa.locator(".teams-in").get_by_role("button", name="Deshacer").click()
    expect(ftaa.locator(".teams-in button")).to_have_text("Equipos en cancha", timeout=4000)
    ftaa.context.close()


def report(browser, url, errors):
    """The report shows the rows and sums of the API as they come, and exports them."""
    now = now_of(url)
    s = lambda seconds: now - seconds * 1000
    late = {**q9(now), "began": s(824), "started": now}
    late["parts"] = [{**p, "reason": "REFEREES"} if p["part"] == "REVIEW" else p for p in late["parts"]]
    late["parts"][4] = part("START", "DONE_LATE", s(96), now, 67, 6, 1)
    quiet = cycle(now, [part("REVIEW", "DONE", s(1200), s(1150)), part("RESET", "NO_DATA", None), part("ENTRY", "DONE", s(1150), s(1050)),
                        part("CHECKLIST", "DONE", s(1050), s(1000)), part("START", "DONE", s(1000), s(824))],
                  after="Q7", label="Q8", began=s(1360), started=s(824), mode="BREAK", plan=None)
    body = {"now": now, "usual_ms": 505_000, "rows": [quiet, late], "fields": [{"id": "f1", "name": "FIELD 1", "cycle": None}],
            "summary": {"cycles": 1, "over_plan_ms": 344_000, "reasons": {"NONE": 2, "REFEREES": 1}, "parts": [
                {"part": p, "measured": 1, "late": n, "over_ms": ms, "over_median_ms": ms or None, "over_max_ms": ms or None}
                for p, n, ms in [("REVIEW", 1, 150_000), ("RESET", 0, 0), ("ENTRY", 0, 0), ("CHECKLIST", 1, 63_000), ("START", 1, 67_000)]]}}
    request(url, "/__cycle", body)
    ctx = browser.new_context(viewport={"width": 1280, "height": 900}, accept_downloads=True)
    page = ctx.new_page()
    attach_error_collectors(page, errors)
    page.goto(f"{url}/?lang=es#k={KEYS['fta']}")
    page.get_by_role("button", name="Reporte", exact=True).click()
    sums = page.locator("table.cycle-sums")
    expect(page.get_by_text("1 ciclo contra el plan: +5:44 en total")).to_be_visible(timeout=5000)
    assert sums.locator("tbody tr").nth(0).inner_text().split("\t") == ["Revisión", "1 de 1", "+2:30", "+2:30", "+2:30"]
    assert sums.locator("tbody tr").nth(1).inner_text().split("\t") == ["Reset", "0 de 1", "—", "—", "—"]
    expect(page.get_by_text("Referees 1 · Sin razón marcada 2")).to_be_visible()
    rows = page.locator("table.cycle-rows tbody tr")
    expect(rows).to_have_count(2)
    first, second = rows.nth(1).inner_text(), rows.nth(0).inner_text()
    for text in ("Q8 → Q9", "13:44", "+5:44", "3:49", "+2:30", "Referees", "2:20", "+1:03"):
        assert text in first, (text, first)
    assert "Q7 → Q8" in second and "sin dato" in second and "+" not in second, second
    page.screenshot(path=str(SHOTS / "21-fta-cycle-report.png"), full_page=True)
    with page.expect_download() as download:
        page.get_by_role("button", name="Ciclos .csv").click()
    lines = Path(download.value.path()).read_text(encoding="utf-8-sig").splitlines()
    table = list(csv.DictReader(lines))
    assert [r["to"] for r in table] == ["Q8", "Q9"] and download.value.suggested_filename.endswith(".csv")
    assert (table[1]["cycle_s"], table[1]["over_plan_s"], table[1]["review_s"], table[1]["review_over_s"], table[1]["review_reason"]) == \
        ("824", "344", "229", "150", "REFEREES"), table[1]
    assert table[0]["reset_s"] == "" and table[0]["over_plan_s"] == ""
    # On a phone the tables scroll on their own.
    page.set_viewport_size({"width": 390, "height": 844})
    page.wait_for_timeout(300)
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    ctx.close()


def main():
    SHOTS.mkdir(parents=True, exist_ok=True)
    proc, url = start_mock(free_port(), state="pending")
    errors = []
    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            report(browser, url, errors)
            run(browser, url, errors)
            browser.close()
        assert not errors, errors
        print("PASS: the pace of the cycle names the right part, sounds once per MATCH and only the FTA sees it")
    finally:
        proc.terminate()
        proc.wait()


if __name__ == "__main__":
    main()
