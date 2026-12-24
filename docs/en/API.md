# API Reference

Complete API documentation for kiro2api. All endpoints require authentication via API Key.

## Authentication

All API requests must include an API Key. The gate accepts **six** channels and takes the first one present, in this priority order:

**Option 1: Authorization Header (Recommended)**
```
Authorization: Bearer sk-your-api-key
```

**Option 2: Custom Header**
```
x-api-key: sk-your-api-key
```

**Option 3: Gemini-Native Header**
```
x-goog-api-key: sk-your-api-key
```

**Options 4-6: Query Parameters** (for clients that cannot set headers, e.g. browser `EventSource`; the Gemini SDKs use `?key=`)
```
?api_key=sk-your-api-key
?token=sk-your-api-key
?key=sk-your-api-key
```

Headers outrank query parameters, and within each group the order above decides: `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > `?api_key=` > `?token=` > `?key=`. Keys are compared in constant time. `/health` and `/v1/ping` are liveness probes and require no authentication.

Example:
```bash
curl http://localhost:8080/health
```

## Standard Bare Paths

Each protocol supports two sets of paths:

**Prefixed paths** (explicit per-provider, used in the endpoint documentation below):
- OpenAI: `/openai/v1/chat/completions`, `/openai/v1/responses`, `/openai/v1/models`
- Claude: `/claude/v1/messages`, `/claude/v1/messages/count_tokens`, `/claude/v1/models`
- Gemini: `/gemini/v1beta/models/{model}:generateContent`, `/gemini/v1beta/models/{model}:streamGenerateContent`, `/gemini/v1beta/models`

**Standard bare paths** (major SDKs work out of the box without a suffix on `base_url`):
- OpenAI: `/v1/chat/completions`, `/v1/responses`, `/v1/models`
- Claude: `/v1/messages`, `/v1/messages/count_tokens`
- Gemini: `/v1beta/models/{model}:generateContent`, `/v1beta/models/{model}:streamGenerateContent`, `/v1beta/models`

**Important**: The bare `/v1/models` endpoint returns OpenAI format (a single path cannot return two formats). For the Claude-format model list, use `/claude/v1/models`.

## OpenAI Compatible API

These endpoints follow OpenAI API format and are compatible with OpenAI SDKs.

### GET /openai/v1/models

List available models.

**Request:**
```bash
curl http://localhost:8080/openai/v1/models \
  -H "Authorization: Bearer sk-your-api-key"
```

**Response** (abridged — the list has 18 entries):
```json
{
  "object": "list",
  "data": [
    {"id": "claude-sonnet-4.5", "object": "model", "created": 1700000000, "owned_by": "kiro2api"},
    {"id": "claude-sonnet-4.6", "object": "model", "created": 1700000000, "owned_by": "kiro2api"},
    {"id": "claude-sonnet-5", "object": "model", "created": 1700000000, "owned_by": "kiro2api"}
  ]
}
```

`created` is the hard-coded constant `1700000000` on every entry (not a real publication date), and `owned_by` is the literal `"kiro2api"`.

> ℹ️ **All three protocol lists serve the same catalog.** `GET /openai/v1/models` (and bare `/v1/models`), `GET /claude/v1/models` and `GET /gemini/v1beta/models` are rendered from one catalog compiled into the binary, in this order:
> `claude-sonnet-4.5`, `claude-sonnet-4.6`, `claude-sonnet-5`, `claude-opus-4.5`, `claude-opus-4.6`, `claude-opus-4.7`, `claude-opus-4.8`, `claude-opus-5`, `claude-haiku-4.5`, `claude-fable-5`, `deepseek-3.2`, `glm-5`, `qwen3-coder-next`, `minimax-m2.1`, `minimax-m2.5`, `gpt-5.6-terra`, `gpt-5.6-luna`, `gpt-5.6-sol`.
> Only the per-protocol JSON shape differs; the ids and their order are identical. **List-then-use works**: every id above is one the gateway's model resolution accepts, so an id taken from this response never trips the gateway's own `400`.
>
> The list is still **compiled in, not derived from your pool**: it does not query your accounts and is therefore not filtered by subscription tier. The pool-aware view is `GET /api/admin/models`, which prefers the live per-account capability union once accounts have been probed and falls back to this very same catalog otherwise.

> 💡 **Model Availability Guide**: which models actually *work* depends on the subscription tier of the Kiro (CodeWhisperer) accounts in your pool.
> - Free tier (KIRO FREE): typically authorizes only `claude-sonnet-4.5`.
> - Higher tiers unlock additional Claude-family models (opus/haiku, etc.).
> - Requesting a model your accounts cannot serve returns a clear `400` (`INVALID_MODEL_ID`). If one account does not support the model, the next is tried; `400` is returned only when none does. Accounts are **not** penalized.
>
> So a listed id always clears the gateway but is still no guarantee *upstream*, and an unlisted id is not necessarily rejected: incoming model names are resolved by **lowercase substring match** to one of 19 internal Kiro model ids (the 18 catalog ids plus the routing alias `auto`, which the catalog does not list), and only a name matching none of them is rejected with `400` by the gateway itself. Be ready to handle `400` (`INVALID_MODEL_ID`) for any id whose tier your pool does not have. This service's streaming interface is true incremental streaming, pushing tokens as soon as they arrive over the AWS eventstream.

### POST /openai/v1/chat/completions

Generate chat completions. Supports streaming and function calling.

**Request:**
```bash
curl -X POST http://localhost:8080/openai/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
      {"role": "user", "content": "What is 2+2?"}
    ],
    "stream": false
  }'
```

**Request Body:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `model` | string | Yes | Model ID (e.g., `claude-sonnet-4.5`) |
| `messages` | array | Yes | Message history with `role` and `content`. `content` can be a string or array of objects (supports multimodal) |
| `stream` | boolean | No | Enable streaming (default: false) |
| `tools` | array | No | Function definitions for tool calling (nested `{"type":"function","function":{...}}` shape) |
| `temperature` | number | No | **Accepted and ignored** — see the note below |
| `max_tokens` | number | No | **Accepted and ignored** — see the note below |
| `tool_choice` | string or object | No | **Accepted and ignored** — see the note below |

> ⚠️ **Generation controls do not take effect.** The Kiro data plane this service relays to has no sampling or budget fields on the wire, so nothing is forwarded and nothing is rejected either — the request still returns `200` with a normal answer:
> - `temperature` (and `top_p`, and every other sampling knob) is not even a field on the request struct. It is discarded as an unknown key during deserialization. Setting `temperature: 0` gives you neither determinism nor an error.
> - `max_tokens` is parsed but never sent upstream, so it does **not** cap the answer. A `finish_reason` of `"length"` reports the *upstream's own* output budget or an exhausted context window — never a limit you set here.
> - `tool_choice` is parsed but never sent upstream. You cannot force (`required`, or a named function) or forbid (`none`) a tool on this protocol; the model decides on its own. The only place any such hint is honored is the Gemini front end — see [`generationConfig` / `toolConfig`](#post-geminiv1betamodelsmodelgeneratecontent).
>
> These fields are listed because clients and SDKs already send them and doing so is harmless. Do not build behavior on them.

**Multimodal Content Format:**

`content` can be a string (text only) or array of objects (supports text and images):

```json
{
  "role": "user",
  "content": [
    {"type": "text", "text": "What is this"},
    {
      "type": "image_url",
      "image_url": {
        "url": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
      }
    }
  ]
}
```

Supported content types:
- `text`: Plain text content
- `image_url`: Image — **Base64 Data URI only** (`data:image/...;base64,...`)

> ⚠️ A remote `http(s)://` image URL is **rejected**, not fetched and not silently dropped: the request fails with `400` `invalid_request_error` telling you to inline the image as a `data:` URL. Download and base64-encode the image yourself before sending it. Anthropic `image` blocks follow the same rule (`source.type` must be `base64`; `source.type: "url"` is the same `400`). The Gemini front end has no remote-image field at all — images ride only in `inlineData`, which is base64 by definition.

**Response (Non-Streaming):**
```json
{
  "id": "chatcmpl-xxx",
  "object": "chat.completion",
  "created": 1715970000,
  "model": "claude-sonnet-4.5",
  "choices": [
    {
      "index": 0,
      "message": {
        "role": "assistant",
        "content": "2 + 2 = 4"
      },
      "finish_reason": "stop"
    }
  ],
  "usage": {
    "prompt_tokens": 10,
    "completion_tokens": 5,
    "total_tokens": 15
  }
}
```

**Response (Streaming):** `chat.completion.chunk` frames. The first frame carries `delta.role`, the last carries `finish_reason`, terminated with `data: [DONE]`:
```
data: {"choices":[{"delta":{"role":"assistant"},"index":0}]}
data: {"choices":[{"delta":{"content":"2"},"index":0}]}
data: {"choices":[{"delta":{"content":" + 2 = 4"},"index":0}]}
data: {"choices":[{"delta":{},"finish_reason":"stop","index":0}]}
data: [DONE]
```

**Function Calling Example:**
```bash
curl -X POST http://localhost:8080/openai/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
      {"role": "user", "content": "What is the weather in Paris?"}
    ],
    "tools": [
      {
        "type": "function",
        "function": {
          "name": "get_weather",
          "description": "Get weather for a city",
          "parameters": {
            "type": "object",
            "properties": {
              "city": {"type": "string"}
            },
            "required": ["city"]
          }
        }
      }
    ]
  }'
```

Tool calls are returned in `choices[0].message.tool_calls` with `finish_reason:"tool_calls"`. Send the tool result back with a `role:"tool"` message. Tool calls are passed through **verbatim** — no simulation.

When upstream refuses, `finish_reason` is `content_filter`.

### Tool specs backfilled from history

Upstream requires that `toolConfig` be present whenever a message carries `toolUse` or `toolResult` content blocks; without it the whole request is rejected with `TOOL_CONFIG_MISSING`.

Tools can legitimately be dropped before the request reaches the data plane, however. The Responses built-ins (`web_search`, `local_shell`, `file_search`) are executed by OpenAI's own service and this relay's hub has no equivalent, so they are discarded during conversion. If a client sends **only** built-ins on some turn, `tools` becomes an empty array while the tool calls in the conversation history remain.

The request then carries tool calls with no tool definitions — a malformed request **this service produced itself**, not a fault of the caller.

**Current behaviour:** before sending upstream, every tool name appearing in the conversation history is collected, and any not declared in the current `tools` gets a minimal spec (empty object schema). These are tools the model itself already called; backfilling them only makes the request self-consistent, and without it the whole turn fails outright. Tools the client **did** declare take precedence: a matching name is neither overwritten nor duplicated.

When there are no tools and no tool calls in the history, behaviour is unchanged: no `toolConfig` is sent and the task type stays `vibe`.

### POST /openai/v1/responses

OpenAI Responses API. Added for clients that require the newer Responses protocol instead of Chat Completions (e.g. **Codex CLI**, which dropped Chat Completions support in Feb 2026 — pointing Codex CLI at kiro2api needs this endpoint). Supports text, streaming, and function/tool calling.

