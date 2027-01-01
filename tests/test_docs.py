#!/usr/bin/env python3
"""The public documents say the same in English and Spanish: same headings, links, tables and commands.

`NAME.md` is English and `NAME.es.md` Spanish. Every link to a file or a heading must exist.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "public" if (ROOT / "public").is_dir() else ROOT
# Both languages inside one file, or a text that stays in its original language.
TOGETHER = {"CONTRIBUTING.md", "SECURITY.md", "PULL_REQUEST_TEMPLATE.md", "THIRD_PARTY_LICENSES.md"}


def documents():
    found = [*DOCS.glob("*.md"), *(DOCS / "docs").rglob("*.md"), *(DOCS / ".github").rglob("*.md")]
    return sorted(path for path in found if path.name not in TOGETHER)


def outside_code(text):
    return re.sub(r"^ *```.*?^ *```", "", text, flags=re.S | re.M)


def headings(text):
    return re.findall(r"^(#+) +(.+)$", outside_code(text), re.M)


def anchors(text):
    """Names GitHub gives to the headings."""
    seen, names = {}, set()
    for _, title in headings(text):
        title = re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", title)
        name = re.sub(r"[^\w\- ]", "", title.lower()).replace(" ", "-")
        names.add(f"{name}-{seen[name]}" if name in seen else name)
        seen[name] = seen.get(name, 0) + 1
    return names


def links(text):
    return re.findall(r"\]\(([^)\s]+)\)", outside_code(text)) + re.findall(r'(?:href|src)="([^"]+)"', text)


def neutral(link):
    """The same target for both languages."""
    return re.sub(r"#.+", "#", link).replace(".es.md", ".md").replace("/img/es/", "/img/en/").replace("?lang=es", "")


def commands(text):
    """Code blocks without comments; `text` blocks are prose."""
    blocks = re.findall(r"^ *```(\w*)\n(.*?)^ *```", text, re.S | re.M)
    return [(kind, [re.sub(r"\s+(#|//).*| / .*", "", line).strip() for line in code.splitlines()]) for kind, code in blocks if kind != "text"]


def first_difference(one, two):
    while isinstance(one, (list, tuple)):
        one, two = next(((a, b) for a, b in zip(one, two) if a != b), (len(one), len(two)))
    return f"{one!r} and {two!r}"


def same(what, english, spanish, name):
    assert len(english) == len(spanish), f"{name}: {len(english)} {what} in English and {len(spanish)} in Spanish"
    for one, two in zip(english, spanish):
        assert one == two, f"{name}: {what} differ: {first_difference(one, two)}"


def check_pair(english, spanish):
    name = english.relative_to(DOCS)
    one, two = english.read_text(encoding="utf-8"), spanish.read_text(encoding="utf-8")
    same("heading levels", [level for level, _ in headings(one)], [level for level, _ in headings(two)], name)
    same("links", sorted(map(neutral, links(one))), sorted(map(neutral, links(two))), name)
    same("table rows and list items", [line[:2] for line in re.findall(r"^ *(\| |- |\d\.).*$", outside_code(one), re.M)],
         [line[:2] for line in re.findall(r"^ *(\| |- |\d\.).*$", outside_code(two), re.M)], name)
    same("commands", *([(kind, [PLACES.get(line, line) for line in code]) for kind, code in commands(text)] for text in (one, two)), name)


# Example values that are also translated.
PLACES = {
    'BASE="http://IP_DE_LA_LAPTOP:8765"': 'BASE="http://LAPTOP_IP:8765"',
    '$BASE = "http://IP_DE_LA_LAPTOP:8765"': '$BASE = "http://LAPTOP_IP:8765"',
    '--event "Evento de ejemplo" --timezone "America/Mexico_City" \\': '--event "Example event" --timezone "America/Mexico_City" \\',
    r'py -3 tools\event_setup.py --dir $DATA --base $BASE --event "Evento de ejemplo" --timezone "America/Mexico_City" --default-roles':
        r'py -3 tools\event_setup.py --dir $DATA --base $BASE --event "Example event" --timezone "America/Mexico_City" --default-roles',
    './fieldops backup "$DATA" real "$DATA/copia.sqlite3"': './fieldops backup "$DATA" real "$DATA/backup.sqlite3"',
}


def check_links(path):
    text = path.read_text(encoding="utf-8")
    for link in links(text):
        if re.match(r"[a-z]+:", link):
            assert not link.startswith("http:"), f"{path.name}: {link} is not https"
            continue
        file, _, anchor = link.partition("#")
        target = (path.parent / file).resolve() if file else path
        assert target.exists(), f"{path.relative_to(DOCS)}: {link} does not exist"
        if anchor:
            assert anchor in anchors(target.read_text(encoding="utf-8")), f"{path.relative_to(DOCS)}: no heading for {link}"


def main():
    found = documents()
    english = [path for path in found if not path.name.endswith(".es.md")]
    alone = [path.name for path in english if not path.with_suffix(".es.md").exists()]
    alone += [path.name for path in found if path.name.endswith(".es.md") and not path.with_name(path.name.replace(".es.md", ".md")).exists()]
    assert not alone, f"documents in one language only: {alone}"
    for path in english:
        check_pair(path, path.with_suffix(".es.md"))
    for path in [*found, *(DOCS / name for name in ("CONTRIBUTING.md", "SECURITY.md"))]:
        check_links(path)
    print(f"PASS: {len(english)} documents say the same in English and Spanish; every link exists")


if __name__ == "__main__":
    try:
        main()
    except AssertionError as error:
        sys.exit(f"FAIL: {error}")
