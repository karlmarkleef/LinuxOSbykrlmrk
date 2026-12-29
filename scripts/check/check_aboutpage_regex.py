#!/usr/bin/env python3
"""Validate the LEOS Shell AboutPage caelestia-cli version regex.

The AboutPage runs:

    const m = text.match(/caelestia-cli\\s+(\\d\\S*)/);

A missing closing slash in that literal is a latent JavaScript syntax error
that only surfaces when the page is loaded. This check validates the literal
structure, compiles it, and exercises stable/dev/git/whitespace/missing and
malformed version outputs.

Usage: check_aboutpage_regex.py [FILE ...]

Defaults to the canonical source file plus the deployed RootFS copy when the
RootFS is present.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

DEFAULT_PATHS = [
    Path("shell-main/shell-main/modules/nexus/pages/AboutPage.qml"),
    Path("/var/tmp/m415-rootfs/etc/xdg/quickshell/caelestia/modules/nexus/pages/AboutPage.qml"),
]

EXTRACT_RE = re.compile(r"const\s+m\s*=\s*text\.match\(\s*/(.*?)/\s*\)\s*;")

CASES = [
    (
        "full dev/git version",
        "Packages:\n"
        "    caelestia-shell  not installed\n"
        "    caelestia-cli    1.1.4.dev68+g13f595489-1\n"
        "    quickshell       0.3.2-1\n",
        "1.1.4.dev68+g13f595489-1",
    ),
    ("stable version", "caelestia-cli    1.0.0-1\n", "1.0.0-1"),
    ("tab separator", "caelestia-cli\t1.1.4.dev68+g13f595489-1\n", "1.1.4.dev68+g13f595489-1"),
    ("single space", "caelestia-cli 2.0.0\n", "2.0.0"),
    ("leading whitespace", "   caelestia-cli    0.9.0\n", "0.9.0"),
    ("missing package", "Packages:\n    caelestia-shell  not installed\n", None),
    ("not installed", "caelestia-cli    not installed\n", None),
    ("name only", "caelestia-cli\n", None),
    ("non-numeric version", "caelestia-cli    v1.0.0\n", None),
    ("empty output", "", None),
]


def extract_regex(text: str) -> str:
    matches = EXTRACT_RE.findall(text)
    if len(matches) != 1:
        raise SystemExit(
            f"FAIL: expected exactly one well-formed regex literal, found {len(matches)}"
        )
    return matches[0]


def main(argv: list[str]) -> int:
    paths = [Path(arg) for arg in argv[1:]] or [p for p in DEFAULT_PATHS if p.exists()]
    if not paths:
        print("FAIL: no AboutPage.qml candidates found")
        return 1

    failures = 0
    compiled: dict[Path, re.Pattern[str]] = {}

    for path in paths:
        if not path.is_file():
            print(f"FAIL: missing file {path}")
            failures += 1
            continue
        text = path.read_text(encoding="utf-8")
        try:
            pattern = extract_regex(text)
        except SystemExit as err:
            print(f"FAIL: {path}: {err}")
            failures += 1
            continue
        try:
            compiled[path] = re.compile(pattern)
        except re.error as err:
            print(f"FAIL: {path}: invalid regex {pattern!r}: {err}")
            failures += 1
            continue
        print(f"PASS: {path}: regex /{pattern}/")

    patterns = list(compiled.values())
    for label, sample, expected in CASES:
        results = []
        for pattern in patterns:
            match = pattern.search(sample)
            results.append(match.group(1) if match else None)
        if not results:
            continue
        if any(result != expected for result in results):
            print(f"FAIL: case {label!r}: expected {expected!r}, got {results!r}")
            failures += 1
        else:
            print(f"PASS: case {label!r}: {results[0]!r}")

    # The historical defect: a literal without a closing slash.
    if re.search(r"text\.match\(/caelestia-cli[^\n]*\)\);", "\n".join(
        p.read_text(encoding="utf-8") for p in paths if p.is_file()
    )):
        print("FAIL: malformed regex literal detected (missing closing '/')")
        failures += 1
    else:
        print("PASS: no malformed regex literal")

    if failures:
        print(f"RESULT: FAIL ({failures} failure(s))")
        return 1
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
