# Optional local usage imports

Zuno reads Claude Code, Codex and Gemini CLI session files directly. For Antigravity, enable the provider to read conversation metadata from `~/.gemini/antigravity/conversations/*.db`. The reader opens SQLite databases read-only and uses local step timestamps, model identifiers and token counts. It skips message payloads and credentials. The local format can change between versions. Unrecognized formats may leave some sessions or models unavailable.

When Antigravity records parent links in `conversation_summaries.db`, Zuno groups delegated conversations under the original session. Without that index, each conversation counts separately.

In Agent usage settings, enable the provider. For Claude or Gemini, **also enable its telemetry source** after importing. Antigravity automatically detects its SDK export. When an export contains a valid turn within the 62-day history window it replaces that provider's native history, including periods before the first export. This prevents double counting. If the export is missing, unreadable or has no usable turns, Zuno returns to local records. The source rows show when that happens or when no usable history was found.

To keep using native records, turn off the Claude or Gemini import, or move `antigravity.jsonl` outside the import folder. Live sessions in **Agents** always use native sources. Neither widget requires Python for normal use. The optional bridge needs Python 3.11+ and its standard library. Run the examples from this checkout in PowerShell.

## Antigravity SDK

Add the following helper to an existing Python application that uses the [Antigravity SDK](https://antigravity.google/docs/sdk/observability/). Make this checkout's `scripts` directory importable in that application's environment. Use your own opaque session and turn IDs and the configured model ID.

```python
from agent_telemetry import record_turn

async def run_turn(agent, prompt, session_id, turn_id, model_id):
    response = await agent.chat(prompt)
    record_turn(response.usage_metadata, session=session_id,
                turn_id=turn_id, model=model_id)
    return response
```

For streaming, call the helper once after consuming the complete response. A missing or zero usage object writes nothing. Reuse the same IDs on retry. The SDK aggregates calls in a turn. Adding session totals, steps or subagent trajectories would double-count work. A turn across several models has only one price attribution here.

The optional bridge covers only SDK calls you instrument. Use the native reader for desktop activity. Neither source reports account-wide quotas.

## Gemini CLI file export

In a dedicated PowerShell window, use [Gemini CLI local telemetry](https://geminicli.com/docs/cli/telemetry/) with prompt logging explicitly disabled. Start with a fresh private directory outside the repository.

```powershell
$dir = Join-Path $env:LOCALAPPDATA 'Zuno\usage-exports'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$env:GEMINI_TELEMETRY_ENABLED = 'true'
$env:GEMINI_TELEMETRY_TARGET = 'local'
$env:GEMINI_TELEMETRY_LOG_PROMPTS = 'false'
$env:GEMINI_TELEMETRY_OUTFILE = Join-Path $dir 'gemini.log'
gemini
```

Close that shell to drop the overrides. Verify that your CLI version and policy honor them before using sensitive data. The CLI's [file exporter](https://github.com/google-gemini/gemini-cli/blob/main/packages/core/src/telemetry/file-exporters.ts) mixes pretty-printed logs, spans and metrics. Even with prompts disabled, the source can contain identities, paths or tool details. Keep it private. The importer selects only [API response events](https://github.com/google-gemini/gemini-cli/blob/main/packages/core/src/telemetry/types.ts) and skips the parallel semantic events and aggregate metrics.

## Claude Code and the Desktop Code tab

[Claude Code monitoring](https://code.claude.com/docs/en/monitoring-usage) supports OTLP and console logging. For an existing export, use uncompressed [OTLP JSON files](https://github.com/open-telemetry/opentelemetry-collector-contrib/tree/main/exporter/fileexporter) with one log batch per line. Skip the collector example if you already have one.

For a temporary capture, use a current OpenTelemetry Collector Contrib installation with the [filter](https://github.com/open-telemetry/opentelemetry-collector-contrib/tree/main/processor/filterprocessor), [transform](https://github.com/open-telemetry/opentelemetry-collector-contrib/tree/main/processor/transformprocessor) and file components. In a dedicated shell:

```powershell
$dir = Join-Path $env:LOCALAPPDATA 'Zuno\usage-exports'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$env:ZUNO_CLAUDE_EXPORT = Join-Path $dir 'claude.jsonl'
otelcol-contrib validate --config=./scripts/claude-usage-collector.yaml
if ($LASTEXITCODE -eq 0) { otelcol-contrib --config=./scripts/claude-usage-collector.yaml }
```

The [sample pipeline](../scripts/claude-usage-collector.yaml) binds only to loopback. It drops non-request events, clears the log body and restricts attributes before writing. OTLP envelope metadata, timestamps, model and correlation IDs can remain. There is no authentication on this local endpoint. Use a trusted machine and stop the collector with Ctrl+C after the client finishes exporting.

For terminal Claude Code, use a second dedicated shell:

```powershell
$env:CLAUDE_CODE_ENABLE_TELEMETRY = '1'
$env:OTEL_LOGS_EXPORTER = 'otlp'
$env:OTEL_METRICS_EXPORTER = 'none'
$env:OTEL_TRACES_EXPORTER = 'none'
$env:OTEL_EXPORTER_OTLP_PROTOCOL = 'http/protobuf'
$env:OTEL_EXPORTER_OTLP_ENDPOINT = 'http://127.0.0.1:14318'
$env:OTEL_LOG_USER_PROMPTS = '0'
$env:OTEL_LOG_ASSISTANT_RESPONSES = '0'
$env:OTEL_LOG_TOOL_DETAILS = '0'
$env:OTEL_LOG_RAW_API_BODIES = '0'
claude
```

Desktop's **Code** tab can use the same values in the managed Claude Code environment for eligible sessions. A separate shell does not change an already running Desktop process. Confirm the effective endpoint with `/status` where supported and check that the export grows. Remote sessions need a collector reachable from their own environment. Respect enterprise routing policies. This does not import regular Claude desktop chats or Cowork. No monitoring setup is needed for Zuno's normal Claude Code transcript reader.

## Import both files in one pass

```powershell
$dir = Join-Path $env:LOCALAPPDATA 'Zuno\usage-exports'
python -B scripts/agent_telemetry.py --claude "$dir\claude.jsonl" --gemini "$dir\gemini.log"
```

Omit either option if you only have one file. Repeat after sessions, or use your own scheduled invocation with absolute paths. Run one importer at a time. Each pass reads up to 8 MiB per input plus a 256-byte checkpoint check. Repeat while pending bytes decrease. A partial final document waits for its closing line and newline. Split records over 2 MiB upstream. Invalid complete JSON increments the invalid count. File replacement, truncation or changed bytes before the checkpoint trigger replay. Preserve the cursor files alongside normalized history. For a full reimport into a fresh profile, keep the original exports.

The bridge appends to `%LOCALAPPDATA%\Zuno\usage\{claude,gemini,antigravity}.jsonl`. Each UTF-8 line contains a hashed ID and session, UTC Unix seconds, a model ID, token categories and optionally USD cost. Example for Gemini:

```json
{"id":"event-1","session":"session-1","timestamp":1767225600,"model":"gemini-2.5-pro","usage_metadata":{"prompt_token_count":16,"cached_content_token_count":4,"candidates_token_count":7,"thoughts_token_count":3}}
```

- Google prompt tokens include cache reads. Gemini tool input is added to the prompt count. Output combines candidates and thoughts once.
- Claude input excludes cache reads and creation. Both are recorded separately. One user turn can contain multiple API requests.
- Zuno deduplicates by provider and ID. Without a request ID the importer fingerprints session, event time, sequence, prompt ID, model and counts. Indistinguishable events may collapse. The importer never copies message bodies, prompts, tool arguments or raw session IDs.
- A positive exported USD estimate takes precedence when cache is counted or no local rate exists. Otherwise Zuno applies its [bundled rates](../resources/pricing/agent-models.json) to the selected tokens. Unknown rates without a reported cost leave tokens unpriced. Estimates do not measure subscription invoices or remaining credits.

Run `python -B scripts/test_agent_telemetry.py` for synthetic fixtures and a static check of the collector's field allowlist. The tests require no running agents or collector.
