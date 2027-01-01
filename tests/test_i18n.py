#!/usr/bin/env python3
"""Every Spanish text the server sends has an English version in web/i18n.js (needs node)."""
import json
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from server_strings import ROOT, server_strings  # noqa: E402

SCRIPT = r"""
const fs = require('fs'), vm = require('vm');
const ctx = { location: { href: 'http://x/', search: '' }, document: { documentElement: {} },
              localStorage: { getItem() { return null; }, setItem() {} }, navigator: { language: 'es-MX' }, URL, URLSearchParams };
vm.createContext(ctx);
vm.runInContext(fs.readFileSync(process.argv[1], 'utf8') + ';this.out = { st, serverMessages, t, messages };', ctx);
const texts = JSON.parse(fs.readFileSync(0, 'utf8'));
const { st, serverMessages } = ctx.out;
console.log(JSON.stringify({
  missing: texts.filter(s => !Object.hasOwn(serverMessages, s)),
  stale: Object.keys(serverMessages).filter(s => !texts.includes(s)),
  spanish_kept: texts.filter(s => st(s, 'es') !== s),
  with_value: [st('sources.json está mal escrito en la línea 12.', 'en'), st('Falta «event_key» en sources.json.', 'en')],
  unknown_passthrough: st('nota libre del FTA', 'en') === 'nota libre del FTA',
  missing_key_safe: ctx.out.t('noSuchKey', {}, 'en') === 'noSuchKey',
  ui_keys_missing: [...new Set([...fs.readFileSync(process.argv[2], 'utf8')
    .matchAll(/\bt\(\s*'([A-Za-z0-9_]+)'/g)].map(m => m[1]))].filter(k => !Object.hasOwn(ctx.out.messages, k)),
}));
"""


def main():
    node = shutil.which("node")
    if not node:
        print("SKIP: node not installed")
        return
    texts = server_strings()
    run = subprocess.run([node, "-e", SCRIPT, str(ROOT / "web/i18n.js"), str(ROOT / "web/app.js")], input=json.dumps(texts),
                         capture_output=True, text=True, encoding="utf-8", check=True)
    result = json.loads(run.stdout)
    assert not result["missing"], f"server texts without English: {result['missing']}"
    assert not result["stale"], f"translations for texts the server no longer sends: {result['stale']}"
    assert not result["spanish_kept"], result["spanish_kept"]
    assert result["with_value"] == ["sources.json has a mistake on line 12.", "«event_key» is missing in sources.json."], result["with_value"]
    assert result["unknown_passthrough"]
    assert result["missing_key_safe"], "t() must not throw on an unknown key"
    assert not result["ui_keys_missing"], f"t() keys used in app.js but missing: {result['ui_keys_missing']}"
    print(f"PASS: {len(texts)} server texts have English; every t() key in app.js exists; unknown keys are safe")


if __name__ == "__main__":
    main()
