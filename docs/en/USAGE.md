# Usage Guide

This guide covers using kiro2api through the web panels and integrating it with third-party clients.

## Web Management Panel

Access the web panel at `http://localhost:8080` (or your server IP).

### Login

1. Open `http://localhost:8080/admin` in your browser
2. Enter your `adminApiKey` (falls back to `apiKey` if unset)
3. Click **Login**

The key comes from `.env` (`ADMIN_API_KEY` / `API_KEY`) or `config.json`. The `/api/admin/*` endpoints are guarded by this key — but only once one of the two is actually configured; with neither set the admin API is open to anyone. The `/api/user/*` endpoints are reached by callers with their own **API-KEY**.

### Dashboard

The dashboard provides a system overview:

- **Service Status**: Running time (live counter), version, and run mode
- **Account Pool**: Number of active Kiro accounts and their health status
- **Global Credits**: Remaining balance aggregated across the pool
- **System Info**: Rust build info, OS, memory usage, CPU usage, PID
- **Configuration**: Current load-balancing mode and per-credential RPM limit
- **Check for Updates**: On dashboard load the panel silently auto-checks GitHub for a newer release. When one exists, the button highlights as **Update to vX**; clicking it opens an **Update Service vX** dialog that shows the release notes for the current UI language in a scrollable box, plus the upgrade command `docker compose pull && docker compose up -d` with a one-click copy button. It only informs and displays — it never runs the upgrade automatically
- **Sponsor QR Codes**: Shareable codes pulled from remote config

### Account Management

Manage your Kiro (CodeWhisperer) accounts:

1. Click **Credentials** in the sidebar
2. View all configured accounts with their status (health, weight, failure/throttle counts, balance)
3. **Add Account**: Bring in accounts without touching `credentials.json` — interactive **Builder ID** (device code), **IAM Identity Center (SSO)** login, **social token** import, or **batch import**. Batch import accepts one bearer/SSO token per line, or a pasted credentials array / `{accounts}` object, and processes accounts **one by one with a live display**: a progress bar and a "processing account i/N" line, running **success / duplicate / failed** counts, and a per-account status list where each row updates in real time (pending → checking → verifying → verified with that account's usage / duplicate / failed-excluded). For each account it queries the balance once (a real upstream `getUsageLimits` call) to **verify it is alive** — a live account is kept, a dead one is automatically rolled back/deleted and filtered out. It also **dedupes by `refreshToken`**: an account already in the pool is skipped, so the same account is never imported twice (which would make two credentials race the same rotating token — mutual invalidation and wasted quota). Verified accounts are saved immediately, so interrupting mid-import keeps whatever already succeeded, and the dialog cannot be closed while importing
4. **Enable / Disable / Reset**: Toggle an account on/off (saved to `credentials.json`, so it survives a restart), or reset it to clear its failures, cooldown, and any stop caused by quota, auth errors, or an upstream suspension
5. **Edit Priority / Weight**: Tune how the load balancer rotates the account
6. **Check Balance**: Query the remaining credits for an account
7. **Remove Account**: Delete an account permanently

Changes take effect immediately without restarting.

### Logs

View live server logs:

1. Click **Logs** in the sidebar
2. Logs stream in real time over **SSE**, with a structured table
3. **Filter by Direction**: View requests, responses, or errors
4. **Search**: Filter logs by text content
5. **Pagination**: Browse older entries page by page
6. **Download**: Export the current buffer as a `.txt` file

Live logs require `logCapacity > 0` in `config.json` (default `5000`; see the [Deployment Guide](DEPLOY.md)). When set to `0`, log endpoints return `503`.

### Usage Statistics

Monitor API usage and performance:

1. Click **Stats** in the sidebar
2. View summary metrics:
   - Daily and per-account request totals
   - Failure and throttle logs
   - A live requests-per-minute view
3. Usage records include the **client IP** and **account label**
4. Drill down by day for historical trends

### Model Test

Verify that an account/model actually works, straight through the relay:

1. Click **Model Test** in the sidebar
2. Pick a model (and, optionally, a specific endpoint)
3. Click **Send** — the test request goes through the relay and the raw result is shown
4. This calls the relay with one of your created API keys. When no custom keys have been created yet, it **defaults to the master API key** (`adminApiKey` / `apiKey`) so testing works out of the box

The key is stored only in the browser (localStorage) and is used solely to call the relay endpoint.

### API Keys Management

Manage the outbound keys you hand to callers:

1. Click **API keys** in the sidebar
2. **View Keys**: List all configured keys (values masked)
3. **Add Key**: Issue a new key, set a spending limit and expiry
4. **Enable / Disable**: Toggle keys on/off without deleting
5. **Delete Key**: Remove a key permanently
6. **Inspect Usage**: Reset or browse paginated per-key usage records

Spending limits and expiry are enforced on **all four protocol front ends** (Anthropic / OpenAI / OpenAI-Responses / Gemini) — whichever endpoint a caller uses, the spend is billed to that key and counts against the same limit.

Each key holder can also sign in to the **User Panel** (`/user`) with their own key to review quota and usage.

### Settings

Configure runtime behavior:

1. Click **Settings** in the sidebar
2. Modify settings that take effect immediately:
   - **Load Balancing**: Switch between `priority` (stays on the current account and switches only when it becomes unavailable, lowest priority number first) and `balanced` (round-robin weighted by `weight`)
   - **Auth Keys**: Rotate `apiKey` / `adminApiKey` at runtime (no restart)
   - **Integration Snippets**: Copy ready-made examples per protocol × language
   - **Server Info**: Shows the master key and the kiro2api version
3. Changes apply live without restarting the service

> [!WARNING]
> The masking on that Server Info card is applied **in the browser only**. The endpoint behind it, `GET /api/admin/server-info`, returns `masterApiKey` in **full plaintext** — the panel needs the real value for its copy button. Never paste a raw `server-info` response into an issue, a log, a screenshot of a network tab, or third-party tooling. `GET /api/admin/config/auth-keys` is the endpoint that actually returns the masked form. The same applies to the API-KEY list: the panel masks the values it displays, but `GET /api/admin/api-keys` returns every key in plaintext.

### Service Control

Manage the service from the top control bar:

- **Restart Service**: Restart the service in one click (useful after configuration changes). Shutdown drains in-flight requests within a bounded window (8 seconds) and then exits, so the final usage/billing flush always runs — a restart no longer loses the stats recorded since the last write
- **Theme**: Toggle between light and dark themes
- **Language**: Switch the interface language (5 languages)
- **GitHub**: Jump to the repository

## Image Input

kiro2api supports multimodal content, including image input. Three API formats are supported for image transmission.

> [!IMPORTANT]
> **Images must be inlined as base64 — remote URLs are rejected.** The Kiro data plane only accepts inline bytes, so a `http(s)://` image URL is not fetched for you and is not silently dropped either: the request fails with `400` `invalid_request_error` asking you to inline the image as a `data:` URL. This covers OpenAI `image_url` with a remote URL and Anthropic `{"type":"image","source":{"type":"url",…}}` alike. Download the image and base64-encode it yourself first.

### OpenAI Format

Use `image_url` type in the `messages` array, with a Base64 Data URI:

```bash
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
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
    ]
  }'
```

### Claude Format

Use `image` type in the `content` array:

```bash
curl -X POST http://localhost:8080/v1/messages \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {"type": "text", "text": "What is this"},
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
            }
          }
        ]
      }
    ]
  }'
```

### Gemini Native Format

Use `inlineData` in the `parts` array:

```bash
curl -X POST http://localhost:8080/v1beta/models/claude-sonnet-4.5:generateContent \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "contents": [
      {
        "parts": [
          {"text": "What is this"},
          {
            "inlineData": {
              "mimeType": "image/png",
              "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
            }
          }
        ]
      }
    ]
  }'
```

## Supported Models

The models you can call depend on your **Kiro account subscription tier**. The free tier (KIRO FREE) typically authorizes only `claude-sonnet-4.5`; opus / GPT tiers require a higher subscription.

Incoming model names are matched to Kiro's internal models by **lowercase substring**. Two different `400`s follow from this, and they need different fixes:

- A name that matches **nothing** is rejected by the gateway's own conversion step (message `无法识别的模型名: <name>`). No request ever reaches Kiro, so `INVALID_MODEL_ID` is *not* involved — fix the name, not the account.
- A name that **does** map but is not authorized for the account's subscription tier is refused by the upstream with reason `INVALID_MODEL_ID`, which the service reports as `400` with a message starting with ``Model `<name>` is not available on any account in the pool.``

The first is never retried. For the second, the next account is tried, and `400` is returned only when none supports the model. Neither penalizes the account.

| Model ID | Description |
|----------|-------------|
| `claude-sonnet-4.5` | Claude Sonnet, available on the free tier; the recommended default |

**Don't trust `/models` as a capability list**: the protocol endpoints (`/v1/models`, `/claude/v1/models`, `/v1beta/models`) all return the **same built-in catalog** of 18 models, in the same order. It is compiled into the binary and is not filtered by your accounts' subscription tier. To see what your accounts offer, use `GET /api/admin/models` (the union of their upstream models, or the built-in catalog when that union is empty); whatever id you pick, be ready to handle `400` (`INVALID_MODEL_ID`).

## Third-Party Client Integration

> [!NOTE]
> Base URLs use the **standard bare prefixes**: OpenAI = `{host}/v1`, Anthropic = `{host}` (the SDK appends `/v1/messages`), Gemini = `{host}` with the API version set to `v1beta` (see the example below). Explicit vendor prefixes `/openai/v1`, `/claude/v1`, `/gemini/v1beta` also work.

### ChatGPT-Next-Web

1. Deploy ChatGPT-Next-Web or open the web interface
2. Click **Settings** (bottom-left)
3. Under **API Settings**:
   - **API Key**: Enter your kiro2api API Key (sk-...)
   - **API Endpoint**: `http://SERVER_IP:8080/v1`
4. Click **Save**
5. Start a new conversation and select `claude-sonnet-4.5`

### LobeChat

1. Open LobeChat settings
2. Go to **Model Provider** → **OpenAI**
3. Configure:
   - **API Key**: Your kiro2api API Key
   - **Base URL**: `http://SERVER_IP:8080/v1`
4. Save and refresh
5. The model appears in the model selector

### OpenCat (iOS)

1. Open OpenCat app
2. Tap **Settings** → **API Configuration**
3. Add custom endpoint:
   - **Name**: kiro2api
   - **API Key**: Your kiro2api API Key
   - **Base URL**: `http://SERVER_IP:8080/v1`
4. Select kiro2api as your provider
5. Choose `claude-sonnet-4.5` and start chatting

### Python SDK (OpenAI)

```python
from openai import OpenAI

client = OpenAI(
    api_key="sk-your-api-key",
    base_url="http://localhost:8080/v1"
)

response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[
        {"role": "user", "content": "Explain quantum computing"}
    ],
    stream=True
)

for chunk in response:
    print(chunk.choices[0].delta.content or "", end="")
```

### Python SDK (Anthropic/Claude)

```python
import anthropic

client = anthropic.Anthropic(
    api_key="sk-your-api-key",
    base_url="http://localhost:8080"
)

message = client.messages.create(
    model="claude-sonnet-4.5",
    max_tokens=1024,
    messages=[
        {"role": "user", "content": "Write a haiku about programming"}
    ]
)

print(message.content[0].text)
```

### Python SDK (Gemini)

```python
from google import genai

client = genai.Client(
    api_key="sk-your-api-key",
    http_options={"base_url": "http://localhost:8080", "api_version": "v1beta"}
)

response = client.models.generate_content(
    model="claude-sonnet-4.5",
    contents="Hello"
)
print(response.text)
```

### cURL

```bash
# Non-streaming request
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [{"role": "user", "content": "Hi"}]
  }'

# Streaming request
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [{"role": "user", "content": "Hi"}],
    "stream": true
  }'
```

> [!NOTE]
> Streaming is honest about failures on every protocol: if the upstream returns an error, or the connection is interrupted mid-stream, the stream ends with that protocol's own error event (OpenAI/Responses `error`, Anthropic `error`, Gemini error payload) — never with a normal finish. When the answer is cut short — by the upstream's own output budget or by an exhausted context window — the stream reports the matching truncation reason (`length` / `max_tokens` / `MAX_TOKENS`) instead of a clean stop, so clients can tell "finished" from "cut off".

> [!NOTE]
> **Generation parameters are accepted but have no effect.** `temperature` (and any other sampling knob), `max_tokens` / `max_output_tokens` / `maxOutputTokens`, and `tool_choice` are all discarded — the upstream data plane has no wire fields for them. Requests carrying them still succeed with a normal answer, so a truncation reason you see is always the upstream's own limit, never one you set, and a "forced" tool choice is only ever a suggestion the model may ignore. The single exception is Gemini `toolConfig` with `functionCallingConfig.mode: "NONE"`, which is honored by withholding the tool definitions entirely. See [API.md](API.md#post-openaiv1chatcompletions) for the per-protocol detail.

## Conversation Context

kiro2api holds **no server-side session memory**. To have a multi-turn conversation, send the full history with each request.

### Method 1: Client-Side History

Most clients (ChatGPT-Next-Web, LobeChat, etc.) maintain conversation history locally and resend it automatically. Simply continue the conversation in the UI.

### Method 2: Resend History Programmatically

For programmatic use, append prior turns to the `messages` array yourself:

```python
history = [{"role": "user", "content": "Remember this: I like Python"}]
r1 = client.chat.completions.create(model="claude-sonnet-4.5", messages=history)
history.append({"role": "assistant", "content": r1.choices[0].message.content})

# Continue the same conversation by resending the full history
history.append({"role": "user", "content": "What do I like?"})
r2 = client.chat.completions.create(model="claude-sonnet-4.5", messages=history)
```

The OpenAI Responses endpoint follows the same rule: `previous_response_id` is **not supported** (returns `400`), because there is no server-side session to resume.

## Token & Account Maintenance

kiro2api keeps accounts alive automatically — you rarely touch credentials by hand.

### Token Self-Healing

When an access token expires, the service refreshes it **in memory** with single-flight coordination (so concurrent requests don't cascade into 401s), then atomically writes the result back to `credentials.json`. No manual refresh, no restart.

### Failure Classification & Cooldown

Failures are classified from the response body:

- **Invalid credentials** → the account is disabled permanently
- **Transient failure (`429`, `5xx`, network error)** → three consecutive failures put the account in cooldown for 90 seconds, after which it recovers on its own
- **`401` / `403` without a clear reason** → two consecutive failures disable the account; Reset or a restart restores it, and it is retried automatically when no other account is available
- **Quota exhausted** → the account is disabled and cannot be selected before its reset time, even after a restart; Reset can bring it back early. After that it recovers on its own, unless it was disabled while handling a request and the service has not been restarted since; then it needs a Reset or a restart, or is retried automatically when no other account is available
- **Suspended upstream** → the account is disabled until you Reset it

### Failure Retry & Account Switching

- Each client identity has a single conversation endpoint, chosen by `upstreamEndpoint` (`ide-runtime` by default, `ide` or `cli`)
- On `429`, `5xx` or a network error, the service backs off and retries on another account, trying up to 3 accounts per request
- If an account is out of quota, does not support the requested model, or has its configuration rejected, the service moves to the next account without using up one of those attempts
- Errors in the request itself are **not retried and do not penalize the account**; the upstream reason goes straight back to the client

## Performance Tips

1. **Use Multiple Accounts**: Distribute load across several Kiro accounts for better throughput
2. **Pick a Load-Balancing Mode**: Use `priority` to stay on one account until it becomes unavailable, or `balanced` to spread requests by each account's `weight`
3. **Cap Per-Account RPM**: Set `MAX_RPM_PER_CREDENTIAL` to protect each account from overload (`0` = unlimited)
4. **Match Model to Tier**: Free-tier accounts serve `claude-sonnet-4.5`; requesting an unauthorized model just returns `400`
5. **Enable Live Logs Sparingly**: `logCapacity` drives the ring buffer and SSE stream; keep it modest on busy deployments

## Troubleshooting

### "Unauthorized" Error (401)

- Verify the API Key is correct
- Check the format of whichever channel you use — the gate accepts six, in this order: `Authorization: Bearer sk-xxx`, `x-api-key: sk-xxx`, `x-goog-api-key: sk-xxx`, `?api_key=sk-xxx`, `?token=sk-xxx`, `?key=sk-xxx`
- If the token was refreshing during the request, retry once — self-healing may have re-issued it
- Rotate the key in **Settings** if needed

### "No Available Accounts"

- All accounts may be disabled or cooling down
- Check account health in **Credentials**; re-enable or reset an account
- Accounts in cooldown recover on their own; ones that are out of quota or suspended upstream can be restored with Reset
- Add another account via the interactive login flows

### Slow Responses

- Check account health status
- Reduce concurrent requests or cap `MAX_RPM_PER_CREDENTIAL`
- Add more accounts for load distribution
- Confirm the server can reach `*.kiro.dev` (default endpoint) and `*.amazonaws.com`; interactive login also uses `*.awsapps.com`

### Model Not Found (400 `INVALID_MODEL_ID`)

- Verify the model name — matching is by lowercase substring
- Don't rely on `GET /v1/models`: it returns the built-in catalog and does not reflect your pool. Query `GET /api/admin/models` for the models your accounts offer
- Model availability depends on your Kiro account subscription tier
