"""Exercise the visible workflow in independent Chromium browser contexts."""
import socket
import subprocess
import tempfile
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


def opened(page, title):
    control = page.locator("summary").and_(page.get_by_text(title, exact=True))
    control.click()
    return control.locator("..")


def login(page, url, access):
    page.goto(url)
    page.get_by_label("Clave de acceso").fill(access)
    page.get_by_role("button", name="Entrar").click()
    expect(page.get_by_role("button", name="Salir")).to_be_visible()


with tempfile.TemporaryDirectory() as directory:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    url = f"http://127.0.0.1:{port}"
    process = subprocess.Popen(["target/release/fieldops", directory, str(port), "demo"], stdout=subprocess.DEVNULL)
    try:
        with sync_playwright() as engine:
            browser = engine.chromium.launch()
            admin = browser.new_page(viewport={"width": 1400, "height": 850})
            browser_errors = []
            admin.on("pageerror", lambda error: browser_errors.append(str(error)))
            login(admin, url, (Path(directory) / "demo.operator-key").read_text().strip())
            editor = opened(admin, "Crear evento")
            editor.get_by_label("Nombre", exact=True).fill("Ensayo visual")
            editor.get_by_label("Temporada o versión manual").fill("Temporada de prueba")
            editor.get_by_role("button", name="Crear evento").click()
            expect(admin.get_by_role("heading", name="Ensayo visual")).to_be_visible()
            settings = opened(admin, "Configurar evento")
            settings.get_by_label("Nombre de FIELD").fill("Cancha Norte")
            settings.get_by_role("button", name="Agregar FIELD").click()
            expect(admin.get_by_role("heading", name="Cancha Norte")).to_be_visible()

            def invite(role):
                controls = opened(admin, "Accesos del evento")
                controls.get_by_label("Nombre operativo").fill(f"Voluntario {role}")
                controls.get_by_label("Rol", exact=True).select_option(role)
                controls.get_by_role("button", name="Crear clave").click()
                return admin.get_by_label("Clave temporal").input_value()

            assistant_key = invite("FTAA")
            csa_key = invite("CSA")
            assistant = browser.new_page(viewport={"width": 390, "height": 844})
            assistant.on("pageerror", lambda error: browser_errors.append(str(error)))
            login(assistant, url, assistant_key)
            setup = opened(assistant, "Seleccionar MATCH o replay")
            setup.get_by_label("Etiqueta del MATCH").fill("Q12")
            setup.get_by_label("RED1", exact=True).fill("0042")
            setup.get_by_role("button", name="Abrir intento").click()
            expect(assistant.get_by_text("0042", exact=True)).to_be_visible()
            assistant.get_by_role("button", name="Excepción", exact=True).click()
            assistant.get_by_label("Excepción técnica").fill("Gamepad sin respuesta")
            assistant.get_by_role("button", name="Registrar excepción").click()

            csa = browser.new_page(viewport={"width": 390, "height": 844})
            csa.on("pageerror", lambda error: browser_errors.append(str(error)))
            login(csa, url, csa_key)
            observation = opened(csa, "Aportar observación")
            observation.get_by_label("Observación técnica").fill("Conector recolocado")
            observation.get_by_label("Estoy atendiendo").check()
            observation.get_by_role("button", name="Guardar observación").click()
            expect(admin.get_by_text("Conector recolocado", exact=True)).to_be_visible(timeout=10000)
            expect(admin.get_by_text("Atiende Voluntario CSA", exact=True)).to_be_visible()
            assert csa.evaluate("document.documentElement.scrollWidth === innerWidth")
            expect(csa.get_by_role("button", name="Registrar Ready Handoff")).to_have_count(0)
            admin.once("dialog", lambda dialog: dialog.accept())
            admin.get_by_role("button", name="Registrar Ready Handoff").click()
            expect(csa.get_by_text("Head Referee", exact=True)).to_be_visible(timeout=10000)
            assert not browser_errors, browser_errors
            print("PASS: Chromium desktop and mobile, three roles, polling and human handoff")
    finally:
        process.terminate()
        process.wait(timeout=5)
