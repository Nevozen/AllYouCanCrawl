"""Check merge decisions with local fixtures. No GitHub session is needed."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "dev"))
import flow


def snapshot():
    return dict(baseRefName="main", headRefName="feat/schema", headRefOid="a" * 40,
                author=dict(login="owner"), state="OPEN", isDraft=False,
                isCrossRepository=False, mergeStateStatus="CLEAN", reviewDecision=None,
                statusCheckRollup=[dict(name="aycc-verify", status="COMPLETED",
                                        conclusion="SUCCESS", workflowName="AYCC CI")])


class Delivery(unittest.TestCase):
    def gate(self, data):
        return flow.pr_ready(data, "feat/schema", "a" * 40, "owner")

    def test_good(self):
        self.assertEqual(self.gate(snapshot()), "ready")

    def test_blocked(self):
        for changes in (dict(isDraft=True), dict(isCrossRepository=True),
                        dict(state="CLOSED"), dict(baseRefName="develop"),
                        dict(headRefOid="b" * 40), dict(headRefName="feat/other"),
                        dict(author=dict(login="outsider")), dict(mergeStateStatus="DIRTY"),
                        dict(mergeStateStatus="BEHIND"), dict(reviewDecision="CHANGES_REQUESTED")):
            with self.subTest(changes=changes), self.assertRaises(SystemExit):
                self.gate({**snapshot(), **changes})

    def test_wait(self):
        for changes in (dict(statusCheckRollup=[]), dict(reviewDecision="REVIEW_REQUIRED"),
                        dict(mergeStateStatus="BLOCKED"), dict(mergeStateStatus="UNKNOWN"),
                        dict(statusCheckRollup=[dict(status="IN_PROGRESS")])):
            self.assertEqual(self.gate({**snapshot(), **changes}), "wait")

    def test_failed_skipped_or_unexpected_check(self):
        for changes in (dict(conclusion="FAILURE"), dict(conclusion="SKIPPED"),
                        dict(conclusion="CANCELLED"), dict(workflowName="Untrusted")):
            data = snapshot()
            data["statusCheckRollup"][0].update(changes)
            with self.assertRaises(SystemExit):
                self.gate(data)

    def test_branches_and_destinations(self):
        for branch in ("main", "feat/", "feat/one/two", "-f", "fix/bad slug"):
            self.assertFalse(flow.branch_ok(branch))
        self.assertTrue(flow.branch_ok("feat/jeddah-fixture"))
        for url in ("git@github.com:owner/AllYouCanCrawl.git",
                    "https://github.com/owner/AllYouCanCrawl"):
            self.assertEqual(flow.repository(url, "owner/AllYouCanCrawl"), "owner/AllYouCanCrawl")
        for url in ("https://github.com/owner/other.git", "https://example.com/x/AllYouCanCrawl",
                    "https://github.com/other/AllYouCanCrawl"):
            with self.assertRaises(SystemExit):
                flow.repository(url, "owner/AllYouCanCrawl")

    def test_unfinished_template(self):
        with self.assertRaises(SystemExit):
            flow.validate_body((flow.ROOT / ".github/PULL_REQUEST_TEMPLATE.md").read_text(encoding="utf8"))

    def test_each_section_needs_content_besides_the_verification_lines(self):
        sections = ("Summary", "Scope", "Evidence", "Risks and rollback")
        body = "".join(f"## {name}\nDetails for {name}\n" for name in sections)
        body += "Verified: local checks passed\nNot verified: hosted checks pending\n"
        flow.validate_body(body)
        for name in sections:
            with self.subTest(name=name), self.assertRaises(SystemExit):
                flow.validate_body(body.replace(f"Details for {name}", "   "))

    def test_merged(self):
        self.assertEqual(self.gate({**snapshot(), "state": "MERGED"}), "merged")
