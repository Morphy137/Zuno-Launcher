"""One-shot, local usage import. No agent credentials, model calls or network access."""
import argparse
import hashlib
import json
import math
import os
import re
import time
from datetime import datetime
from pathlib import Path

READ_LIMIT = 8 * 1024 * 1024
MAX_RECORD = 2 * 1024 * 1024
GOOGLE = ("prompt_token_count", "cached_content_token_count",
          "candidates_token_count", "thoughts_token_count")
CLAUDE = ("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")


def directory():
    return Path(os.environ["LOCALAPPDATA"]) / "Zuno" / "usage"


def digest(*values):
    return hashlib.sha256(json.dumps(values, separators=(",", ":")).encode()).hexdigest()


def count(value):
    if value is None:
        return 0
    if type(value) not in (str, int) or not str(value).isascii() or not str(value).isdigit():
        raise ValueError("Invalid token count")
    n = int(value)
    if n > 2**53:
        raise ValueError("Token count out of range")
    return n


def row(session, event_id, timestamp, model, usage, cost=None):
    if not isinstance(model, str) or not re.fullmatch(r"[A-Za-z0-9.:_/@+-]{1,200}", model):
        raise ValueError("Invalid model ID")
    cached = usage.get("cached_content_token_count", 0)
    if cached > usage.get("prompt_token_count", 0) or sum(usage.values()) - cached > 2**32 - 1:
        raise ValueError("Invalid token breakdown")
    if not any(usage.values()) or not 0 < timestamp <= 253_402_300_799 or not event_id:
        return None
    result = dict(id=digest(event_id), session=digest(session or event_id),
                  timestamp=timestamp, model=model, usage_metadata=usage)
    if cost is not None and math.isfinite(float(cost)) and float(cost) >= 0:
        result["cost_usd"] = float(cost)
    return result


