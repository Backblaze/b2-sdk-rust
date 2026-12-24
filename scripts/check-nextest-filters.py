#!/usr/bin/env python3
"""Ensure every configured nextest filter selects at least one test."""

import json
import subprocess
import sys
import tomllib
from pathlib import Path


def main():
    with Path('.config/nextest.toml').open('rb') as config:
        profiles = tomllib.load(config).get('profile', {})
    filters = [(name, expression) for name, profile in profiles.items()
               for expression in ([profile['default-filter']] if 'default-filter' in profile else [])
               + [override['filter'] for override in profile.get('overrides', []) if 'filter' in override]]
    if not filters:
        print('No nextest filters found', file=sys.stderr)
        return 1

    failed = False
    for profile, expression in filters:
        result = subprocess.run(
            ['cargo', 'nextest', 'list', '--locked', '--all-features', '--profile', profile,
             '-E', expression, '--message-format', 'json'], capture_output=True, text=True)
        if result.returncode:
            print(f'{profile}: {expression}: cargo nextest failed\n{result.stderr}', file=sys.stderr)
            failed = True
            continue
        try:
            suites = json.loads(result.stdout)['rust-suites']
            matches = sum(case['filter-match']['status'] == 'matches'
                          for suite in suites.values() for case in suite['testcases'].values())
        except (ValueError, KeyError, TypeError) as error:
            print(f'{profile}: {expression}: invalid nextest JSON: {error}', file=sys.stderr)
            failed = True
            continue
        if not matches:
            print(f'{profile}: filter matched no tests: {expression}', file=sys.stderr)
            failed = True
        else:
            print(f'{profile}: {expression}: {matches} test(s) matched')
    return int(failed)


if __name__ == '__main__':
    sys.exit(main())
