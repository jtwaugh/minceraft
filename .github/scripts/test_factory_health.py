"""Tests for factory_health.py. python3 -I test_factory_health.py (no network)."""
import inspect
import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
os.environ.setdefault("GITHUB_REPOSITORY", "o/r")
from factory_health import STARTED_WORDS  # noqa: E402
from factory_stalled_tickets import state_of  # noqa: E402


class StartedWords(unittest.TestCase):
    def test_every_state_has_a_label(self):
        # A state without a label crashed the health check (KeyError 'stopped').
        states = set(re.findall(r'return "([a-z-]+)", ', inspect.getsource(state_of)))
        self.assertIn("stopped", states)
        self.assertEqual(states - set(STARTED_WORDS), set())


if __name__ == "__main__":
    unittest.main()