def append(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("ab") as out:
        out.write(json.dumps(data, separators=(",", ":")).encode() + b"\n")


def record_turn(metadata, *, session, turn_id, model, timestamp=None):
    """Call once after a completed Antigravity SDK response, with stable caller IDs."""
    if metadata is None:
        return False
    if not session or not turn_id:
        raise ValueError("Provide stable session and turn identifiers")
    counts = {k: count(getattr(metadata, k, None)) for k in GOOGLE}
    data = row(session, (session, turn_id), int(timestamp or time.time()), model, counts)
    if not data:
        return False
    append(directory() / "antigravity.jsonl", data)
    return True


def attributes(obj):
    attrs = obj.get("attributes", obj.get("_attributes", {}))
    if isinstance(attrs, dict):
        return attrs
    result = {}
    if isinstance(attrs, list):
        for pair in attrs:
            if not isinstance(pair, dict) or not isinstance(pair.get("value"), dict):
                continue
            for kind in ("stringValue", "intValue", "doubleValue"):
                if kind in pair["value"]:
                    result[pair.get("key")] = pair["value"][kind]
                    break
    return result


def objects(value):
    if isinstance(value, list):
        yield from (item for item in value if isinstance(item, dict))


def logs(value):
    for batch in objects(value if isinstance(value, list) else [value]):
        if "resourceLogs" not in batch:
            yield batch, {}
        for resource in objects(batch.get("resourceLogs")):
            info = resource.get("resource")
            common = attributes(info) if isinstance(info, dict) else {}
            for scope in objects(resource.get("scopeLogs")):
                for record in objects(scope.get("logRecords")):
                    yield record, common


def convert(provider, record, common):
    a = attributes(record)
    name = a.get("event.name", record.get("eventName"))
    session = a.get("session.id") or common.get("session.id")
    cost = None
    if provider == "claude" and name in ("api_request", "claude_code.api_request"):
        counts = dict(zip(CLAUDE, (count(a.get("input_tokens")), count(a.get("output_tokens")),
                                  count(a.get("cache_read_tokens")), count(a.get("cache_creation_tokens")))))
        cost = a.get("cost_usd")
        if cost is None and "cost_usd_micros" in a:
            cost = count(a["cost_usd_micros"]) / 1_000_000
    elif provider == "gemini" and name == "gemini_cli.api_response":
        counts = dict(zip(GOOGLE, (
            count(a.get("input_token_count")) + count(a.get("tool_token_count")),
            count(a.get("cached_content_token_count")), count(a.get("output_token_count")),
            count(a.get("thoughts_token_count")))))
    else:
        return None

    stamp = a.get("event.timestamp")
    if stamp:
        dt = datetime.fromisoformat(stamp)
        if not dt.tzinfo:
            return None
        seconds = int(dt.timestamp())
    else:
        seconds = int(record["timeUnixNano"]) // 1_000_000_000
    model = a["model"]
    identity = a.get("request_id") or (session, stamp or record.get("timeUnixNano"),
                                      a.get("event.sequence"), a.get("prompt_id"), model, counts)
    return row(session, identity, seconds, model, counts, cost)


def checkpoint(source, offset):
    source.seek(max(0, offset - 256))
    return hashlib.sha256(source.read(min(256, offset))).hexdigest()


def resume(source, state):
    if state.exists():
        with state.open("rb") as f:
            saved = json.loads(f.read(1024))
        offset = saved["offset"]
        if (source.seek(0, 2) >= offset and checkpoint(source, offset) == saved["tail"]
                and saved["inode"] == os.fstat(source.fileno()).st_ino):
            return offset
    return 0


def ingest(provider, path):
    """Checkpoint only complete documents. Gemini emits pretty JSON, OTLP emits JSONL."""
    root = directory()
    root.mkdir(parents=True, exist_ok=True)
    dest = root / (provider + ".jsonl")
    state = root / (provider + "-" + digest(os.path.normcase(str(path.resolve()))) + ".cursor")
    if dest.exists() and dest.samefile(path):
        raise ValueError("Select a raw telemetry export")
    written = skipped = 0
    with path.open("rb") as source:
        start = resume(source, state)
        source.seek(start)
        limit = start + READ_LIMIT
        end = start
        oversized = False
        while source.tell() + MAX_RECORD <= limit:
            raw = source.readline(MAX_RECORD + 1)
            if raw.rstrip() in (b"{", b"["):
                parts = [raw]
                while source.tell() - end <= MAX_RECORD:
                    line = source.readline(MAX_RECORD + 1 - (source.tell() - end))
                    if not line:
                        break
                    parts.append(line)
                    if line.rstrip() in (b"}", b"]"):
                        break
                if source.tell() - end <= MAX_RECORD and parts[-1].rstrip() not in (b"}", b"]"):
                    break
                raw = b"".join(parts)
            if len(raw) > MAX_RECORD:
                oversized = True
                break
            if not raw.endswith(b"\n"):
                break
            if raw.strip():
                try:
                    doc = json.loads(raw)
                except (ValueError, RecursionError):
                    skipped += 1
                else:
                    for record, common in logs(doc):
                        try:
                            data = convert(provider, record, common)
                        except (ValueError, TypeError, KeyError, OverflowError, OSError, RecursionError):
                            skipped += 1
                            continue
                        if data:
                            append(dest, data)
                            written += 1
            end = source.tell()
        pending = source.seek(0, 2) - end
        temp = state.with_suffix(".tmp")
        temp.write_text(json.dumps(dict(offset=end, tail=checkpoint(source, end),
                                        inode=os.fstat(source.fileno()).st_ino)), encoding="ascii")
        temp.replace(state)
    if oversized:
        raise ValueError(f"Export record exceeds 2 MiB at byte {end}. Split the export.")
    return written, skipped, pending


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("claude", "gemini"):
        parser.add_argument("--" + name, type=Path, metavar="EXPORT")
    args = vars(parser.parse_args())
    if not any(args.values()):
        parser.error("Provide --claude and/or --gemini")
    failed = False
    for name, path in args.items():
        if not path:
            continue
        try:
            written, skipped, pending = ingest(name, path)
        except (OSError, ValueError) as error:
            print(f"{name}: {error}")
            failed = True
        else:
            print(f"{name}: {written} written, {skipped} invalid, {pending} bytes pending")
    raise SystemExit(int(failed))
