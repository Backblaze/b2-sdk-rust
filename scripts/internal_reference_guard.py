#!/usr/bin/env python3
"""Report configured reference patterns in diff lines or text."""

import argparse
import os
from pathlib import Path
import re
import sys

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--allowlist", type=Path, required=True)
    parser.add_argument("--text", metavar="LABEL", help="scan stdin as text with this label")
    args = parser.parse_args()
    patterns = [re.compile(line) for line in os.environ.get("REFERENCE_GUARD_PATTERNS", "").splitlines() if line.strip()]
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
        for pattern in patterns:
            for match in pattern.finditer(content):
                if match.group().casefold() not in allowed:
                    print(f"{label}: {match.group()}")
                    found = True
    return int(found)


if __name__ == "__main__":
    sys.exit(main())
