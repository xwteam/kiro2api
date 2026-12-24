# API 레퍼런스

kiro2api의 모든 API 엔드포인트 상세 정보입니다.

## 인증

모든 프로토콜 요청에 인증이 필요합니다(`apiKey`/`API_KEY`가 설정된 경우). 게이트는 아래 채널을 **`Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 쿼리(`api_key` > `token` > `key`)** 우선순위로 모두 받아들이며, 값은 상수 시간 비교로 검증됩니다:

### Bearer Token (권장)

```bash
curl -H "Authorization: Bearer sk-당신의키"
```

### API Key 헤더

```bash
curl -H "x-api-key: sk-당신의키"
```

### Gemini 네이티브 헤더

```bash
curl -H "x-goog-api-key: sk-당신의키"
```

### 쿼리 파라미터

`api_key`(브라우저 SSE용) / `token`(구 계약) / `key`(Gemini 생태 표준) 중 아무거나 쓸 수 있습니다:

```bash
curl "http://localhost:8080/v1/models?token=sk-당신의키"
curl "http://localhost:8080/v1beta/models?key=sk-당신의키"
```

> API Key는 `.env` 파일의 `API_KEY` 값, `data/config.json`의 `apiKey`, 또는 서비스 시작 로그에서 확인 가능합니다. `/health`와 `/v1/ping` 탐활 엔드포인트는 인증이 필요 없습니다.

## 이중 프리픽스 경로

각 프로토콜은 두 가지 경로 형식을 동시에 제공합니다:

### 표준 베어 경로 (권장)

주요 SDK가 `base_url`에 접미사 없이 즉시 작동하도록 표준 경로를 노출합니다:

**OpenAI 형식**:
- `/v1/chat/completions`
- `/v1/models`

**Anthropic 형식**:
- `/v1/messages`
- `/v1/messages/count_tokens`

**Gemini 형식**:
- `/v1beta/models/{model}:generateContent`
- `/v1beta/models/{model}:streamGenerateContent`
- `/v1beta/models`

### 접두사 경로 (제공자별 명시)

네 제공자를 명확히 구분해야 할 때 사용합니다:

- OpenAI: `/openai/v1/chat/completions`, `/openai/v1/models`, `/openai/v1/responses`
- Claude: `/claude/v1/messages`, `/claude/v1/messages/count_tokens`, `/claude/v1/models`
- Gemini: `/gemini/v1beta/models/{model}:generateContent`, `:streamGenerateContent`

> [!IMPORTANT]
> 베어 `/v1/models`는 OpenAI 형식을 반환합니다(하나의 경로로 두 형식을 반환할 수 없음). Anthropic 형식 모델 목록이 필요하면 `/claude/v1/models`를 사용하세요.

## OpenAI 호환 API

### POST /openai/v1/chat/completions

OpenAI 형식의 대화 완성 API입니다.

**요청**:

```bash
curl -X POST http://localhost:8080/openai/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
      {"role": "user", "content": "안녕하세요"}
    ],
    "stream": false
  }'
```

**요청 파라미터**:

| 파라미터 | 타입 | 필수 | 설명 |
|---------|------|------|------|
| `model` | string | ✅ | 모델 ID (예: claude-sonnet-4.5). 소문자 부분 문자열 매칭 |
| `messages` | array | ✅ | 메시지 배열. `content`는 문자열 또는 객체 배열 (멀티모달 지원) |
| `stream` | boolean | ❌ | 스트리밍 응답 (기본값: false) |
| `tools` | array | ❌ | 함수 호출 도구 정의 (네이티브 `tool_calls` 진짜 전달) |
| `tool_choice` | string 또는 object | ❌ | **받기만 하고 무시됩니다** — 아래 「생성 파라미터에 대한 주의」 참고 |
| `max_tokens` | integer | ❌ | **받기만 하고 무시됩니다** — 응답 길이를 제한하지 않습니다. 아래 참고 |
| `temperature` | number | ❌ | **파싱조차 되지 않고 버려집니다** — 아래 참고 |

> [!IMPORTANT]
> **생성 파라미터에 대한 주의(4개 프로토콜 공통)**
>
> Kiro 업스트림 데이터 평면 요청 포맷에는 샘플링/길이/도구 강제에 해당하는 필드가 **존재하지 않습니다**. 따라서 아래 파라미터는 보내도 오류가 나지 않지만 **아무 효과도 없습니다**:
>
> - `temperature` / `top_p` — 요청 구조체에 필드 자체가 없어 역직렬화 단계에서 조용히 버려집니다. `temperature: 0`으로 결정론적 응답을 기대해도 그렇게 되지 않으며, 경고도 나오지 않습니다.
> - `max_tokens` / `maxOutputTokens` / `max_output_tokens` — 내부 중추 구조체까지는 들어오지만 업스트림 요청 본문에는 **실리지 않습니다**. 응답 길이를 제한하지 못합니다. 실제로 응답이 잘리는 것은 업스트림 자신의 예산에 걸렸을 때뿐이며, 그때는 프로토콜별 잘림 신호(OpenAI `finish_reason:"length"`, Anthropic `stop_reason:"max_tokens"`, Gemini `finishReason:"MAX_TOKENS"`, Responses `status:"incomplete"` + `incomplete_details.reason:"max_output_tokens"`)로 정직하게 보고됩니다.
> - `tool_choice` — 중추 구조체까지 실려 오지만 그 뒤로 아무도 읽지 않습니다. 특정 도구를 강제하거나 `required`로 만들 수 없습니다. 도구를 **끄는 것**만은 Gemini에서 가능합니다: `toolConfig.functionCallingConfig.mode`가 `"NONE"`이면 도구 명세 자체를 업스트림에 내려보내지 않습니다(`AUTO`는 기본 동작과 같고, `ANY`는 표현할 방법이 없어 기본 동작으로 처리됩니다). 다른 프로토콜에서 도구를 끄려면 `tools`를 아예 보내지 마십시오.

**멀티모달 content 형식**:

`content`는 문자열 (텍스트만) 또는 객체 배열 (텍스트와 이미지 지원):

```json
{
  "role": "user",
  "content": [
    {"type": "text", "text": "이것은 무엇입니까"},
    {
      "type": "image_url",
      "image_url": {
        "url": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
      }
    }
  ]
}
```

지원되는 content 타입:
- `text`: 순수 텍스트 콘텐츠
- `image_url`: 이미지. **Base64 Data URI(`data:image/...;base64,...`)만 지원합니다.** 업스트림 Kiro는 인라인 base64만 받으므로 `https://example.com/x.jpg` 같은 원격 URL을 넣으면 조용히 무시되는 것이 아니라 요청 전체가 `400 invalid_request_error`로 거부됩니다(이미지가 빠진 채 답변이 나가는 것을 막기 위한 의도적 동작). 원격 이미지는 클라이언트에서 먼저 내려받아 Data URI로 인라인하십시오.

**메시지 형식**:

```json
{
  "role": "user|assistant|system|tool",
  "content": "텍스트 또는 배열"
}
```

**응답 (비스트리밍)**:

```json
{
  "id": "chatcmpl-xxx",
  "object": "chat.completion",
  "created": 1234567890,
  "model": "claude-sonnet-4.5",
  "choices": [
    {
      "index": 0,
      "message": {
        "role": "assistant",
        "content": "응답 텍스트"
      },
      "finish_reason": "stop"
    }
  ],
  "usage": {
    "prompt_tokens": 10,
    "completion_tokens": 50,
    "total_tokens": 60
  }
}
```

도구를 사용하면 `message`에 `tool_calls`가 들어가고 `finish_reason`은 `tool_calls`가 됩니다.

업스트림이 응답을 거부하면 `finish_reason`은 `content_filter`입니다.

**응답 (스트리밍)**:

```
data: {"choices":[{"delta":{"role":"assistant"}}]}
data: {"choices":[{"delta":{"content":"응답"}}]}
data: {"choices":[{"delta":{"content":" 텍스트"}}]}
data: [DONE]
```

첫 프레임에 `delta.role`, 마지막 프레임에 `finish_reason`이 실리며 `chat.completion.chunk` 객체 타입으로 반환됩니다.

**에러 응답**:

```json
{
  "error": {
    "message": "오류 설명",
    "type": "invalid_request_error",
    "code": null
  }
}
```

`code`는 중계 자신이 만든 오류(모델명 매핑 실패, 본문 파싱 실패, 사용 가능한 계정 없음 등)에서는 **항상 `null`**이고, 업스트림 예외를 변환한 오류에서만 HTTP 상태 코드가 **숫자로** 들어갑니다. 문자열 `INVALID_MODEL_ID`가 `code`에 실리는 일은 없습니다(아래 「에러 코드」의 `400` 항목 참고).

### GET /openai/v1/models

프로토콜 모델 목록 조회 (컴파일 시점에 고정된 카탈로그. 계정 풀·구독 등급으로 필터링되지 않습니다 — 아래 💡 참고)

**요청**:

```bash
curl http://localhost:8080/openai/v1/models \
  -H "Authorization: Bearer sk-당신의키"
```

**응답** (지면 관계로 앞 세 항목만 발췌. 실제로는 아래 「모델 카탈로그」 18종이 그 순서 그대로 실립니다):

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

`object`는 항상 `"model"`이고, `created`(`1700000000`)와 `owned_by`(`"kiro2api"`)는 **모든 항목에 똑같이 박히는 하드코딩 상수**입니다 — 실제 공개 시각이나 소유자가 아니므로 정렬·필터에 쓰지 마십시오.

**모델 카탈로그(세 프로토콜 공통)**:

`GET /v1/models`(=`/openai/v1/models`) · `GET /claude/v1/models` · `GET /v1beta/models`(=`/gemini/v1beta/models`) 세 목록은 **모두 같은 카탈로그를 같은 순서로** 반환합니다(형식만 프로토콜별로 다릅니다). 카탈로그의 id는 전부 이 서비스의 모델명 매핑이 받아들이는 값이므로, **「목록에서 고른 id를 그대로 호출한다」는 흐름이 그대로 성립합니다**.

| # | id | 표시 이름 | 컨텍스트 상한 |
|---|----|----------|--------------|
| 1 | `claude-sonnet-4.5` | Claude Sonnet 4.5 | 200,000 |
| 2 | `claude-sonnet-4.6` | Claude Sonnet 4.6 | 200,000 |
| 3 | `claude-sonnet-5` | Claude Sonnet 5 | 200,000 |
| 4 | `claude-opus-4.5` | Claude Opus 4.5 | 200,000 |
| 5 | `claude-opus-4.6` | Claude Opus 4.6 | 200,000 |
| 6 | `claude-opus-4.7` | Claude Opus 4.7 | 200,000 |
| 7 | `claude-opus-4.8` | Claude Opus 4.8 | 200,000 |
| 8 | `claude-opus-5` | Claude Opus 5 | 200,000 |
| 9 | `claude-haiku-4.5` | Claude Haiku 4.5 | 200,000 |
| 10 | `claude-fable-5` | Claude Fable 5 | 200,000 |
| 11 | `deepseek-3.2` | DeepSeek 3.2 | 128,000 |
| 12 | `glm-5` | GLM-5 | 128,000 |
| 13 | `qwen3-coder-next` | Qwen3 Coder Next | 256,000 |
| 14 | `minimax-m2.1` | MiniMax M2.1 | 192,000 |
| 15 | `minimax-m2.5` | MiniMax M2.5 | 192,000 |
| 16 | `gpt-5.6-terra` | GPT-5.6 Terra | 400,000 |
| 17 | `gpt-5.6-luna` | GPT-5.6 Luna | 400,000 |
| 18 | `gpt-5.6-sol` | GPT-5.6 Sol | 128,000 |

> 「표시 이름」은 `GET /claude/v1/models`의 `display_name`과 `GET /api/admin/models`의 `display_name`에만 실립니다(OpenAI·Gemini 목록에는 아예 없는 필드입니다). 「컨텍스트 상한」은 카탈로그가 들고 있는 메타데이터로 `GET /api/admin/models`의 `max_tokens`로만 노출되며, 요청에 넣는 `max_tokens`는 여전히 무시됩니다(위 「생성 파라미터에 대한 주의」 참고).

