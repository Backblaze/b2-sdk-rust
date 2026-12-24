import json
import os
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'check-nextest-filters.py'
ROOT = Path(__file__).resolve().parents[2]

class NextestFilters(unittest.TestCase):
    def run_check(self, config, responses=None):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / '.config').mkdir()
            (root / '.config/nextest.toml').write_text(config)
            cargo = root / 'cargo'
            cargo.write_text('#!/usr/bin/env python3\nimport json, os, sys\nr = json.loads(os.environ["FAKE_RESPONSES"])[sys.argv[sys.argv.index("-E") + 1]]\nprint(r["out"])\nprint(r.get("err", ""), file=sys.stderr)\nsys.exit(r.get("status", 0))\n')
            cargo.chmod(0o755)
            env = dict(os.environ, PATH=f'{root}:' + os.environ['PATH'], FAKE_RESPONSES=json.dumps(responses or {}))
            return subprocess.run([sys.executable, str(SCRIPT)], cwd=root, env=env, text=True, capture_output=True)

    def response(self, matched):
        return {'out': json.dumps({'rust-suites': {'suite': {'testcases': {'case': {'filter-match': {'status': 'matches' if matched else 'mismatch'}}}}}})}

    def test_matching_filter_passes(self):
        result = self.run_check('[profile.test]\ndefault-filter="yes"', {'yes': self.response(True)})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_unmatched_filter_reports_profile_and_filter(self):
        result = self.run_check('[profile.test]\ndefault-filter="no"', {'no': self.response(False)})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('test', result.stderr)
        self.assertIn('no', result.stderr)

    def test_second_filter_is_checked(self):
        result = self.run_check('[profile.test]\ndefault-filter="yes"\n[[profile.test.overrides]]\nfilter="no"', {'yes': self.response(True), 'no': self.response(False)})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('no', result.stderr)

    def test_cargo_failure_is_reported(self):
        result = self.run_check('[profile.test]\ndefault-filter="yes"', {'yes': {'out': '', 'err': 'cargo failed', 'status': 2}})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('cargo failed', result.stderr)

    def test_override_without_filter_is_skipped(self):
        result = self.run_check('[profile.test]\ndefault-filter="yes"\n[[profile.test.overrides]]\npriority=1', {'yes': self.response(True)})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_bad_json_fails(self):
        result = self.run_check('[profile.test]\ndefault-filter="yes"', {'yes': {'out': 'bad json'}})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('JSON', result.stderr)

    def test_workflows_pin_same_linux_nextest(self):
        ci = (ROOT / '.github/workflows/ci.yml').read_text()
        mutations = (ROOT / '.github/workflows/mutations.yml').read_text()
        for pattern in (r'cargo-nextest-(\d+\.\d+\.\d+)',
                        r'nextest_sha=([0-9a-f]{64})'):
            self.assertEqual(re.findall(pattern, ci)[0], re.findall(pattern, mutations)[-1])

    def test_no_filters_fails(self):
        result = self.run_check('[profile.test]\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('filter', result.stderr)

if __name__ == '__main__':
    unittest.main()
