"""The PR guard scans only added diff lines and permits exact allowlisted hits."""

from pathlib import Path
import subprocess
import os
import shutil
import textwrap
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SCANNER = ROOT / "scripts/internal_reference_guard.py"


class InternalReferenceGuardTests(unittest.TestCase):
    def scan(self, diff, allowlist="", text_label=None, patterns="TEST-[0-9]+\n(?i:example[.]invalid)"):
        with tempfile.TemporaryDirectory() as directory:
            allow = Path(directory) / "allowlist"
            allow.write_text(allowlist)
            return subprocess.run(
                [sys.executable, str(SCANNER), "--allowlist", str(allow)]
                + (["--text", text_label] if text_label is not None else []),
                input=diff, text=True, capture_output=True, check=False,
                env={**{k: v for k, v in os.environ.items() if k != "REFERENCE_GUARD_PATTERNS"},
                     **({"REFERENCE_GUARD_PATTERNS": patterns} if patterns is not None else {})},
            )

    def test_workflow_uses_base_and_fetches_pr_head(self):
        workflow = (ROOT / ".github/workflows/internal-reference-guard.yml").read_text()
        self.assertIn("  pull_request_target:\n", workflow)
        self.assertNotIn("  pull_request:\n", workflow)
        self.assertIn("ref: ${{ github.event.pull_request.base.sha }}", workflow)
        self.assertIn('git fetch --no-tags origin "refs/pull/$PR_NUMBER/head"', workflow)
        self.assertIn('"$BASE_SHA...$HEAD_SHA"', workflow)

    def test_workflow_scans_with_base_script_even_if_head_changes_it(self):
        workflow = (ROOT / ".github/workflows/internal-reference-guard.yml").read_text()
        run = textwrap.dedent(workflow.split("        run: |\n", 1)[1])
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, remote = root / "repo", root / "origin.git"
            repo.mkdir()
            def git(*args, cwd=repo):
                return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()
            git("init", "-q")
            git("config", "user.name", "Test")
            git("config", "user.email", "test@example.invalid")
            (repo / "scripts").mkdir()
            (repo / ".github").mkdir()
            shutil.copy(SCANNER, repo / "scripts/internal_reference_guard.py")
            (repo / ".github/internal-reference-allowlist.txt").write_text("")
            git("add", ".")
            git("commit", "-qm", "base")
            base = git("rev-parse", "HEAD")
            git("clone", "--bare", "-q", str(repo), str(remote), cwd=root)
            git("remote", "add", "origin", str(remote))
            (repo / "scripts/internal_reference_guard.py").write_text("import sys; sys.exit(0)\n")
            (repo / "change.txt").write_text("TEST-123\n")
            git("add", ".")
            git("commit", "-qm", "head")
            head = git("rev-parse", "HEAD")
            git("push", "-q", "origin", "HEAD:refs/pull/17/head")
            git("checkout", "-q", "--detach", base)
            env = {**os.environ, "BASE_SHA": base, "HEAD_SHA": head, "PR_NUMBER": "17",
                   "PR_TITLE": "", "PR_BODY": "", "RUNNER_TEMP": str(root),
                   "REFERENCE_GUARD_PATTERNS": "TEST-[0-9]+"}
            result = subprocess.run(["bash", "-c", run], cwd=repo, env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn("TEST-123", result.stdout)

    def test_no_patterns_is_noop(self):
        result = self.scan("diff --git a/a b/a\n@@ -0,0 +1 @@\n+TEST-123\n", patterns=None)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "")

    def test_title_reference_fails(self):
        result = self.scan("See TEST" + "-123", text_label="PR title")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(result.stdout.strip(), "PR title: TEST" + "-123")

    def test_body_reference_fails(self):
        result = self.scan("First line\nSee TEST" + "-42", text_label="PR body")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(result.stdout.strip(), "PR body: TEST" + "-42")

    def test_allowlisted_text_passes(self):
        result = self.scan("TEST" + "-123", "TEST" + "-123 # public example\n", text_label="PR title")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "")

    def test_clean_text_passes(self):
        result = self.scan("A public change", text_label="commit abc")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "")

    def test_internal_reference_fails(self):
        result = self.scan("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1 @@\n+See TEST" + "-123\n")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("TEST" + "-123", result.stdout)

    def test_clean_and_removed_references_pass(self):
        result = self.scan("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-TEST" + "-123\n+public text\n")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_exact_allowlist_and_other_hit(self):
        diff = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1 @@\n+TEST" + "-123\n"
        self.assertEqual(self.scan(diff, "TEST" + "-123 # public example\n").returncode, 0)
        result = self.scan(diff.replace("TEST" + "-123\n", "TEST" + "-123 and TEST" + "-42\n"), "TEST" + "-123 # public example\n")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("TEST" + "-42", result.stdout)

    def test_host_case_and_added_line_starting_with_pluses(self):
        result = self.scan("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1 @@\n+++Example" + ".INVALID\n")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("Example" + ".INVALID", result.stdout)


if __name__ == "__main__":
    unittest.main()