> 💡 **모델 선택 가이드**: 카탈로그에 있다고 호출이 반드시 통과하는 것은 아닙니다 — 실제 인가는 **Kiro 계정의 구독 등급**이 정하며, 이 서비스는 그 목록을 미리 알지 못합니다.
> - 등급이 낮을수록(무료 등급 `KIRO FREE` 등) 인가되는 모델 수가 적고, 상위 등급(`KIRO PRO+` 등)일수록 많습니다.
> - 어떤 계정에 무엇이 인가되어 있는지 실제로 알아보려면 `POST /api/admin/credentials/{id}/models/refresh`로 그 계정의 업스트림 목록을 가져온 뒤 `GET /api/admin/models`로 확인하십시오.
> - 계정이 요청한 모델을 지원하지 않으면 다른 계정으로 재시도하고, 모든 계정이 지원하지 않을 때만 `400`(`INVALID_MODEL_ID`)을 반환합니다. 계정 상태에는 영향이 없습니다.
>
> ⚠️ 프로토콜의 `/models`는 계정 풀이나 구독 등급으로 **필터링되지 않으며**, 목록을 만들려고 업스트림을 치지도 않습니다(컴파일 시점 카탈로그를 그대로 내보냅니다). 따라서 목록에 있는 모델이라도 등급이 인가하지 않으면 `400`(`INVALID_MODEL_ID`)이 날 수 있습니다. 반대로 카탈로그에 없는 표기라도 이름 매핑에 걸리면 정상 동작합니다(예: `gpt-5.6` → `gpt-5.6-sol`, `claude-3-5-sonnet` → `claude-sonnet-4.5`). 이름 매핑이 해석해 내는 내부 모델 id는 카탈로그 18종에 라우팅 별칭 `auto`를 더한 19종입니다. 관리 API `GET /api/admin/models`는 계정들의 업스트림 합집합(캐시)을 우선 반환하고, 합집합이 비어 있을 때 **바로 이 카탈로그 18종**으로 대체합니다.

### 이력에서 보완되는 도구 사양

업스트림은 메시지에 `toolUse` / `toolResult` 콘텐츠 블록이 있으면 `toolConfig`가 반드시 존재해야 한다고 요구합니다. 없으면 요청 전체가 `TOOL_CONFIG_MISSING`으로 거부됩니다.

그런데 도구는 데이터 플레인에 도달하기 전에 정당하게 폐기될 수 있습니다. Responses의 내장 도구(`web_search` / `local_shell` / `file_search`)는 OpenAI 자체 서비스가 실행하며 본 중계의 허브에는 등가물이 없어 변환 시 폐기됩니다. 클라이언트가 어떤 턴에서 **내장 도구만** 보내면 `tools`는 빈 배열이 되는 반면 대화 이력의 도구 호출은 그대로 남습니다.

그 결과 요청은 「도구 호출은 있는데 도구 정의는 없는」 형태가 됩니다. 이는 **본 서비스가 스스로 만들어낸** 잘못된 요청이며 호출자의 잘못이 아닙니다.

**현재 동작:** 업스트림으로 보내기 전에 대화 이력에 나타난 모든 도구 이름을 수집하고, 현재 `tools`에 선언되지 않은 것에는 최소 사양(빈 객체 스키마)을 보완합니다. 보완 대상은 모델이 이미 호출한 도구이며, 보완은 요청을 자기 일관되게 만들 뿐입니다. 보완하지 않으면 그 턴은 통째로 실패합니다. 클라이언트가 **선언한** 도구가 우선하며, 같은 이름은 덮어쓰이거나 중복되지 않습니다.

도구가 없고 이력에도 도구 호출이 없으면 동작은 그대로입니다: `toolConfig`를 보내지 않고 작업 유형은 `vibe`로 유지됩니다.

### POST /openai/v1/responses

OpenAI Responses API입니다. Chat Completions 대신 최신 Responses 프로토콜을 요구하는 클라이언트(예: 2026년 2월부로 Chat Completions 지원을 중단한 **Codex CLI** — Codex CLI를 kiro2api에 연결하려면 이 엔드포인트가 필요합니다)를 위해 추가되었습니다. 텍스트, 스트리밍, 함수/도구 호출을 지원합니다.

**요청**:

```bash
curl -X POST http://localhost:8080/openai/v1/responses \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "input": "2+2는 얼마인가요?",
    "stream": false
  }'
```

**요청 본문**:

| 파라미터 | 타입 | 필수 | 설명 |
|---------|------|------|------|
| `model` | string | ✅ | 모델 ID (예: `claude-sonnet-4.5`) |
| `input` | string 또는 array | ✅ | 단일 문자열(사용자 메시지 하나를 축약한 형태), 또는 입력 항목 배열(아래 참고) |
| `instructions` | string | ❌ | 대화 앞에 붙는 시스템/개발자 사전 지시문(→ system) |
| `stream` | boolean | ❌ | 스트리밍 활성화 여부 (기본값: false) |
| `tools` | array | ❌ | 도구 호출용 함수 정의, **평면(flat) 구조**: `{"type":"function","name","description","parameters"}` (참고: Chat Completions의 중첩 구조 `{"type":"function","function":{...}}`와 다름) |
| `max_output_tokens` | integer | ❌ | **받기만 하고 무시됩니다** — 응답 길이를 제한하지 않습니다(위 「생성 파라미터에 대한 주의」 참고) |
| `tool_choice` | string 또는 object | ❌ | **받기만 하고 무시됩니다** — `required`나 `{"type":"function","name":"..."}`로 특정 도구를 강제할 수 없습니다(위 「생성 파라미터에 대한 주의」 참고) |

**`input` 배열 항목 유형**: 중계 허브로 매핑되는 것은 아래 **세 가지뿐**입니다. `type`을 생략하면 `role` 유무로 message 항목으로 판정합니다. 그 밖의 `type` 문자열(`reasoning`, `local_shell_call` 등 Responses 측 산출물)은 **해당 항목만 건너뛰며**, 더 이상 요청 전체를 거부하지 않습니다. 멀티턴에서는 클라이언트가 직전 `output`을 통째로 되돌려 보내므로 이런 항목이 반드시 포함되며, 오류로 처리하면 **첫 턴은 되고 둘째 턴에서 반드시 터졌습니다**(v0.7.1에서 수정).
> ⚠️ **`tools` 배열의 내장 도구는 폐기됩니다.** OpenAI 규격상 `tools`에는 `type:"function"` 외에 `web_search`, `local_shell`, `file_search` 같은 **내장 도구**도 들어갑니다. 이들은 OpenAI 자체 서비스가 실행하며 **규격상 `name` 필드 자체가 없습니다**. 본 서버의 허브에는 등가물이 없고 대신 실행할 수도 없으므로, **파싱한 뒤 폐기하고 WARN을 남깁니다**(`responses_builtin_tool_dropped`, `tool_type` 포함). 요청 자체가 실패하지는 않습니다(v0.7.1 이전에는 `400 tools[N]: missing field name`으로, 내장 도구 하나가 턴 전체를 무너뜨렸습니다). **영향**: 모델은 해당 내장 기능(웹 검색 등)을 사용할 수 없습니다. `name`이 있는 `function` / `custom` 도구는 종전대로 동작하며, `parameters`는 생략 가능하고 빈 객체 스키마로 처리됩니다.

- `{"type":"message","role":"user"|"assistant"|"system","content":[...]}` — 콘텐츠 파트는 `{"type":"input_text","text":...}`, `{"type":"output_text","text":...}`, `{"type":"input_image","image_url":"..."}` 세 가지. `content`에 문자열을 바로 넣어도 됩니다.
  - ⚠️ `input_image`의 `image_url`은 **`data:<mime>;base64,<데이터>` 형식만** 처리됩니다. 원격 `http(s)` URL을 넣으면 오류가 나지 않고 그 이미지 블록이 **조용히 버려져** 모델이 이미지를 보지 못합니다. 반드시 Base64 Data URI로 인라인하십시오.
- `{"type":"function_call","call_id","name","arguments"}` — 이전 어시스턴트의 도구 호출 턴 (멀티턴 히스토리는 직접 다시 전송). `arguments`는 **JSON 문자열**입니다.
- `{"type":"function_call_output","call_id","output"}` — 다시 전달하는 도구 실행 결과. Anthropic의 `tool_result`에 해당하지만, **여기서 `"tool_result"`라는 이름은 인식되지 않습니다**.

**지원하지 않음(조용히 무시하지 않고 명시적으로 오류 반환)**: `previous_response_id` — 이 서버는 서버 측 대화 상태를 유지하지 않습니다. 이 필드를 보내면 조용히 무시하는 대신 400 `invalid_request_error`를 반환합니다. 매 요청마다 전체 대화 내용을 `input`에 담아 다시 보내세요 (Codex CLI는 이미 이렇게 동작합니다).

**응답 (비스트리밍)**:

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
> 위가 응답 객체의 **전부**입니다. 공식 OpenAI 응답에는 있지만 이 서버가 **절대 내보내지 않는** 필드가 있으니 클라이언트에서 읽지 마십시오(`KeyError`가 납니다): `output_text` 파트의 `annotations`, `usage`의 `input_tokens_details` / `output_tokens_details`, 그리고 최상위의 `previous_response_id` / `instructions` / `error`. 실패는 별도 필드가 아니라 HTTP 상태 코드와 오류 본문으로 전달됩니다.
>
> 선택 필드는 `incomplete_details` 하나뿐이며, 업스트림이 응답을 자르거나 거부했을 때 나타납니다 — `status`는 `"incomplete"`가 되고, `incomplete_details`는 잘림 시 `{"reason": "max_output_tokens"}`, 거부 시 `{"reason": "content_filter"}`입니다.

> 시작 사전 읽기에서 모든 계정이 거부하면 OpenAI Chat, Responses, Gemini는 HTTP 200이나 정상 시작 프레임을 먼저 보내지 않고 각 프로토콜의 비 200 오류 응답(429 / 400 / 502)을 직접 반환합니다.

**응답 (스트리밍)**: 각 이벤트마다 단조 증가하는 `sequence_number`를 포함하는, 공식 프로토콜 순서를 그대로 따르는 명명된 SSE 이벤트 시퀀스입니다. `data: [DONE]` 같은 종료 표시는 **없으며** (이는 Chat Completions 방식의 관례입니다) — 정상 종료는 `response.completed`, 잘림이나 거부는 `response.incomplete`, 실패는 `response.failed`로 알립니다:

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

도구 호출의 경우, `response.output_item.added`(타입 `function_call`) 다음에는 위의 텍스트 이벤트 대신 `response.function_call_arguments.delta` / `response.function_call_arguments.done` / `response.output_item.done`이 이어집니다.

**함수 호출 예시**:

```bash
curl -X POST http://localhost:8080/openai/v1/responses \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "input": "파리 날씨가 어때요?",
    "tools": [
      {
        "type": "function",
        "name": "get_weather",
        "description": "도시의 날씨를 조회합니다",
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
응답 `output`에는 `function_call` 항목이 포함됩니다:
```json
{"id": "fc_xxx", "type": "function_call", "status": "completed", "call_id": "call_xxx", "name": "get_weather", "arguments": "{\"city\": \"파리\"}"}
```

## Claude 호환 API

### POST /claude/v1/messages

업스트림이 응답을 거부하면 `stop_reason`은 `refusal`입니다(스트리밍에서는 `message_delta`에 표시).

Claude(Anthropic) 형식의 메시지 생성 API입니다. 내부적으로 **Anthropic Messages를 중추 모(母) 포맷**으로 사용하므로, 이 프로토콜이 중전(中転) 커널에 가장 직접적으로 매핑됩니다.

**요청**:

```bash
curl -X POST http://localhost:8080/claude/v1/messages \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "model": "claude-sonnet-4.5",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "안녕하세요"}
    ],
    "stream": false
  }'
```

**요청 파라미터**:

| 파라미터 | 타입 | 필수 | 설명 |
|---------|------|------|------|
| `model` | string | ✅ | 모델 ID |
| `messages` | array | ✅ | 메시지 배열. `content`는 문자열 또는 블록 배열(`text`/`image`/`tool_use`/`tool_result`) |
| `system` | string 또는 array | ❌ | 시스템 프롬프트. 문자열과 콘텐츠 블록 배열(`[{"type":"text","text":"…"}]`) 양쪽 모두 받습니다 |
| `tools` | array | ❌ | 도구 정의 (`tool_use` 진짜 전달) |
| `stream` | boolean | ❌ | 스트리밍 응답 |
| `max_tokens` | integer | ❌ | 이 서버에서는 **필수가 아니며(생략 가능), 보내도 무시됩니다** — 응답 길이를 제한하지 않습니다. 다만 공식 Anthropic SDK는 클라이언트 쪽에서 이 필드를 요구하므로 SDK를 쓴다면 그대로 채워 보내면 됩니다(위 「생성 파라미터에 대한 주의」 참고) |
| `tool_choice` | object | ❌ | **받기만 하고 무시됩니다** — 특정 도구를 강제할 수 없습니다 |
| `temperature` | number | ❌ | **파싱조차 되지 않고 버려집니다** — 효과 없음 |

**응답**:

```json
{
  "id": "msg-xxx",
  "type": "message",
  "role": "assistant",
  "content": [
    {
      "type": "text",
      "text": "응답 텍스트"
    }
  ],
  "model": "claude-sonnet-4.5",
  "stop_reason": "end_turn",
  "usage": {
    "input_tokens": 10,
    "output_tokens": 50
  }
}
```

스트리밍은 Anthropic 표준 SSE입니다(`message_start` → `content_block_start` → `content_block_delta` → … → `message_stop`). 도구는 `tool_use` 블록과 `input_json_delta`를 사용합니다.

### GET /claude/v1/models

Claude(Anthropic) 형식 모델 목록. 베어 `/v1/models`가 OpenAI 형식을 반환하므로, Anthropic 형태 목록이 필요하면 이 경로를 사용합니다. 내용물은 위 「모델 카탈로그」 18종으로 OpenAI·Gemini 목록과 **완전히 같고 순서도 같습니다** — 형식만 Anthropic 규격일 뿐, Claude 계열만 골라 담지 않습니다(`deepseek-3.2`, `glm-5`, `gpt-5.6-*` 등도 그대로 실립니다).

**요청**:

```bash
curl http://localhost:8080/claude/v1/models \
  -H "Authorization: Bearer sk-당신의키"
