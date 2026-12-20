"""Synthetic data only. Run with python -B scripts/test_agent_telemetry.py."""
import json
import os
import re
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import agent_telemetry as bridge


def event(name, **values):
    return {"attributes": {"session.id": "local", "event.name": name, "model": "gemini-test",
                           "event.timestamp": "2026-01-01T00:00:00.123Z", **values}}


class UsageTest(unittest.TestCase):
    def setUp(self):
        scratch = TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.enterContext(patch.dict(os.environ, LOCALAPPDATA=scratch.name))
        self.path = Path(scratch.name) / "export.log"

    def rows(self, provider):
        return [json.loads(line) for line in
                (bridge.directory() / (provider + ".jsonl")).read_text().splitlines()]

    def test_sdk_uses_only_turn_categories(self):
        usage = SimpleNamespace(prompt_token_count=8, candidates_token_count=4,
                                cached_content_token_count=3, thoughts_token_count=None,
                                total_token_count=12, prompt="secret")
        for session in ("one", "one", "two"):
            bridge.record_turn(usage, session=session, turn_id="1", model="m", timestamp=42)
        first, retry, second = self.rows("antigravity")
        self.assertEqual(first, retry)
        self.assertNotEqual(first["id"], second["id"])
        self.assertEqual(first["usage_metadata"], dict(zip(bridge.GOOGLE, (8, 3, 4, 0))))
        self.assertNotIn("secret", str(first))

    def test_claude_otlp(self):
        attrs = event("api_request", input_tokens="10", cache_read_tokens="2",
                      cache_creation_tokens="4", output_tokens="5", cost_usd_micros="4000",
                      request_id="req", prompt="secret")["attributes"]
        log = {"attributes": [{"key": k, "value": {"stringValue": v}} for k, v in attrs.items()]}
        batch = {"resourceLogs": [{"scopeLogs": [{"logRecords": [log, event("user_prompt")]}]}]}
        self.path.write_bytes(json.dumps(batch).encode() + b"\n")
        self.assertEqual(bridge.ingest("claude", self.path), (1, 0, 0))
        row, = self.rows("claude")
        self.assertEqual(row["cost_usd"], 0.004)
        self.assertEqual(row["usage_metadata"], dict(zip(bridge.CLAUDE, (10, 5, 2, 4))))
        self.assertEqual(row["timestamp"], 1767225600)
        self.assertNotIn("secret", str(row))

    def test_gemini_mixed_pretty_incremental_and_truncated(self):
        log = event("gemini_cli.api_response", input_token_count=14, cached_content_token_count=4,
                    tool_token_count=2, thoughts_token_count=3, output_token_count=7)
        raw = json.dumps(log, indent=2).encode() + b"\n"
        self.path.write_bytes(b'{"metrics":[]}\n' + raw[:-2])
        self.assertEqual(bridge.ingest("gemini", self.path), (0, 0, len(raw) - 2))
        with self.path.open("ab") as f:
            f.write(raw[-2:])
        self.assertEqual(bridge.ingest("gemini", self.path), (1, 0, 0))
        self.assertEqual(bridge.ingest("gemini", self.path), (0, 0, 0))
        self.path.write_bytes(raw)
        self.assertEqual(bridge.ingest("gemini", self.path), (1, 0, 0))
        first, replay = self.rows("gemini")
        self.assertEqual(first, replay)
        self.assertEqual(first["usage_metadata"], dict(zip(bridge.GOOGLE, (16, 4, 7, 3))))

    def test_collector_privacy_allowlist(self):
        config = Path(__file__).with_name("claude-usage-collector.yaml").read_text()
        self.assertIn("processors: [filter/usage, transform/usage]", config)
        self.assertIn('set(log.body, "")', config)
        self.assertIn('log.attributes["event.name"] != "api_request"', config)
        for target in ("resource", "scope", "log"):
            match = re.search(rf"keep_keys\({target}\.attributes, (\[.*?\])\)", config)
            keys = json.loads(match[1])
            expected = ["service.name"] if target != "log" else [
                "event.name", "event.timestamp", "event.sequence", "session.id", "model",
                "request_id", "input_tokens", "output_tokens", "cache_read_tokens",
                "cache_creation_tokens", "cost_usd", "cost_usd_micros",
            ]
            self.assertEqual(keys, expected)

    def test_bounded_and_malformed(self):
        self.path.write_bytes(b"bad\n" * 10)
        with patch.object(bridge, "MAX_RECORD", 8), patch.object(bridge, "READ_LIMIT", 16):
            self.assertEqual(bridge.ingest("gemini", self.path), (0, 3, 28))
            self.assertEqual(bridge.ingest("gemini", self.path), (0, 3, 16))
            self.path.write_bytes(b"x" * 21)
            with self.assertRaises(ValueError):
                bridge.ingest("gemini", self.path)


if __name__ == "__main__":
    unittest.main()
