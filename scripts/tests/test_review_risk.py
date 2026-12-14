import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from review_risk import classify, count_approvals, directed_by, evaluate, glob_to_regex, is_agent, reviewer_permission  # noqa: E402

POLICY = json.loads((Path(__file__).resolve().parents[2] / ".github/review-policy.json").read_text())


def tier(files, author="goanpeca", labels=()):
    return classify(files, author, list(labels), POLICY)


class Globs(unittest.TestCase):
    def test_segments(self):
        self.assertTrue(glob_to_regex("src/auth/**").match("src/auth/token.rs"))
        self.assertTrue(glob_to_regex("src/**/tests.rs").match("src/tests.rs"))
        self.assertTrue(glob_to_regex("src/**/tests.rs").match("src/bucket/tests.rs"))
        self.assertFalse(glob_to_regex("README.md").match("docs/README.md"))
        self.assertFalse(glob_to_regex("src/auth/**").match("src/authx.rs"))


class Tiers(unittest.TestCase):
    def test_change_sets_tier(self):
        self.assertEqual(tier(["docs/a.md", ".changes/unreleased/x.yaml"])[0], "low")
        self.assertEqual(tier(["src/auth/tests.rs"])[0], "low")
        self.assertEqual(tier(["src/secret_tests.rs"])[0], "low")
        self.assertEqual(tier(["src/auth/token_tests.rs"])[0], "low")
        self.assertEqual(tier(["src/lib.rs", "README.md"])[0], "medium")
        self.assertEqual(tier(["src/http/client.rs"])[0], "high")
        self.assertEqual(tier(["README.md", ".github/workflows/ci.yml"])[0], "high")
        self.assertEqual(tier(["Cargo.toml"])[0], "high")
        self.assertEqual(tier([".claude/hooks/publish-gate.sh"])[0], "high")
        self.assertEqual(tier(["REVIEW.md"])[0], "medium")
        self.assertEqual(tier(["some/new/file.txt"])[0], "medium")

    def test_required(self):
        self.assertEqual(tier(["docs/a.md"])[1], 0)
        self.assertEqual(tier(["src/lib.rs"])[1], 1)
        self.assertEqual(tier(["src/raw/mod.rs"])[1], 2)
        self.assertEqual(tier(["docs/a.md"], author="someone-else")[1], 1)
        self.assertEqual(tier(["docs/a.md"], labels=["needs-human-review"])[1], 1)

    def test_circuit_breaker_adds_one(self):
        tight = json.loads(json.dumps(POLICY))
        tight["circuitBreaker"]["tightened"] = True
        self.assertEqual(classify(["docs/a.md"], "goanpeca", [], tight)[1], 1)
        self.assertEqual(classify(["src/raw/mod.rs"], "goanpeca", [], tight)[1], 3)