```

**응답** (앞 두 항목만 발췌):

```json
{
  "data": [
    {"type": "model", "id": "claude-sonnet-4.5", "display_name": "Claude Sonnet 4.5", "created_at": "2026-01-01T00:00:00Z"},
    {"type": "model", "id": "claude-sonnet-4.6", "display_name": "Claude Sonnet 4.6", "created_at": "2026-01-01T00:00:00Z"}
  ],
  "has_more": false,
  "first_id": "claude-sonnet-4.5",
  "last_id": "gpt-5.6-sol"
}
```

> 이 엔드포인트만 Anthropic 공개 규격에 맞춰 **snake_case**입니다. `created_at`은 모든 항목에 똑같이 박히는 하드코딩 상수 `"2026-01-01T00:00:00Z"`이고, `has_more`는 **항상 `false`**(커서 페이지네이션 미구현)이며, `first_id`/`last_id`는 카탈로그의 첫·마지막 id입니다.

### POST /claude/v1/messages/count_tokens

Token 개수 추정(대략치)

**요청**:

```bash
curl -X POST http://localhost:8080/claude/v1/messages/count_tokens \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
      {"role": "user", "content": "안녕하세요"}
    ]
  }'
```

**응답**:

```json
{
  "input_tokens": 10
}
```

## Gemini 원생 API

### GET /gemini/v1beta/models

Gemini 모델 목록. 내용물은 위 「모델 카탈로그」 18종으로 OpenAI·Anthropic 목록과 같고 순서도 같으며, Gemini 규격대로 `name`에 `models/` 접두사가 붙습니다.

**요청**:

```bash
curl http://localhost:8080/gemini/v1beta/models \
  -H "Authorization: Bearer sk-당신의키"
```

**응답** (앞 두 항목만 발췌):

```json
{
  "models": [
    {"name": "models/claude-sonnet-4.5", "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]},
    {"name": "models/claude-sonnet-4.6", "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]}
  ]
}
```

> `supportedGenerationMethods`는 전 항목 공통의 하드코딩 상수 2종입니다(`countTokens`는 여기에 넣지 않습니다). `displayName`은 채우지 않으므로 **응답에 아예 나타나지 않습니다** — 표시 이름이 필요하면 `GET /claude/v1/models` 또는 `GET /api/admin/models`를 쓰십시오.

### POST /gemini/v1beta/models/{model}:generateContent

업스트림이 응답을 거부하면 `finishReason`은 `SAFETY`입니다.

Gemini 형식의 콘텐츠 생성 (**전체 camelCase**)

**요청**:

```bash
curl -X POST http://localhost:8080/gemini/v1beta/models/claude-sonnet-4.5:generateContent \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          {"text": "안녕하세요"}
        ]
      }
    ]
  }'
```

`contents[]`(`parts[]`의 `text`/`inline_data`), `system_instruction?`, `tools[].function_declarations`, `toolConfig?`를 지원합니다. Gemini 네이티브 포맷 `{candidates[].content.parts, finishReason, usageMetadata}`을 반환하며, 도구 사용 시 `functionCall`이 실립니다.

> [!IMPORTANT]
> **`generationConfig`는 실질적으로 무시됩니다.** 이 구조체에서 파싱하는 필드는 `maxOutputTokens`(스네이크 표기 `max_output_tokens`도 인식) 하나뿐이고, 그마저도 업스트림 요청에 실리지 않아 응답 길이를 제한하지 못합니다. `temperature`, `topP`, `topK`, `candidateCount`, `stopSequences` 등 나머지는 필드 자체가 없어 조용히 버려집니다 — 오류는 나지 않지만 효과도 없습니다(위 「생성 파라미터에 대한 주의」 참고).
>
> `toolConfig`에서 실제로 효력이 있는 것은 `functionCallingConfig.mode: "NONE"` 하나입니다 — 이 경우 도구 명세를 업스트림에 내려보내지 않아 함수 호출이 확실히 억제됩니다. `"AUTO"`는 기본 동작과 같고, `"ANY"`(최소 1회 호출 강제)는 업스트림에 표현할 수단이 없어 기본 동작으로 처리됩니다.

### POST /gemini/v1beta/models/{model}:streamGenerateContent

스트리밍 콘텐츠 생성 (`?alt=sse` 형식, camelCase, `[DONE]` 없음)

**요청**:

```bash
curl -X POST "http://localhost:8080/gemini/v1beta/models/claude-sonnet-4.5:streamGenerateContent?alt=sse" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [{"text": "안녕하세요"}]
      }
    ]
  }'
```

> [!IMPORTANT]
> 인증 게이트는 다음 채널을 이 우선순위로 모두 받아들입니다: `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 쿼리(`?api_key=` > `?token=` > `?key=`). Gemini 네이티브의 `x-goog-api-key` 헤더와 `?key=` 파라미터도 지원하므로 공식 `google-genai` SDK는 `base_url`만 바꾸면 그대로 동작합니다. 바뀌어야 하는 것은 **값**입니다 — 언제나 **본 서비스의** API Key를 넘기고, 실제 Google/OpenAI 벤더 키를 넘기지 마십시오.

## 관리 API

`/admin` 관리 패널은 `/api/admin/*` API로 구동됩니다. 아래 엔드포인트는 모두 `adminApiKey`(미설정 시 `apiKey`로 대체. 둘 다 비어 있으면 관리 API가 개방되므로 그 상태로 외부에 노출하지 마십시오)로 인증됩니다. 응답 본문은 **`GET /api/admin/config`와 `GET /api/admin/models`를 제외하면** camelCase입니다(이 둘은 패널의 데이터 모델에 맞춰 snake_case). 레거시 엔드포인트도 예외로, `GET /admin/api/config`는 `GET /api/admin/config`와 동일한 snake_case 뷰를 돌려주고 `GET /admin/api/stats`는 `summary`뿐 아니라 **응답 전체가** snake_case입니다(`accounts[]`의 각 항목도 `last_used_unix` / `in_cooldown` / `auth_method` / `expires_at_unix` / `has_profile_arn` 형태). 어느 쪽이든 **계정의 access/refresh 토큰은 절대 포함하지 않습니다**(`GET /api/admin/credentials`는 상태만 반환).

> [!WARNING]
> 관리 API 응답이 비밀 정보를 담지 않는 것은 **아닙니다**. `GET`/`POST /api/admin/api-keys`의 `key` 필드는 **완전한 평문**이고, `GET /api/admin/server-info`의 `masterApiKey`도 **완전한 평문**입니다. 마스킹되는 것은 `GET /api/admin/config/auth-keys`와 `GET /api/admin/config`뿐입니다. 읽기 전용 관리자 역할이 없으므로 관리 키를 가진 주체는 모든 key를 조회·생성·교체할 수 있습니다. 관리 API 응답은 비밀 정보로 취급하고 이슈·로그·서드파티 도구에 붙여넣지 마십시오.

### GET /api/admin/config/client-identity

CLI는 `runtime.{region}.kiro.dev`와 `management.{region}.kiro.dev`를 사용합니다. `GET /api/admin/server-info`의 `kiroVersion`은 전역 엔드포인트에 해당하는 버전이며 계정별 재정의는 반영하지 않습니다. `GET /api/admin/config`는 기존 필드를 유지하며 IDE 버전은 `kiro_version`입니다.

실행 중인 값(최상위 세 필드), 재시작 후 적용될 저장값(`saved`, 설정 파일에 없는 키는 기본값), 둘이 다른지 여부(`restartRequired`), 그리고 이번 실행에서 업스트림이 최근 업데이트를 요구한 시각(없으면 `null`)을 반환합니다. 패널은 `saved`를 편집합니다.

```http
GET /api/admin/config/client-identity
Authorization: Bearer <adminApiKey>
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"cli"},"restartRequired":true,"lastUnsupportedVersionAt":null}
```

### GET /api/admin/config/client-identity/check

공식 IDE와 CLI 최신 버전을 동시에 조회합니다(CLI는 `prod.download.cli.kiro.dev`를 먼저, 실패하면 내용이 같은 `desktop-release.q.us-east-1.amazonaws.com`을 조회). 하나라도 실패하면 502를 반환합니다(예: `{"error":"official request failed"}`). 성공하면 이전 API의 응답에 `latestIdeVersion`, `latestCliVersion`, `checkedAt`(UTC+8), `checkedAtTimezone`(`Asia/Shanghai`)을 더해 반환합니다.

```http
GET /api/admin/config/client-identity/check
Authorization: Bearer <adminApiKey>
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide"},"restartRequired":false,"lastUnsupportedVersionAt":null,"latestIdeVersion":"1.7.25","latestCliVersion":"3.10.2","checkedAt":"2026-11-15T12:00:00+08:00","checkedAtTimezone":"Asia/Shanghai"}
```

### PUT /api/admin/config/client-identity

세 필드는 모두 선택 사항입니다. 버전은 점으로 구분한 비어 있지 않은 ASCII 숫자 세 부분이어야 하며(예: `1.4.178`) 엔드포인트는 `ide-runtime` / `ide` / `cli`만 허용합니다. 검증 실패는 400 `{"error":"invalid client identity"}`, 설정 읽기·쓰기 실패는 500입니다. 요청에 포함된 필드만 기록하고 다른 필드와 키는 그대로 유지합니다. 실행 중인 설정은 바뀌지 않으며 재시작 후 적용됩니다. 응답은 `GET`과 같습니다. IDE 버전만 바꿔서는 엔드포인트가 전환되지 않으며 `upstreamEndpoint`를 바꿔야 합니다.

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

계정 풀 상태 개요 (암묵적 "로그인 확인" 면. 200이면 key 유효로 간주)

**요청**:

```bash
curl http://localhost:8080/api/admin/credentials \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "total": 2,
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
      "successCount": 150,
      "hasProxy": false,
      "hasProxyPassword": false,
      "healthStatus": "healthy",
      "statusReason": "none",
      "throttleCount": 0
    }
  ]
}
```

> **`failureCount`는 누적 실패 수, `throttleCount`는 제한 이벤트 수입니다.** 예전에는 뒤바뀌어 있어 정지된 계정이 「제한 1, 실패 0」으로 표시되었습니다.

`statusReason`은 **계정을 현재 사용할 수 없는 이유 또는 가장 최근에 실패한 이유**입니다(`none` / `banned` = 업스트림이 계정을 정지 / `quota` / `token_expired` / `throttled` / `refresh_denied`).

> **다음 계정은 선택되지 않으며 `available`에도 포함되지 않습니다:**
> - `banned`: 업스트림이 계정을 정지했습니다. 이 판정은 `credentials.json`에 저장되어 재시작 후에도 유지되며 「초기화」로만 해제할 수 있습니다.
> - `quota`: 한도를 모두 사용했습니다. 복구 시각이 저장되며, 그 전에는 재시작해도 선택되지 않습니다. 시각이 지나면 자동으로 복구됩니다. 다만 요청 처리 중 한도가 소진되어 중지된 계정은 「초기화」하거나 재시작해야 하며, 선택할 수 있는 다른 계정이 없으면 자동으로 다시 시도합니다.
> - 이유가 분명하지 않은 `401` / `403`이 연속 2회: 중지되며, 「초기화」하거나 재시작하면 복구됩니다. 선택할 수 있는 다른 계정이 없을 때도 자동으로 다시 시도합니다.
> - 쿨다운 중: `429`, `5xx`, 네트워크 오류는 일시적 실패로 보고 백오프 후 재시도합니다. 연속 3회 실패하면 90초간 쿨다운한 뒤 자동으로 복구됩니다. 위의 `401` / `403` 실패와 횟수를 함께 세며, 한 번 성공하면 0으로 돌아가고 저장되지 않습니다.
>
> 「초기화」는 `POST /api/admin/credentials/{id}/reset`입니다. 그 외 `statusReason`은 표시용이며 다음 성공 시 지워집니다.

