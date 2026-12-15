"""Tests for the health check's reports. python3 -I test_factory_health.py (no network)."""
import io
import os
import sys
import unittest
from contextlib import redirect_stdout
from datetime import datetime, timezone
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
os.environ.setdefault("GITHUB_REPOSITORY", "o/r")
import factory_health  # noqa: E402
from factory_ready import MARKER  # noqa: E402

NOW = datetime(2026, 12, 15, 12, 0, tzinfo=timezone.utc)
STATES = ("running", "starting", "stopped", "open-pr", "restart", "ask", "asked")


def started(n):
    return {"number": n, "comments": [{"created_at": "2026-12-15T10:00:00Z", "body": MARKER}]}


class StartedReport(unittest.TestCase):
    def report(self, state):
        snap = SimpleNamespace(issues=[started(7)])
        out = io.StringIO()
        with mock.patch("factory_stalled_tickets.state_of", return_value=(state, "detail")), \
                redirect_stdout(out):
            factory_health.started_report(snap, NOW)
        return out.getvalue()

    def test_every_state_prints(self):
        # A state the report has no words for crashed the whole health check
        # (KeyError 'stopped'), so it could no longer tell stale from failing.
        for state in STATES:
            with self.subTest(state=state):
                self.assertIn("#7: ", self.report(state))

    def test_stopped_waits_on_maintainer(self):
        self.assertIn("WAITING ON YOU", self.report("stopped"))

    def test_unknown_state_falls_back_to_its_name(self):
        self.assertIn("#7: someday (detail;", self.report("someday"))


if __name__ == "__main__":
    unittest.main()
