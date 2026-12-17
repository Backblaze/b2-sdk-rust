"""The PR guard scans only added diff lines and permits exact allowlisted hits."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SCANNER = ROOT / "scripts/internal_reference_guard.py"


class InternalReferenceGuardTests(unittest.TestCase):
    def scan(self, diff, allowlist=""):
        with tempfile.TemporaryDirectory() as directory:
            allow = Path(directory) / "allowlist"
            allow.write_text(allowlist)
            return subprocess.run(
                [sys.executable, str(SCANNER), "--allowlist", str(allow)],
                input=diff, text=True, capture_output=True, check=False,
            )

    def test_internal_reference_fails(self):
        result = self.scan("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1 @@\n+See DEV" + "-123\n")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("DEV" + "-123", result.stdout)

    def test_clean_and_removed_references_pass(self):
        result = self.scan("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-DEV" + "-123\n+public text\n")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_exact_allowlist_and_other_hit(self):
        diff = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1 @@\n+DEV" + "-123\n"
        self.assertEqual(self.scan(diff, "DEV" + "-123 # public example\n").returncode, 0)
        result = self.scan(diff.replace("DEV" + "-123\n", "DEV" + "-123 and HD" + "-42\n"), "DEV" + "-123 # public example\n")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("HD" + "-42", result.stdout)

    def test_host_case_and_added_line_starting_with_pluses(self):
        result = self.scan("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -0,0 +1 @@\n+++Atlassian" + ".NET\n")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("Atlassian" + ".NET", result.stdout)


if __name__ == "__main__":
    unittest.main()