> **v0.21.0: IDE 새 주소 엔드포인트(기본값)**
>
> - 업스트림의 이전 호스트 `q.{region}.amazonaws.com`이 중단되어 이제 새 서비스 `runtime` / `management.{region}.kiro.dev`를 사용합니다. `upstreamEndpoint`는 세 값: `ide`(이전 q 호스트, 예비용), `ide-runtime`(기본), `cli`. 토큰 갱신은 그대로입니다.
> - `upstreamEndpoint`를 명시하지 않은 설정은 업그레이드 후 `ide-runtime`을 사용합니다. 이전 q 호스트를 유지하려면 `"ide"`, CLI 엔드포인트를 쓰려면 `"cli"`를 설정하세요.
>
> **v0.20.0: 클라이언트 식별 정보**
>
> - 기존 IDE 클라이언트 버전이 업스트림에서 중단되어 업그레이드가 필수입니다. 기본값은 IDE `1.7.25`, Node `24.22.1`, 대화 SDK `1.0.44`입니다. `config.json`에 `"kiroVersion": "0.11.107"`을 명시했다면 수정하거나 삭제하세요.
> - Social / Builder ID는 시작 시 기본 `profileArn`을 오프라인으로 채웁니다. 기업 IAM Identity Center에 없으면 `ListAvailableProfiles`로 조회해 1개면 사용, 여러 개면 경고 후 첫 번째 사용, 0개면 설정 오류를 반환합니다. 결과는 자격 증명에 저장되며 관리자가 직접 설정할 수 있습니다.
> - 지원되지 않는 클라이언트 버전은 전역 오류입니다. 재시도·계정 전환·실패 기록 없이 프로토콜별 형식으로 400을 반환하고, error 로그에 기록하며 이번 실행의 최근 시각을 패널에 표시합니다. `profileArn`이 없거나 무효이거나 조회되지 않으면 해당 계정만의 문제로 보고 실패로 기록하지 않은 채 다음 계정으로 재시도하며, 모든 계정이 실패할 때만 400을 반환합니다. 「조회 결과 없음」은 10분, 조회 네트워크 실패는 30초 동안 재사용하고(계정을 수정하면 무효화), 조회 중 401/403이 오면 먼저 토큰을 강제 갱신한 뒤 한 번 더 조회합니다.
> - 선택적 CLI 엔드포인트입니다. `upstreamEndpoint` 기본값은 `ide`이며, `cli`로 설정하면 대화·웹 검색·모델 목록·잔액이 새 서비스를 사용합니다. 토큰 갱신은 그대로입니다. 대화·모델 목록·잔액은 정상 동작을 확인했습니다.
> - 관리 패널에서 공식 IDE / CLI 최신 버전 확인, 구버전 강조, 식별 설정 저장이 가능하며 재시작 후 적용됩니다. API는 실행 중인 값과 재시작 대기 중인 저장값(`saved`, `restartRequired`)을 함께 반환하고, 패널은 저장값을 편집해 바뀐 항목만 전송합니다. IDE 버전만 바꿔서는 서비스가 전환되지 않습니다.
>
> **v0.19.0: 스트리밍 재시도, 계정 상태와 사용량 기록**
>
> - 스트리밍 요청은 업스트림을 오류 없이 정상적으로 모두 읽었을 때만 계정 성공으로 기록합니다. 중간 오류는 실패로만 기록하고 클라이언트의 자발적 연결 종료는 성공이나 실패로 기록하지 않습니다. 업스트림 응답 거부가 정상 종료되면 성공입니다.
> - 네 프로토콜 모두 실제 내용이 나올 때까지 스트림 시작을 미리 읽습니다. 계량 이벤트 뒤 오류나 시작 프레임 중간의 연결 종료에도 계정을 전환하며 사전 읽기 중 연결 유지를 보냅니다. 모든 계정이 시작 시 거부하면 정상 시작 프레임 없이 각 프로토콜의 비 200 오류를 반환합니다(스로틀 429, 파라미터 400, 기타 502).
> - 비스트리밍 응답이 프레임 중간에 끊기면 일부 내용을 성공으로 반환하지 않고 다른 계정으로 재시도합니다. 개별 잘못된 프레임은 이전처럼 통째로 건너뛰며 정상 완료는 실패가 아닙니다.
> - 출력과 업스트림 계량이 모두 없는 실패는 기록하지 않습니다. 소비가 있는 업스트림 예외 프레임·오류 이벤트, 전송 중단이나 스트림 잘림은 `failed: true`로 기록합니다. 소비가 있는 클라이언트의 자발적 연결 종료는 `failed: false`로 기록하며 이전 기록도 기본값은 `false`입니다.
> - `usage/summary`의 `successfulRequests`는 실패하지 않은 기록, `failedRequests`는 401/403/429 로그와 그 밖의 실패 기록을 셉니다. 401/403/429 실패 기록은 소비만 더하고 요청 수를 중복 계산하지 않습니다. 각 요청은 한 번만 세며 토큰·크레딧·비용은 모든 기록을 포함하고 평균 지연은 실패하지 않은 기록만 사용합니다.
> - 업스트림에 토큰 계량이 없으면 OpenAI Chat의 `usage`(스트리밍 `include_usage` 포함), Responses의 `usage`, Gemini의 `usageMetadata`는 Anthropic과 같이 추정값을 반환합니다. 입력은 변환된 요청에서 추정하고(이전에는 0), 출력은 문자 수를 4로 나누어 올림합니다(이전에는 버림). 도구 호출 이름과 인자도 출력에 포함합니다. 업스트림 계량이 있으면 계속 그 값을 우선합니다.
>
> **v0.18.1: 업스트림 오류 이벤트와 계정 토큰**
>
> - 업스트림의 일반 이벤트 `error`, `throttlingError`, `validationError`, `serviceUnavailableError`, `InternalServerException`, `ThrottlingException`, `ValidationException`, `ServiceUnavailableException`을 예외 프레임과 같은 오류 경로로 처리하여 빈 응답이나 일부 응답을 성공으로 취급하지 않습니다. 스로틀링은 429, 파라미터 검증 오류는 400, 그 밖의 서버 오류는 502에 매핑합니다. 네 프로토콜의 스트리밍과 비스트리밍 모두 각자의 오류 형식을 반환하며 Responses 스트리밍은 `response.failed`로 종료합니다. 계정 풀에도 해당 신호가 전달되고 스로틀은 쿨다운 판단에 반영됩니다.오류의 `reason`도 계정 풀 판단에 전달합니다. 스트림에서 `INVALID_MODEL_ID`(해당 계정이 모델을 지원하지 않음)가 오면 계정에 불이익 없이 다른 계정으로 재시도하며, 예외 프레임도 마찬가지입니다.
> - IAM Identity Center 인증 코드, Builder ID 디바이스 코드, SSO Token 가져오기를 통한 로그인과 토큰 갱신에서는 `idToken`을 우선하지 않고 항상 `accessToken`을 저장합니다. 기존 자격 증명은 마이그레이션할 필요 없이 다음 갱신 때 자동으로 교체됩니다. Social(Google/GitHub) 및 Kiro API Key 계정은 영향을 받지 않습니다.
>
> **v0.18.0: 업스트림 응답 거부 계약**
>
> - `stopReason: "refusal"` 또는 `stopDetails.refusal`이 포함된 업스트림 `metadataEvent`를 버리지 않고, 스트리밍과 비스트리밍 모두 각 프로토콜의 거부 신호로 반환합니다. Anthropic은 `stop_reason: "refusal"`(스트리밍에서는 `message_delta`), Chat Completions는 `finish_reason: "content_filter"`, Responses는 `status: "incomplete"`와 `incomplete_details: {"reason":"content_filter"}`(스트리밍 종료 이벤트는 `response.incomplete`), Gemini는 `finishReason: "SAFETY"`입니다.
> - 거부 전에 출력된 본문은 보존하며 내용을 지어내거나 거부 이유를 본문에 넣지 않습니다. 거부는 도구 호출과 잘림보다 우선합니다. 비스트리밍에서는 해당 턴의 도구 호출을 버리고, 스트리밍에서는 거부 이후 도착한 도구 프레임을 무시합니다. 이미 전송된 도구 호출은 취소할 수 없으므로 클라이언트는 종료 이유를 확인하고 거부된 턴의 도구 호출을 실행하지 않아야 합니다.
> - 거부 시 재시도하거나 계정을 전환하지 않으며 계정 장애로도 집계하지 않습니다. 업스트림의 `category` / `explanation` / `recommendedModel`은 각각 200자로 잘라 계정 ID와 모델을 포함한 warn 수준의 `upstream_refusal` 로그에 기록합니다.
>
> **v0.17.0: 세 프로토콜의 계약 변경**
>
> - **OpenAI / Gemini / Responses에서 extended thinking을 켤 수 있습니다**(이전에는 허브 요청에서
>   하드코딩으로 꺼져 있어 무엇을 보내도 적용되지 않았습니다). 각 프로토콜 고유의 방식을 사용합니다:
>   OpenAI의 `reasoning_effort`, Gemini의 `thinkingConfig`, Responses의 `reasoning`.
> - **응답 신규 필드**: OpenAI는 `choices[].delta.reasoning_content`(`content`와 나란한 독립 필드로,
>   모르는 클라이언트는 그냥 무시), Gemini는 `thought: true`인 part, Responses는 `reasoning` 출력 항목과
>   `response.reasoning_summary_text.delta`. **켜기만 하고 분리하지 않으면 해롭습니다** —
>   사고 내용이 본문에 섞이므로 둘은 반드시 함께 씁니다.
> - **이 세 프로토콜에 세션 식별자가 붙습니다.**
> - **Gemini 스트리밍에 SSE 킵얼라이브**: 상류 첫 바이트가 느릴 때 중간 프록시가 연결을 끊지 않습니다.
> - **CORS 계층 추가**: 브라우저의 교차 출처 클라이언트가 프로토콜 엔드포인트를 직접 호출할 수 있습니다.
> - **`KIRO_API_KEY` 환경 변수 추가**: Kiro API 키 하나만으로 서비스를 기동합니다(마운트 볼륨에 자격 증명
>   파일 불필요. 시작 시 계정 풀에 병합·저장되며 동일 키는 중복 가져오지 않음).
>
> **v0.17.1**: 위 세 스트리밍 출구가 **응답 끝부분을 삼킬** 수 있었습니다(끝이 `<`일 때, 코드의 `<div` 등).
> 수정되었습니다. 네이티브 Anthropic 출구는 영향 없음.

> **v0.16.0: 관리 측 두 가지 동작 변경**
> - **우선순위 변경이 즉시 반영됩니다.** 이전에는 고정 선택(스티키) 하에서 재선택이 일어나지
>   않아, 현재 계정이 쓸 수 없게 될 때까지 변경이 효과가 없었습니다.
> - **모든 계정이 정지된 뒤 풀이 자가 복구합니다.** 상류의 일시적 장애로 전부 정지되어도 누군가
>   재시작할 때까지 완전히 사용 불능이 되지 않습니다. 자가 복구는 영구 비활성화·차단·한도 복구
>   시각 이전의 계정을 되살리지 않습니다.
> **v0.15.0: 두 가지 동작 변경**
> - **한도 소진을 복구 시각과 함께 저장**(자격 증명에 `quotaResetUnix` 추가). 이전에는 메모리에만
>   있어 재시작할 때마다 잊고 사용자 요청으로 다시 발견했습니다(처음 몇 번은 실패). 이제는
>   재시작 후에도 기억하며 **시각이 되면 자동으로 풀에 복귀**합니다. 복구 시각은 잔액 API의
>   `nextResetAt`을 우선 사용합니다. 관리 화면의 "재설정"은 이 표시를 지웁니다.
> - **서버 내장 검색 `web_search`가 실제로 동작합니다**. 이 도구만 선언한 경우 본 서비스가 요청을
>   가로채 상류 MCP 엔드포인트를 호출하고 `server_tool_use`와 `web_search_tool_result` 두 개의
>   콘텐츠 블록을 반환하며, `stream: true`이면 SSE 이벤트 스트림으로 보냅니다(v0.23.3부터). 다른 도구와 섞여 있으면 가로채지 않습니다(무엇을 호출할지는 모델이
>   결정하므로). 검색 실패 시 5xx가 아니라 빈 결과를 반환합니다.
> **v0.14.0**: `tlsBackend`를 설정에서 전환할 수 있습니다(`native-tls` 기본 / `rustls`, 재시작 시 적용).
> 자체 서명 CA 프록시 뒤에서는 보통 한쪽만 핸드셰이크에 성공하기 때문입니다.
> 인식할 수 없는 값은 경고 후 기본값으로 폴백하며 기동을 막지 않습니다.
> **v0.13.0**: `thinking`이 실제로 동작합니다(업스트림이 이해하는 지시로 변환하고, 응답에서는
> 독립적인 `thinking` 블록으로 반환합니다. 스트리밍은 `thinking_delta`. 다른 세 프로토콜에서는
> 사고 내용을 본문에 통합하며 버리지 않습니다). 토큰 추정은 문자 종류별 가중치를 적용하며
> (이전에는 중국어를 약 3배 과소평가), 스트리밍 입력 토큰도 기존의 **0 고정**에서 추정값으로
> 바뀌었습니다. 모델 목록에 **`context_window`**를 추가해 `max_tokens`와 분리했습니다.
> **v0.12.0: 선택 우선순위와 혼합 등급 풀** —— `priority`(숫자가 작을수록 우선)가 **실제로
> 선택에 반영됩니다**(이전에는 `weight`의 별칭이라 무효). **`priority`를 지정하지 않은 계정은 일괄 `999`**
> 이며 추가·가져오기 때 지정하거나 수동으로 설정합니다. 등급이 섞인 경우 `/v1/models`는 전체 계정의 **합집합**을
> 반환하며, 릴레이는 해당 모델을 제공하지 않는 계정을 건너뛰고 **어떤 계정도 제공하지 않을
> 때만** `400`을 반환합니다.
> **v0.11.0의 도구 계약 변경:** `tools[].type`를 받습니다(서버 측 내장 도구는 `input_schema`가
> **v0.11.1: 도구 `description`은 전송 시 항상 비어 있지 않습니다.** 업스트림은 빈 설명에 `400 Invalid tool use format / REQUEST_BODY_INVALID`로 응답하며 **요청 전체**를 거부합니다. 설명이 없으면 도구 이름으로 대체합니다. 이 reason은 **결정적** 오류로 분류되어 곧바로 `400`을 반환합니다.
> 없는데 해당 필드가 필수여서 요청 전체가 400이었습니다). `input_schema`는 업스트림이 확실히
> 받아들이는 형태로 **정규화**됩니다(형태만, 의미는 변경 없음). `name`이 **63**자를 넘으면
> 축약해 전송하고 응답에서는 선언한 이름으로 복원합니다. `description`은 항상 문자열입니다.
> 그 외 `POST /api/admin/credentials/{id}/refresh` 추가.
> **프록시 필드는 v0.10.1부터 실제로 동작합니다.** 이전에는 `proxyUrl` / `proxyUsername` /
> `proxyPassword`를 API가 받아도 **저장하지 않았고**, `hasProxy`는 항상 `false`였습니다.
> 이제 우선순위는 **자격 증명 > 전역 > 직결**이며, 자격 증명에 `"direct"`를 넣으면 해당 계정은
> 명시적으로 직결합니다. `http://` / `https://` / `socks5://`를 지원합니다.
> 한 계정의 **데이터 플레인, 토큰 갱신, 잔량 조회, 모델 목록, 백그라운드 갱신은 모두 같은
> 출구**를 사용합니다.

