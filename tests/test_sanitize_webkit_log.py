import json
import unittest

from scripts.sanitize_webkit_log import sanitize_line


class InspectorLogTest(unittest.TestCase):
    def test_only_event_type_and_status_survive(self):
        event = {"method": "Network.responseReceived", "params": {"response": {
            "status": 206, "headers": {"Authorization": "example-only"},
            "url": "http://127.0.0.1/private-path", "body": "private fixture",
        }}}
        self.assertEqual(sanitize_line("INSPECTOR " + json.dumps(event) + "\n"),
                         'INSPECTOR {"method": "Network.responseReceived", "status": 206}\n')
        self.assertEqual(sanitize_line("INSPECTOR incomplete"), "INSPECTOR [omitted]\n")
        self.assertEqual(sanitize_line("PLAYER CLOSED\n"), "PLAYER CLOSED\n")