class Approvals(unittest.TestCase):
    def test_permission_api_prefers_role_and_treats_404_as_no_access(self):
        with patch.dict("os.environ", {"GITHUB_REPOSITORY": "backblaze-labs/b2-sdk-rust"}), patch(
            "review_risk.subprocess.run", return_value=Mock(stdout='{"role_name":"maintain","permission":"read"}')
        ) as api:
            self.assertEqual(reviewer_permission("maintainer"), "maintain")
            api.assert_called_once_with(
                ["gh", "api", "repos/backblaze-labs/b2-sdk-rust/collaborators/maintainer/permission"],
                check=True, capture_output=True, text=True,
            )
        with patch.dict("os.environ", {"GITHUB_REPOSITORY": "backblaze-labs/b2-sdk-rust"}), patch(
            "review_risk.subprocess.run",
            side_effect=subprocess.CalledProcessError(1, "gh", stderr="gh: Not Found (HTTP 404)"),
        ):
            self.assertEqual(reviewer_permission("outsider"), "none")

    def test_read_only_approval_cannot_satisfy_gate(self):
        pr = {"user": {"login": "goanpeca", "type": "User"}, "head": {"sha": "head"}, "labels": []}
        review = {"user": {"login": "outsider", "type": "User"}, "state": "APPROVED", "commit_id": "head"}
        with patch.dict("os.environ", {"GITHUB_REPOSITORY": "backblaze-labs/b2-sdk-rust"}), patch(
            "review_risk.subprocess.run", return_value=Mock(stdout='{"permission":"read"}')
        ):
            ok, lines = evaluate(pr, ["src/lib.rs"], [review], POLICY)
        self.assertFalse(ok, "a read-only approval must not satisfy a required approval")
        self.assertIn("0/1", "\n".join(lines))

    def test_write_access_approval_satisfies_gate(self):
        pr = {"user": {"login": "goanpeca", "type": "User"}, "head": {"sha": "head"}, "labels": []}
        review = {"user": {"login": "writer", "type": "User"}, "state": "APPROVED", "commit_id": "head"}
        with patch.dict("os.environ", {"GITHUB_REPOSITORY": "backblaze-labs/b2-sdk-rust"}), patch(
            "review_risk.subprocess.run", return_value=Mock(stdout='{"permission":"write"}')
        ):
            ok, lines = evaluate(pr, ["src/lib.rs"], [review], POLICY)
        self.assertTrue(ok)
        self.assertIn("1/1", "\n".join(lines))

    def test_only_human_non_author_head_approvals(self):
        head = "bbb"

        def review(login, state, commit=head, kind="User"):
            return {"user": {"login": login, "type": kind}, "state": state, "commit_id": commit}

        approvers, blockers = count_approvals(
            [
                review("alice", "APPROVED"),
                review("bob", "APPROVED", "aaa"),
                review("author", "APPROVED"),
                review("claude", "APPROVED", kind="Bot"),
                review("copilot-pull-request-reviewer", "APPROVED"),
                review("carol", "APPROVED"),
                review("carol", "COMMENTED"),
                review("dave", "APPROVED"),
                review("dave", "CHANGES_REQUESTED"),
                {"user": None, "state": "APPROVED", "commit_id": head},
            ],
            "author",
            head,
            lambda _: "write",
        )
        self.assertEqual(sorted(approvers), ["alice", "carol"])
        self.assertEqual(blockers, ["dave"])
        self.assertTrue(is_agent({"login": "github-actions[bot]"}))
        self.assertFalse(is_agent({"login": "alice", "type": "User"}))

    def test_agent_pr_needs_its_director(self):
        pr = {"user": {"login": "claude[bot]", "type": "Bot"}, "head": {"sha": "h"}, "labels": [], "body": ""}
        ok, lines = evaluate(pr, ["docs/a.md"], [], POLICY, lambda _: "write")
        self.assertFalse(ok)
        self.assertIn("Directed by", "\n".join(lines))
        pr["body"] = "Summary\n\nDirected by: @goanpeca\n"
        self.assertEqual(directed_by(pr["body"]), "goanpeca")
        alice = {"user": {"login": "alice", "type": "User"}, "state": "APPROVED", "commit_id": "h"}
        self.assertFalse(evaluate(pr, ["docs/a.md"], [alice], POLICY, lambda _: "write")[0])
        director = {"user": {"login": "goanpeca", "type": "User"}, "state": "APPROVED", "commit_id": "h"}
        self.assertTrue(evaluate(pr, ["docs/a.md"], [director], POLICY, lambda _: "write")[0])
        self.assertFalse(evaluate(pr, ["docs/a.md"], [director], POLICY, lambda _: "read")[0])

    def test_only_write_access_change_requests_block(self):
        def review(login, state):
            return {"user": {"login": login, "type": "User"}, "state": state, "commit_id": "head"}

        reviews = [review("writer", "APPROVED"), review("reader", "CHANGES_REQUESTED")]
        permissions = {"writer": "write", "reader": "read"}
        self.assertEqual(
            count_approvals(reviews, "author", "head", permissions.__getitem__), (["writer"], [])
        )
        permissions["reader"] = "maintain"
        self.assertEqual(
            count_approvals(reviews, "author", "head", permissions.__getitem__),
            (["writer"], ["reader"]),
        )

    def test_only_current_relevant_reviews_request_permission(self):
        def review(login, state, commit="head"):
            return {"user": {"login": login, "type": "User"}, "state": state, "commit_id": commit}

        checked = []

        def permission(login):
            checked.append(login)
            return "admin"

        count_approvals(
            [review("stale", "APPROVED", "old"), review("commenter", "COMMENTED"),
             review("writer", "APPROVED"), review("writer", "APPROVED")],
            "author", "head", permission,
        )
        self.assertEqual(checked, ["writer"])


if __name__ == "__main__":
    unittest.main()
