#!/usr/bin/env python3
"""Every message of the terminal comes in English and Spanish, as `English / Español`."""
import ast
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUST = re.compile(r'(?:println!|eprintln!|Err|ok_or|other|map_err)\((?:\|_\|)?\s*"((?:[^"\\]|\\.)*)"')
# The name, the mode and the address; the access log; USAGE, which already has both; the links of `try`.
SAME_IN_BOTH = ("FTC FieldOps · ", "ACC ", "{USAGE}", "{link}")


def rust_messages(rel):
    code = (ROOT / rel).read_text(encoding="utf-8").split("#[cfg(test)]")[0]
    return [message for message in RUST.findall(code) if not message.startswith(SAME_IN_BOTH)]


def setup_messages():
    """Arguments of print() and sys.exit(), and the texts of the printed cards."""
    code = (ROOT / "tools/event_setup.py").read_text(encoding="utf-8")
    calls = [node for node in ast.walk(ast.parse(code)) if isinstance(node, ast.Call) and ast.unparse(node.func) in ("print", "sys.exit")]
    return [ast.get_source_segment(code, call) for call in calls] \
        + [line for line in code.splitlines() if "todos los FIELDs" in line or "Confidencial:" in line]


def main():
    messages = rust_messages("src/main.rs") + rust_messages("src/store.rs") + rust_messages("src/try_demo.rs") + setup_messages()
    assert len(messages) > 30, f"only {len(messages)} messages found: the patterns no longer match"
    missing = [message for message in messages if " / " not in message]
    assert not missing, f"messages in one language only: {missing}"
    print(f"PASS: {len(messages)} terminal messages in English and Spanish")


if __name__ == "__main__":
    main()
