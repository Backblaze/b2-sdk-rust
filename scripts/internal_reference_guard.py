#!/usr/bin/env python3
"""Report blazer's internal-reference patterns in added unified-diff lines."""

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
    args = parser.parse_args()
    allowed = {line.split("#", 1)[0].strip().casefold() for line in args.allowlist.read_text().splitlines()}
    found = False
    in_hunk = False
    path = ""
    for line in sys.stdin:
        if line.startswith("diff --git "):
            in_hunk = False
            path = line.rstrip()
        elif line.startswith("@@ "):
            in_hunk = True
        elif in_hunk and line.startswith("+"):
            for pattern in PATTERNS:
                for match in pattern.finditer(line[1:]):
                    if match.group().casefold() not in allowed:
                        print(f"{path}: {match.group()}")
                        found = True
    return int(found)


if __name__ == "__main__":
    sys.exit(main())
