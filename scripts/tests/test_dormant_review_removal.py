"""Guard against restoring references to retired review automation."""

import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class DormantReviewRemovalTests(unittest.TestCase):
    def test_retired_artifacts_are_absent(self):
        for relative in (
            '.github/workflows/nightly-' + 'review.yml',
            '.github/workflows/reviewer-' + 'evals.yml',
            'evals/' + 'reviewer',
        ):
            with self.subTest(path=relative):
                self.assertFalse((ROOT / relative).exists(), relative)

    def test_workflows_docs_and_ruleset_do_not_reference_retired_automation(self):
        files = [path for path in (ROOT / '.github/workflows').rglob('*')
                 if path.suffix in ('.yml', '.yaml')]
        workflow_files = set(files)
        files += list((ROOT / 'docs').rglob('*.md'))
        files += list(ROOT.glob('*.md'))
        files += [ROOT / '.github/rulesets/main.json']
        forbidden = (
            'nightly-' + 'review', 'reviewer-' + 'evals',
            'claude-' + 'review', 'evals/' + 'reviewer',
            'ANTHROPIC_' + 'API_KEY', '`security-' + 'review`',
            '"security-' + 'review"',
        )
        for path in files:
            content = path.read_text()
            terms = forbidden
            if path in workflow_files or path == ROOT / '.github/rulesets/main.json':
                terms += ('security-' + 'review',)
            for term in terms:
                with self.subTest(path=path.relative_to(ROOT), term=term):
                    self.assertFalse(term in content, f"{path.relative_to(ROOT)} references {term}")


if __name__ == '__main__':
    unittest.main()
