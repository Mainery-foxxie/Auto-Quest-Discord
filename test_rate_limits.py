"""Offline API cooldown regressions; never load real credentials or use the network."""

import io
import json
import runpy
import time
import unittest
from contextlib import ExitStack, redirect_stdout
from pathlib import Path
from unittest.mock import mock_open, patch

import requests


def response(status=200, body=None, headers=None):
    result = requests.Response()
    result.status_code = status
    result._content = json.dumps(body if body is not None else {}).encode()
    result.headers.update(headers or {})
    return result


def quest(qid):
    return {
        "id": qid,
        "config": {"task_config": {"tasks": {"WATCH_VIDEO": {"target": 60}}}},
    }


class RateLimitTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with patch("builtins.open", mock_open(read_data='{"TOKENS": ["offline-test"]}')):
            cls.app = runpy.run_path(str(Path(__file__).with_name("main.py")), run_name="offline_test")

    def setUp(self):
        capture = redirect_stdout(io.StringIO())
        capture.__enter__()
        self.addCleanup(capture.__exit__, None, None, None)
        network = patch.object(requests.Session, "request", side_effect=AssertionError("Network forbidden"))
        network.start()
        self.addCleanup(network.stop)
        clock = patch.object(time, "monotonic", return_value=100.0)
        self.clock = clock.start()
        self.addCleanup(clock.stop)
        self.api = self.app["DiscordAPI"]("offline-test", 1)
        self.api._delay = lambda: None
        self.addCleanup(self.api.session.close)

    def test_enrollment_returns_without_sleeping_on_long_cooldown(self):
        completer = self.app["QuestAutocompleter"](self.api)
        limited = response(429, {"retry_after": 3000.5, "global": False})
        with patch.object(self.api.session, "post", return_value=limited) as send:
            with patch.dict(completer.enroll_quest.__globals__, {"random_sleep": lambda *_: None}):
                with patch.object(time, "sleep", side_effect=AssertionError("Rate-limit handler slept")):
                    self.assertFalse(completer.enroll_quest(quest("one")))
        self.assertEqual(send.call_count, 1)

    def test_auto_accept_skips_cooled_enrollments_but_keeps_existing_quests(self):
        completer = self.app["QuestAutocompleter"](self.api)
        quests = [quest("one"), quest("two"), quest("three")]
        limited = response(429, {"retry_after": 3000.5})
        pacing = {"random_sleep": lambda *_: None, "human_sleep": lambda *_: None}
        with patch.dict(completer.auto_accept.__globals__, pacing):
            with patch.object(self.api.session, "post", return_value=limited) as send:
                with patch.object(time, "sleep", return_value=None):
                    with patch.object(completer, "fetch_quests", return_value=[]) as fetch:
                        self.assertEqual(completer.auto_accept(quests), quests)
                        self.assertEqual(completer.auto_accept(quests), quests)
        self.assertEqual(send.call_count, 1)
        fetch.assert_not_called()

    def test_route_cooldown_suppresses_requests_until_server_deadline(self):
        limited = response(429, {"retry_after": 3000.5})
        with patch.object(self.api.session, "post", side_effect=[limited, response(201)]) as send:
            self.assertEqual(self.api.post("/quests/one/enroll").status_code, 429)
            self.clock.return_value = 3100.4
            self.assertEqual(self.api.post("/quests/two/enroll").status_code, 429)
            self.assertEqual(send.call_count, 1)
            self.clock.return_value = 3100.5
            self.assertEqual(self.api.post("/quests/two/enroll").status_code, 201)
            self.assertEqual(send.call_count, 2)

    def test_enrollment_limit_does_not_block_permitted_fetch_or_other_accounts(self):
        other = self.app["DiscordAPI"]("another-offline-account", 1)
        other._delay = lambda: None
        self.addCleanup(other.session.close)
        with patch.object(self.api.session, "post", return_value=response(429, {"retry_after": 3000})):
            self.api.post("/quests/one/enroll")
        with patch.object(self.api.session, "get", return_value=response()) as fetch:
            self.assertEqual(self.api.get("/quests/@me").status_code, 200)
            fetch.assert_called_once()
        with patch.object(other.session, "post", return_value=response(201)) as enroll:
            self.assertEqual(other.post("/quests/one/enroll").status_code, 201)
            enroll.assert_called_once()

    def test_global_cooldown_blocks_every_route_until_expiry(self):
        for body, headers in (
            ({"retry_after": 90, "global": True}, {}),
            ({}, {"Retry-After": "90", "X-RateLimit-Global": "true"}),
            ({}, {"Retry-After": "90", "X-RateLimit-Scope": "global"}),
        ):
            with self.subTest(body=body, headers=headers):
                self.clock.return_value = 100.0
                with patch.object(self.api.session, "post", return_value=response(429, body, headers)):
                    self.api.post("/quests/one/enroll")
                with patch.object(self.api.session, "get", return_value=response()) as fetch:
                    self.assertEqual(self.api.get("/quests/@me").status_code, 429)
                    fetch.assert_not_called()
                    self.clock.return_value = 190.0
                    self.assertEqual(self.api.get("/quests/@me").status_code, 200)

    def test_header_fallback_and_malformed_delays_are_safe(self):
        cases = (
            ({}, {"Retry-After": "120.5"}, 120.5),
            ({"retry_after": "bad"}, {"X-RateLimit-Reset-After": "45.25"}, 45.25),
            ({"retry_after": 5}, {"Retry-After": "60"}, 60),
            ({"retry_after": -1}, {}, 60),
            ({"retry_after": float("nan")}, {}, 60),
            ({"retry_after": float("inf")}, {}, 60),
            ([], {}, 60),
        )
        for body, headers, delay in cases:
            with self.subTest(body=body, headers=headers):
                api = self.app["DiscordAPI"]("offline-test", 1)
                api._delay = lambda: None
                self.addCleanup(api.session.close)
                self.clock.return_value = 100.0
                with patch.object(api.session, "post", side_effect=[response(429, body, headers), response(201)]) as send:
                    api.post("/quests/one/enroll")
                    self.clock.return_value = 100 + delay - 0.01
                    self.assertEqual(api.post("/quests/one/enroll").status_code, 429)
                    self.assertEqual(send.call_count, 1)
                    self.clock.return_value = 100 + delay
                    self.assertEqual(api.post("/quests/one/enroll").status_code, 201)

    def test_exhausted_success_headers_prevent_next_request(self):
        exhausted = response(200, headers={
            "X-RateLimit-Remaining": "0", "X-RateLimit-Reset-After": "30.5",
        })
        with patch.object(self.api.session, "get", side_effect=[exhausted, response()]) as send:
            self.assertEqual(self.api.get("/quests/@me").status_code, 200)
            self.assertEqual(self.api.get("/quests/@me").status_code, 429)
            self.assertEqual(send.call_count, 1)
            self.clock.return_value = 130.5
            self.assertEqual(self.api.get("/quests/@me").status_code, 200)

    def test_bucket_cooldown_applies_to_other_known_routes(self):
        headers = {"X-RateLimit-Bucket": "shared-quest-bucket"}
        with patch.object(self.api.session, "get", return_value=response(headers=headers)):
            self.api.get("/quests/@me")
        with patch.object(self.api.session, "post", return_value=response(429, {"retry_after": 30}, headers)):
            self.api.post("/quests/one/enroll")
        with patch.object(self.api.session, "get", return_value=response()) as send:
            self.assertEqual(self.api.get("/quests/@me").status_code, 429)
            send.assert_not_called()

    def test_fetch_defers_to_next_scan_without_sleep_or_immediate_retry(self):
        completer = self.app["QuestAutocompleter"](self.api)
        with patch.object(self.api.session, "get", return_value=response(429, {"retry_after": 3000})) as send:
            with patch.object(time, "sleep", side_effect=AssertionError("Fetch cooldown slept")):
                self.assertEqual(completer.fetch_quests(), [])
                self.assertEqual(completer.fetch_quests(), [])
        self.assertEqual(send.call_count, 1)

    def test_idle_poll_delay_is_exactly_sixty_seconds(self):
        completer = self.app["QuestAutocompleter"](self.api)
        delays = []

        def stop_after_poll(delay):
            delays.append(delay)
            raise KeyboardInterrupt

        with ExitStack() as stack:
            stack.enter_context(patch.object(completer, "fetch_quests", return_value=[]))
            stack.enter_context(patch.object(time, "sleep", side_effect=stop_after_poll))
            if hasattr(self.api, "quest_access_denied"):
                stack.enter_context(patch.object(self.api.quest_access_denied, "wait", side_effect=stop_after_poll))
            with self.assertRaises(KeyboardInterrupt):
                completer.run()
        self.assertEqual(delays, [60])


if __name__ == "__main__":
    unittest.main()
