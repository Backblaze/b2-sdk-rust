"""Guard the public API compatibility workflow and its local entry point."""

import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class SemverWorkflowTests(unittest.TestCase):
    def test_pull_requests_install_pinned_tool_and_run_make_target(self):
        workflow_path = ROOT / ".github/workflows/api-compat.yml"
        self.assertTrue(workflow_path.is_file(), "API compatibility workflow is missing")
        workflow = workflow_path.read_text()
        self.assertRegex(workflow, r"(?m)^\s*pull_request:")
        self.assertRegex(workflow, r"(?m)^\s*contents:\s*read\s*$")
        self.assertRegex(workflow, r"cargo install\s+--locked\s+--version\s+(?:\d+\.\d+\.\d+|\"\$SEMVER_CHECKS_VERSION\")\s+cargo-semver-checks")
        self.assertRegex(workflow, r"(?m)^\s*- run: make semver-check\s*$")
        self.assertIn("concurrency:", workflow)
        self.assertIn("cancel-in-progress: true", workflow)
        self.assertNotIn("continue-on-error", workflow)
        for action in re.findall(r"uses:\s*([^\s#]+)", workflow):
            self.assertRegex(action, r"^[^@]+@[0-9a-f]{40}$")

    def test_binary_cache_uses_version_and_installs_only_on_miss(self):
        workflow = (ROOT / ".github/workflows/api-compat.yml").read_text()
        self.assertRegex(workflow, r"(?m)^\s+SEMVER_CHECKS_VERSION:\s+\d+\.\d+\.\d+\s*$")
        self.assertRegex(workflow, r"uses:\s*actions/cache@[0-9a-f]{40}(?:\s|$)")
        self.assertIn("path: ~/.cargo/bin/cargo-semver-checks", workflow)
        self.assertIn("key: cargo-semver-checks-${{ env.SEMVER_CHECKS_VERSION }}-${{ runner.os }}", workflow)
        self.assertRegex(workflow, r"(?m)^\s+- if: steps\.semver_cache\.outputs\.cache-hit != 'true'\n\s+run: cargo install --locked --version \"\$SEMVER_CHECKS_VERSION\" cargo-semver-checks$")

    def test_make_target_invokes_registry_check_and_propagates_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            cargo = Path(directory) / "cargo"
            cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$*"\nexit 42\n')
            cargo.chmod(0o755)
            result = subprocess.run(
                ["make", "semver-check"], cwd=ROOT, capture_output=True, text=True,
                env={**os.environ, "PATH": f"{directory}{os.pathsep}{os.environ['PATH']}"},
                check=False,
            )
            self.assertIn("semver-checks", result.stdout)
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn("Error 42", result.stderr)


if __name__ == "__main__":
    unittest.main()
