#!/usr/bin/env python3
"""Build the static FieldOps demo with the pinned Rust toolchain."""

import argparse
from pathlib import Path
import shutil
import subprocess


ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"
CSP = ("default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; "
       "img-src 'self' blob:; manifest-src 'self'; base-uri 'none'; form-action 'none'")


def build(output):
    artifacts = ROOT / "target" / "demo-wasm"
    subprocess.run(["cargo", "build", "--manifest-path", "demo/Cargo.toml", "--locked", "--release",
                    "--target", TARGET, "--target-dir", str(artifacts)], cwd=ROOT, check=True)
    wasm = artifacts / TARGET / "release" / "fieldops_demo.wasm"
    size = wasm.stat().st_size
    if size > 600_000:
        raise RuntimeError(f"Demo WASM exceeds 600 KB ({size} bytes)")

    shutil.copytree(ROOT / "demo" / "site", output, dirs_exist_ok=True, ignore=shutil.ignore_patterns("bridge.js"))
    shutil.copy2(wasm, output)
    app = output / "app"
    shutil.copytree(ROOT / "web", app, dirs_exist_ok=True)
    shutil.copy2(ROOT / "demo" / "site" / "bridge.js", app)
    for name, old, new in [
        ("index.html", 'href="/', 'href="./'),
        ("index.html", 'src="/', 'src="./'),
        ("index.html", "<head>", f'<head>\n<meta http-equiv="Content-Security-Policy" content="{CSP}">'),
        ("index.html", '<script src="./i18n.js"', '<script src="./bridge.js" defer></script>\n<script src="./i18n.js"'),
        ("style.css", 'url(/fonts/', 'url(./fonts/'),
        ("manifest.webmanifest", '"/icons/', '"./icons/'),
        ("app.js", '/api/v1/', './api/v1/'),
        ("app.js", "location.pathname === '/'", "demoPath() === '/'"),
        ("app.js", "routeForRole(sess.role, location.pathname)", "routeForRole(sess.role, demoPath())"),
        ("app.js", "location.pathname !== target", "demoPath() !== target"),
        ("app.js", "replaceState(null, '', target)", "replaceState(null, '', demoUrl(target))"),
        ("app.js", "replaceState(null, '', '/')", "replaceState(null, '', demoUrl('/'))"),
        ("app.js", "location.pathname.match", "demoPath().match"),
        ("app.js", "replaceState(null, '', '/monitor/' + encodeURIComponent(f.id))",
         "replaceState(null, '', demoUrl('/monitor/' + encodeURIComponent(f.id)))"),
        ("app.js", "const path = location.pathname;", "const path = demoPath();"),
    ]:
        path = app / name
        source = path.read_text(encoding="utf-8")
        if old not in source:
            raise RuntimeError(f"Demo path rewrite no longer matches {path.name}: {old}")
        path.write_text(source.replace(old, new), encoding="utf-8")
    print(f"{output.resolve()} · {size} bytes WASM")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", nargs="?", type=Path, default=ROOT / "target" / "demo-site")
    build(parser.parse_args().output)


if __name__ == "__main__":
    main()
