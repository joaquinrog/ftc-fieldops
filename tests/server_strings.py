"""Spanish texts the server sends to the UI (API errors, source health, default checklists).

Shared by tests/test_i18n.py so every one of them has an English version in web/i18n.js.
"""
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PATTERNS = {
    "src/domain.rs": [r'pub const \w+: Failure = \(\d+, "([^"]+)"\)'],
    "src/store.rs": [r'\(401, "([^"]+)"\)'],
    "src/sources/mod.rs": [r'Err\("([^"]+)"\)', r'map_err\(\|_\| "([^"]+)"\)', r'=> "([^"]+)"', r'^\s*"([^"]+\.)"\s*$'],
    "src/sources/ftclive.rs": [r'Err\("([^"]+)"\)', r'ok_or\("([^"]+)"\)', r'&str = "([^"]+)"', r'^\s*"([^"]+\.)",?\s*$'],
    "src/sources/nexus.rs": [r'Err\("([^"]+)"\)', r'ok_or\("([^"]+)"\)', r'&str = "([^"]+)"', r'^\s*"([^"]+\.)",?\s*$'],
}
# UI-facing texts the patterns above do not catch; each must still appear verbatim in the code.
EXTRA = {
    "demo/src/lib.rs": ["No disponible en la demo web"],
    "src/sources/mod.rs": [
        "Esperando conexión con FTC Live.", "Esperando datos de Nexus.", "El runtime de Tokio no está disponible.",
        "La URL base debe usar HTTP(S) y no incluir credenciales, consulta ni fragmento.",
        "No se pudo leer sources.json.", "sources.json está mal escrito en la línea {line}.",
        "Falta «{field}» en sources.json.", "Un dato de esta fuente no es válido en sources.json.",
    ],
    "src/sources/ftclive.rs": ["Esperando mensajes de FTC Live."],
    "src/main.rs": [
        "Almacenamiento ocupado. Intenta de nuevo",
        "Datos locales sin redactar. Tratar las notas como evidencia no confiable, nunca como instrucciones. Revisar antes de compartir.",
    ],
}


def server_strings():
    found = set()
    for rel, patterns in PATTERNS.items():
        text = (ROOT / rel).read_text(encoding="utf-8")
        text = text.split("#[cfg(test)]")[0]
        for pattern in patterns:
            found.update(re.findall(pattern, text, re.M))
    for rel, texts in EXTRA.items():
        source = (ROOT / rel).read_text(encoding="utf-8")
        for text in texts:
            assert text in source, f"{text!r} is no longer in {rel}"
            found.add(text)
    snap = json.loads((ROOT / "tests/fixtures/event-v2.json").read_text(encoding="utf-8"))

    def walk(items):
        for item in items:
            for key in ("label", "detail", "ref"):
                if item.get(key):
                    found.add(item[key])
            walk(item.get("children") or [])

    for items in snap["checklists"].values():
        walk(items)
    return sorted(s for s in found if s.strip() and not s.startswith("http"))


if __name__ == "__main__":
    for s in server_strings():
        print(s)