> [!NOTE]
> - `priority` 모드에서는 같은 계정을 계속 사용하며 `isCurrent`가 사용 중인 계정을 표시합니다. 시작 후 첫 요청을 처리하기 전이나 `balanced` 모드에서는 의미가 없습니다. 최상위 `currentId`는 항상 `-1`이므로 사용하지 마십시오.
> - `priority`(숫자가 작을수록 우선)와 `weight`(`balanced` 모드의 가중치)는 서로 독립된 값입니다.
> - `healthStatus`가 가질 수 있는 값은 `disabled`(관리자가 비활성화했거나, 실행 중 한도 소진·인증 실패로 중지됨) | `unhealthy`(쿨다운 중, 업스트림 정지, 또는 한도 소진 후 복구 시각 전) | `warning`(실패 누적) | `healthy` 넷뿐입니다.

### POST /api/admin/credentials

추가·수정·일괄 가져오기는 선택적 `provider`(`social`, `builder_id`, `idc`, `api_key`)와 `profileArn`을 받습니다. 일괄 가져오기는 중첩 `credentials`가 바깥 필드보다 우선하며 알 수 없는 `provider`는 무시합니다. 계정별 `endpoint`(`ide-runtime` / `ide` / `cli`)는 자격 증명 파일에서만 지원하고 전역 설정보다 우선합니다. 이 관리 API들은 해당 필드를 받지 않습니다. 계정 목록의 `hasProfileArn`은 존재 여부만 표시합니다.

자격 증명 1건을 풀에 추가하고 영속화

필수 필드는 `refreshToken` 하나뿐입니다(`authMethod`가 `idc`면 `clientId` + `clientSecret`도 필요). access token과 만료 시각은 **여기서 받지 않습니다** — 첫 자동 갱신 때 채워지며, 그 밖의 알 수 없는 키는 거부되지 않고 조용히 무시됩니다.

**Kiro API Key(`ksk_…`)로 가져오기**는 또 다른 경로입니다: `refreshToken` **대신** `kiroApiKey`(별칭 `ksk`)를 보냅니다. 이런 자격 증명에서는 **키 자체가 데이터 플레인 bearer**이며 교환·갱신·만료가 없고 OAuth 경로를 전혀 거치지 않으므로 `refreshToken`·`clientId`·`clientSecret`·`expiresAt` 모두 필요 없습니다.

```bash
curl -X POST http://localhost:8080/api/admin/credentials \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-관리자키" \
  -d '{"kiroApiKey": "ksk_xxx"}'
```

디스크 형태(`credentials.json`을 직접 편집해도 됩니다):

```json
{"kiroApiKey": "ksk_xxx", "authMethod": "api_key"}
```

**`kiroApiKey`가 있으면 `authMethod`에 무엇이 적혀 있든 API Key로 처리합니다** —— `idc`를 선언하면서 키를 지닌 경우 「clientId와 clientSecret 필수」 검증에 걸려 사실은 완전한 자격 증명이 미비로 판정되기 때문입니다.

반대로 `authMethod: api_key`를 선언하면서 `kiroApiKey`가 없는 자격 증명은 자기모순입니다: 제시할 bearer가 없는데도 API Key 자격 증명으로 판정되어 갱신되지 않고, 계정 간 재시도 속에서 선택될 때마다 같은 지점에서 실패합니다. 이런 자격 증명은 **로드 시 비활성화**되며 **「초기화」로도 되살아나지 않습니다** —— 초기화는 strike·쿨다운·결론만 지울 뿐 설정을 바꾸지 못하므로 되살려도 같은 실패로 되돌아갑니다. 설정을 고치고 재시작하세요.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/credentials \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "refreshToken": "...",
    "authMethod": "social",
    "profileArn": "arn:aws:codewhisperer:us-east-1:...:profile/..."
  }'
```

이미 풀에 있는 계정(같은 `refreshToken` 또는 `kiroApiKey`)이면 `200`과 함께 `duplicate: true`를 반환하고, `credentialId`는 기존 계정이며 제출한 내용은 저장되지 **않습니다**. `priority` 기본값은 `999`, `weight` 기본값은 `1`이고 서로 환산되지 않습니다.

### PUT /api/admin/credentials/{id}

추가·수정·일괄 가져오기는 선택적 `provider`(`social`, `builder_id`, `idc`, `api_key`)와 `profileArn`을 받습니다. 일괄 가져오기는 중첩 `credentials`가 바깥 필드보다 우선하며 알 수 없는 `provider`는 무시합니다. 계정별 `endpoint`(`ide-runtime` / `ide` / `cli`)는 자격 증명 파일에서만 지원하고 전역 설정보다 우선합니다. 이 관리 API들은 해당 필드를 받지 않습니다. 계정 목록의 `hasProfileArn`은 존재 여부만 표시합니다.

기존 자격 증명 업데이트

**요청**:

```bash
curl -X PUT http://localhost:8080/api/admin/credentials/12345 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"weight": 2}'
```

**프록시 변경**: `proxyUrl`, `proxyUsername`, `proxyPassword`는 각각 선택 항목이며, 생략한 항목은 변경되지 않습니다(v0.23.2부터 적용되며, 이전에는 이 엔드포인트가 세 항목을 모두 무시했습니다).

- `proxyUrl`은 `http://`, `https://`, `socks4://`, `socks4a://`, `socks5://`, `socks5h://`를 지원합니다. `host:port`만 쓰면 `http://`로 처리하고, URL에 포함된 `user:password@`는 나머지 두 항목으로 나누어 저장합니다. 빈 문자열은 계정별 프록시를 해제하고 전역 프록시로 되돌리며, `"direct"`는 프록시를 사용하지 않습니다. 두 경우 모두 사용자 이름과 비밀번호도 지워집니다.
- `proxyUsername`이 빈 문자열이면 인증이 필요 없다는 뜻이며 비밀번호도 함께 지워집니다. `proxyPassword`가 빈 문자열이면 비밀번호만 지워집니다.
- `"direct"`는 `HTTPS_PROXY` 같은 환경 변수의 프록시도 사용하지 않습니다. SOCKS4 프록시는 사용자 이름과 비밀번호를 지원하지 않으므로, SOCKS4 URL로 바꾸면 저장된 사용자 이름과 비밀번호도 지워집니다.
- 사용할 수 없는 URL이거나, 쓸 수 없는 사용자 이름·비밀번호(프록시 URL이 없거나 SOCKS4인 경우)이면 `400`을 반환하고 요청 전체를 적용하지 않습니다. `POST /api/admin/credentials`도 같은 방식으로 검증합니다.

저장 후 새 요청부터 바로 새 프록시를 사용하며, 진행 중인 요청에는 영향이 없습니다. `GET /api/admin/credentials`는 `proxyUrl`과 `proxyUsername`(계정별로 설정하지 않았으면 생략), 그리고 `hasProxyPassword`를 반환합니다. 비밀번호 자체는 반환하지 않습니다. 이전 버전에서 저장한 URL이 지원되는 형식이 아니면 `proxyUrl`은 원문 대신 `unrecognized`를 반환합니다.

```bash
curl -X PUT http://localhost:8080/api/admin/credentials/12345 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"proxyUrl": "socks5://127.0.0.1:1080"}'
```

### DELETE /api/admin/credentials/{id}

풀에서 자격 증명 제거

**요청**:

```bash
curl -X DELETE http://localhost:8080/api/admin/credentials/12345 \
  -H "Authorization: Bearer sk-당신의키"
```

### POST /api/admin/credentials/{id}/disabled

계정 수동 활성화/비활성화. 즉시 적용되고 `credentials.json`에 저장되어 재시작 후에도 유지됩니다.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/disabled \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"disabled": true}'
```

**응답**:

```json
{"success": true, "message": "..."}
```

### POST /api/admin/credentials/{id}/reset

연속 실패 카운트와 쿨다운을 초기화하고(누적 `failureCount`는 그대로), 한도 소진·인증 실패·업스트림 정지로 인한 중지를 해제합니다. 관리자가 비활성화했거나 자격 증명 무효로 영구 비활성화된 계정에는 영향이 없습니다.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/reset \
  -H "Authorization: Bearer sk-당신의키"
```

### POST /api/admin/credentials/batch-import

추가·수정·일괄 가져오기는 선택적 `provider`(`social`, `builder_id`, `idc`, `api_key`)와 `profileArn`을 받습니다. 일괄 가져오기는 중첩 `credentials`가 바깥 필드보다 우선하며 알 수 없는 `provider`는 무시합니다. 계정별 `endpoint`(`ide-runtime` / `ide` / `cli`)는 자격 증명 파일에서만 지원하고 전역 설정보다 우선합니다. 이 관리 API들은 해당 필드를 받지 않습니다. 계정 목록의 `hasProfileArn`은 존재 여부만 표시합니다.

일괄 가져오기. 본문은 반드시 `{"data": <페이로드>}` 형태여야 하며(`data`가 없으면 `422`), `<페이로드>`로는 배열 / KAM `{accounts:[...]}` 객체 / 단일 객체를 모두 받습니다. 행별로 정규화·검증·영속화하며 한 건이 실패해도 나머지는 계속 진행합니다.

행에서 읽는 키는 `refreshToken`(필수) · `clientId` · `clientSecret` · `region`/`authRegion`/`apiRegion` · `email` · `nickname` · `machineId` · `provider` · `profileArn` · `priority`(작을수록 우선, 기본값 `999`) · `weight`(기본값 `1`)뿐입니다(KAM의 `credentials{...}` 안에 넣어도 되며 안쪽 값이 우선합니다. 단, `email`·`nickname`·`authRegion`·`apiRegion`은 바깥쪽에서만 읽습니다). `authMethod`조차 본문에서 읽지 않고 `clientId`+`clientSecret`이 함께 있으면 `idc`, 아니면 `social`로 추론하며, `accessToken`/`expiresAt` 같은 나머지 키는 조용히 무시됩니다.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/credentials/batch-import \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"data": [{"refreshToken":"...","email":"a@example.com"}]}'
```

### 대화형 로그인 (credentials.json 직접 편집 없이 새 Kiro 계정 추가)

Builder ID 디바이스 코드, IAM SSO 인가 코드, 소셜/SSO 토큰 3종 로그인 플로우를 제공합니다.

**요청 (Builder ID 디바이스 코드)**:

```bash
# 1) 시작 → 디바이스 코드 반환
curl -X POST http://localhost:8080/api/admin/login/builderid/start \
  -H "Authorization: Bearer sk-당신의키"

# 2) 폴링 → 완료 시 저장
curl -X POST http://localhost:8080/api/admin/login/builderid/poll \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"...": "..."}'
```

**응답 (poll)**:

```json
{
  "success": true,
  "completed": true,
  "status": "...",
  "credentialId": 12345,
  "email": "..."
}
```

**IAM SSO / SSO 토큰**:

- `POST /api/admin/login/iam-sso/start` → `POST /api/admin/login/iam-sso/complete` — start는 `{sessionId,authorizeUrl}`을 반환하고, complete는 콜백 URL을 소비(`state` 검증)한 뒤 저장합니다.
- `POST /api/admin/login/sso-token` — 원시 bearer/SSO 토큰 일괄 가져오기(한 줄에 하나). `{added,duplicate,failed:[{lineIndex,error}]}` 반환.

### GET /api/admin/api-keys

발급된 대외 API Key 목록. 응답의 `key` 필드는 **완전한 평문**입니다(패널이 브라우저에서 마스킹해 표시하지만 "복사" 버튼에는 실제 값이 필요).

**요청**:

```bash
curl http://localhost:8080/api/admin/api-keys \
  -H "Authorization: Bearer sk-당신의키"
