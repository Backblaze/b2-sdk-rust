#!/usr/bin/env python3
"""Report blazer's internal-reference patterns in diff lines or text."""

import argparse
from pathlib import Path
import re
import sys

# Keep these tracker keys and hosts aligned with blazer's guard.
PATTERNS = (
    re.compile(r"(?<![a-zA-Z0-9])(?:B2|DEV|DEVDOCS|DOCS|HD)-[0-9]+(?![a-zA-Z0-9])"),
    re.compile(r"(?<![a-zA-Z0-9])(?:backblaze\.atlassian\.net|atlassian\.net)(?![a-zA-Z0-9])", re.IGNORECASE),
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--allowlist", type=Path, required=True)
    parser.add_argument("--text", metavar="LABEL", help="scan stdin as text with this label")
    args = parser.parse_args()
    allowed = {line.split("#", 1)[0].strip().casefold() for line in args.allowlist.read_text().splitlines()}
    found = False
    in_hunk = False
    path = ""
    for line in sys.stdin:
        if args.text is not None:
            label, content = args.text, line
        elif line.startswith("diff --git "):
            in_hunk = False
            path = line.rstrip()
            continue
        elif line.startswith("@@ "):
            in_hunk = True
            continue
        elif in_hunk and line.startswith("+"):
            label, content = path, line[1:]
        else:
            continue
        for pattern in PATTERNS:
            for match in pattern.finditer(content):
                if match.group().casefold() not in allowed:
                    print(f"{label}: {match.group()}")
                    found = True
    return int(found)


if __name__ == "__main__":
    sys.exit(main())