**Request:**
```bash
curl -X POST http://localhost:8080/openai/v1/responses \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "input": "What is 2+2?",
    "stream": false
  }'
```

**Request Body:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `model` | string | Yes | Model ID (e.g., `claude-sonnet-4.5`) |
| `input` | string or array | Yes | A plain string (shorthand for a single user message), or an array of input items (see below) |
| `instructions` | string | No | System/developer preamble prepended to the conversation |
| `stream` | boolean | No | Enable streaming (default: false) |
| `tools` | array | No | Function definitions for tool calling, **flat shape**: `{"type":"function","name","description","parameters"}` (note: different from Chat Completions' nested `{"type":"function","function":{...}}` shape) |
| `tool_choice` | string or object | No | **Accepted and ignored** — parsed, never sent upstream. `required` / `none` / `{"type":"function","name":"..."}` do not force or forbid anything; the model decides |
| `max_output_tokens` | number | No | **Accepted and ignored** — parsed, never sent upstream, so it does not cap the answer. See the [generation-controls note](#post-openaiv1chatcompletions) |

**`input` array item types** — exactly three are accepted:
- `{"type":"message","role":"user"|"assistant"|"system","content":[...]}` — content parts: `{"type":"input_text","text":...}`, `{"type":"input_image","image_url":"..."}`, `{"type":"output_text","text":...}`. `type` may also be **omitted entirely** on a message item (`{"role":"user","content":"hi"}` works, which is what the official SDKs emit)
- `{"type":"function_call","call_id","name","arguments"}` — a prior assistant tool-call turn (for multi-turn history you resend yourself)
- `{"type":"function_call_output","call_id","output"}` — a tool's result you're sending back

> ⚠️ **These three are what map to the hub.** Items carrying any other `type` — `reasoning`, `local_shell_call` and other Responses-side artifacts — are **skipped individually** and no longer reject the whole request. A client doing multi-turn replays the *entire* previous `output`, which necessarily contains such items, so treating them as errors failed on **turn two, not turn one** (fixed in v0.7.1). Extra keys *within* an accepted item (`id`, `status`, … as returned in a previous response's `output`) are ignored, so replaying prior output items verbatim is fine.
> ⚠️ **Built-in tools in the `tools` array are dropped.** Per the OpenAI spec a tools array carries more than `type:"function"` — `web_search`, `local_shell`, `file_search` and friends are **built-ins executed by OpenAI's own service, and by spec they have no `name` field at all**. This server's hub has no equivalent and cannot execute them, so they are **parsed, dropped, and logged as a WARN** (`responses_builtin_tool_dropped`, carrying `tool_type`) rather than failing the request (before v0.7.1 this returned `400 tools[N]: missing field name` — a single built-in killed the whole turn). **Consequence:** the model does not get that built-in capability (web search, for instance). Named `function` / `custom` tools work as before; `parameters` may be omitted and defaults to an empty object schema.

**Not supported (explicit, not silent):** `previous_response_id` — this server does not keep server-side conversation state. Sending a **non-empty** value returns a `400` `invalid_request_error` rather than silently ignoring it (an explicit `null` or `""` is treated as absent and passes). Resend the full conversation in `input` on every request (this is what Codex CLI already does).

**Response (Non-Streaming):**
```json
{
  "id": "resp_xxx",
  "object": "response",
  "created_at": 1715970000,
  "status": "completed",
  "model": "claude-sonnet-4.5",
  "output": [
    {
      "id": "msg_xxx",
      "type": "message",
      "role": "assistant",
      "status": "completed",
      "content": [
        {"type": "output_text", "text": "2 + 2 = 4"}
      ]
    }
  ],
  "usage": {
    "input_tokens": 10,
    "output_tokens": 5,
    "total_tokens": 15
  }
}
```

> [!NOTE]
> That is the **complete** shape — this server emits no other top-level keys. In particular `previous_response_id`, `instructions` and `error` are **absent**, not `null`, and an `output_text` part carries no `annotations`; `usage` has exactly the three counters shown, with no `input_tokens_details` / `output_tokens_details` breakdown. Read them defensively (`.get(...)`) if your client library expects the full OpenAI shape.
>
> One optional key can appear: when the upstream truncates or refuses the answer, `status` is `"incomplete"` (and so is the message item's `status`) and `incomplete_details` is added with `{"reason": "max_output_tokens"}` for truncation or `{"reason": "content_filter"}` for refusal. It is omitted entirely on a `"completed"` response. Both an output-budget cut-off and an exhausted context window report `max_output_tokens`.

> If all accounts reject during the opening pre-read, OpenAI Chat, Responses and Gemini return their protocol-specific non-200 error response (429 / 400 / 502) directly, without first sending HTTP 200 or a normal opening frame.

**Response (Streaming):** a spec-correct sequence of named SSE events, each carrying a monotonically increasing `sequence_number`. There is **no** `data: [DONE]` sentinel (that's a Chat Completions convention) — normal completion is signaled by `response.completed`; truncation or refusal by `response.incomplete`; failure by `response.failed`:

```
event: response.created
data: {"type":"response.created","sequence_number":0,"response":{...}}

event: response.in_progress
data: {"type":"response.in_progress","sequence_number":1,...}

event: response.output_item.added
data: {"type":"response.output_item.added","sequence_number":2,...}

event: response.content_part.added
data: {"type":"response.content_part.added","sequence_number":3,...}

event: response.output_text.delta
data: {"type":"response.output_text.delta","sequence_number":4,"delta":"2"}

event: response.output_text.done
data: {"type":"response.output_text.done","sequence_number":5,"text":"2 + 2 = 4"}

event: response.content_part.done
data: {"type":"response.content_part.done","sequence_number":6,...}

event: response.output_item.done
data: {"type":"response.output_item.done","sequence_number":7,...}

event: response.completed
data: {"type":"response.completed","sequence_number":8,"response":{...}}
```

For a tool call, `response.output_item.added` (type `function_call`) is followed by `response.function_call_arguments.delta` / `response.function_call_arguments.done` / `response.output_item.done` instead of the text events above.

**Function Calling Example:**
```bash
curl -X POST http://localhost:8080/openai/v1/responses \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "input": "What is the weather in Paris?",
    "tools": [
      {
        "type": "function",
        "name": "get_weather",
        "description": "Get weather for a city",
        "parameters": {
          "type": "object",
          "properties": {
            "city": {"type": "string"}
          },
          "required": ["city"]
        }
      }
    ]
  }'
```
Response `output` will contain a `function_call` item:
```json
{"id": "fc_xxx", "type": "function_call", "status": "completed", "call_id": "call_xxx", "name": "get_weather", "arguments": "{\"city\": \"Paris\"}"}
```

## Claude Compatible API

These endpoints follow Anthropic Claude API format. Anthropic Messages is the **internal hub format** — the other protocols are converted to and from it and reuse the same relay core.

### GET /claude/v1/models

List available models. Same 18-entry catalog as the other protocol `/models` endpoints, in the same order, rendered in Anthropic's shape — see the note under [GET /openai/v1/models](#get-openaiv1models). `has_more` is always `false` (there is no cursor pagination), `first_id` / `last_id` are the catalog's first and last ids, and `created_at` is the hard-coded constant `2026-01-01T00:00:00Z` on every entry.

**Request:**
```bash
curl http://localhost:8080/claude/v1/models \
  -H "Authorization: Bearer sk-your-api-key"
```

**Response** (abridged — `data` has 18 entries):
```json
{
  "data": [
    {"type": "model", "id": "claude-sonnet-4.5", "display_name": "Claude Sonnet 4.5", "created_at": "2026-01-01T00:00:00Z"},
    {"type": "model", "id": "claude-sonnet-4.6", "display_name": "Claude Sonnet 4.6", "created_at": "2026-01-01T00:00:00Z"},
    {"type": "model", "id": "claude-sonnet-5", "display_name": "Claude Sonnet 5", "created_at": "2026-01-01T00:00:00Z"}
  ],
  "has_more": false,
  "first_id": "claude-sonnet-4.5",
  "last_id": "gpt-5.6-sol"
}
```

### POST /claude/v1/messages

Generate messages using Claude API format.

**Request:**
```bash
curl -X POST http://localhost:8080/claude/v1/messages \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Hello"}
    ],
    "stream": false
  }'
```

**Request Body:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `model` | string | Yes | Model ID |
| `messages` | array | Yes | Message history. `content` is a string or an array of blocks: `text` / `image` / `tool_use` / `tool_result` |
| `system` | string or array | No | System prompt. Both a bare string and Anthropic's content-block array form (`[{"type":"text","text":"…"}]`, as sent by Claude Code and prompt-caching SDKs) are accepted |
| `stream` | boolean | No | Enable streaming |
| `tools` | array | No | Tool definitions |
| `max_tokens` | number | No | **Accepted and ignored** — see the note below |
| `temperature` | number | No | **Accepted and ignored** — see the note below |

> ⚠️ Same as on the OpenAI front end (see the [generation-controls note](#post-openaiv1chatcompletions)): `temperature` is not a field on the request struct and is dropped as an unknown key, and `max_tokens` is parsed but never forwarded to the upstream, so it does not cap the answer. A `stop_reason` of `"max_tokens"` reports the *upstream's own* output budget — not a limit you set — and an exhausted context window comes back as `"model_context_window_exceeded"`. (`stop_reason` is otherwise `"refusal"` for refusal, `"tool_use"` when the turn contains tool calls, else `"end_turn"`.)
>
> Note also that **this server does not require `max_tokens`** — omitting it returns `200`, it does not `400`/`422`. The official Anthropic SDKs still require it client-side, so keep sending it when you use one; the examples here do.

**Response:**
```json
{
  "id": "msg_xxx",
  "type": "message",
  "role": "assistant",
  "content": [
    {
      "type": "text",
      "text": "Hello! How can I help you?"
    }
  ],
  "model": "claude-sonnet-4.5",
  "stop_reason": "end_turn",
  "usage": {
    "input_tokens": 10,
    "output_tokens": 15
  }
}
```

**Response (Streaming):** standard Anthropic SSE — `message_start` → `content_block_start` → `content_block_delta` → … → `content_block_stop` → `message_stop`. Tool calls are carried via `tool_use` blocks and `input_json_delta`.

### POST /claude/v1/messages/count_tokens

Estimate token count for messages.

**Request:**
```bash
curl -X POST http://localhost:8080/claude/v1/messages/count_tokens \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
      {"role": "user", "content": "Hello"}
    ]
  }'
```

**Response:**
```json
{
  "input_tokens": 10
}
```

## Gemini Native API

These endpoints follow Google Gemini API format. **Responses are always camelCase**; requests accept camelCase and, like the official API, the proto snake_case aliases as well.

### GET /gemini/v1beta/models

List available models. Same 18-entry catalog as the other protocol `/models` endpoints, in the same order — see the note under [GET /openai/v1/models](#get-openaiv1models). Each entry carries only `name` (the catalog id prefixed with `models/`) and `supportedGenerationMethods` (the same two methods on every entry); `displayName` is omitted, and there are no `description` / `inputTokenLimit` / `outputTokenLimit` fields.

**Request:**
```bash
curl http://localhost:8080/gemini/v1beta/models \
  -H "Authorization: Bearer sk-your-api-key"
```

**Response** (abridged — `models` has 18 entries):
```json
{
  "models": [
    {"name": "models/claude-sonnet-4.5", "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]},
    {"name": "models/claude-sonnet-4.6", "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]},
    {"name": "models/claude-sonnet-5", "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]}
  ]
}
```

### POST /gemini/v1beta/models/{model}:generateContent

On upstream refusal, `finishReason` is `SAFETY`.

Generate content using Gemini format.

**Request:**
```bash
curl -X POST http://localhost:8080/gemini/v1beta/models/claude-sonnet-4.5:generateContent \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [{"text": "Hello"}]
      }
    ]
  }'
```

`contents[].parts` support `text` and `inlineData`; `systemInstruction` and `tools[].functionDeclarations` are honored. Tool calls are returned as `functionCall`. Inbound keys are accepted in both spellings — camelCase and the proto snake_case aliases (`system_instruction`, `tool_config`, `generation_config`, `max_output_tokens`, `inline_data`, `mime_type`, `function_call`, `function_response`, `function_declarations`) — but responses are always camelCase.

> ⚠️ **`generationConfig` has no effect.** Only `maxOutputTokens` is even parsed (every other key, `temperature` included, is dropped as an unknown field), and the parsed value is never forwarded upstream — so it does not cap the answer. A `finishReason` of `"MAX_TOKENS"` reports the *upstream's own* budget or an exhausted context window, not a limit you set. Nothing here errors; the request just returns `200` with an ordinary answer.
>
> **`toolConfig` is the one partial exception.** `functionCallingConfig.mode: "NONE"` **is** honored (the mode string is compared case-insensitively) — the tool specs are withheld from the upstream, so the model cannot call a function on that turn. `"AUTO"` is the default behavior anyway. `"ANY"` (force at least one call) **cannot** be expressed on the upstream wire and silently falls back to the default — do not rely on it. Nothing else in `toolConfig` is forwarded.

**Response:**
```json
{
  "candidates": [
    {
      "content": {
        "role": "model",
        "parts": [{"text": "Hello! How can I help?"}]
      },
      "finishReason": "STOP"
    }
  ],
  "usageMetadata": {
    "promptTokenCount": 10,
    "candidatesTokenCount": 5,
    "totalTokenCount": 15
  }
}
```

### POST /gemini/v1beta/models/{model}:streamGenerateContent

Stream content generation (SSE, `?alt=sse` shape, camelCase, no `[DONE]`).

**Request:**
```bash
curl -X POST "http://localhost:8080/gemini/v1beta/models/claude-sonnet-4.5:streamGenerateContent?alt=sse" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "contents": [{"role": "user", "parts": [{"text": "Hello"}]}]
  }'
```

**Response (SSE):**
```
data: {"candidates":[{"content":{"role":"model","parts":[{"text":"Hello"}]}}]}
data: {"candidates":[{"content":{"role":"model","parts":[{"text":"!"}]}}]}
```

> [!NOTE]
> The key may ride on any channel the gate accepts, in this priority order: `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > query (`?api_key=` > `?token=` > `?key=`). The Gemini-native `x-goog-api-key` header and `?key=` parameter **are** honored, so the official `google-genai` SDK works with nothing but a `base_url` swap. What has to change is the *value*: always pass **this service's** API key, never a real Google/OpenAI vendor key.

## Admin API

The admin panel at `/admin` (a static SPA embedded via rust-embed) is backed by the `/api/admin/*` API. Every endpoint below is authenticated with `adminApiKey` (falling back to `apiKey` if unset; if both are empty the admin API is open — do not expose such a deployment). Auth is carried the same way as the protocol gate — all six channels apply (`Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > `?api_key=` > `?token=` > `?key=`); use `?api_key=` for the SSE log stream, which cannot set headers. Response bodies are camelCase **except `GET /api/admin/config` and `GET /api/admin/models`, which are snake_case to match the panel's data model**. The legacy endpoints are snake_case throughout: `GET /admin/api/config` serves the very same view as `/api/admin/config`, and in `GET /admin/api/stats` **both** the `summary` and every entry of `accounts[]` are snake_case (`last_used_unix`, `in_cooldown`, `auth_method`, `expires_at_unix`, `has_profile_arn`, `cooldown_until`) — do not parse them as camelCase. Admin responses **never contain account access/refresh tokens** (`GET /api/admin/credentials` exposes status only).

> [!WARNING]
> Admin responses are **not** secret-free. `GET`/`POST /api/admin/api-keys` return every outbound key as full plaintext in the `key` field, and `GET /api/admin/server-info` returns `masterApiKey` as full plaintext; only `GET /api/admin/config/auth-keys` and `GET /api/admin/config` are masked. There is no read-only admin role — anything holding the admin key can read, create and rotate every key. Treat admin responses as secrets: do not paste them into issues, logs or third-party tooling.

> [!NOTE]
> **Every paginated admin endpoint shares one convention.** The query keys are `?page=` and `?page_size=` — **snake_case**, matching the request struct; a camelCase `pageSize` in the query string is simply an unknown key and the default applies. Defaults are `page=1` and `page_size=20`. `page_size` is raised to at least `1`, `page` is clamped into `[1, totalPages]`, and the response envelope is camelCase: `{records, total, page, pageSize, totalPages}`. An unknown id or an empty store is **not** a `404` — it answers `records: []` with `total: 0`, `page: 1`, `totalPages: 0`.
> This applies to `/api/admin/credentials/{id}/usage/records`, `/failure-logs`, `/throttle-logs`, `/api/admin/usage/daily/{date}/records` and `/api/admin/api-keys/{id}/usage/records`. The user-facing `GET /api/user/usage/records` uses the same shape and query keys but defaults to `page_size=50`.

### GET /api/admin/config/client-identity

CLI uses `runtime.{region}.kiro.dev` and `management.{region}.kiro.dev`. The `kiroVersion` in `GET /api/admin/server-info` reflects the globally selected endpoint, not per-account overrides. `GET /api/admin/config` retains its existing fields, including the IDE `kiro_version`.

Returns the running values (the three top-level fields), the saved values that take effect after a restart (`saved`; keys absent from the config file take their defaults), whether the two differ (`restartRequired`), and the most recent upstream update requirement in this run (`null` if none). The panel edits `saved`.

```http
GET /api/admin/config/client-identity
Authorization: Bearer <adminApiKey>
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"cli"},"restartRequired":true,"lastUnsupportedVersionAt":null}
```

### GET /api/admin/config/client-identity/check

Fetches the latest official IDE and CLI versions together (CLI tries `prod.download.cli.kiro.dev` first, then the identical `desktop-release.q.us-east-1.amazonaws.com`); either failure returns 502, for example `{"error":"official request failed"}`. On success the previous endpoint's response is extended with `latestIdeVersion`, `latestCliVersion`, `checkedAt` (UTC+8) and `checkedAtTimezone` (`Asia/Shanghai`).

```http
GET /api/admin/config/client-identity/check
Authorization: Bearer <adminApiKey>
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide"},"restartRequired":false,"lastUnsupportedVersionAt":null,"latestIdeVersion":"1.7.25","latestCliVersion":"3.10.2","checkedAt":"2026-11-15T12:00:00+08:00","checkedAtTimezone":"Asia/Shanghai"}
```

### PUT /api/admin/config/client-identity

All three fields are optional. Versions must have three nonempty ASCII-digit components separated by dots (for example `1.4.178`); the endpoint must be `ide-runtime`, `ide` or `cli`. Invalid values return 400 `{"error":"invalid client identity"}`; configuration read/write failures return 500. Only the fields present in the request are written; all other fields and keys are preserved. The running configuration is unchanged: restart to apply. The response is the same as `GET`. Changing only the IDE version does not change the endpoint; set `upstreamEndpoint` for that.

```http
PUT /api/admin/config/client-identity
Authorization: Bearer <adminApiKey>
Content-Type: application/json

{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"cli"}
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"cli"},"restartRequired":true,"lastUnsupportedVersionAt":null}
```

### GET /api/admin/credentials

Get the account pool status. This is also the implicit login check — a `200` means the key is valid.

**Request:**
```bash
curl http://localhost:8080/api/admin/credentials \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "total": 3,
  "available": 2,
  "currentId": -1,
  "credentials": [
    {
      "id": 12345,
      "priority": 1,
      "weight": 1,
      "disabled": false,
      "failureCount": 0,
      "isCurrent": false,
      "expiresAt": "2026-07-25T12:00:00Z",
      "authMethod": "social",
      "hasProfileArn": true,
      "successCount": 128,
      "lastUsedAt": "2026-07-25T11:59:00Z",
      "hasProxy": false,
      "hasProxyPassword": false,
      "healthStatus": "healthy",
      "statusReason": "none",
      "throttleCount": 0
    }
  ]
}
```

> **`failureCount` is the lifetime failure count and `throttleCount` the number of throttle events.** The two used to be crossed — the first carried the consecutive-failure counter (zeroed by a success or a cooldown), the second carried lifetime failures — so a banned account read "Throttles 1, Failures 0", reporting a suspended account as something that just needs a minute.

`statusReason` is why the account is currently unavailable, or why its most recent failure happened — `none` / `banned` (upstream suspended the account) / `quota` / `token_expired` / `throttled` / `refresh_denied`.

> **The following accounts are not selected and not counted in `available`:**
> - `banned`: upstream has suspended the account. The verdict is saved in `credentials.json`, survives a restart, and can only be lifted with Reset.
> - `quota`: the quota is used up. The reset time is saved, and the account cannot be selected before then, even after a restart. It recovers on its own once that time passes; if it was disabled because a request ran out of quota, it also needs a Reset or a restart, or is retried automatically when no other account is available.
> - Two consecutive `401` / `403` responses without a clear reason: disabled until a Reset or a restart; also retried automatically when no other account is available.
> - In cooldown: `429`, `5xx` and network errors are retried with backoff as transient failures; three in a row put the account in cooldown for 90 seconds, after which it recovers on its own. These two kinds of failure share one counter, which a single success clears and which is not saved.
>
> Reset is `POST /api/admin/credentials/{id}/reset`. Every other `statusReason` is informational and clears on the account's next success.

> **v0.21.0: IDE new endpoint (default)**
>
> - The old upstream host `q.{region}.amazonaws.com` has been disabled, so requests now go to the new `runtime` / `management.{region}.kiro.dev` services. `upstreamEndpoint` takes three values: `ide` (old q host, never switched to automatically), `ide-runtime` (default), `cli`. Token refresh is unchanged.
> - A config without an explicit `upstreamEndpoint` uses `ide-runtime` after upgrade. Set `"ide"` to keep the old q host, or `"cli"` for the CLI endpoint.
>
> **v0.20.0: Client identity**
>
> - The old IDE client version is disabled upstream; upgrading is required. Defaults are IDE `1.7.25`, Node `24.22.1` and conversation SDK `1.0.44`. Change or remove an explicit `"kiroVersion": "0.11.107"` in `config.json` or requests remain rejected.
> - Social and Builder ID receive the default `profileArn` offline at startup. Missing enterprise IAM Identity Center profiles are looked up with `ListAvailableProfiles`: use the sole result, warn and use the first of several, or report a configuration error for none. The result is persisted; administrators can set it manually.
> - An unsupported client version is a global error: no retries, no account switching, no failure penalty; 400 is returned in the protocol-native error shape, logged at error level, and the panel shows the latest occurrence in this run. A missing, invalid or undiscoverable `profileArn` only concerns the current account: it is not penalized, the request moves on to the next account, and 400 is returned only when every account fails. A "no profile found" result is cached for 10 minutes and a failed lookup backs off for 30 seconds (both reset when the account is edited); a 401/403 during lookup forces a token refresh and one retry first.
> - An optional CLI endpoint: `upstreamEndpoint` defaults to `ide` and can be set to `cli`, in which case conversations, web search, model listings and balance use the new services. Token refresh is unchanged. Conversation, model listing and balance are verified working.
> - The panel checks current official IDE / CLI versions, highlights outdated versions and saves identity settings for the next restart. The API returns both the running values and the saved values pending restart (`saved`, `restartRequired`); the panel edits the saved values and submits only changed fields. Changing only the IDE version does not switch services.
>
> **v0.19.0: streaming retries, account status and usage records**
>
> - A streaming request counts as an account success only after the upstream stream ends normally without error. A midstream error counts only as failure; an intentional client disconnect counts as neither. An upstream refusal that ends normally still counts as success.
> - All four protocols pre-read streaming openings until actual content: an error after metering or a disconnect mid-frame at the start can trigger an account retry; keepalives continue during pre-read. If all accounts reject at the start, the protocol's non-200 error response is returned without a normal opening frame (429 for throttling, 400 for parameters, 502 otherwise).
> - A non-streaming response cut off mid-frame is retried on another account instead of returned as a successful partial answer. Individual malformed frames are still skipped whole; normal completion is not a failure.
> - Failed requests with neither output nor upstream metering produce no record. Upstream exception frames or error events, transport interruption or stream truncation with consumption are recorded as `failed: true`. An intentional client disconnect with consumption is recorded as `failed: false`; old records also default to `false`.
> - In `usage/summary`, `successfulRequests` counts non-failed records; `failedRequests` counts 401/403/429 logs plus other failed records. Failed 401/403/429 records contribute consumption without being counted again as requests. Each request counts once; tokens, credits and cost include all records, while average latency uses only non-failed records.
> - When upstream provides no token metering, OpenAI Chat `usage` (including streaming `include_usage`), Responses `usage` and Gemini `usageMetadata` now use estimates, as in Anthropic: input is estimated from the converted request (previously 0), and output is the character count divided by 4 rounded up (previously rounded down), including tool-call names and arguments. Upstream metering still takes precedence when provided.
>
> **v0.18.1: upstream error events and account tokens**
>
> - The ordinary upstream events `error`, `throttlingError`, `validationError`, `serviceUnavailableError`, `InternalServerException`, `ThrottlingException`, `ValidationException`, and `ServiceUnavailableException` now follow the same error path as exception frames instead of treating empty or partial answers as successes. Throttling maps to 429, validation to 400, and other server errors to 502. All four protocols return their native error shapes in streaming and non-streaming responses; Responses streaming terminates with `response.failed`. The account pool receives the corresponding signals, with throttles counted toward cooldown decisions. The error's `reason` is now passed to the account pool as well: an in-stream `INVALID_MODEL_ID` (the account does not support the model) is retried on another account without penalizing this one; exception frames behave the same way.
> - IAM Identity Center authorization-code login, Builder ID device-code login, SSO Token import, and token refresh now always save `accessToken` rather than preferring `idToken`. Existing credentials need no migration: their next refresh replaces the token automatically. Social (Google/GitHub) and Kiro API Key accounts are unaffected.
>
> **v0.18.0: upstream refusal contract**
>
> - Upstream `metadataEvent` with `stopReason: "refusal"` or `stopDetails.refusal` is no longer discarded. Streaming and non-streaming responses use native refusal signals: Anthropic `stop_reason: "refusal"` (streaming `message_delta`); Chat Completions `finish_reason: "content_filter"`; Responses `status: "incomplete"` with `incomplete_details: {"reason":"content_filter"}` (streaming `response.incomplete`); Gemini `finishReason: "SAFETY"`.
> - Previously emitted text is preserved; no content is invented and the refusal reason is not inserted into the answer. Refusal takes precedence over tool calls and truncation. Non-streaming responses discard that turn's tool calls; streaming ignores tool frames received after the refusal. Tool calls already streamed cannot be retracted: clients must check the finish reason and not execute tool calls from a refused turn.
> - Refusals are not retried, do not trigger account switching, and do not count as account failures. Upstream `category`, `explanation`, and `recommendedModel` are each truncated to 200 characters and logged at warn level in `upstream_refusal` with account ID and model.
>
> **v0.17.0: contract changes across three protocols**
>
> - **Extended thinking now works on OpenAI / Gemini / Responses** (it was hard-coded off in the
>   hub request, so nothing you sent could enable it). Use each protocol's own knob:
>   `reasoning_effort` (OpenAI), `thinkingConfig` (Gemini), `reasoning` (Responses).
> - **New response fields**: OpenAI emits thinking on `choices[].delta.reasoning_content` (a field
>   parallel to `content`; clients that don't know it simply ignore it); Gemini emits a part with
>   `thought: true`; Responses emits a `reasoning` output item plus
>   `response.reasoning_summary_text.delta`. **Enabling thinking without stripping it is harmful** —
>   the reasoning text would otherwise land in the body, so the two sides go together.
> - **Those three protocols now carry session identity.**
> - **SSE keep-alive for Gemini streaming**: intermediate proxies no longer drop the connection
>   while upstream is slow to first byte.
> - **A CORS layer** — browser-based cross-origin clients can now call the protocol endpoints.
> - **A `KIRO_API_KEY` env var** — start the service from a single Kiro API Key with no credentials
>   file in the mounted volume; it is merged into the account pool at startup and persisted, and an
>   identical key is not imported twice.
>
> **v0.17.1**: those three streaming exits could **swallow the tail of a response** (when it ended
> in a `<`, e.g. `<div` in code). Fixed. The native Anthropic exit was never affected.

> **v0.16.0: two admin-side behavioural changes**
> - **A priority change now takes effect immediately.** Under sticky selection it previously did not
>   trigger reselection, so the change had no effect until the current account became unusable.
> - **The pool now heals itself when every account has been stopped.** A burst of upstream failures
>   no longer leaves the pool permanently unusable until someone restarts it. Self-healing never
>   revives accounts that are persistently disabled, banned, or still inside their quota window.
> **v0.15.0: two behavioural changes**
> - **Quota exhaustion is persisted with its reset time** (credentials gain `quotaResetUnix`). It
>   used to live only in memory, so every restart forgot it and rediscovered it using real user
>   requests, which failed in the meantime. It now survives restarts, and a restarted
>   service picks the account up again once the reset time passes. The time comes from the balance
>   API's `nextResetAt` when available. The admin "reset" control clears the marker.
> - **The server-side `web_search` tool is now actually implemented.** When it is the only tool
>   declared, the request is intercepted, sent to the upstream MCP endpoint, and answered with
>   `server_tool_use` and `web_search_tool_result` content blocks, sent as an SSE event stream when
>   `stream: true` is set (since v0.23.3). Requests that mix it with other
>   tools are not intercepted — there the model decides which tool to call. A failed search
>   returns an empty result set rather than a 5xx.
> **v0.14.0: `tlsBackend` is configurable.** Set `"tlsBackend": "native-tls"` (default) or
> `"rustls"`; the change takes effect on restart. The two differ in trust handling — native-tls
> uses the system store, rustls carries its own roots — and behind a **self-signed-CA proxy**
> typically only one of them completes the handshake, presenting as "cannot refresh tokens" or
> "cannot connect" with nothing on the surface pointing at TLS. An unrecognised value falls back
> to the default with a warning rather than preventing startup.
> **v0.13.0: extended thinking, token accounting and context windows**
> - **`thinking` now actually works.** Both `{"type":"enabled","budget_tokens":N}` and
>   `{"type":"adaptive"}` are translated into the directive upstream understands, and the
>   reasoning comes back as proper `thinking` content blocks (`thinking_delta` when streaming).
>   The field used to be dropped silently, and upstream's reasoning text was passed through as if
>   it were the answer. On the other three protocols (OpenAI / Gemini / Responses) there is no
>   thinking block, so the reasoning is **folded into the text** rather than discarded.
> - **Token estimation is script-weighted** — roughly 1.5 characters per token for CJK against 4
>   for Latin. The previous global chars/4 under-counted Chinese about threefold, which fed both
>   usage statistics and USD-denominated limits. Streaming used to report **0 input tokens**; it
>   now uses the same estimate.
> - The model list gained **`context_window`** (how much it can read), separate from `max_tokens`
>   (how much it can write). Upstream's `maxInputTokens` is used when present; the static catalog
>   is only a fallback. Everything used to be reported as 200K, under-reporting a 1M-context model
>   fivefold.
> **v0.12.0: selection priority and mixed-tier pools**
> - `priority` (lower number wins) **now actually drives selection**. In the Priority mode the
>   relay switches to the eligible account with the smallest priority. It used to be a mere alias
>   for `weight` and never affected selection, so the "set priority" control was a no-op in the
>   default mode. **An account without a `priority` gets `999`**; set it when adding or importing, or via
>   `POST /api/admin/credentials/{id}/priority`.
> - With accounts on different subscription tiers (FREE, API-key and so on), it is normal for a
>   model to exist on only some of them: `/v1/models` returns the **union** across the pool. When
>   a request names such a model the relay skips accounts that do not offer it, and returns `400`
>   only when **no** account can serve it, with a message that says exactly that.
> - "This account lacks that model" is remembered (in memory only; relearned after a restart), so
>   later requests skip those accounts instead of rediscovering it with an upstream 400 each time.
> **Tool contract changes in v0.11.0** (these affect clients directly):
> **v0.11.1: a tool's `description` is guaranteed non-empty on the wire.** Upstream answers an empty description with `400 Invalid tool use format / REQUEST_BODY_INVALID` and rejects the **entire request**; when you omit one, this service falls back to the tool name. That reason is now classified as **deterministic** and returned as a `400` directly, instead of being retried across accounts and surfacing as a 502.
> - `tools[].type` is now accepted. Anthropic's **server-side tools** (`web_search_20250305`
>   and friends) carry no `input_schema`, and that field used to be mandatory — so the request
>   was rejected with a 400 by this service before it ever reached upstream.
> - `tools[].input_schema` is **normalized** into a shape upstream reliably accepts (filling in
>   `type` / `properties` / `required` / `additionalProperties`). **Shape only — semantics are
>   untouched**, and already-valid fields are preserved verbatim.
> - `tools[].name` longer than **63** characters is shortened to `prefix_<8 hex>` on the wire and
>   **restored** to the name you declared in the response, on both the streaming and
>   non-streaming paths, so clients see no difference.
> - A tool's `description` is always a string on the wire (empty when absent) — never `null` —
>   and is truncated at 10000 characters on a character boundary.
>
> Also new: `POST /api/admin/credentials/{id}/refresh` forces an immediate token rotation, to
> answer whether an account's refreshToken is still valid. API Key (ksk) credentials return 400,
> since there is nothing to rotate.
> **Proxy fields became effective in v0.10.1.** Previously `proxyUrl` / `proxyUsername` /
> `proxyPassword` were accepted by the API but **never persisted**, and `hasProxy` was always
> `false` — the panel reported success while traffic went out direct. Now: precedence is
> **credential `proxyUrl` > global `proxyUrl` > direct**; a credential value of `"direct"`
> (case-insensitive) forces that account to bypass a configured global proxy. `http://`,
> `https://` and `socks5://` are supported, and `hasProxy` reflects whether the account
> has an account-level or global proxy selected.
>
> One account's **data plane, token refresh, balance query, model list and background renewal
> all share the same exit.** An unparseable proxy URL in a config file is logged at `error` level
> and the account uses the default exit, as if no proxy were configured; since v0.23.2 the
> admin API rejects such a URL with `400`.

> [!NOTE]
> Every field shown above always serializes. Four further fields, `email`, `nickname`, `proxyUrl` and `proxyUsername`, appear only when the account actually carries them. `expiresAt` and `lastUsedAt` are always present but hold `null` when the underlying timestamp is unset.
>
> `priority` mode keeps using one account, and `isCurrent` marks the one in use. It carries no meaning before the first request after startup or in `balanced` mode. The top-level `currentId` is always `-1`; do not use it. `hasProxy` tells whether an account-level or global `proxyUrl` is selected for the account; it is `false` for an account set to `"direct"`. It does not cover proxies from environment variables, nor does it mean the proxy has been verified.
>
> `priority` (lower number wins) and `weight` (share of traffic under `balanced`) are independent values. `healthStatus` is one of `disabled` (turned off by an admin, or stopped while the service runs because of exhausted quota or auth failures) | `unhealthy` (in cooldown, banned upstream, or, out of quota and still waiting for the reset) | `warning` (has failure strikes) | `healthy`.

### POST /api/admin/credentials

Add, update and batch import accept optional `provider` (`social`, `builder_id`, `idc`, `api_key`) and `profileArn`. For batch import, nested `credentials` values take precedence; an unknown `provider` is ignored. Per-account `endpoint` (`ide-runtime` / `ide` / `cli`) is supported in credential files only and overrides the global endpoint; these admin APIs do not accept it. Account lists expose `hasProfileArn`, not the ARN itself.

Add one credential to the pool and persist it.

Only `refreshToken` is required (plus `clientId` + `clientSecret` when `authMethod` is `idc`). The access token and its expiry are **not accepted here** — they are left empty and filled in by the first automatic refresh. Unknown keys (including `accessToken` / `expiresAt`) are silently ignored, not rejected, so a request carrying them still returns `200` while those values are dropped. Other optional keys: `authMethod`, `email`, `nickname`, `profileArn`, `priority`, `weight`, `authRegion`, `apiRegion`, `machineId`, `proxyUrl`, `proxyUsername`, `proxyPassword`. `priority` defaults to `999` and `weight` to `1`; neither is derived from the other.

If the account is already in the pool (same `refreshToken` or `kiroApiKey`), the response is `200` with `duplicate: true` and the existing `credentialId`, and the submitted values are **not** saved.

**Importing with a Kiro API Key (`ksk_…`)** is the other route: send `kiroApiKey` (alias `ksk`) **instead of** `refreshToken`. For such a credential the key **is** the data-plane bearer — nothing is exchanged, refreshed or expires, and the OAuth path is bypassed entirely, so no `refreshToken`, `clientId`, `clientSecret` or `expiresAt` is needed.

```bash
curl -X POST http://localhost:8080/api/admin/credentials \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"kiroApiKey": "ksk_xxx"}'
```

On disk (editing `credentials.json` directly works too):

```json
{"kiroApiKey": "ksk_xxx", "authMethod": "api_key"}
```

**A present `kiroApiKey` decides the auth method regardless of what `authMethod` says** — declaring `idc` while carrying a key would otherwise fall into the "clientId and clientSecret are required" check and reject a credential that is in fact complete.

Conversely, a credential declaring `authMethod: api_key` **without** a `kiroApiKey` is self-contradictory: it has no bearer to offer, yet counts as an API-key credential and so is never refreshed, leaving it to spin through cross-account retries and fail at the same point every time it is selected. Such credentials are **disabled on load**, and **Reset refuses to revive them** — resetting clears strikes, cooldowns and verdicts, none of which changes the configuration, so the credential would walk straight back into the same failure. Fix the configuration and restart.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{
    "refreshToken": "...",
    "authMethod": "social",
    "profileArn": "arn:aws:codewhisperer:us-east-1:...:profile/..."
  }'
```

### PUT /api/admin/credentials/{id}

Add, update and batch import accept optional `provider` (`social`, `builder_id`, `idc`, `api_key`) and `profileArn`. For batch import, nested `credentials` values take precedence; an unknown `provider` is ignored. Per-account `endpoint` (`ide-runtime` / `ide` / `cli`) is supported in credential files only and overrides the global endpoint; these admin APIs do not accept it. Account lists expose `hasProfileArn`, not the ARN itself.

Update an existing credential.

**Request:**
```bash
curl -X PUT http://localhost:8080/api/admin/credentials/12345 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"nickname": "Primary"}'
```

**Changing the proxy:** `proxyUrl`, `proxyUsername` and `proxyPassword` are each optional, and an omitted field is left unchanged (effective since v0.23.2; this endpoint used to ignore all three).

- `proxyUrl` accepts `http://`, `https://`, `socks4://`, `socks4a://`, `socks5://` and `socks5h://`. A bare `host:port` is treated as `http://`, and an embedded `user:password@` is split into the other two fields. An empty string removes the account-level proxy and falls back to the global one; `"direct"` bypasses any proxy. Both also clear the username and password.
- An empty `proxyUsername` means the proxy needs no authentication and clears the password too. An empty `proxyPassword` clears only the password.
- `"direct"` also ignores proxies set in environment variables such as `HTTPS_PROXY`. SOCKS4 proxies do not support a username or password, so switching to a SOCKS4 URL also clears any stored ones.
- An unusable URL, or a username or password that cannot be used (no proxy URL, or a SOCKS4 proxy), returns `400` and nothing in the request is applied. `POST /api/admin/credentials` validates the same way.

New requests use the new proxy as soon as it is saved; requests already in flight are not affected. `GET /api/admin/credentials` returns `proxyUrl` and `proxyUsername` (omitted when not set on the account) plus `hasProxyPassword`; the password itself is never returned. If a URL saved by an earlier version is not in a supported format, `proxyUrl` is returned as `unrecognized` instead of the original text.

```bash
curl -X PUT http://localhost:8080/api/admin/credentials/12345 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"proxyUrl": "socks5://127.0.0.1:1080"}'
```

### DELETE /api/admin/credentials/{id}

Remove a credential from the pool.

**Request:**
```bash
curl -X DELETE http://localhost:8080/api/admin/credentials/12345 \
  -H "Authorization: Bearer sk-your-admin-key"
```

### POST /api/admin/credentials/{id}/disabled

Enable/disable an account. Takes effect immediately and is written to `credentials.json`, so it survives a restart. Body `{disabled:bool}`; returns `{success,message}`.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/disabled \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"disabled": true}'
```

### POST /api/admin/credentials/{id}/priority

Set an account's selection priority: **the lower the number, the earlier it is picked**. The default is `999`, negative values become `0`, and it applies in `priority` mode. It is independent of `weight` (higher = larger share under `balanced`).

Body is `{"priority": <int>}` only. `priority` is required — omitting it returns `422`. There is **no** separate `weight` field on this endpoint; an extra `weight` key is silently ignored. To set the weight explicitly, use `PUT /api/admin/credentials/{id}` with `{"weight": N}`.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/priority \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"priority": 2}'
```

### POST /api/admin/credentials/{id}/reset

Clear an account's consecutive-failure counter and cooldown (the cumulative `failureCount` is kept), and lift a stop caused by exhausted quota, auth failures or an upstream suspension. Accounts turned off by an admin or permanently disabled for invalid credentials are not affected.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/reset \
  -H "Authorization: Bearer sk-your-admin-key"
```

### POST /api/admin/credentials/batch-import

Add, update and batch import accept optional `provider` (`social`, `builder_id`, `idc`, `api_key`) and `profileArn`. For batch import, nested `credentials` values take precedence; an unknown `provider` is ignored. Per-account `endpoint` (`ide-runtime` / `ide` / `cli`) is supported in credential files only and overrides the global endpoint; these admin APIs do not accept it. Account lists expose `hasProfileArn`, not the ARN itself.

Bulk import credentials. The payload is always wrapped in a required `data` key — posting a bare array returns `422`. `data` itself may be an array, a KAM `{accounts: [...]}` object, or a single object; each row is normalized/validated/persisted independently. As with the single-credential endpoint, only `refreshToken` (plus `clientId`/`clientSecret` for `idc`) is required. `priority` (lower number wins, default `999`), `weight` (default `1`), `provider` and `profileArn` are also honored, while `accessToken` / `expiresAt` are ignored during normalization. `email`, `nickname`, `authRegion` and `apiRegion` are read only from the outer object, not from a nested `credentials` object.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/batch-import \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{
    "data": [
      {"refreshToken":"...","authMethod":"social","email":"a@x.io"}
    ]
  }'
```

**Response:**
```json
{
  "success": true,
  "message": "imported 1 of 1 credential(s), 0 duplicate, 0 failed",
  "total": 1,
  "added": 1,
  "duplicate": 0,
  "failed": 0,
  "results": [{"index": 1, "status": "added", "credentialId": 2, "email": "a@x.io"}]
}
```

Per-item `index` is **1-based**. `status` is `added` | `duplicate` | `failed`; `credentialId` / `email` / `error` are omitted when absent. There is **no** per-item `success` field — filter on `status` instead. Top-level `success` is `true` only when `failed == 0`.

### POST /api/admin/login/builderid/start · /api/admin/login/builderid/poll

AWS Builder ID device-code login. `start` returns a device code and verification URL; `poll` returns `{success,completed,status,interval?,credentialId?,email?}` and persists the credential on success. Brings in a new Kiro account without hand-editing `credentials.json`.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/login/builderid/start \
  -H "Authorization: Bearer sk-your-admin-key"
```

### POST /api/admin/login/iam-sso/start · /api/admin/login/iam-sso/complete

IAM Identity Center (SSO) login. `start` returns `{sessionId,authorizeUrl}`; `complete` consumes the callback URL (validates `state`) and persists the credential.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/login/iam-sso/start \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"startUrl": "https://xxx.awsapps.com/start", "region": "us-east-1"}'
```

### POST /api/admin/login/sso-token

Bulk-import raw bearer/SSO tokens (one per line).

`bearerToken` is required (omitting it returns `422`) and holds the **whole newline-separated blob** — the server splits it per line, skips blank lines and caps the batch at 200 entries. `region` is optional and falls back to the hard-coded literal `us-east-1` — **not** to the server's configured `REGION`, so a deployment started with another region must pass it explicitly. Per-line failures come back in `failed[]` as `{lineIndex, error}` with the **0-based** line number of the original input.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/login/sso-token \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"bearerToken": "token1\ntoken2", "region": "us-east-1"}'
```

**Response:**
```json
{
  "added": 2,
  "duplicate": 0,
  "failed": []
}
```

### GET /api/admin/api-keys · POST /api/admin/api-keys

List / create the outbound API keys you hand to callers. Both responses carry each key's `key` field as **full plaintext** — the panel needs the real value for its copy button and masks it client-side only.

**Request:**
```bash
curl http://localhost:8080/api/admin/api-keys \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
[
  {
    "id": 1,
    "key": "sk-c8a63d2e6323ca12efd128144f621e8f",
    "name": "My Key",
    "enabled": true,
    "createdAt": "2026-07-25T12:00:00Z",
    "expiresAt": null,
    "spendingLimit": null,
    "limitUnit": "usd",
    "durationDays": null,
    "activatedAt": null
  }
]
```

### PUT /api/admin/api-keys/{id} · DELETE /api/admin/api-keys/{id}

Update (label / limits / status) or delete an API key. `{id}` is the numeric key id from the list response, not the `sk-…` key string.

Accepted body fields: `name`, `enabled`, `expiresAt`, `spendingLimit`, `limitUnit`, `durationDays`, `boundCredentialIds`. All are optional — an omitted field is left unchanged, while an explicit `null` on `expiresAt` / `spendingLimit` / `durationDays` / `boundCredentialIds` clears it. Unknown keys are silently ignored, so note that the status flag here is **`enabled`** (API keys), not the `disabled` used by the credential endpoints — sending `disabled` returns `200` without changing anything.

**Request:**
```bash
curl -X PUT http://localhost:8080/api/admin/api-keys/7 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"name": "My Key", "enabled": false}'
```

### GET /api/admin/api-keys/usage · GET /api/admin/api-keys/{id}/usage

Usage across all keys, or a single key's usage. `DELETE /api/admin/api-keys/{id}/usage` resets it. Paginated records at `GET /api/admin/api-keys/{id}/usage/records?page=&page_size=`.

**Request:**
```bash
curl http://localhost:8080/api/admin/api-keys/usage \
  -H "Authorization: Bearer sk-your-admin-key"
```

### GET /api/admin/credentials/{id}/usage/records · /usage/today

Paginated per-account usage records (newest first), or today's summary for one account. Both take the numeric account id in the path and neither `404`s on an unknown id — records answers an empty page, `usage/today` answers a zero summary.

**Request:**
```bash
curl "http://localhost:8080/api/admin/credentials/12345/usage/records?page=1&page_size=20" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response** (`/usage/records`):
```json
{
  "records": [
    {
      "model": "claude-sonnet-4.5",
      "failed": false,
      "inputTokens": 1200,
      "outputTokens": 340,
      "estimatedCost": 0.0123,
      "creditsUsed": 0.0171,
      "createdAt": "2026-07-25T11:59:00Z",
      "credentialId": 12345,
      "credentialLabel": "Primary",
      "clientIp": "203.0.113.7"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 20,
  "totalPages": 1
}
```

`failed` indicates failure from an upstream exception frame or error event, transport interruption, or stream truncation. An intentional client disconnect is `false` even after consumption; old records default to `false`. This field also applies to `records[]` in `GET /api/admin/credentials/{id}/usage/records`, `GET /api/admin/api-keys/{id}/usage/records`, `GET /api/admin/usage/daily/{date}/records` and `GET /api/user/usage/records`.

`model`, `inputTokens`, `outputTokens`, `estimatedCost`, `createdAt`, `failed` and `credentialId` always serialize; `creditsUsed`, `cacheReadInputTokens`, `cacheCreationInputTokens`, `clientIp` and `credentialLabel` are omitted when absent. `credentialLabel` is resolved from the pool as nickname → email → `#{id}`. `creditsSaved` is declared on the record but never produced, so it is always absent.

**Request** (`/usage/today`):
```bash
curl http://localhost:8080/api/admin/credentials/12345/usage/today \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "date": "2026-07-28",
  "credentialId": 12345,
  "totalRequests": 42,
  "totalInputTokens": 50000,
  "totalOutputTokens": 12000,
  "totalCost": 0.42,
  "totalCredits": 0.58
}
```

`date` is the **UTC+8** calendar day, and so is the window being summed — the day rolls over at 16:00 UTC, not at midnight UTC. `totalCreditsSaved` is declared but never produced, so it is always absent. This endpoint takes no query parameters.

### GET /api/admin/credentials/{id}/failure-logs · /throttle-logs

Recent failure / throttle events for one account, newest first. `failure-logs` holds the auth failures (`statusCode` is the real `401` / `403`), `throttle-logs` holds upstream `429` responses and quota-exhausted events (`statusCode` is the hard-coded constant `429`). Both share one response shape and the paginated-endpoint convention above, and both answer an empty page instead of `404` for an unknown id.

**Request:**
```bash
curl "http://localhost:8080/api/admin/credentials/12345/throttle-logs?page=1&page_size=20" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "records": [
    {
      "credentialId": 12345,
      "requestType": "api",
      "statusCode": 429,
      "responseBody": "<upstream response body, truncated>",
      "createdAt": "2026-07-25T11:59:00Z"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 20,
  "totalPages": 1
}
```

`requestType` is the literal `"api"` on every event today — nothing else is ever recorded. `responseBody` is the upstream body truncated to 2000 characters for failures and to **200** characters for throttles. Both logs keep at most 500 events per account (oldest dropped), so they are a recent-history window, not a complete audit trail.

### GET /api/admin/credentials/{id}/balance

Get an account's balance (5-minute cached). `quotaExhausted` tells whether the account is currently unselectable because its quota is used up; after a manual Reset it becomes `false`, while `remaining` may still be a cached `0`.

**Request:**
```bash
curl http://localhost:8080/api/admin/credentials/12345/balance \
  -H "Authorization: Bearer sk-your-admin-key"
```

### GET /api/admin/credits/global

Aggregate remaining credits across the pool. **Read-only over the shared balance cache — it never calls upstream.**

For every account in the pool it reads that account's cached balance snapshot and sums `remaining` — **without filtering on TTL**. The 5-minute TTL answers "should we re-query upstream", not "should we display": summing only still-fresh entries meant that after five minutes without opening the accounts page the global-credits card went blank, even though every account's balance was sitting on disk, forcing a manual refresh — precisely the upstream call this cache exists to avoid. Accounts with no cached entry at all are still skipped silently and are never fetched here. `oldestCacheUnix` is the earliest fetch time among the snapshots that were summed, so the UI can state how old the figure is. So `cachedCount` < `totalCount` simply means the rest have not been warmed yet — warm them via `GET /api/admin/credentials/{id}/balance` (or by opening the accounts page). Takes no parameters.

**Request:**
```bash
curl http://localhost:8080/api/admin/credits/global \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "globalCredits": 1234.5,
  "cachedCount": 2,
  "totalCount": 3,
  "oldestCacheUnix": 1785000000
}
```

`oldestCacheUnix` is the fetch time of the oldest snapshot that went into the sum (for an "updated N ago" label); it is `null` — present, not omitted — when nothing was cached, in which case `globalCredits` is `0` and `cachedCount` is `0`.

### GET /api/admin/usage/daily · /usage/daily/{date}/records

Daily usage summary, or records for a specific day (includes client IP and account label).

`GET /api/admin/usage/daily` takes no parameters and returns a **bare JSON array**, newest day first. `GET /api/admin/usage/daily/{date}/records` takes the day as `YYYY-MM-DD` in the path — a **UTC+8** calendar day, the same day key `usage/today` reports — plus the shared `?page=&page_size=` convention. The day's records are capped at the newest 2000 before pagination, so `total` never exceeds 2000 however busy the day was. An unknown or malformed date is not an error: it answers an empty page.

**Request:**
```bash
curl http://localhost:8080/api/admin/usage/daily \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
[
  {"date": "2026-07-28", "totalRequests": 128, "totalCost": 1.23, "totalCredits": 1.71}
]
```

`totalCreditsSaved` is declared but never produced, so it is always absent, and there are no token totals on this rollup — only requests / cost / credits.

**Request** (one day's records):
```bash
curl "http://localhost:8080/api/admin/usage/daily/2026-07-28/records?page=1&page_size=20" \
  -H "Authorization: Bearer sk-your-admin-key"
```

The response is the same envelope and the same record fields as [`/api/admin/credentials/{id}/usage/records`](#get-apiadmincredentialsidusagerecords--usagetoday), across all accounts rather than one.

### GET /api/admin/usage/summary

Aggregate usage over a time window, with a bucketed series for charting and best-effort health metrics.

The window is chosen by **one** of two query parameters: `?range=` takes the enum `6h` | `24h` | `3d` | `7d` | `30d` and wins when both are given; `?hours=` takes any positive integer. With neither, the window is `24h`. An unrecognized `range` or `hours=0` returns `400` with `{"error": "...", ...}` (`invalid range` also carries `allowed` and `hint`). `bucketSecs` is derived, never passed in: `3600` for windows up to 24h, `86400` beyond.

**Request:**
```bash
curl "http://localhost:8080/api/admin/usage/summary?range=24h" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response** (`series` abridged):
```json
{
  "range": "24h",
  "windowSecs": 86400,
  "sinceUnix": 1784913600,
  "untilUnix": 1785000000,
  "bucketSecs": 3600,
  "totalRequests": 128,
  "totalInputTokens": 500000,
  "totalOutputTokens": 120000,
  "totalCost": 1.23,
  "totalCredits": 1.71,
  "dailyFallbackApplied": false,
  "series": [
    {"bucketStartUnix": 1784916000, "totalRequests": 12, "totalCost": 0.11, "totalCredits": 0.15}
  ],
  "successfulRequests": 128,
  "failedRequests": 3,
  "errorRate": 0.0229,
  "avgLatencyMs": 2450.0,
  "rotationSuccessRate": 0.9771
}
```

Every field above always serializes; an empty window returns zeros with `series: []` (still `200`), `series` is ordered by bucket start ascending, and `range` echoes the effective label (`"<N>h"` when you passed `hours`). Read the derived numbers with their caveats:

- `successfulRequests` counts usage records in the window not marked `failed` and no longer always equals `totalRequests`. `failedRequests` counts failure logs (401/403), throttle logs (429), and other usage records marked `failed` (such as transport interruptions, 502 and 400). Failed 401/403/429 records contribute consumption but do not count again as requests; each request counts once. Tokens, credits and costs include all records. Event-log eviction can make `failedRequests` a lower bound.
- `errorRate` = `failedRequests / (successfulRequests + failedRequests)`, `rotationSuccessRate` is its complement — it is an approximation of "requests that eventually reached upstream", not an instrumented count of cross-account retries. With no activity at all they are `0.0` and `1.0`.
- `avgLatencyMs` averages only non-failed records that carry a latency; records written before latency was tracked are excluded, and with no samples it is `0.0`.
- `dailyFallbackApplied` is `true` when a window longer than a day had to be topped up from the daily rollups because raw records had been evicted. Only requests / cost / credits are topped up — token totals cannot be, so they may read low on long windows.

### GET /api/admin/rpm

Live requests-per-minute snapshot.

**Request:**
```bash
curl http://localhost:8080/api/admin/rpm \
  -H "Authorization: Bearer sk-your-admin-key"
```

### GET /api/admin/config

Get a redacted config view (booleans / non-secret fields only). This response is **snake_case**, not camelCase.

**Request:**
```bash
curl http://localhost:8080/api/admin/config \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "host": "127.0.0.1",
  "port": 8080,
  "region": "us-east-1",
  "load_balancing_mode": "priority",
  "max_rpm_per_credential": 0,
  "kiro_version": "1.7.25",
  "system_version": "win32#10.0.22631",
  "node_version": "24.22.1",
  "credentials_path": "/app/data/credentials.json",
  "api_key_set": true,
  "admin_api_key_set": true
}
```

### GET /api/admin/models

The real model catalog, with `display_name` / `type` / `max_tokens`. This response is **snake_case**, not camelCase.

This one is pool-aware: it serves the live per-account capability union once accounts have been probed, and otherwise falls back to the same built-in 18-model catalog the protocol `/models` endpoints always serve — so with a warm cache the two lists can differ, and with a cold one they hold the same ids.

When the union is empty it also kicks off a background refill (single-flight, bounded, with a 60-second cooldown) so a later call can answer from the union; the current call still answers from the catalog. `rate_multiplier` only appears on union entries that carry one — the catalog fallback never emits it.

**Request:**
```bash
curl http://localhost:8080/api/admin/models \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response** (abridged):
```json
{
  "object": "list",
  "data": [
    {
      "id": "claude-sonnet-4.5",
      "object": "model",
      "created": 1700000000,
      "owned_by": "kiro2api",
      "display_name": "Claude Sonnet 4.5",
      "type": "chat",
      "max_tokens": 200000
    }
  ]
}
```

### POST /api/admin/credentials/models/refresh · /credentials/{id}/models/refresh

Refresh the model cache that `GET /api/admin/models` reads from. **Both call upstream** (`ListAvailableModels` once per account touched, refreshing that account's token first if it is about to expire), so they are the manual counterpart to the background refill `GET /api/admin/models` triggers on its own. Neither takes a body or query parameters — a posted body is simply unused.

`POST /api/admin/credentials/{id}/models/refresh` refreshes exactly one account:

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/models/refresh \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "success": true,
  "id": "12345",
  "count": 18
}
```

`id` is echoed as the **string** from the path and `count` is how many models that account reported. An id that is not in the pool returns `404` `{"error": "account not found", "id": "…"}` (a disabled account is still refreshable — being disabled is not a `404`). An upstream failure returns `502` `{"success": false, "id": "…", "error": "<upstream message>"}`, where `error` carries the real reason (status code plus the upstream's own text) rather than a generic string.

`POST /api/admin/credentials/models/refresh` refreshes the pool, but **not account by account**: it groups enabled accounts by subscription tier, refreshes one representative per known tier, then probes accounts of unknown tier until the union stops growing (3 consecutive no-growth successes), 12 successful probes are reached, or they run out. That is deliberate — refreshing every account would otherwise mean one upstream call per account on each click.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/models/refresh \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "success": true,
  "refreshed": 2,
  "failed": 1,
  "errors": [{"id": 12346, "error": "models upstream HTTP 403: ..."}],
  "tiers": ["KIRO FREE", "KIRO PRO+"]
}
```

The batch endpoint always returns `200` with `success: true` — it reports per-account outcomes instead of failing: `refreshed` / `failed` are counts, `errors[]` holds one `{id, error}` per failed account (here `id` is a **number**, and unparseable ids become `0`), and `tiers[]` lists the tiers actually covered. A pool where every call fails still answers `200` with `refreshed: 0`.

The tier strings are not an enum of this service's making — they are the upstream subscription titles, the same value `GET /api/admin/credentials/{id}/balance` returns as `subscriptionTitle`. Grouping therefore depends on the balance cache being warm; an account with no cached title counts as unknown-tier and can only enter the bounded probe. `tiers[]` uses the literal `"unknown"` for a probed account whose title is still uncached afterwards.

### GET /api/admin/config/load-balancing · PUT

Read / change the load-balancing mode at runtime (`priority` / `balanced`), persisted to `config.json`.

**Request:**
```bash
curl -X PUT http://localhost:8080/api/admin/config/load-balancing \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"mode": "balanced"}'
```

### GET /api/admin/config/auth-keys · PUT

Read (masked) / rotate `apiKey` and `adminApiKey` at runtime; takes effect immediately (no restart).

**Request:**
```bash
curl -X PUT http://localhost:8080/api/admin/config/auth-keys \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"apiKey": "sk-new-key"}'
```

### GET /api/admin/server-info

`{masterApiKey,version,kiroVersion,rustVersion,…}` plus runtime metrics (`serverTime`, `serverTimeUnix`, `os`, `memoryUsedBytes`, `memoryTotalBytes`, `cpuPercent`, `runMode`, `pid`, `uptimeSecs`). `version` is the kiro2api version, `kiroVersion` is the Kiro IDE version in use.

`masterApiKey` is the configured `apiKey` in **full plaintext** (`null` when unset) — it is **not** masked here; the panel masks it in the browser but its copy button needs the real value. Use `GET /api/admin/config/auth-keys` when you want the masked form.

**Request:**
```bash
curl http://localhost:8080/api/admin/server-info \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response** (abridged):
```json
{
  "masterApiKey": "sk-your-master-key",
  "version": "0.23.3",
  "kiroVersion": "1.7.25",
  "rustVersion": "1.90.0",
  "runMode": "Docker",
  "uptimeSecs": 3600
}
```

### GET /api/admin/check-update

Compare the running version against the latest GitHub Release of `xwteam/kiro2api`.

Takes no parameters and **always returns `200`** — it is deliberately forgiving: a network failure, a rate-limited or `404` GitHub API, a repository with no releases, and an unparseable payload all degrade to `hasUpdate: false` with `latest` equal to `current`, never an error the panel would have to render. It is the only endpoint here that talks to GitHub (`api.github.com`), so a deployment without egress to it simply always reports no update.

**Request:**
```bash
curl http://localhost:8080/api/admin/check-update \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "current": "0.4.0",
  "latest": "0.4.1",
  "hasUpdate": true,
  "updateUrl": "https://github.com/xwteam/kiro2api/releases/tag/v0.4.1",
  "releaseNotes": "..."
}
```

`current` is this build's crate version. `latest` is the release `tag_name` with a leading `v` stripped, and `hasUpdate` is a plain string inequality against `current`, not a semver comparison — a differently-shaped tag reads as "update available". `updateUrl` is the release's `html_url`, falling back to `https://github.com/xwteam/kiro2api/releases`; `releaseNotes` is the release body verbatim, `""` when there is none.

### POST /api/admin/update

Return the shell command that updates this deployment. **It does not update anything** — nothing is downloaded, nothing is restarted; the panel just shows the command with a copy button. Takes no body or parameters and always returns `200`.

**Request:**
```bash
curl -X POST http://localhost:8080/api/admin/update \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "status": "ok",
  "message": "请在服务器上执行以下命令完成更新:",
  "command": "docker compose pull && docker compose up -d"
}
```

All three values are hard-coded constants: `status` is always `"ok"`, `message` is that fixed Chinese sentence ("run the following command on the server to finish updating"), and `command` is the Docker Compose pair regardless of how you actually deployed. On a bare-metal or Kubernetes deployment, treat it as a reminder rather than a runnable instruction.

### POST /api/admin/restart

Exit the process so that whatever supervises it starts a fresh one. **This is the only admin endpoint that touches the running process itself.**

`?confirm=true` is required. Without it (or with `confirm=false`) the request is refused with `400` and the process is untouched:

```json
{
  "error": {
    "message": "重启需二次确认,请带查询参数 ?confirm=true",
    "type": "confirmation_required"
  }
}
```

The message is that fixed Chinese sentence ("restarting needs a second confirmation, pass the query parameter `?confirm=true`"); match on `error.type` rather than on the text. With confirmation the response is returned **first**, then a background task waits 0.5 s, flushes the debounced stores (usage stats, balance cache, failure/throttle event logs, and the API-KEY store) and calls `exit(0)`. So a `200` means "the process is about to go away", not "the process has restarted" — expect in-flight requests to be cut off and the port to drop for as long as your supervisor takes to bring it back.

**Request:**
```bash
curl -X POST "http://localhost:8080/api/admin/restart?confirm=true" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**Response:**
```json
{
  "status": "ok",
  "message": "Server restarting..."
}
```

Both fields are hard-coded constants. Note that "restart" is really "exit": whether the service comes back is entirely up to what supervises it. Under Docker with `restart: unless-stopped` (or systemd with a restart policy) it returns on its own; run bare with no supervisor and this endpoint simply stops the service.

### GET /api/admin/logs/stream · /snapshot · /download

Live logs (requires `logCapacity > 0`; otherwise `503`).

- `GET /api/admin/logs/stream` — SSE stream (history event, then per-line log events with heartbeats). EventSource cannot set headers, so authenticate with `?api_key=<admin key>`.
- `GET /api/admin/logs/snapshot` — current buffer as a JSON array.
- `GET /api/admin/logs/download` — buffer as a `.txt` attachment.

**Request:**
```bash
curl "http://localhost:8080/api/admin/logs/stream?api_key=sk-your-admin-key"
```

> [!NOTE]
> The service self-heals its accounts: an expired token is refreshed **in memory** (single-flight coordinated) and the result is atomically written back to `credentials.json`. Only genuine credential invalidation disables an account permanently. Transient failures such as throttling recover after a cooldown; accounts that are out of quota or suspended upstream are taken out of use. On `429`, `5xx` or a network error, the request backs off and is retried on another account.

### Legacy admin endpoints (kept for backward compatibility)

- `GET /admin/api/stats` — `{accounts:[…], summary:{total,active,disabled,in_cooldown}}`.
- `GET /admin/api/config` — redacted config, the same view as `GET /api/admin/config`.
- `POST /admin/api/accounts/{id}/enable` | `disable` — manual enable/disable.

`POST /admin/api/accounts/{id}/disable` is the legacy alias of [`POST /api/admin/credentials/{id}/disabled`](#post-apiadmincredentialsiddisabled) with `{"disabled": true}` (and `/enable` the same with `false`). Both take effect immediately and are written to `credentials.json`, so the state survives a restart. What differs is the calling convention:

- **No body.** The state is fixed by the path segment, so there is nothing to post and a body is ignored.
- **A different response shape** — `{ok, id, disabled}` instead of the modern `{success, message}`, with `id` echoed as the string from the path:

```bash
curl -X POST http://localhost:8080/admin/api/accounts/12345/disable \
  -H "Authorization: Bearer sk-your-admin-key"
```

```json
{
  "ok": true,
  "id": "12345",
  "disabled": true
}
```

An id that is not in the pool returns `404` `{"error": "account not found", "id": "…"}`, exactly as the modern endpoint does.

## User API

The user panel at `/user` (a static SPA embedded via rust-embed) is backed by `/api/user/*`. These endpoints are **not** behind the admin gate — each request authenticates with the caller's **own API-KEY**, taken from the header channels only, in this order: `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` (the query channels the protocol gate accepts do **not** work here). `POST /api/user/login` additionally accepts `{apiKey}` in the body, and a non-empty body value wins over any header. The handler validates the key and scopes all data to it. Invalid key → `401`. Responses are camelCase; `credits = cost / 0.72`.

### POST /api/user/login

Validate the key.

**Request:**
```bash
curl -X POST http://localhost:8080/api/user/login \
  -H "Content-Type: application/json" \
  -d '{"apiKey": "sk-your-api-key"}'
```

**Response:**
```json
{
  "id": 7,
  "name": "My Key",
  "spendingLimit": 100,
  "limitUnit": "usd",
  "totalCost": 1.23,
  "totalCredits": 1.71,
  "expiresAt": null,
  "durationDays": null,
  "activatedAt": "2026-07-25T00:00:00Z"
}
```

### GET /api/user/usage · /usage/records

That key's usage summary (including `byModel[]`), or paginated usage records (`?page=&page_size=`, newest first).

**Request:**
```bash
curl http://localhost:8080/api/user/usage \
  -H "x-api-key: sk-your-api-key"
```

`GET /api/user/usage/records` uses the same envelope as the admin record endpoints but defaults to **`page_size=50`** (the admin default is 20); `page=1` and the clamping rules are the same. Records are scoped to the calling key — there is no id in the path, so a key can only ever read its own usage. A valid key with no records answers an empty page, not a `404`; an invalid, disabled or expired key answers `401` `{"error": "…"}`.

**Request:**
```bash
curl "http://localhost:8080/api/user/usage/records?page=1&page_size=50" \
  -H "x-api-key: sk-your-api-key"
```

**Response:**
```json
{
  "records": [
    {
      "model": "claude-sonnet-4.5",
      "failed": false,
      "inputTokens": 1200,
      "outputTokens": 340,
      "estimatedCost": 0.0123,
      "creditsUsed": 0.0171,
      "createdAt": "2026-07-25T11:59:00Z",
      "clientIp": "203.0.113.7"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 50,
  "totalPages": 1
}
```

`failed` indicates failure from an upstream exception frame or error event, transport interruption, or stream truncation. An intentional client disconnect is `false` even after consumption; old records default to `false`. This field also applies to `records[]` in `GET /api/admin/credentials/{id}/usage/records`, `GET /api/admin/api-keys/{id}/usage/records`, `GET /api/admin/usage/daily/{date}/records` and `GET /api/user/usage/records`.

`model`, `inputTokens`, `outputTokens`, `estimatedCost`, `createdAt`, `failed` and the envelope counters always serialize; `creditsUsed`, `cacheReadInputTokens`, `cacheCreationInputTokens` and `clientIp` are omitted when absent. Two further fields are declared on this record but never populated on the user side, so they are **always absent**: `creditsSaved` (no data source) and `credentialLabel` (the user view does not resolve account labels — unlike the admin records, which do). Note there is no `credentialId` either: which pooled account served a request is not exposed to the key's owner.

## System Endpoints

### GET /health

Health check endpoint (no authentication required).

**Request:**
```bash
curl http://localhost:8080/health
```

**Response:**
```json
{
  "service": "kiro2api",
  "status": "ok",
  "version": "0.23.3"
}
```

### GET /v1/ping

Liveness probe (no authentication required).

**Request:**
```bash
curl http://localhost:8080/v1/ping
```

**Response:**
```json
{
  "pong": true
}
```

## Error Responses

The error body shape varies by protocol:

- **Anthropic**: `{"type":"error","error":{"type","message"}}`
- **OpenAI / Responses**: `{"error":{"message","type","code"}}`
- **Gemini**: `{"error":{"code","message","status"}}`

### HTTP Status Codes

| Code | Meaning | Description |
|------|---------|-------------|
| 200 | OK | Request succeeded |
| 400 | Bad Request | On the relay endpoints, several causes: a body they cannot deserialize (they answer `400`, never `422`); a model name matching nothing in the internal map — rejected by the gateway itself, message `无法识别的模型名: <name>`; or a mapped model that no account's tier can serve — refused upstream (reason `INVALID_MODEL_ID`) and reported as a message starting with ``Model `<name>` is not available on any account in the pool.``. Two admin endpoints add their own: `POST /api/admin/restart` without `?confirm=true`, and `GET /api/admin/usage/summary` with an unrecognized `range` or `hours=0`; and a request body exceeding the upstream length limit — upstream reason `CONTENT_LENGTH_EXCEEDS_THRESHOLD`, answered with an "Input is too long…" message that also states the error will not recover on its own (each turn resends the whole conversation, so the next is larger still) and that the context must be trimmed or the conversation restarted. **This cause likewise is not retried and does not damage accounts** — before v0.7.12 it was misclassified as transient, retried across accounts, and charged a failure to every account it touched; and a message carrying tool calls without any tool definitions — upstream reason `TOOL_CONFIG_MISSING`. This should not normally occur: the relay backfills a minimal spec for every tool named in the conversation history before sending (see "Tool specs backfilled from history"). The cause is kept as a backstop and likewise is not retried and does not damage accounts; ⑤ **unsupported client version**: a global configuration error with no retry, no account switch and no failure penalty, returned in the protocol-native shape. ⑥ **missing, invalid or undiscoverable `profileArn`**: concerns only the current account, which is not penalized; the next account is tried first, and 400 with an explanation is returned only when every account fails. |
| 401 | Unauthorized | Missing or invalid API Key (when `apiKey` is configured); also a disabled or expired store key |
| 402 | Payment Required | A store-managed key has reached its spending limit (`{"type":"error","error":{"type":"billing_error",…}}`) |
| 404 | Not Found | Admin endpoints only: unknown account / API-KEY / login-session id |
| 422 | Unprocessable Entity | Admin endpoints and `/api/user/login` only: the body does not deserialize into the expected shape (missing or wrongly typed required field). The body is axum's `text/plain` diagnostic, not any of the three JSON error shapes above. The relay endpoints (the four conversational ones plus `/v1/messages/count_tokens`) never answer `422` — they convert the same failure into a `400` carrying their protocol's error shape |
| 502 | Bad Gateway | Upstream Kiro / CodeWhisperer failure. Upstream connections are not reused (`Connection: close`) and always use HTTP/1.1; the TLS backend defaults to native-tls (switchable via `tlsBackend`). Transient failures (network, 5xx, throttling) back off exponentially from 200ms to 2s with jitter before switching accounts; account-level failures move straight to the next account without backoff. |
| 503 | Service Unavailable | No account available (all in cooldown / disabled / over RPM); also the log endpoints when `logCapacity` is `0` |

### Common Error Causes

| Cause | Meaning | Solution |
|-------|---------|----------|
| Invalid API Key | Key missing or wrong | Verify the value on whichever of the six channels you use (`Authorization: Bearer` / `x-api-key` / `x-goog-api-key` / `?api_key=` / `?token=` / `?key=`); remember the header channels outrank the query ones, so a stale header masks a correct query parameter |
| Spending limit reached (`402`) | A store-managed key is at or over its configured limit | Raise or clear the key's limit in the admin panel, or issue a new key |
| `INVALID_MODEL_ID` | Model not served by your pool | `/v1/models` lists what the gateway accepts, not what your tier authorizes, so it cannot tell you this — check `GET /api/admin/models` and your accounts' subscription tier; the account is **not** penalized. The code is the *upstream* reason string and is not echoed in the response body: match on the `400` plus its message, never on the literal `INVALID_MODEL_ID` |
| No account available | All accounts in cooldown / disabled / over RPM | Add accounts, wait for cooldown, or Reset the account |
| Upstream failure | Kiro / CodeWhisperer error | Backoff and cross-account retry are automatic; check the admin logs |

## Rate Limiting

Per-credential RPM limiting is configurable via `MAX_RPM_PER_CREDENTIAL` (`0` = unlimited). Separately, three consecutive transient failures (`429`, `5xx`, network errors) put an account in cooldown for 90 seconds, after which it recovers on its own.

```env
MAX_RPM_PER_CREDENTIAL=60
```

When an account is over its RPM or in cooldown, the pool rotates to the next available account; if none is available the request returns `503`.

> [!IMPORTANT]
> **Exceeding the local RPM cap never produces a `429`.** It only makes that account ineligible for selection, and the request is served by another account. Only when *every* account is excluded does the caller see anything, and that is a `503` (`overloaded_error`, `no available upstream account`). A `429` reaching your client always originates from an **upstream** throttle. Do not treat `429` as the signal for your own `MAX_RPM_PER_CREDENTIAL`, and do not read the resulting `503` as a total pool outage.

## Streaming

All four protocols support streaming. The service decodes the AWS eventstream from the upstream and re-encodes it into each protocol's native format:

**OpenAI Chat (SSE):**
```
data: {"choices":[{"delta":{"content":"text"},"index":0}]}
data: [DONE]
```

**OpenAI Responses (named SSE events, monotonic `sequence_number`, no `[DONE]`):**
```
event: response.output_text.delta
data: {"type":"response.output_text.delta","sequence_number":4,"delta":"text"}
```

**Anthropic (SSE):**
```
event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"text"}}
```

**Gemini (SSE, `?alt=sse`, camelCase):**
```
data: {"candidates":[{"content":{"role":"model","parts":[{"text":"text"}]}}]}
```

Set `stream: true` in the request body to enable streaming. When `stream: false`, the service still decodes the full event stream internally and returns one complete JSON response.

## Related Documentation

- [README](README.md) — overview, features, and quick deploy
- [USAGE](USAGE.md) — client integration guide
- [DEPLOY](DEPLOY.md) — deployment and configuration
- [Root README](../../README.md)