```

### POST /api/admin/api-keys

API Key 발급. 응답에는 새 key가 **완전한 평문**으로 담깁니다(한 번에 복사해 전달하는 용도).

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/api-keys \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"name": "내 Key"}'
```

### PUT /api/admin/api-keys/{id}

API Key 업데이트 (레이블/한도 등)

`{id}`는 `GET /api/admin/api-keys`가 돌려주는 **숫자** id입니다 — key 문자열이나 `key-1` 같은 값을 넣으면 `400 Invalid URL`이 납니다. 본문에 넣을 수 있는 필드는 `name`, `enabled`, `expiresAt`, `spendingLimit`, `limitUnit`, `durationDays`, `boundCredentialIds`이며, 생략한 필드는 그대로 유지되고 모르는 키는 거부되지 않고 무시됩니다(활성/비활성은 자격 증명 쪽의 `disabled`가 아니라 `enabled`).

**요청**:

```bash
curl -X PUT http://localhost:8080/api/admin/api-keys/7 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"name": "새 레이블"}'
```

### DELETE /api/admin/api-keys/{id}

API Key 삭제

**요청**:

```bash
curl -X DELETE http://localhost:8080/api/admin/api-keys/7 \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/api-keys/usage

전체 API Key 사용량 (단일 key는 `.../{id}/usage`, 초기화는 `DELETE .../usage`, 페이지 기록은 `.../{id}/usage/records?page=&page_size=`)

**요청**:

```bash
curl http://localhost:8080/api/admin/api-keys/usage \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/usage/daily

일별(CST=UTC+8) 사용량 요약, 날짜 내림차순. 특정 날짜의 개별 기록은 아래 `.../daily/{date}/records`, 계정 단위는 `/api/admin/credentials/{id}/usage/records`와 `.../usage/today` 항목을 보십시오.

**요청**:

```bash
curl http://localhost:8080/api/admin/usage/daily \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/usage/daily/{date}/records

특정 CST 날짜의 사용량 기록 페이지 조회

`{date}`는 `YYYY-MM-DD`(CST=UTC+8) 형식입니다. 최신순(내림차순)으로 정렬한 뒤 **2000건까지 자르고 나서** 페이지를 나누므로, `total`은 그날의 전체 건수가 아니라 잘린 뒤의 건수입니다. 존재하지 않는 날짜나 빈 저장소도 `404`가 아니라 빈 페이지(`total: 0`, `totalPages: 0`, `page: 1`)를 200으로 돌려줍니다.

**페이지 파라미터(관리 API 공통)**: `page`(기본 `1`) / `page_size`(기본 `20`). 이름은 응답과 달리 **snake_case**입니다. 범위를 벗어난 `page`는 `[1, totalPages]`로 조여지고 `page_size=0`은 1로 올라갑니다.

**요청**:

```bash
curl "http://localhost:8080/api/admin/usage/daily/2026-07-25/records?page=1&page_size=20" \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "records": [
    {
      "model": "claude-sonnet-4.5",
      "failed": false,
      "inputTokens": 1200,
      "outputTokens": 340,
      "estimatedCost": 0.0123,
      "creditsUsed": 0.25,
      "cacheReadInputTokens": 0,
      "cacheCreationInputTokens": 0,
      "createdAt": "2026-07-25T09:12:33Z",
      "credentialId": 12345,
      "credentialLabel": "a@example.com",
      "clientIp": "203.0.113.7"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 20,
  "totalPages": 1
}
```

`failed`는 업스트림 예외 프레임·오류 이벤트, 전송 중단 또는 스트림 잘림으로 인한 실패를 나타냅니다. 클라이언트의 자발적 연결 종료는 소비가 있어도 `false`이며 이전 기록의 기본값도 `false`입니다. 이 필드는 `GET /api/admin/credentials/{id}/usage/records`, `GET /api/admin/api-keys/{id}/usage/records`, `GET /api/admin/usage/daily/{date}/records`, `GET /api/user/usage/records`의 `records[]`에도 적용됩니다.

> `creditsUsed` / `cacheReadInputTokens` / `cacheCreationInputTokens` / `credentialLabel` / `clientIp`는 값이 없으면 `null`이 아니라 **필드 자체가 빠집니다**. `creditsUsed`는 업스트림이 보고한 실제 적립금 소비량이지 `estimatedCost`에서 환산한 값이 **아닙니다**(업스트림이 주지 않으면 필드가 없고, 이 API는 비용에서 역산하지 않습니다). `credentialLabel`은 저장된 값이 아니라 계정 풀에서 닉네임 → 이메일 → `#{id}` 순으로 만들어 붙이는 표시용 이름입니다. `creditsSaved`는 이 저장소가 산출하지 않으므로 **항상 빠집니다**.

### GET /api/admin/usage/summary

시간 창 단위 사용량 집계 + 운영 건강 지표 (전 계정 합산)

쿼리 파라미터는 둘 중 하나입니다 — `range`(`6h` | `24h` | `3d` | `7d` | `30d`, 이쪽이 우선) 또는 `hours`(양의 정수). 둘 다 없으면 **24h**로 봅니다. 열거값 밖의 `range`는 `400` + `{"error":"invalid range","allowed":["6h","24h","3d","7d","30d"],"hint":"use ?range=<enum> or ?hours=<positive int>"}`, `hours=0`은 `400` + `{"error":"hours must be a positive integer"}`. 빈 저장소나 활동 없는 창은 200 + 전부 0입니다.

**요청**:

```bash
curl "http://localhost:8080/api/admin/usage/summary?range=24h" \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "range": "24h",
  "windowSecs": 86400,
  "sinceUnix": 1753400000,
  "untilUnix": 1753486400,
  "bucketSecs": 3600,
  "totalRequests": 128,
  "totalInputTokens": 240000,
  "totalOutputTokens": 61000,
  "totalCost": 1.2345,
  "totalCredits": 32.0,
  "dailyFallbackApplied": false,
  "series": [
    {"bucketStartUnix": 1753400000, "totalRequests": 12, "totalCost": 0.11, "totalCredits": 0.15}
  ],
  "successfulRequests": 128,
  "failedRequests": 3,
  "errorRate": 0.022900763358778626,
  "avgLatencyMs": 1843.5,
  "rotationSuccessRate": 0.9770992366412213
}
```

> - `range`는 입력을 정규화해 되돌려 준 라벨입니다(`hours=N`으로 물었으면 `"<N>h"`). 창은 `[untilUnix - windowSecs, untilUnix]`이고 `untilUnix`는 요청 처리 시각입니다.
> - `bucketSecs`는 창이 24시간 이하면 3600(시간별), 그보다 길면 86400(일별)입니다. `series`는 버킷 시작 오름차순이며 활동이 없으면 빈 배열입니다.
> - 창이 **1일보다 길면** 원본 기록의 계정당 상한(10000건) 탓에 오래된 건이 이미 밀려났을 수 있어, 창에 통째로 들어가는 CST 하루마다 일별 집계와 대조해 `max(원본, 일별)`의 차액으로 requests/cost/credits만 메웁니다. 그렇게 메웠으면 `dailyFallbackApplied: true`가 되며, **토큰 합계는 메우지 않으므로 낮게 나올 수 있습니다**.
> - `successfulRequests`는 창 안에서 `failed`로 표시되지 않은 사용량 기록 수이며 항상 `totalRequests`와 같지는 않습니다. `failedRequests`는 실패 로그(401/403) + 스로틀 로그(429) + 그 밖의 `failed` 사용량 기록(전송 중단, 502, 400 등) 수입니다. 401/403/429 실패 기록은 소비만 더하고 요청 수는 중복 계산하지 않으며 각 요청은 한 번만 셉니다. 토큰·크레딧·비용에는 모든 기록이 포함됩니다. 이벤트 로그가 축출되면 `failedRequests`는 하한이 될 수 있습니다.
> - `avgLatencyMs`는 지연이 기록된 실패하지 않은 기록만의 평균이며(옛 기록에는 지연이 없습니다) 표본이 하나도 없으면 `0.0`입니다.
> - `rotationSuccessRate`는 `1 − errorRate`인 **근사치**입니다 — 계정 교체 재시도 자체를 따로 계측하지 않고 "성공 기록이 남았는가"를 성공 신호로 삼습니다. 창 안에 활동이 전혀 없으면 `errorRate: 0.0` / `rotationSuccessRate: 1.0`.
> - `totalCredits`는 각 기록에 실린 **업스트림 보고 적립금 소비량의 합**입니다 — `totalCost`에서 환산한 값이 아니며, 적립금 값이 없는 기록은 0으로 칩니다.
> - 수치는 전부 반올림하지 않은 원본이므로 자릿수는 클라이언트가 알아서 다듬으십시오.

### GET /api/admin/credentials/{id}/usage/today

계정 1건의 **오늘**(CST=UTC+8) 사용량 요약

쿼리 파라미터 없음. 알 수 없는 id도 `404`가 아니라 전부 0인 요약을 200으로 돌려줍니다. `credentialId`는 경로의 id를 u32로 파싱한 값이며, 숫자가 아니면 `0`이 됩니다.

**요청**:

```bash
curl http://localhost:8080/api/admin/credentials/12345/usage/today \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "date": "2026-07-25",
  "credentialId": 12345,
  "totalRequests": 42,
  "totalInputTokens": 81000,
  "totalOutputTokens": 20500,
  "totalCost": 0.4321,
  "totalCredits": 10.5
}
```

> `totalCreditsSaved`는 이 저장소가 산출하지 않아 **항상 빠집니다**. `totalCredits`는 업스트림이 보고한 적립금 소비량의 합이며 `totalCost`에서 환산한 값이 아닙니다. 집계 대상은 살아 있는 원본 기록뿐이므로, 오늘 하루 요청이 계정당 상한(10000건)을 넘길 만큼 많으면 밀려난 만큼 낮게 나옵니다.

### GET /api/admin/credentials/{id}/balance

계정 잔액 (5분 캐시). `quotaExhausted`는 한도 소진으로 현재 선택할 수 없는지를 나타내며, 수동 「초기화」 후에는 `false`가 됩니다(`remaining`은 캐시된 `0`일 수 있음).

**요청**:

```bash
curl http://localhost:8080/api/admin/credentials/12345/balance \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/credits/global

전 계정 잔여 적립금 합계 (**캐시만 읽고 업스트림은 절대 호출하지 않음**). 캐시에 있는 **모든** 스냅샷을 합산하며 **TTL로 걸러내지 않습니다**. TTL(5분)은 「업스트림에 다시 조회할지」에 답하는 것이지 「표시할지」를 정하는 것이 아닙니다. 신선한 항목만 합산하던 때에는 계정 페이지를 5분만 열지 않아도 홈 화면의 전체 적립금이 공백이 되었고, 모든 계정의 잔액이 디스크에 있는데도 수동 새로고침을 강요했습니다 —— 그 새로고침이야말로 이 캐시가 피하려던 업스트림 호출입니다. 캐시 자체가 없는 계정은 종전대로 건너뛰며 여기서 채우지 않습니다. `oldestCacheUnix`는 합산에 사용된 스냅샷 중 가장 오래된 취득 시각으로, UI가 데이터의 나이를 표시하는 데 씁니다.

풀에 있는 각 계정의 잔액 캐시(5분 TTL) 중 **아직 신선한 것만** 골라 `remaining`을 더합니다. 캐시가 없거나 만료된 계정은 그냥 건너뜁니다 — 이 엔드포인트는 새 값을 가져오지 않으며, 캐시를 채우는 쪽은 위 `GET /api/admin/credentials/{id}/balance`입니다. 쿼리 파라미터 없음, 항상 200.

**요청**:

```bash
curl http://localhost:8080/api/admin/credits/global \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "globalCredits": 1234.5,
  "cachedCount": 3,
  "totalCount": 5,
  "oldestCacheUnix": 1753486000
}
```

> `cachedCount`(합계에 실제로 참여한 계정 수)가 `totalCount`(풀 전체 계정 수)보다 작으면 그 차이만큼 **합계가 과소 집계된 상태**라는 뜻이므로 그대로 "전체 잔액"이라고 표시하지 마십시오. `oldestCacheUnix`는 합계에 참여한 캐시 중 가장 오래된 것의 취득 시각(Unix 초)이며, 참여한 계정이 하나도 없으면 **`null`**입니다(필드는 빠지지 않고 항상 나옵니다).

### GET /api/admin/credentials/{id}/failure-logs

최근 실패 이벤트(401/403). 429 스로틀 이벤트는 아래 `.../throttle-logs` 항목을 보십시오.

**요청**:

```bash
curl http://localhost:8080/api/admin/credentials/12345/failure-logs \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/credentials/{id}/throttle-logs

계정 1건의 스로틀 이벤트 페이지 조회: 업스트림 `429` 응답과 한도 소진으로 판정된 이벤트

페이지 파라미터는 관리 API 공통(`page` 기본 `1` / `page_size` 기본 `20`)이고, 응답 모양도 위 `.../failure-logs`와 같습니다. 알 수 없는 id나 빈 저장소도 `404`가 아니라 빈 페이지를 200으로 돌려줍니다.

