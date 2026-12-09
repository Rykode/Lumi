"""Prints the CHANGELOG.md section of one version, for the text of its GitHub release.

    python tools/changelog.py 1.0.0
"""
import pathlib
import re
import sys


def section(text: str, version: str) -> str:
    start = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n", text, re.M)
    if not start:
        raise SystemExit(f"CHANGELOG.md has no section for {version}")
    rest = text[start.end():]
    end = re.search(r"^(## \[|\[[^\]]+\]: )", rest, re.M)
    body = (rest[: end.start()] if end else rest).strip()
    if not body:
        raise SystemExit(f"the section for {version} in CHANGELOG.md is empty")
    return body


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    path = pathlib.Path(__file__).resolve().parent.parent / "CHANGELOG.md"
    print(section(path.read_text(encoding="utf-8"), sys.argv[1].removeprefix("v")))