**요청**:

```bash
curl "http://localhost:8080/api/admin/credentials/12345/throttle-logs?page=1&page_size=20" \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "records": [
    {
      "credentialId": 12345,
      "requestType": "api",
      "statusCode": 429,
      "responseBody": "{\"message\":\"Too many requests\"}",
      "createdAt": "2026-07-25T09:12:33Z"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 20,
  "totalPages": 1
}
```

> `statusCode`는 이 로그에서 **항상 429**입니다(기록 시점에 상수로 박습니다). `requestType`도 현재 중계가 남기는 값이 `"api"` 하나뿐입니다. `responseBody`는 업스트림 응답 본문을 **200자**에서 자른 것입니다(실패 로그 쪽은 2000자). 이벤트는 계정당 500건 LRU 상한이라 오래된 것부터 밀려납니다.

### GET /api/admin/rpm

실시간 RPM 스냅샷

**요청**:

```bash
curl http://localhost:8080/api/admin/rpm \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/config

마스킹된 설정 뷰 (불리언 / 비민감 필드만). 이 엔드포인트의 응답 필드명은 패널의 데이터 모델에 맞춰 **snake_case**입니다.

**요청**:

```bash
curl http://localhost:8080/api/admin/config \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "host": "0.0.0.0",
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

### GET /api/admin/config/load-balancing

부하 분산 모드 런타임 조회 (전환은 `PUT`, `priority` / `balanced`, `config.json`에 영속화)

**요청**:

```bash
curl http://localhost:8080/api/admin/config/load-balancing \
  -H "Authorization: Bearer sk-당신의키"

# 전환
curl -X PUT http://localhost:8080/api/admin/config/load-balancing \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{"mode": "balanced"}'
```

### GET /api/admin/config/auth-keys

`apiKey` / `adminApiKey` 런타임 조회(마스킹) (교체는 `PUT`, 즉시 적용·재시작 불필요)

**요청**:

```bash
curl http://localhost:8080/api/admin/config/auth-keys \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/server-info

`{masterApiKey,version,kiroVersion,rustVersion,…}` 및 런타임 지표(`serverTime`, `serverTimeUnix`, `os`, `memoryUsedBytes`, `memoryTotalBytes`, `cpuPercent`, `runMode`, `pid`, `uptimeSecs`) 반환. `version`은 kiro2api 버전, `kiroVersion`은 현재 사용 중인 Kiro IDE 버전.

`masterApiKey`는 설정된 `apiKey`의 **완전한 평문**(미설정 시 `null`)이며 여기서는 **마스킹되지 않습니다** — 패널이 브라우저에서 마스킹해 보여주고 "복사" 버튼은 실제 값을 사용합니다. 마스킹된 값이 필요하면 `GET /api/admin/config/auth-keys`를 사용하십시오.

**요청**:

```bash
curl http://localhost:8080/api/admin/server-info \
  -H "Authorization: Bearer sk-당신의키"
```

### GET /api/admin/check-update

GitHub Releases의 최신 버전과 현재 실행 중인 버전 비교 (읽기 전용, 아무것도 바꾸지 않음)

`https://api.github.com/repos/xwteam/kiro2api/releases/latest`를 조회해 `tag_name`에서 앞의 `v`를 떼고 빌드에 박힌 버전과 **문자열 비교**합니다. 네트워크 실패·릴리스 없음·비공개 저장소 404 등은 오류로 만들지 않고 보수적으로 `hasUpdate: false` / `latest = current` / `updateUrl = https://github.com/xwteam/kiro2api/releases` / `releaseNotes = ""`로 답합니다 — **항상 200**이므로 "확인에 실패했는지"는 이 응답만으로 구분할 수 없습니다.

**요청**:

```bash
curl http://localhost:8080/api/admin/check-update \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "current": "0.4.0",
  "latest": "0.4.1",
  "hasUpdate": true,
  "updateUrl": "https://github.com/xwteam/kiro2api/releases/tag/v0.4.1",
  "releaseNotes": "릴리스 노트 본문"
}
```

> `hasUpdate`는 `latest != current`라는 단순 문자열 불일치이므로 태그가 되돌아가면 다운그레이드도 `true`가 됩니다(의미 기반 버전 비교가 아닙니다). `updateUrl`은 릴리스의 `html_url`이고 그게 없으면 저장소 릴리스 목록 주소로 대체하며, `releaseNotes`는 릴리스 본문 원문(없으면 빈 문자열)입니다.

### POST /api/admin/update

업데이트 **명령문만** 돌려줍니다 — 서버는 아무것도 실행하지 않습니다

요청 본문 없음. 세 필드 모두 하드코딩된 상수이고 실제 업데이트는 운영자가 서버에서 직접 실행해야 합니다(패널은 이 문자열을 복사 버튼과 함께 보여줄 뿐입니다). 항상 200.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/update \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "status": "ok",
  "message": "请在服务器上执行以下命令完成更新:",
  "command": "docker compose pull && docker compose up -d"
}
```

> `message`는 서버가 내보내는 **문자 그대로의 값**이며 현재 중국어로 하드코딩되어 있습니다(뜻: "서버에서 다음 명령을 실행해 업데이트를 완료하세요:"). `status`도 상수 `"ok"`라 성공/실패 신호로 쓸 수 없습니다.

### POST /api/admin/restart

프로세스를 종료해 재기동을 유도합니다 (**파괴적 · 2차 확인 필수**)

`?confirm=true`가 없으면 아무 일도 하지 않고 `400`입니다. 확인이 있으면 먼저 200을 돌려준 뒤, 백그라운드에서 0.5초 기다렸다가 디바운스 저장소(사용량 통계 · API Key · 잔액 캐시 · 실패/스로틀 이벤트 로그)를 전부 디스크에 내리고 `exit(0)` 합니다. **되살리는 주체는 이 서비스가 아니라 실행 환경입니다** — `restart: unless-stopped`로 도는 컨테이너면 곧바로 다시 뜨지만, 감시자 없는 베어메탈에서는 그냥 정지이므로 systemd/supervisor 같은 보호 장치가 필요합니다.

**요청**:

```bash
curl -X POST "http://localhost:8080/api/admin/restart?confirm=true" \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{"status": "ok", "message": "Server restarting..."}
```

두 값 모두 하드코딩된 상수입니다. 확인 없이 부르면 `400`:

```json
{"error": {"message": "重启需二次确认,请带查询参数 ?confirm=true", "type": "confirmation_required"}}
```

> 이 `message`도 서버가 내보내는 문자 그대로의 값입니다(뜻: "재시작에는 2차 확인이 필요합니다. 쿼리 파라미터 `?confirm=true`를 붙이십시오"). 분기에는 문구가 아니라 `type: "confirmation_required"`를 보십시오.

### GET /api/admin/models

`display_name` / `type` / `max_tokens`를 포함한 모델 목록. 동작은 그대로입니다 — 계정들의 업스트림 `ListAvailableModels` 합집합(캐시)이 비어 있지 않으면 그것을 반환하고, 비어 있으면 세 프로토콜의 `/models`가 쓰는 것과 **똑같은 카탈로그 18종**으로 대체합니다. 즉 캐시가 식어 있는 동안에는 프로토콜 목록과 내용이 같고, 캐시가 채워지면 계정 등급이 실제로 인가한 집합을 반영합니다(합집합에만 있는 모델도, 카탈로그에만 있고 합집합에는 없는 모델도 생길 수 있습니다). 응답 필드명은 패널에 맞춰 **snake_case**입니다(`display_name`, `owned_by`, `max_tokens`, 그리고 `type`).

합집합이 비어 있을 때는 이번 응답을 정적 카탈로그로 돌려주면서 뒤에서 회수를 한 번 시도합니다(응답을 막지 않으며, 단일 비행 + 60초 쿨다운 + 실패 상한이 걸려 있습니다). 즉시 채우고 싶으면 아래 `POST /api/admin/credentials/models/refresh`를 쓰십시오.

**요청**:

```bash
curl http://localhost:8080/api/admin/models \
  -H "Authorization: Bearer sk-당신의키"
```

**응답** (앞 한 항목만 발췌):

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

> `created`(`1700000000`)와 `type`(`"chat"`)은 하드코딩 상수입니다. `owned_by`는 정적 카탈로그로 대체할 때 `"kiro2api"`이고, 업스트림 합집합을 낼 때는 업스트림 값이 아니라 **id에서 추론한 제공자**(`anthropic` / `openai` / `deepseek` / `minimax` / `glm` / `qwen` / `kiro`, 어디에도 안 걸리면 `unknown`)가 들어갑니다. 합집합 경로의 `display_name`은 업스트림 값이며 업스트림이 주지 않으면 id를 그대로 씁니다. `rate_multiplier`는 업스트림이 주지 않으면 **필드 자체가 빠집니다**(정적 대체 경로에서는 항상 빠집니다). 업스트림 항목의 `max_tokens`가 0이면 200000으로 채워 내보냅니다.

### POST /api/admin/credentials/models/refresh

구독 등급별 대표 계정만 골라 모델 목록 캐시를 채웁니다 (**업스트림 실호출**)

요청 본문 없음. 전 계정을 훑지 않습니다 — 비활성 계정을 뺀 뒤 잔액 캐시가 등급을 알고 있는 계정들에 대해 **등급마다 대표 1개**만 갱신하고(등급이 다르면 서비스되는 모델도 다르므로 그 합집합이 전 등급을 덮습니다), 등급을 아직 모르는 계정에는 **한계가 걸린 탐색**을 돌립니다: 합집합 크기가 연속 3회 늘지 않거나, 성공이 12건에 도달하거나, 후보가 떨어지면 멈춥니다. 개별 계정 실패는 `errors[]`에 모으고 나머지는 계속 진행하므로 **전부 실패해도 HTTP는 200 + `success: true`**입니다 — 성패는 `failed`와 `errors[]`로 판단하십시오.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/credentials/models/refresh \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{
  "success": true,
  "refreshed": 2,
  "failed": 1,
  "errors": [
    {"id": 12346, "error": "models upstream HTTP 403: Your User ID is suspended"}
  ],
  "tiers": ["KIRO FREE", "KIRO PRO+"]
}
```

> 「등급」은 잔액 캐시에 담긴 구독 이름(`KIRO FREE`, `KIRO PRO+` 등)이며, 캐시가 신선(5분 TTL)할 때만 인정됩니다. `tiers`는 이번 호출이 실제로 덮은 등급 목록이고, 끝내 등급을 알 수 없는 계정을 갱신했으면 `"unknown"`이 섞입니다. `errors[].id`는 계정 id를 **숫자로** 파싱한 값이라 숫자가 아닌 id는 `0`이 됩니다(아래 단건 엔드포인트는 같은 id를 문자열로 되돌려 주므로 형이 다릅니다). 재기동 직후처럼 신선한 잔액 캐시가 하나도 없으면 알려진 등급이 0개라 탐색만 돌게 되고, 그 탐색까지 전부 실패하면 `refreshed: 0`으로 끝날 수도 있습니다.

### POST /api/admin/credentials/{id}/models/refresh

계정 1건의 모델 목록을 업스트림에서 실제로 가져와 캐시에 채웁니다

요청 본문 없음. 풀에 없는 id면 `404` + `{"error":"account not found","id":"…"}`이고, 업스트림 호출이 실패하면 `502`입니다. 비활성 계정이라는 이유로 거부하지는 않습니다.

**요청**:

```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/models/refresh \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{"success": true, "id": "12345", "count": 18}
```

`count`는 업스트림 응답을 정규화하고 중복 id를 제거한 뒤 캐시에 넣은 모델 개수입니다(계정 등급에 따라 달라집니다). 업스트림 실패 시 `502`:

```json
{"success": false, "id": "12345", "error": "models upstream HTTP 403: Your User ID is suspended"}
```

> `error`에는 상태 코드와 업스트림 설명이 그대로 실려 화면에 진짜 원인을 띄울 수 있습니다. 토큰류는 포함되지 않습니다.

### GET /api/admin/logs/stream

실시간 로그 SSE 스트림 (`logCapacity > 0` 필요, 아니면 `503`)

먼저 history 이벤트, 이후 줄 단위 log 이벤트와 하트비트를 푸시합니다. EventSource는 헤더를 설정할 수 없으므로 `?api_key=<admin key>`로 인증합니다.

**요청**:

```bash
curl "http://localhost:8080/api/admin/logs/stream?api_key=sk-당신의키"
```

### GET /api/admin/logs/snapshot

현재 로그 버퍼를 JSON 배열로 반환 (`.txt` 첨부 다운로드는 `.../logs/download`)

**요청**:

```bash
curl http://localhost:8080/api/admin/logs/snapshot \
  -H "Authorization: Bearer sk-당신의키"
```

### POST /admin/api/accounts/{id}/disable · POST /admin/api/accounts/{id}/enable (레거시 별칭)

계정 수동 비활성화/활성화. 위 `POST /api/admin/credentials/{id}/disabled`와 **같은 일**(풀에 있는 그 계정의 `disabled` 플래그를 바꾸고 `credentials.json`에 저장)을 하는 구 경로이므로 계약을 여기서 되풀이하지 않습니다. 다만 **모양이 다릅니다**:

- 요청 본문이 없습니다 — 켜고 끄는 것을 본문의 `disabled`가 아니라 **경로**(`/enable` 대 `/disable`)로 정합니다.
- 성공 응답이 `{success,message}`가 아니라 `{ok,id,disabled}`이고, `id`는 경로에 넣은 문자열 그대로입니다.
- 없는 id일 때 `404` + `{"error":"account not found","id":"…"}`인 것은 양쪽이 같습니다.

새로 붙이는 통합에는 `/api/admin/credentials/{id}/disabled` 쪽을 쓰십시오. 두 경로 모두 같은 admin 게이트 뒤에 있습니다.

**요청**:

```bash
curl -X POST http://localhost:8080/admin/api/accounts/12345/disable \
  -H "Authorization: Bearer sk-당신의키"

curl -X POST http://localhost:8080/admin/api/accounts/12345/enable \
  -H "Authorization: Bearer sk-당신의키"
```

**응답**:

```json
{"ok": true, "id": "12345", "disabled": true}
```

## 사용자 API

`/user` 사용자 패널은 `/api/user/*`로 구동됩니다. 이 엔드포인트들은 admin 게이트를 **거치지 않습니다** — 각 요청은 호출자 **자신의 API-KEY**로 인증되며, handler가 검증 후 데이터를 해당 key로 한정합니다. key는 헤더 3종에서 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` 순으로 읽습니다(프로토콜 라우트와 달리 **query 파라미터는 받지 않습니다**). `POST /api/user/login`은 여기에 더해 body의 `{apiKey}`를 받으며, body 값이 헤더보다 **우선**합니다. key가 유효하지 않으면 `401`, 본문은 `{"error":"…"}`. 응답은 camelCase, `credits = cost / 0.72`.

### POST /api/user/login

key 검증

**요청**:

```bash
curl -X POST http://localhost:8080/api/user/login \
  -H "Content-Type: application/json" \
  -d '{"apiKey": "sk-당신의키"}'
```

**응답**:

```json
{
  "id": 7,
  "name": "내 Key",
  "spendingLimit": 100,
  "limitUnit": "credits",
  "totalCost": 12.3,
  "totalCredits": 17.08,
  "expiresAt": "2026-12-31T00:00:00Z",
  "durationDays": 30,
  "activatedAt": "2026-07-25T00:00:00Z"
}
```

### GET /api/user/usage

해당 key의 사용량 요약 (`byModel[]` 포함). 개별 기록 페이지는 아래 `.../usage/records` 항목을 보십시오.

**요청**:

```bash
curl http://localhost:8080/api/user/usage \
  -H "x-api-key: sk-당신의키"
```

### GET /api/user/usage/records

해당 key의 사용량 기록 페이지 조회 (최신순)

`page`(기본 `1`) / `page_size`(**기본 `50`** — 관리 API 쪽 기본값 20과 다릅니다). 인증은 이 절 머리말대로 헤더 3종에서만 읽으며 쿼리로는 key를 넘길 수 없고, key가 유효하지 않으면 `401` + `{"error":"…"}`입니다. 유효한 key인데 기록이 없으면 빈 페이지를 200으로 돌려줍니다.

**요청**:

```bash
curl "http://localhost:8080/api/user/usage/records?page=1&page_size=50" \
  -H "x-api-key: sk-당신의키"
```

**응답**:

```json
{
  "records": [
    {
      "model": "claude-sonnet-4.5",
      "failed": false,
      "inputTokens": 1200,
      "outputTokens": 340,
      "estimatedCost": 0.0123,
      "creditsUsed": 0.25,
      "cacheReadInputTokens": 0,
      "cacheCreationInputTokens": 0,
      "createdAt": "2026-07-25T09:12:33Z",
      "clientIp": "203.0.113.7"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 50,
  "totalPages": 1
}
```

`failed`는 업스트림 예외 프레임·오류 이벤트, 전송 중단 또는 스트림 잘림으로 인한 실패를 나타냅니다. 클라이언트의 자발적 연결 종료는 소비가 있어도 `false`이며 이전 기록의 기본값도 `false`입니다. 이 필드는 `GET /api/admin/credentials/{id}/usage/records`, `GET /api/admin/api-keys/{id}/usage/records`, `GET /api/admin/usage/daily/{date}/records`, `GET /api/user/usage/records`의 `records[]`에도 적용됩니다.

> 관리 API의 같은 이름 응답과 달리 `credentialId`라는 필드가 **아예 없고**(어느 계정으로 중계됐는지는 사용자 면에 노출하지 않습니다), `credentialLabel`과 `creditsSaved`도 채우지 않으므로 **항상 빠집니다**. `creditsUsed` / `cacheReadInputTokens` / `cacheCreationInputTokens` / `clientIp`도 값이 없으면 필드째 빠집니다.
>
> 이 절 머리말의 `credits = cost / 0.72`는 **요약**(`POST /api/user/login`·`GET /api/user/usage`의 `totalCredits`)에만 해당하는 환산식입니다. 여기 기록 하나하나의 `creditsUsed`는 업스트림이 보고한 실제 소비량이라 `estimatedCost / 0.72`와 일치하지 않는 것이 정상이며, 둘을 더해 비교하지 마십시오.

## 운영

### GET /health

헬스 체크 (Docker 프로브 호환, 인증 불필요)

**요청**:

```bash
curl http://localhost:8080/health
```

**응답**:

```json
{"service":"kiro2api","status":"ok","version":"0.23.3"}
```

### GET /v1/ping

탐활 (인증 불필요)

**요청**:

```bash
curl http://localhost:8080/v1/ping
```

**응답**:

```json
{"pong":true}
```

## 에러 코드

| 코드 | 설명 |
|------|------|
| 400 | 파라미터 오류. 성격이 다른 여러 원인이 같은 코드로 옵니다: ①**모델명이 중계의 로컬 매핑에 걸리지 않음** — `message`는 `无法识别的模型名: <보낸 이름>`; ②**계정이 그 모델을 지원하지 않음**(계정 구독 등급에 권한 없음) — 먼저 다른 계정으로 재시도하고, 모든 계정이 지원하지 않을 때만 반환합니다. `message`는 ``Model `<보낸 이름>` is not available on any account in the pool. …``입니다; ③본문 파싱 실패, `previous_response_id` 지정(`previous_response_id is not supported`) 등 형식 오류. **어느 경우에도 응답 본문에 문자열 `INVALID_MODEL_ID`는 실리지 않습니다** — 그것은 중계가 ②를 판정하려고 업스트림 응답에서 찾는 내부 reason 코드일 뿐이며, 이 문서에서 `INVALID_MODEL_ID`라고 쓴 곳은 모두 ②의 상황을 가리키는 약칭입니다; ③**요청 본문이 업스트림 길이 상한을 초과** —— 업스트림 reason 코드는 `CONTENT_LENGTH_EXCEEDS_THRESHOLD`. 「Input is too long…」과 함께, 이 오류가 스스로 회복되지 않으며(클라이언트가 매 턴 전체 대화를 다시 보내므로 다음 턴은 더 길어짐) 컨텍스트를 줄이거나 대화를 새로 시작해야 함을 알립니다. **이 유형 역시 재시도하지 않으며 계정을 손상시키지 않습니다**(v0.7.12 이전에는 일시적 오류로 오분류되어 계정을 넘나들며 재시도하고 거친 모든 계정에 실패를 기록했습니다); ④**메시지에 도구 호출이 있는데 도구 정의가 없음** —— 업스트림 reason 코드는 `TOOL_CONFIG_MISSING`. 정상적으로는 발생하지 않습니다: 중계가 대화 이력에 나타난 도구 이름으로 최소 사양을 보완해 전송합니다. 이 유형은 안전장치이며 마찬가지로 재시도하지 않고 계정을 손상시키지 않습니다  ⑤**업스트림이 클라이언트 버전을 지원하지 않음**: 전역 설정 오류로 재시도·계정 전환·실패 기록 없이 프로토콜별 형식으로 반환합니다. ⑥**`profileArn` 누락·무효·조회 불가**: 해당 계정만의 문제로 불이익을 주지 않고 먼저 다음 계정으로 재시도하며, 모든 계정이 실패할 때만 설명과 함께 400을 반환합니다. |
| 401 | 미인증 (API Key 누락 또는 무효, `apiKey`가 설정된 경우) |
| 402 | 지출 한도 초과 (`{"type":"error","error":{"type":"billing_error",…}}`. 판정은 요청 진입 시점에 1건당 예상 비용(USD 1.0 ≈ 1.39 크레딧)을 예약해 두고 내리므로, 잔여 한도가 그보다 작아지면 한도를 다 쓰기 전에도 거부됩니다) |
| 403 | 금지 (권한 부족) |
| 404 | 찾을 수 없음 (엔드포인트 없음, 또는 관리 API에서 존재하지 않는 id 지정 — 예: `{"error":"api key not found","id":…}`, 만료된 로그인 세션) |
| 422 | 요청 본문 역직렬화 실패 (기본 `Json` 추출기가 그대로 거부 — 필수 필드 누락이나 타입 불일치. 예: `POST /api/admin/credentials/batch-import`를 `{"data": …}` 래퍼 없이 호출. `Json`을 직접 쓰는 `/api/admin/*`, `POST /api/user/login`에서 발생합니다. 반면 프로토콜 4종의 **대화** 엔드포인트(`/v1/chat/completions`, `/v1/responses`, `/v1/messages`, `/v1beta/models/{m}:generateContent`)와 `POST /v1/messages/count_tokens`는 같은 상황을 각 프로토콜 형태의 `400` 본문으로 변환해 돌려줍니다) |
| 429 | 업스트림 Kiro의 스로틀링(`ThrottlingException` 예외 프레임 또는 `throttlingError` / `ThrottlingException` 오류 이벤트를 변환한 결과). `MAX_RPM_PER_CREDENTIAL` 초과는 이 코드가 되지 않습니다 — 해당 계정이 선택 대상에서 빠져 다른 계정으로 넘어가고, 전부 빠졌을 때만 `503`입니다 |
| 500 | 서버 오류 (내부 오류) |
| 502 | 업스트림 Kiro 실패. 업스트림 연결은 재사용하지 않으며(`Connection: close`) 항상 HTTP/1.1을 사용합니다. TLS 백엔드 기본값은 native-tls입니다(`tlsBackend`로 전환 가능). 일시적 실패(네트워크/5xx/스로틀링)는 계정 전환 전에 200ms→2s 지수 백오프+지터를 적용하고, 계정 수준 실패는 대기 없이 다음 계정으로 전환합니다. |
| 503 | 서비스 사용 불가 (사용 가능한 계정 없음 — 전체 쿨다운/비활성화/RPM 초과, 또는 `logCapacity=0`인데 로그 엔드포인트 호출) |

## 에러 응답 형식

에러 본문은 프로토콜마다 다릅니다:

```json
// OpenAI / Responses 형태 (code는 null이거나 HTTP 상태 코드 숫자)
{
  "error": {
    "message": "오류 설명",
    "type": "error_type",
    "code": null
  }
}
```

```json
// Anthropic 형태
{"type": "error", "error": {"type": "...", "message": "..."}}
```

```json
// Gemini 형태
{"error": {"code": 400, "message": "...", "status": "..."}}
```

## 요청 예제

### Python (OpenAI SDK)

```python
from openai import OpenAI

client = OpenAI(
    api_key="sk-당신의키",
    base_url="http://localhost:8080/v1"
)

response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "안녕하세요"}],
    stream=True
)

for chunk in response:
    print(chunk.choices[0].delta.content or "", end="")
```

### Python (Anthropic SDK)

```python
import anthropic

client = anthropic.Anthropic(
    api_key="sk-당신의키",
    base_url="http://localhost:8080"
)

message = client.messages.create(
    model="claude-sonnet-4.5",
    max_tokens=1024,
    messages=[{"role": "user", "content": "안녕하세요"}]
)

print(message.content[0].text)
```

### Python (Gemini SDK)

```python
from google import genai

client = genai.Client(
    api_key="sk-당신의키",
    http_options={"base_url": "http://localhost:8080", "api_version": "v1beta"}
)

response = client.models.generate_content(
    model="claude-sonnet-4.5",
    contents="안녕하세요"
)

print(response.text)
```

### cURL (스트리밍)

```bash
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-당신의키" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [{"role": "user", "content": "안녕하세요"}],
    "stream": true
  }'
```

### JavaScript (fetch)

```javascript
const response = await fetch('http://localhost:8080/v1/chat/completions', {
  method: 'POST',
  headers: {
    'Content-Type': 'application/json',
    'Authorization': 'Bearer sk-당신의키'
  },
  body: JSON.stringify({
    model: 'claude-sonnet-4.5',
    messages: [{ role: 'user', content: '안녕하세요' }],
    stream: false
  })
});

const data = await response.json();
console.log(data.choices[0].message.content);
```

---

더 많은 정보는 [USAGE](USAGE.md), [DEPLOY](DEPLOY.md) 또는 [루트 README](../../README.md)를 참고하세요.
