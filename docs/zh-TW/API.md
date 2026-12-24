# API 文檔

本文檔詳細說明 kiro2api 的所有 API 端點、請求格式和回應格式。kiro2api 是多協議 AI 中轉，後端為 Kiro（CodeWhisperer），統一提供 Claude 系模型。

## 認證

所有協議端點都走統一驗證。驗證閘共受理**六條**攜帶通道（見本節末的完整優先順序），以下三種最常用：

**方式 1：Authorization Header（推薦，相容 OpenAI / Anthropic SDK）**
```bash
curl -H "Authorization: Bearer sk-your-api-key" http://localhost:8080/...
```

**方式 2：x-api-key Header**
```bash
curl -H "x-api-key: sk-your-api-key" http://localhost:8080/...
```

**方式 3：查詢參數 `?token=`**
```bash
curl "http://localhost:8080/...?token=sk-your-api-key"
```

除上述三種外，驗證閘還受理 Gemini 生態的原生通道 `x-goog-api-key` 標頭與 `?key=` 查詢參數，以及 `?api_key=`（每個請求都會解析，只是它主要為無法設標頭的 SSE `EventSource` 而設）。驗證閘合計受理六條通道，完整優先順序為：`Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 查詢參數（`?api_key=` > `?token=` > `?key=`）。

> **注意：** API Key 由部署者透過 `API_KEY` 環境變數或 `config.json` 的 `apiKey` 設定。金鑰以常量時間比較。`apiKey` 留空**且尚未建立任何 API-KEY** 時，協議端點才**開放訪問**（啟動會告警）；一旦在管理面發出第一條 API-KEY，協議閘即收口，不帶有效金鑰的請求一律 `401`。對外部署務必設置 `apiKey`。`/health`、`/v1/ping` 探活端點不需驗證。

## 路徑說明

每家介面同時支援兩套路徑：

**帶前綴路徑（四家明確區分）：**
- OpenAI：`/openai/v1`
- Claude：`/claude/v1`
- Gemini：`/gemini/v1beta`

**標準裸路徑（主流 SDK 填 base_url 無需加後綴開箱即用）：**
- OpenAI：`/v1/chat/completions`、`/v1/models`
- OpenAI Responses：`/v1/responses`
- Claude：`/v1/messages`、`/v1/messages/count_tokens`
- Gemini：`/v1beta/models/{model}:generateContent`、`:streamGenerateContent`、`/v1beta/models`

> **重要：** 裸 `/v1/models` 回傳 OpenAI 格式（同一路徑無法同時回傳兩種格式）；需要 Claude 格式的模型列表請用 `/claude/v1/models`。內部以 **Anthropic Messages 為中樞母格式**，其餘協議雙向轉換後複用同一條中轉內核。

## OpenAI 相容 API（`/v1` 或 `/openai/v1`）

### GET /models

回傳本服務**完整的可服務模型目錄**（18 個 id）。三個協議的 `/models` 共用同一份目錄（`src/models_catalog.rs`），只是各自套上該協議的外形。

**請求：**
```bash
curl http://localhost:8080/v1/models \
  -H "Authorization: Bearer sk-your-api-key"
```

**回應**（節選前 3 條；實際 18 條，完整順序見下）：
```json
{
  "object": "list",
  "data": [
    {
      "id": "claude-sonnet-4.5",
      "object": "model",
      "created": 1700000000,
      "owned_by": "kiro2api"
    },
    {
      "id": "claude-sonnet-4.6",
      "object": "model",
      "created": 1700000000,
      "owned_by": "kiro2api"
    },
    {
      "id": "claude-sonnet-5",
      "object": "model",
      "created": 1700000000,
      "owned_by": "kiro2api"
    }
  ]
}
```

`object` 恆為 `"list"`、每條的 `object` 恆為 `"model"`；`created` 是**寫死的常數** `1700000000`（不讀時鐘），`owned_by` 是**寫死的常數** `"kiro2api"`。

<a id="model-catalog"></a>**完整目錄（18 條，順序即回應順序，三個協議一致）：**

`claude-sonnet-4.5`、`claude-sonnet-4.6`、`claude-sonnet-5`、`claude-opus-4.5`、`claude-opus-4.6`、`claude-opus-4.7`、`claude-opus-4.8`、`claude-opus-5`、`claude-haiku-4.5`、`claude-fable-5`、`deepseek-3.2`、`glm-5`、`qwen3-coder-next`、`minimax-m2.1`、`minimax-m2.5`、`gpt-5.6-terra`、`gpt-5.6-luna`、`gpt-5.6-sol`

> [!IMPORTANT]
> **「先列模型、再照列出的 id 呼叫」現在真的成立**：目錄裡的每個 id 都是模型名對映表認得的內部 id（有測試把這條契約釘住），因此列出來的 id 不會在本地被判為「無法識別的模型名」。三個協議列的是**同一批 id**，換協議不會看到不一樣的清單。
>
> 但這份目錄仍是**寫死的常數**、端點完全不讀帳號池，因此**不依你帳號的訂閱檔位過濾**——池子裡一個帳號都沒有時，它照樣回傳這 18 個 id。上游若判定某模型對當前帳號檔位不可用，仍會回 `400`（上游 reason `INVALID_MODEL_ID`）。要看帳號**實際授權**的動態並集請用 `GET /api/admin/models`（回各帳號上游模型的並集，並集為空才回落到這同一份目錄）。
>
> 除目錄裡的 18 個 id 外，對映表另認特殊值 `auto`（路由別名，不在 `/models` 清單裡）。

> 💡 **模型選擇建議**：**可用模型取決於帳號訂閱檔位**。
> - 免費檔（KIRO FREE）通常只授權 `claude-sonnet-4.5`，適合絕大多數對話與 agent 場景，推薦作為預設選擇。
> - opus / GPT 等模型需更高檔位授權。
> - 請求不支援的模型時會先換帳號，全部帳號都不支援才返回 `400`（`INVALID_MODEL_ID`），**不誤傷帳號**。
>
> 傳入的模型名以**小寫子字串**比對到 Kiro 內部模型（未匹配到 → `400`）。注意 `/models` 不做檔位過濾，**它列出的模型照樣可能回 `400`（`INVALID_MODEL_ID`）**——但這回只會來自**上游檔位判定**，不會再是本地對映失敗；別把它當成「本帳號已授權」的白名單，請以實際請求的結果為準並處理好 `400`。本服務的串流介面為真正的增量串流，首字一生成即開始推送。

### POST /chat/completions

發送對話請求，支援流式和非流式回應。

**請求體：**
```json
{
  "model": "claude-sonnet-4.5",
  "messages": [
    {"role": "user", "content": "你好"}
  ],
  "stream": false,
  "temperature": 0.7,
  "max_tokens": 2048,
  "tools": [],
  "tool_choice": "auto"
}
```

**參數說明：**

| 參數 | 類型 | 必填 | 說明 |
|------|------|------|------|
| `model` | string | ✅ | 模型名稱（如 claude-sonnet-4.5） |
| `messages` | array | ✅ | 訊息陣列，每個訊息包含 role 和 content。`content` 可以是字串或物件陣列（支援多模態）；`role:"tool"` 攜帶工具結果 |
| `stream` | boolean | ❌ | 是否流式輸出（預設 false） |
| `temperature` | number | ❌ | **無效**：本服務的請求體結構根本沒有這個欄位，傳了會被當成未知鍵直接丟棄（不報錯、也沒有任何預設值） |
| `max_tokens` | number | ❌ | **無效**：會被解析，但 Kiro 資料面的 wire 沒有對應欄位，轉換時刻意不轉發，因此**不會**限制回應長度 |
| `tools` | array | ❌ | 函數定義陣列（巢狀格式 `{"type":"function","function":{...}}`） |
| `tool_choice` | string | ❌ | **無效**：會被解析並帶到中樞格式，但同樣不轉發給上游，無法強制/禁止工具呼叫 |

> [!IMPORTANT]
> `temperature` / `max_tokens` / `tool_choice` 只是為了讓官方 SDK 能原樣送出而被**相容接受**，三者都到不了 Kiro 後端（Kiro 資料面 wire 沒有取樣參數、長度上限或工具選擇欄位），**傳了不會報錯，但也不會生效**。回應裡出現 `finish_reason:"length"` 只代表**上游自己**判定截斷，與你傳的 `max_tokens` 無關。

**多模態 content 格式**：

`content` 可以是字串（純文字）或物件陣列（支援文字和圖片）：

```json
{
  "role": "user",
  "content": [
    {"type": "text", "text": "這是什麼"},
    {
      "type": "image_url",
      "image_url": {
        "url": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
      }
    }
  ]
}
```

支援的 content 類型：
- `text`：純文字內容
- `image_url`：圖片，支援 Base64 Data URI（`data:image/...;base64,...`）

**非流式回應：**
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
        "content": "你好！有什麼我可以幫助你的嗎？"
      },
      "finish_reason": "stop"
    }
  ],
  "usage": {
    "prompt_tokens": 10,
    "completion_tokens": 20,
    "total_tokens": 30
  }
}
```

工具呼叫時，`message` 內含 `tool_calls`，`finish_reason` 為 `"tool_calls"`。

上游拒答時，`finish_reason` 為 `content_filter`。

**流式回應（SSE 格式，`chat.completion.chunk`）：**
```
data: {"choices":[{"delta":{"role":"assistant"},"index":0}]}
data: {"choices":[{"delta":{"content":"你"},"index":0}]}
data: {"choices":[{"delta":{"content":"好"},"index":0}]}
data: [DONE]
```

首幀帶 `delta.role`，末幀帶 `finish_reason`，以 `data: [DONE]` 收尾。

### 工具規格的歷史補全

上游硬性要求:只要訊息裡出現 `toolUse` / `toolResult` 內容區塊,`toolConfig` 就**必須存在**,否則整個請求被拒(`TOOL_CONFIG_MISSING`)。

但工具**可能在到達資料面之前就被合法地丟掉**:Responses 協議裡的內建工具(`web_search` / `local_shell` / `file_search`)由 OpenAI 服務端自己執行、本服務的中樞沒有等價物,故轉換時丟棄。若客戶端某一輪**只帶了內建工具**,`tools` 就會成為空陣列 —— 而對話歷史裡的工具呼叫還在。

於是請求變成「有工具呼叫、沒有工具定義」,這是**本服務自己造出的畸形請求**,不是呼叫方的錯。

**現在的行為:** 發往上游前,從對話歷史裡收集所有出現過的工具名,凡是當前 `tools` 裡沒有宣告的,補一份最小規格(空物件 schema)。補的是模型自己呼叫過的工具,補上只是讓請求自洽;不補則整輪對話徹底失敗。客戶端**顯式宣告**的工具優先,同名不會被覆蓋也不會重複。

沒有工具、歷史裡也沒有工具呼叫時,行為不變:不發 `toolConfig`,任務類型為 `vibe`。

### POST /responses

OpenAI Responses API。為需要新版 Responses 協議（而非 Chat Completions）的客戶端提供支援——例如 **Codex CLI**，它在 2026 年 2 月起砍掉了對 Chat Completions 的支援，要把 Codex CLI 接到 kiro2api 就得靠這個介面。支援文字對話、流式輸出、工具（函數）呼叫。

**請求**：
```bash
curl -X POST http://localhost:8080/v1/responses \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "input": "1+1等於幾？",
    "stream": false
  }'
```

**請求體**：

| 參數 | 類型 | 必填 | 說明 |
|------|------|------|------|
| `model` | string | ✅ | 模型名稱，如 `claude-sonnet-4.5` |
| `input` | string 或 array | ✅ | 字串（等同一條 user 訊息的簡寫），或輸入條目陣列（見下） |
| `instructions` | string | ❌ | 系統/開發者前置說明，加在對話最前面（→ system） |
| `stream` | boolean | ❌ | 是否流式回傳，預設 false |
| `tools` | array | ❌ | 函數呼叫工具定義，**扁平格式**：`{"type":"function","name","description","parameters"}`（注意：跟 Chat Completions 的巢狀格式 `{"type":"function","function":{...}}` 不一樣） |
| `tool_choice` | string 或 object | ❌ | **無效**：`auto`、`none`、`required`、`{"type":"function","name":"..."}` 都能解析通過，但與 Chat Completions 同理**不會轉發給上游**，無法真的強制或禁止某個工具 |
| `max_output_tokens` | number | ❌ | **無效**：同 Chat Completions 的 `max_tokens`，解析後不轉發，不會限制回應長度 |

**`input` 陣列條目類型**（能映射到中樞的**只有**這三種：`function_call`、`function_call_output`、`message`；`type` 缺省但帶 `role` 時視同 `message`。其餘 `type` 值——`reasoning`、`local_shell_call` 等 Responses 側產物——**整條跳過，不影響其餘條目**，不再否掉整個請求：客戶端做多輪時會把上一輪的**整個** `output` 原樣回灌，裡面必然帶這類條目，判成錯誤的後果是第一輪能通、第二輪必炸，v0.7.1 已修正）：
> ⚠️ **工具陣列裡的內建工具會被丟棄。** 照 OpenAI 規範，`tools` 裡除了 `type:"function"`，還可以有 `web_search`、`local_shell`、`file_search` 等**內建工具**——它們由 OpenAI 服務端自己執行，**照規範就沒有 `name` 欄位**。本服務的中樞沒有等價物，無法代為執行，故**解析後丟棄並記一條 WARN**（`responses_builtin_tool_dropped`，帶 `tool_type`），不會因此拒絕整個請求（v0.7.1 之前會回 `400 tools[N]: missing field name`，一個內建工具就廢掉整輪對話）。**後果**：模型不具備該內建能力（如聯網搜尋）。帶 `name` 的 `function` / `custom` 工具照常生效；`parameters` 可省略，缺省按空物件 schema 處理。

- `{"type":"message","role":"user"|"assistant"|"system","content":[...]}` —— 內容區塊也只認三種：`{"type":"input_text","text":...}`、`{"type":"input_image","image_url":"data:image/...;base64,..."}`、`{"type":"output_text","text":...}`
- `{"type":"function_call","call_id","name","arguments"}` —— 歷史裡助手呼叫工具的那一輪（多輪續聊需要客戶端自己重發完整歷史）
- `{"type":"function_call_output","call_id","output"}` —— 客戶端回傳的工具執行結果。本服務**沒有** `tool_result` 這個條目類型（`tool_result` 是 Anthropic Messages 的內容區塊名，不是 Responses 的輸入條目）：寫成 `{"type":"tool_result",…}` 不會被當成同義詞，而是整條請求 `400`

> [!IMPORTANT]
> `input_image` 的 `image_url` 只認內聯的 `data:<mime>;base64,<...>`，而且**這個協議的處理方式與其它三家不同**：非 `data:` 的遠端 URL（以及 `image_url` 缺省）在這裡是**靜默丟棄**——不報錯、也不回 `400`，那張圖直接不進入送往上游的內容，模型根本收不到。同樣的遠端 URL 在 OpenAI `/chat/completions` 與 Anthropic `/v1/messages` 上則是明確回 `400`。要傳圖務必先轉成 Base64 Data URI。

**明確不支援（會報錯，不會假裝支援）**：`previous_response_id`——本服務不儲存伺服器端對話狀態，傳了這個欄位會回傳 400 `invalid_request_error`，而不是悄悄忽略。請每次請求都在 `input` 裡帶上完整對話歷史（Codex CLI 本身就是這麼做的）。

**回應（非流式）**：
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
        {"type": "output_text", "text": "1+1等於2"}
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
> 上面就是**完整**的頂層欄位集合，別按官方 Responses API 的形狀去讀多餘的鍵：回應**沒有** `previous_response_id`、`instructions`、`error` 這幾個欄位（不是 `null`，是整個鍵不出現），`usage` 只有 `input_tokens` / `output_tokens` / `total_tokens`（**沒有** `input_tokens_details` / `output_tokens_details`），`output_text` 區塊也**沒有** `annotations`。唯一的可選欄位是 `incomplete_details`：上游截斷或拒答、`status` 為 `incomplete` 時才出現：截斷為 `{"reason":"max_output_tokens"}`，拒答為 `{"reason":"content_filter"}`。要判斷失敗請看 HTTP 狀態碼與錯誤體，不要讀 `error` 欄位。

> 開局預讀時所有帳號都被拒，OpenAI Chat、Responses 與 Gemini 不會先回傳 HTTP 200 或正常開局幀，而是直接回傳各協定的非 200 錯誤回應（429 / 400 / 502）。

**回應（流式）**：嚴格按官方協議順序發送帶命名的 SSE 事件，每個事件都帶遞增的 `sequence_number`。**沒有** `data: [DONE]` 結尾標記（那是 Chat Completions 的老約定）——正常完成訊號是 `response.completed`，截斷或拒答是 `response.incomplete`，失敗是 `response.failed`：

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
data: {"type":"response.output_text.delta","sequence_number":4,"delta":"1"}

event: response.output_text.done
data: {"type":"response.output_text.done","sequence_number":5,"text":"1+1等於2"}

event: response.content_part.done
data: {"type":"response.content_part.done","sequence_number":6,...}

event: response.output_item.done
data: {"type":"response.output_item.done","sequence_number":7,...}

event: response.completed
data: {"type":"response.completed","sequence_number":8,"response":{...}}
```

工具呼叫場景下，`response.output_item.added`（類型 `function_call`）之後跟的是 `response.function_call_arguments.delta` / `response.function_call_arguments.done` / `response.output_item.done`，而不是上面的文字事件。

**工具呼叫範例**：
```bash
curl -X POST http://localhost:8080/v1/responses \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-api-key" \
  -d '{
    "model": "claude-sonnet-4.5",
    "input": "查一下巴黎的天氣",
    "tools": [
      {
        "type": "function",
        "name": "get_weather",
        "description": "取得指定城市的天氣",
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
回應 `output` 裡會含有一個 `function_call` 條目：
```json
{"id": "fc_xxx", "type": "function_call", "status": "completed", "call_id": "call_xxx", "name": "get_weather", "arguments": "{\"city\": \"巴黎\"}"}
```

## Claude 相容 API（`/v1` 對話入口；`/claude/v1` 顯式前綴）

### GET /models

以 Anthropic 形狀回傳**同一份 18 條目錄**（id 與順序和 `/v1/models`、`/v1beta/models` 逐字一致，見上方[完整目錄](#model-catalog)），同樣不依帳號檔位過濾。裸 `/v1/models` 回傳 OpenAI 格式，故 Claude 形狀請走 `/claude/v1/models`（避開與 OpenAI 衝突）——差別只在**外形**，內容不再有差異。

**請求：**
```bash
curl http://localhost:8080/claude/v1/models \
  -H "Authorization: Bearer sk-your-api-key"
```

**回應**（節選前 2 條；實際 18 條）：
```json
{
  "data": [
    {
      "type": "model",
      "id": "claude-sonnet-4.5",
      "display_name": "Claude Sonnet 4.5",
      "created_at": "2026-01-01T00:00:00Z"
    },
    {
      "type": "model",
      "id": "claude-sonnet-4.6",
      "display_name": "Claude Sonnet 4.6",
      "created_at": "2026-01-01T00:00:00Z"
    }
  ],
  "has_more": false,
  "first_id": "claude-sonnet-4.5",
  "last_id": "gpt-5.6-sol"
}
```

`display_name` 取自目錄的展示名（如 `Claude Opus 4.8`、`GPT-5.6 Sol`）；`created_at` 是**寫死的常數** `"2026-01-01T00:00:00Z"`；`has_more` 恆為 `false`（不分頁）；`first_id` / `last_id` 就是目錄的首尾 id，即 `claude-sonnet-4.5` 與 `gpt-5.6-sol`（目錄為空時這兩個鍵直接不出現）。

### POST /messages

上游拒答時，`stop_reason` 為 `refusal`（串流位於 `message_delta`）。

發送訊息請求（Claude 格式，中樞母格式）。

**請求體：**
```json
{
  "model": "claude-sonnet-4.5",
  "max_tokens": 1024,
  "system": "你是一個有幫助的助手",
  "messages": [
    {"role": "user", "content": "你好"}
  ],
  "stream": false
}
```

`content` 支援字串或區塊陣列（`text` / `image` / `tool_use` / `tool_result`）。

> [!IMPORTANT]
> `max_tokens` 為**相容接受但不生效**：Anthropic 規範要求帶上它，本服務也照收，但 Kiro 資料面的 wire 沒有長度上限欄位，轉換時刻意不轉發，因此**不會**限制回應長度。回應裡的 `stop_reason:"max_tokens"` 只代表上游自己判定截斷（`ContentLengthExceededException`），與你傳的值無關。

**回應：**
```json
{
  "id": "msg-xxx",
  "type": "message",
  "role": "assistant",
  "content": [
    {
      "type": "text",
      "text": "你好！有什麼我可以幫助你的嗎？"
    }
  ],
  "model": "claude-sonnet-4.5",
  "stop_reason": "end_turn",
  "usage": {
    "input_tokens": 10,
    "output_tokens": 20
  }
}
```

串流為 Anthropic 標準 SSE（`message_start` → `content_block_start` → `content_block_delta` → … → `message_stop`）。工具走 `tool_use` 區塊與 `input_json_delta`。顯式前綴變體：`POST /claude/v1/messages`。

### POST /messages/count_tokens

估算訊息的 token 數（粗略估算）。

**請求體：**
```json
{
  "model": "claude-sonnet-4.5",
  "messages": [
    {"role": "user", "content": "你好"}
  ]
}
```

**回應：**
```json
{
  "input_tokens": 10
}
```

顯式前綴變體：`POST /claude/v1/messages/count_tokens`。

## Gemini 原生 API（`/v1beta` 或 `/gemini/v1beta`）

### GET /models

以 Gemini 形狀回傳**同一份 18 條目錄**（id 與順序和 `/v1/models`、`/claude/v1/models` 逐字一致，見上方[完整目錄](#model-catalog)），只是每個 id 套上 Gemini 慣用的 `models/` 前綴；同樣不依帳號檔位過濾。

**請求：**
```bash
curl http://localhost:8080/v1beta/models \
  -H "x-goog-api-key: sk-your-api-key"
```

**回應**（節選前 2 條；實際 18 條）：
```json
{
  "models": [
    {
      "name": "models/claude-sonnet-4.5",
      "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]
    },
    {
      "name": "models/claude-sonnet-4.6",
      "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]
    }
  ]
}
```

每條只有 `name` 與 `supportedGenerationMethods` 兩個鍵：`supportedGenerationMethods` 是**寫死的常數**陣列 `["generateContent","streamGenerateContent"]`（逐條相同，不反映該模型的真實能力）；`displayName` 一律不填，因此該鍵**不會出現**在回應裡（要展示名請走 `/claude/v1/models` 或 `GET /api/admin/models`）。呼叫時**要去掉 `models/` 前綴**:路由是 `/v1beta/{model_action}` 形式,路徑參數只捕獲**一個**路徑段,把 `name` 原樣填回會變成 `/v1beta/models/models/claude-sonnet-4.5:generateContent`(兩段)而直接 404。正確寫法是 `/v1beta/models/claude-sonnet-4.5:generateContent`。

### POST /models/{model}:generateContent

上游拒答時，`finishReason` 為 `SAFETY`。

生成內容（非流式）。全欄位 **camelCase**。

**請求體：**
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [{"text": "你好"}]
    }
  ],
  "systemInstruction": {
    "parts": [{"text": "你是一個有幫助的助手"}]
  },
  "generationConfig": {
    "temperature": 0.7,
    "maxOutputTokens": 2048
  }
}
```

`parts[]` 支援 `text` 與 `inline_data`（多模態）；`tools[].function_declarations` 定義函數。

> [!IMPORTANT]
> `generationConfig` 為**相容接受但不生效**：本服務只解析其中的 `maxOutputTokens` 一個鍵（`temperature` 等其餘鍵連解析都沒有，直接丟棄），而 `maxOutputTokens` 解析後也**不會轉發**給 Kiro 後端（資料面 wire 沒有對應欄位），因此**不能**用它限制回應長度。`finishReason:"MAX_TOKENS"` 只代表上游自己判定截斷，與你傳的值無關。

> [!NOTE]
> `toolConfig.functionCallingConfig.mode` 是唯一**部分**生效的工具控制項，且只有 `NONE` 兌現得了：`NONE` 時本服務靠**完全不下發工具規格**來執行「本輪禁止呼叫函數」。`AUTO` 就是預設行為；`ANY`（強制至少呼叫一次工具）在 Kiro 資料面 wire 上無從表達，**傳了等同 `AUTO`**，不會強制模型呼叫工具。`mode` 的值大小寫不拘，但外層 `toolConfig` 之下的內層鍵必須是 camelCase 的 `functionCallingConfig`（寫成 `function_calling_config` 讀不到，等同沒傳）。另外 `tools[]` 裡若只有內建工具條目（`googleSearch` / `codeExecution` / `urlContext`——本中轉無從兌現），會被如實歸為「沒有函數工具」。

**回應：**
```json
{
  "candidates": [
    {
      "content": {
        "role": "model",
        "parts": [{"text": "你好！有什麼我可以幫助你的嗎？"}]
      },
      "finishReason": "STOP"
    }
  ],
  "usageMetadata": {
    "promptTokenCount": 10,
    "candidatesTokenCount": 20,
    "totalTokenCount": 30
  }
}
```

工具呼叫時回傳 `functionCall`。

### POST /models/{model}:streamGenerateContent

流式生成內容（SSE 形態，`?alt=sse`，camelCase，無 `[DONE]`）。

**請求體：**
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [{"text": "你好"}]
    }
  ]
}
```

> [!NOTE]
> 憑證可走驗證閘接受的任一通道，優先順序為：`Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 查詢參數（`?api_key=` > `?token=` > `?key=`）。Gemini 原生的 `x-goog-api-key` 標頭與 `?key=` 參數**同樣受理**，因此官方 `google-genai` SDK 只要換掉 `base_url` 就能直接用。要換的是**值**：一律填**本服務**的 API Key，不是 Google / OpenAI 廠商的真金鑰。

## 管理 API（`/admin` · `/api/admin/*`）

`/admin` 管理面板（靜態，rust-embed 嵌入）由 `/api/admin/*` 介面驅動。下列端點均需 `adminApiKey`（未設則回退 `apiKey`；兩者皆空時管理 API 開放——切勿如此對外暴露）。驗證攜帶方式同協議閘——同一支中介軟體，故六條通道全部受理，優先順序為：`Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > 查詢參數（`?api_key=` > `?token=` > `?key=`）；無法設標頭的 SSE 日誌流慣用 `?api_key=`。回應體為 camelCase，**但 `GET /api/admin/config` 與 `GET /api/admin/models` 例外——這兩支是 snake_case，以對齊面板的資料模型**（舊端點 `GET /admin/api/stats` 的 summary 亦然）；所有回應**絕不含帳號的 access/refresh token**（`GET /api/admin/credentials` 只出狀態）。

> [!WARNING]
> 管理介面的回應**並非無密**：`GET`/`POST /api/admin/api-keys` 的 `key` 欄位是**完整明文**，`GET /api/admin/server-info` 的 `masterApiKey` 也是**完整明文**；只有 `GET /api/admin/config/auth-keys` 與 `GET /api/admin/config` 有去敏。本服務沒有「唯讀管理員」角色——拿到管理金鑰即可讀取、建立、輪換全部 key。請把管理介面的回應當金鑰對待：別貼進 issue、日誌或第三方工具。

### GET /api/admin/config/client-identity

CLI 使用 `runtime.{region}.kiro.dev` 和 `management.{region}.kiro.dev`；`GET /api/admin/server-info` 的 `kiroVersion` 顯示全域端點選中的版本，不反映帳號級覆蓋。`GET /api/admin/config` 保留原有欄位，IDE 版本為 `kiro_version`。

回傳執行中的值（最上層三個欄位）、已儲存但要重啟才生效的值（`saved`，設定檔沒寫的取預設值）、兩者是否不同（`restartRequired`），以及本次執行中最近一次上游要求更新的時間（沒有記錄為 `null`）。面板編輯的是 `saved`。

```http
GET /api/admin/config/client-identity
Authorization: Bearer <adminApiKey>
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"cli"},"restartRequired":true,"lastUnsupportedVersionAt":null}
```

### GET /api/admin/config/client-identity/check

同時查詢官方 IDE 與 CLI 最新版本（CLI 先查 `prod.download.cli.kiro.dev`，失敗再查內容相同的 `desktop-release.q.us-east-1.amazonaws.com`）；任一查詢失敗回傳 502，例如 `{"error":"official request failed"}`。成功時在上一個介面的回應上加上 `latestIdeVersion`、`latestCliVersion`、`checkedAt`（UTC+8）和 `checkedAtTimezone`（`Asia/Shanghai`）。

```http
GET /api/admin/config/client-identity/check
Authorization: Bearer <adminApiKey>
```

```json
{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide","saved":{"kiroVersion":"1.7.25","kiroCliVersion":"3.10.2","upstreamEndpoint":"ide"},"restartRequired":false,"lastUnsupportedVersionAt":null,"latestIdeVersion":"1.7.25","latestCliVersion":"3.10.2","checkedAt":"2026-11-15T12:00:00+08:00","checkedAtTimezone":"Asia/Shanghai"}
```

### PUT /api/admin/config/client-identity

三個欄位均可省略；版本必須是以點分隔的三段非空 ASCII 數字（例如 `1.4.178`），端點只接受 `ide-runtime` / `ide` / `cli`。驗證失敗回傳 400 `{"error":"invalid client identity"}`；設定讀寫失敗回傳 500。只寫入請求中提供的欄位，其他欄位與金鑰原樣保留；不改變執行中的設定，重啟後生效。回應與 `GET` 相同。只修改版本不會切換上游入口，入口由 `upstreamEndpoint` 決定。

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

取得帳號池狀態（同時作為隱式「登入校驗」面——回傳 200 即視為 key 有效）。

**請求：**
```bash
curl http://localhost:8080/api/admin/credentials \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應：**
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
      "lastUsedAt": "2026-07-25T10:30:00Z",
      "hasProxy": false,
      "hasProxyPassword": false,
      "healthStatus": "healthy",
      "statusReason": "none",
      "throttleCount": 0
    }
  ]
}
```

> **`failureCount` 是累計失敗數,`throttleCount` 是限流事件條數。** 兩者曾經錯位,導致被封禁的帳號顯示成「限流 1、失敗 0」。

`statusReason` 是**帳號目前不可用的原因，或最近一次失敗的原因**——`none` / `banned`(被上游停用)/ `quota` / `token_expired` / `throttled` / `refresh_denied`。

> **以下帳號不會被選中，也不計入 `available`：**
> - `banned`：上游已停用該帳號。結論隨 `credentials.json` 儲存，重啟後仍然有效，只能用「重設」解除。
> - `quota`：額度耗盡。恢復時刻會儲存，在此之前帳號不可選，重啟也一樣。到點後自動恢復；如果帳號是在處理請求時因額度耗盡被停用的，還需要「重設」或重啟，或等到沒有其他帳號可選時自動重試。
> - 連續兩次沒有明確原因的 `401` / `403`：停用，「重設」或重啟後恢復；沒有其他帳號可選時也會自動重試。
> - 冷卻中：`429`、`5xx` 和網路錯誤按瞬時失敗退避重試，連續 3 次後冷卻 90 秒，到點自動恢復。這兩種失敗共用一個計數，成功一次就清零，也不儲存。
>
> 「重設」對應 `POST /api/admin/credentials/{id}/reset`。其餘 `statusReason` 只用於顯示，帳號下次成功後清除。

> **v0.21.0: IDE 新地址端點(預設)**
>
> - 上游舊地址 `q.{region}.amazonaws.com` 已停用,現在改走新服務 `runtime` / `management.{region}.kiro.dev`。`upstreamEndpoint` 現有三個取值:`ide`(舊 q 地址,僅作兜底)、`ide-runtime`(預設)、`cli`。令牌刷新不變。
> - 未顯式設定 `upstreamEndpoint` 的設定升級後自動走 `ide-runtime`。要保留舊 q 地址設 `"ide"`,要用 CLI 端點設 `"cli"`。
>
> **v0.20.0: 用戶端身分**
>
> - 舊 IDE 用戶端版本已被上游停用，必須升級。預設 IDE 為 `1.7.25`、Node 為 `24.22.1`、對話 SDK 為 `1.0.44`；若 `config.json` 明確設定 `"kiroVersion": "0.11.107"`，請修改或刪除，否則仍被拒絕。
> - Social / Builder ID 在啟動時離線補上預設 `profileArn`；企業 IAM Identity Center 缺失時呼叫 `ListAvailableProfiles`，一個直接使用、多個取第一個並告警、零個回報設定錯誤；結果寫回憑據，管理員也可手動設定。
> - 上游版本不受支援：全域錯誤，不重試、不換帳號、不計帳號失敗，直接以協定原生格式回傳 400；記錄 error 日誌，面板顯示本次執行中最近一次的時間。`profileArn` 缺失、無效或查不到：只關乎目前帳號，不懲罰帳號、換下一個帳號再試，全池都不行才回傳 400；「查不到」的結論快取 10 分鐘、查詢網路失敗退避 30 秒，帳號被修改即失效；查詢遇到 401/403 先強制刷新令牌再查一次。
> - 可選 CLI 端點，`upstreamEndpoint` 預設為 `ide`，可設為 `cli`；設為 `cli` 時對話、網路搜尋、模型清單和餘額都走新服務，令牌刷新不變。對話、模型清單和餘額已驗證可用。
> - 管理面板可查詢官方最新 IDE / CLI 版本、凸顯落後版本並儲存身分設定，重啟後生效。介面同時回傳執行中的值和已儲存待重啟的值（`saved`、`restartRequired`），面板編輯已儲存的值、只送出改動過的欄位。只修改 IDE 版本號不會切換服務。
>
> **v0.19.0:串流重試、帳號狀態與用量記錄**
>
> - 串流請求僅在上游正常讀完且無錯誤時記帳號成功；中途出錯只記失敗，用戶端主動斷開既不記成功也不記失敗。上游拒答且正常結束仍算成功。
> - 四種協定的串流開局均會預讀，只認真正的內容：計量事件之後報錯或開局半幀斷開也可換號，預讀期間照常發送保活。全部帳號開局被拒時不先發正常開局幀，直接回傳各協定非 200 錯誤（限流 429、參數 400、其他 502）。
> - 非串流回應在半幀處斷開時換號重試，不把半截內容當成功；個別壞幀仍整幀跳過，正常結束不算失敗。
> - 失敗請求無輸出且無上游計量時不寫記錄；有消耗的上游例外幀、錯誤事件、傳輸中斷或串流截斷記為 `failed: true`。用戶端主動斷開但已有消耗時記錄為 `failed: false`，舊記錄也預設為 `false`。
> - `usage/summary` 的 `successfulRequests` 統計未失敗記錄，`failedRequests` 統計 401/403/429 日誌及其他失敗記錄；401/403/429 的失敗記錄只計消耗、不重複計請求。每個請求只計一次，token、積分、成本包含所有記錄，平均延遲只統計未失敗記錄。
> - OpenAI Chat 的 `usage`（含串流 `include_usage`）、Responses 的 `usage` 與 Gemini 的 `usageMetadata` 在上游沒有 token 計量時改用估算，與 Anthropic 一致：輸入按轉換後的請求估算（此前為 0），輸出按字元數除以 4 向上取整（此前向下取整），工具呼叫名稱與參數也計入輸出。上游有計量時仍以上游為準。
>
> **v0.18.1:上游錯誤事件與帳號令牌**
>
> - 上游普通事件 `error`、`throttlingError`、`validationError`、`serviceUnavailableError`、`InternalServerException`、`ThrottlingException`、`ValidationException`、`ServiceUnavailableException` 現在與例外幀走相同的錯誤路徑，不再把空白或部分回答當成成功。限流對應 429、參數驗證對應 400、其他伺服器錯誤對應 502；四種協定的串流與非串流均回傳各自的錯誤格式，Responses 串流以 `response.failed` 結束。帳號池會收到對應訊號，限流會納入冷卻判斷。錯誤裡的 `reason` 也會交給帳號池判斷：串流裡回報 `INVALID_MODEL_ID`（該帳號不支援此模型）時換帳號重試、不懲罰帳號，例外幀同樣適用。
> - IAM Identity Center 授權碼、Builder ID 裝置碼與 SSO Token 匯入登入及令牌刷新現在一律保存 `accessToken`，不再優先保存 `idToken`。既有憑證無須遷移，下次刷新時會自動換成 `accessToken`；Social（Google/GitHub）與 Kiro API Key 帳號不受影響。
>
> **v0.18.0:上游拒答契約**
>
> - 上游 `metadataEvent` 含有 `stopReason: "refusal"` 或 `stopDetails.refusal` 時不再被丟棄。串流與非串流都使用各協定原生的拒答訊號：Anthropic 的 `stop_reason: "refusal"`（串流在 `message_delta`）；Chat Completions 的 `finish_reason: "content_filter"`；Responses 的 `status: "incomplete"` 與 `incomplete_details: {"reason":"content_filter"}`（串流終結事件為 `response.incomplete`）；Gemini 的 `finishReason: "SAFETY"`。
> - 保留拒答前已輸出的正文，不編造內容，也不將拒答原因寫入正文。拒答優先於工具呼叫與截斷：非串流捨棄該輪工具呼叫，串流忽略拒答後抵達的工具幀。已透過串流送出的工具呼叫無法撤回，用戶端應檢查結束原因，不要執行遭拒那一輪的工具呼叫。
> - 拒答不重試、不切換帳號，也不計入帳號故障。上游的 `category` / `explanation` / `recommendedModel` 各截斷至 200 字元，以 warn 層級事件 `upstream_refusal` 寫入服務日誌，並附上帳號 ID 與模型。
>
> **v0.17.0:三個協定的契約變更**
>
> - **OpenAI / Gemini / Responses 現在可以開啟 extended thinking**(此前在中樞請求裡被硬編碼
>   關掉,無論請求怎麼寫都不生效)。開啟方式沿用各協定自己的寫法:OpenAI 的
>   `reasoning_effort`、Gemini 的 `thinkingConfig`、Responses 的 `reasoning`。
> - **回應新增欄位**:OpenAI 的思考內容走 `choices[].delta.reasoning_content`(與 `content`
>   並列的獨立欄位,用戶端不認得時按預設忽略);Gemini 走 `parts[].thought: true` 的 part;
>   Responses 走 `reasoning` 輸出項與 `response.reasoning_summary_text.delta` 事件。
>   **只開啟而不切分是有害的** —— 思考內容會混進正文,所以兩側必須一起用。
> - **這三個協定現在也帶工作階段識別。**
> - **Gemini 串流補上 SSE 保活**:上游首位元組慢時,中間的反代不會再把連線掐掉。
> - **新增 CORS 層**:瀏覽器裡的跨來源用戶端現在可以直接呼叫協定端點。
> - **新增 `KIRO_API_KEY` 環境變數**:用一個 Kiro API Key 即可起服務,掛載卷裡不必先準備
>   憑證檔案;該帳號啟動時併入帳號池並落盤,同名 key 不重複匯入。
>
> **v0.17.1**:上面那三個協定的串流出口曾會**吞掉結尾一小截內容**(回應以 `<` 結尾時,
> 如程式碼裡的 `<div`),已修。原生 Anthropic 出口不受影響。

> **v0.16.0:管理端兩處行為變化**
> - **改優先級立即生效**。此前黏滯選號檔下改了優先級不觸發重新選號,等於沒改。
> - **全池被判停後會自癒**。上游抖一陣把所有帳號判停時,池子不再就此徹底不可用到有人重啟;
>   自癒**不會**喚醒被永久停用、被封禁、或配額尚未到恢復時刻的帳號。
> **v0.15.0:兩處行為變化**
> - **額度耗盡按恢復時刻落盤**(憑證新增 `quotaResetUnix`)。此前只置記憶體態,每次重啟就
>   忘光、再拿使用者的請求去重新發現(前幾次會失敗)。現在重啟仍記得,**到點自動回池**,
>   不必手動重設。恢復時刻優先取餘額介面的 `nextResetAt`。管理面「重設」會清掉該標記。
> - **伺服器端內建搜尋 `web_search` 已真正實作**。只宣告這一個工具時,本服務會攔下請求、
>   呼叫上游 MCP 端點,並回傳 `server_tool_use` + `web_search_tool_result` 兩個內容區塊;`stream: true` 時以 SSE 事件流回傳(自 v0.23.3 起)。
>   混著其它工具時不接管(那種請求由模型決定呼叫哪個)。搜尋失敗回傳空結果集而非 5xx。
> **v0.14.0**:`tlsBackend` 可在設定裡切換(`native-tls` 預設 / `rustls`),改設定重啟即生效。
> 走自簽 CA 代理時往往只有其中一個後端握得上手。取值非法時按預設處理並記 warn。
> **v0.13.0**:`thinking` 現在真正生效(翻譯成上游認的指令,回應裡作為獨立 `thinking` 區塊,
> 串流為 `thinking_delta`;其餘協議並入正文而非丟棄)。token 估算改為按字元類別加權
> (此前對中文低估約三倍),串流的輸入 token 此前**恆為 0**、現同樣走估算。
> 模型列表新增 **`context_window`**,與 `max_tokens` 分開。
> **v0.12.0:選號優先級與多檔位共存** —— `priority`(數字越小越優先)現在真正參與選號
> (此前只是 `weight` 的別名);**沒寫 `priority` 的帳號一律 999**,要更高請在新增或匯入時寫明,或手工設定。池裡混著不同訂閱
> 檔位時,`/v1/models` 回的是全池**並集**,本服務會自動跳過不支援該模型的帳號,全池都不
> 支援才回 `400`。已知的「某帳號不支援某模型」會被記住(僅記憶體)。
> **v0.11.0 起的工具契約變更:** `tools[].type` 被接收(服務端內建工具沒有 `input_schema`,
> **v0.11.1 補充:工具 `description` 上行時保證非空** —— 上游對空描述回 `400 Invalid tool use format / REQUEST_BODY_INVALID`,拒的是**整條請求**。未給描述時本服務用工具名兜底。該 reason 現歸為**確定性**錯誤,直接回 `400`。
> 此前必填會導致整條請求 400);`input_schema` 會被規範化成上游收得下的形狀(只補形狀不改
> 語義);`name` 超過 **63** 字元會被縮短並在回應中還原成原名;`description` 上行恆為字串。
> 另新增 `POST /api/admin/credentials/{id}/refresh`(強制換發新權杖)。
> **代理欄位自 v0.10.1 起真正生效。** 此前 `proxyUrl` / `proxyUsername` / `proxyPassword`
> 被介面收下但**不落庫**,`hasProxy` 恆為 `false`。現在:優先級 **憑證級 > 全域 > 直連**;
> 憑證級填 `"direct"` 表示該帳號顯式直連。支援 `http://` / `https://` / `socks5://`。
> 同一帳號的**資料面、權杖重新整理、餘額查詢、模型清單、背景續期一律走同一個出口**。

> **注意：** `priority` 模式會持續使用同一個帳號，`isCurrent` 標出目前正在使用的那個；服務剛啟動、還沒有處理請求時，或在 `balanced` 模式下，它不代表目前帳號。頂層的 `currentId` 固定為 `-1`，請勿使用。`priority`（數字越小越優先）與 `weight`（`balanced` 模式下的權重）互不影響。`healthStatus` 取值為 `disabled`（管理員停用，或執行期間因額度耗盡、鑑權失敗被停用）| `unhealthy`（冷卻中、被上游停用，或額度耗盡且未到恢復時刻）| `warning` | `healthy`。

### POST /api/admin/credentials

新增、修改及批次匯入可選 `provider`（`social`、`builder_id`、`idc`、`api_key`）和 `profileArn`。批次匯入時巢狀 `credentials` 優先於外層，未知 `provider` 會被忽略。帳號級 `endpoint`（`ide-runtime` / `ide` / `cli`）僅支援憑據檔案，覆蓋全域端點；這些管理介面不接收該欄位。帳號清單的 `hasProfileArn` 只顯示是否存在，不洩露 ARN。

新增一條憑證入池並落盤。

**用 Kiro API Key(`ksk_…`)匯入**是另一條路:傳 `kiroApiKey`(也認別名 `ksk`)**代替** `refreshToken`。這類憑證的 key **本身就是資料面 bearer** —— 不換取令牌、不刷新、不過期,完全不走 OAuth 鏈路,故無需 `refreshToken`/`clientId`/`clientSecret`,也不必給 `expiresAt`。

```bash
curl -X POST http://localhost:8080/api/admin/credentials \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的管理金鑰" \
  -d '{"kiroApiKey": "ksk_xxx"}'
```

落盤形態(直接編輯 `credentials.json` 亦可):

```json
{"kiroApiKey": "ksk_xxx", "authMethod": "api_key"}
```

**給了 `kiroApiKey` 就按 API Key 處理,不看 `authMethod` 寫了什麼** —— 顯式宣告 `idc` 卻帶著 key 會掉進「必填 clientId/clientSecret」的校驗,把一個本來完整的憑證判成缺欄位。

反過來,**宣告了 `authMethod: api_key` 卻沒給 `kiroApiKey`** 的憑證配置自相矛盾:它取不到 bearer,又被判定為 API Key 憑證(故不刷新),留在池裡只會在跨帳號重試裡反覆空轉。此類憑證**載入時即被停用**,且**「重設」拒絕救活它** —— 重設只清 strike/冷卻/結論,改不了配置本身。出路是改對配置再重啟。

帳號已在池裡時（同一個 `refreshToken` 或 `kiroApiKey`）回傳 `200` 且 `duplicate: true`，`credentialId` 為既有帳號，提交的內容**不會**儲存。`priority` 預設 `999`，`weight` 預設 `1`，兩者互不折算。

### PUT /api/admin/credentials/{id}

新增、修改及批次匯入可選 `provider`（`social`、`builder_id`、`idc`、`api_key`）和 `profileArn`。批次匯入時巢狀 `credentials` 優先於外層，未知 `provider` 會被忽略。帳號級 `endpoint`（`ide-runtime` / `ide` / `cli`）僅支援憑據檔案，覆蓋全域端點；這些管理介面不接收該欄位。帳號清單的 `hasProfileArn` 只顯示是否存在，不洩露 ARN。

更新既有憑證。

**修改代理**：`proxyUrl`、`proxyUsername`、`proxyPassword` 各自可選，不傳表示不改（自 v0.23.2 起生效，此前本端點會忽略這三項）。

- `proxyUrl`：支援 `http://`、`https://`、`socks4://`、`socks4a://`、`socks5://`、`socks5h://`。寫成 `主機:連接埠` 時按 `http://` 處理；位址裡內嵌的 `使用者名稱:密碼@` 會拆到另外兩個欄位。空字串表示清除帳號級代理、改用全域代理，`"direct"` 表示不走代理，這兩種情況都會一併清除使用者名稱和密碼。
- `proxyUsername`：空字串表示代理無需認證，密碼一併清除。`proxyPassword`：空字串只清除密碼。
- `"direct"` 同時忽略 `HTTPS_PROXY` 等環境變數裡的代理。SOCKS4 代理不支援使用者名稱和密碼，換成 SOCKS4 位址時原有的使用者名稱和密碼會一併清除。
- 位址無法使用，或給的使用者名稱、密碼用不上（沒有代理位址，或代理是 SOCKS4），回傳 `400`，整條請求不生效。`POST /api/admin/credentials` 的校驗相同。

儲存後新請求立即走新代理，進行中的請求不受影響。`GET /api/admin/credentials` 回傳 `proxyUrl` 和 `proxyUsername`（沒單獨設定時省略），以及 `hasProxyPassword`；密碼不會回傳。舊版本存下的位址若不是受支援的格式，`proxyUrl` 回傳 `unrecognized`，不回顯原文。

```bash
curl -X PUT http://localhost:8080/api/admin/credentials/12345 \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的管理金鑰" \
  -d '{"proxyUrl": "socks5://127.0.0.1:1080"}'
```

### DELETE /api/admin/credentials/{id}

從池中移除憑證。

**請求：**
```bash
curl -X DELETE http://localhost:8080/api/admin/credentials/12345 \
  -H "Authorization: Bearer sk-your-admin-key"
```

### POST /api/admin/credentials/{id}/disabled

手動啟停帳號。立即生效並寫入 `credentials.json`，重啟後保持不變。

**請求體：**
```json
{"disabled": true}
```

**回應：**
```json
{"success": true, "message": "..."}
```

### POST /api/admin/credentials/{id}/priority

設定帳號的選號優先級：**數字越小越優先**，預設 `999`，負數按 `0` 處理，在 `priority` 模式下生效。它與權重 `weight`（`balanced` 模式下越大分到的流量越多）互不影響。

請求體只有 `{"priority": <整數>}`，`priority` **必填**（缺了回 `422`）；本端點**沒有**獨立的 `weight` 欄位，多餘的鍵會被靜默忽略。要顯式設定權重請改用 `PUT /api/admin/credentials/{id}` 傳 `{"weight": N}`。

**請求：**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/priority \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"priority": 2}'
```

### POST /api/admin/credentials/{id}/reset

清除冷卻與連續失敗計數（累計的 `failureCount` 不變），並解除因額度耗盡、原因不明的 `401`/`403` 或被上游停用造成的停用。不會啟用管理員停用或憑證失效而永久停用的帳號。

### POST /api/admin/credentials/batch-import

新增、修改及批次匯入可選 `provider`（`social`、`builder_id`、`idc`、`api_key`）和 `profileArn`。批次匯入時巢狀 `credentials` 優先於外層，未知 `provider` 會被忽略。帳號級 `endpoint`（`ide-runtime` / `ide` / `cli`）僅支援憑據檔案，覆蓋全域端點；這些管理介面不接收該欄位。帳號清單的 `hasProfileArn` 只顯示是否存在，不洩露 ARN。

批次匯入憑證。請求體必須是 `{"data": …}` 這層外殼（直接 POST 裸陣列會被拒為 `422`）；`data` 本身可以是陣列、KAM `{accounts}` 物件或單物件。逐條規整 / 校驗 / 落盤，回傳逐項結果與計數。

**請求：**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/batch-import \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-your-admin-key" \
  -d '{"data": [{"refreshToken": "RT-1", "email": "a@x.io"}]}'
```

逐條實際被讀取的欄位只有：`refreshToken`（**必填**，也可放在巢狀的 `credentials` 裡）、`clientId`、`clientSecret`、`region` / `authRegion` / `apiRegion`、`email`、`nickname`、`machineId`、`provider`、`profileArn`、`priority`（數字越小越優先，預設 `999`）、`weight`（預設 `1`）。其餘鍵（含 `authMethod`、`accessToken`、`expiresAt`）都會被靜默忽略——登入方式由有無 `clientId` + `clientSecret` 推斷，access token 與到期時間由首次自動刷新補齊。

**回應：**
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

逐項的 `index` 從 **1** 起算；`status` 為 `added` | `duplicate` | `failed`；`credentialId` / `email` / `error` 在沒有值時直接不出現。**逐項結果沒有 `success` 欄位**（`success` 只在頂層）。

### POST /api/admin/credentials/{id}/models/refresh

對**單一帳號**實拉一次上游 `ListAvailableModels` 並回填模型快取（`GET /api/admin/models` 的動態並集就是從這份快取取的）。

**無請求體、無查詢參數**——整條路徑就是全部輸入。會先確保該帳號的 access token 新鮮（必要時刷新並寫回活池），再打上游。

**請求：**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/12345/models/refresh \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{"success": true, "id": "12345", "count": 18}
```

`id` 是路徑上原樣回顯的**字串**（不是數字），`count` 為本次從上游拉到並寫進快取的模型條數。

**狀態碼：**

| 狀態碼 | 情形 | 回應體 |
|--------|------|--------|
| 200 | 拉取成功 | `{"success":true,"id":"…","count":N}` |
| 404 | 池中沒有這個 id | `{"error":"account not found","id":"…"}` |
| 502 | 上游拉取失敗 | `{"success":false,"id":"…","error":"models upstream HTTP 403: …"}`。上游連線不複用（`Connection: close`），固定使用 HTTP/1.1，TLS 後端預設 native-tls（可用 `tlsBackend` 切換）。瞬態失敗換帳號前指數退避 200ms→2s + 抖動；帳號級失敗不退避，直接換下一個帳號。 |

> **注意：** 本端點**不跳過已停用的帳號**——`disabled: true` 的帳號一樣會被實拉（只有下面的批次版本才會跳過停用帳號）。`502` 的 `error` 直接透出上游的狀態碼與短說明（如 `HTTP 403: Your User ID ... suspended`），便於面板顯示真因；同一條真因另會以 WARN 進日誌緩衝。回應**絕不含**任何 token。

### POST /api/admin/credentials/models/refresh

**按訂閱檔位**批次刷新模型快取。不是「刷全池」：不同檔位服務不同模型（KIRO FREE 約 9 個、KIRO PRO+ 約 18 個），但同一檔位的帳號結果相同，故每個**已快取到檔位**的帳號群只挑**一個代表**去實拉，並集自然涵蓋全檔位。

檔位還沒快取的帳號（例如冷啟動時餘額快取尚空）走**有界發現**：每刷成功一個就看並集有沒有變大，連續 3 次不再增長、或累計成功達 12 個、或未知帳號試完即停——避免冷啟動把所有帳號串行打一遍。已停用的帳號全程跳過。

**無請求體、無查詢參數。**

**請求：**
```bash
curl -X POST http://localhost:8080/api/admin/credentials/models/refresh \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "success": true,
  "refreshed": 2,
  "failed": 1,
  "errors": [{"id": 7, "error": "models upstream HTTP 403: account suspended"}],
  "tiers": ["KIRO FREE", "KIRO PRO+"]
}
```

- `success` **恆為 `true`**：它只表示「這次批次呼叫本身跑完了」，不代表每個帳號都成功。要判斷有沒有出事請看 `failed` 與 `errors[]`。
- `refreshed` / `failed` —— 成功、失敗的帳號數。
- `errors[]` —— 逐帳號失敗明細，`id` 是**數字**（解析不出數字時為 `0`），`error` 為上游狀態碼 + 短說明。全部成功時為空陣列。
- `tiers[]` —— 本次實際刷成功所涵蓋的檔位名（如 `KIRO FREE`）；發現階段刷成功但仍讀不到檔位的，記一個字面量 `"unknown"` 佔位。
- 池空、或全部帳號都停用時 `refreshed` 為 `0`，仍回 `200`。

本端點只有 `200` 一種狀態碼（單帳號失敗不會冒泡成 `502`）。

### 互動式登入 / 匯入

無需手改 `credentials.json` 即可納入新 Kiro 帳號。

- `POST /api/admin/login/builderid/start` → `POST /api/admin/login/builderid/poll` —— AWS Builder ID 裝置碼流；poll 回傳 `{success,completed,status,interval?,credentialId?,email?}`，成功即落庫。
- `POST /api/admin/login/iam-sso/start` → `POST /api/admin/login/iam-sso/complete` —— IAM Identity Center（SSO）流：start 回傳 `{sessionId,authorizeUrl}`；complete 消費回呼 URL（校驗 `state`）後落庫。
- `POST /api/admin/login/sso-token` —— 批次匯入原始 bearer / SSO token（每行一個）；回傳 `{added,duplicate,failed:[{lineIndex,error}]}`。

### API 金鑰管理

你發給呼叫方的對外 key。

- `GET /api/admin/api-keys` · `POST /api/admin/api-keys` —— 列出 / 建立；回應的 `key` 欄位為**完整明文**（前端自行去敏顯示，「複製」按鈕需要完整值）。
- `PUT /api/admin/api-keys/{id}` · `DELETE /api/admin/api-keys/{id}` —— 更新 / 刪除。
- `GET /api/admin/api-keys/usage` —— 全部 key 的用量。
- `GET /api/admin/api-keys/{id}/usage` · `DELETE …/usage` —— 單 key 用量 / 清零。
- `GET /api/admin/api-keys/{id}/usage/records` —— 分頁用量記錄（`?page=&page_size=`）。

### 用量與統計

- `GET /api/admin/credentials/{id}/usage/records` —— 單帳號分頁用量記錄。
- `GET /api/admin/credentials/{id}/failure-logs` —— 近期 401/403 失敗事件（欄位與下方 `…/throttle-logs` 逐字相同，差異見該小節末）。
- `GET /api/admin/credentials/{id}/balance` —— 帳號餘額（5 分鐘快取）。`quotaExhausted` 表示帳號此刻是否因額度耗盡不可選；手動「重設」後它會變為 `false`，`remaining` 仍可能是快取裡的 `0`。
- `GET /api/admin/usage/daily` —— 每日用量彙總（跨全部帳號，按日期降序的陣列）。
- `GET /api/admin/rpm` —— 即時 RPM 快照。

以下端點各有獨立小節：`…/usage/today`、`…/throttle-logs`、`/api/admin/usage/daily/{date}/records`、`/api/admin/usage/summary`、`/api/admin/credits/global`。

<a id="pagination"></a>**分頁約定**（凡標註 `?page=&page_size=` 的端點共用這一套）：

- 查詢參數是 **snake_case 的 `page_size`**，不是 `pageSize`（**回應體**才是 camelCase 的 `pageSize`）。兩個參數都可省略。
- `page` 從 **1** 起算，預設 `1`；`page_size` 在 `/api/admin/*` 預設 **20**，在 `/api/user/usage/records` 預設 **50**。
- `page_size` 被鉗到至少 `1`；`page` 超出總頁數時鉗到**最後一頁**（因此 `?page=99` 回的是最後一頁而不是空集）；資料為空時回 `page:1`、`totalPages:0`。
- 回應一律是 `{records,total,page,pageSize,totalPages}`，`records` 按時間**降序**（最新在前）。
- 未知 id / 空存儲一律回**空頁 `200`**，不會 `404`、也不會 `500`（只有帳號 CRUD 那些端點才對未知 id 回 `404`）。

### GET /api/admin/credentials/{id}/usage/today

單帳號**當日**（CST，即 UTC+8）用量彙總。

**請求：**
```bash
curl http://localhost:8080/api/admin/credentials/12345/usage/today \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "date": "2026-07-26",
  "credentialId": 12345,
  "totalRequests": 42,
  "totalInputTokens": 12800,
  "totalOutputTokens": 30500,
  "totalCost": 1.234,
  "totalCredits": 1.714
}
```

`date` 是伺服器當下時刻換算成 CST 的日期字串（`YYYY-MM-DD`），日界線按 **UTC+8** 切，與伺服器本身的時區設定無關。`credentialId` 是路徑 id 轉成的數字（解析不出數字時為 `0`）。`totalCredits` 累加各筆記錄的 `creditsUsed`（沒有該值的記錄計 `0`）。

還有一個 `totalCreditsSaved` 欄位在程式碼裡恆為 `None`，因此**永遠不會出現**在回應裡——別去讀它。

未知 id → **全零彙總 `200`**（`credentialId` 照樣回顯你傳的數字），不是 `404`。

### GET /api/admin/credentials/{id}/throttle-logs

單帳號近期**限流事件**分頁列表，降序：上游回傳的 `429`，以及判為額度耗盡的事件。查詢參數見上方[分頁約定](#pagination)。

**請求：**
```bash
curl "http://localhost:8080/api/admin/credentials/12345/throttle-logs?page=1&page_size=10" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "records": [
    {
      "credentialId": 12345,
      "requestType": "api",
      "statusCode": 429,
      "responseBody": "too-many-requests",
      "createdAt": "2026-07-26T10:30:00Z"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 10,
  "totalPages": 1
}
```

`statusCode` 在本端點是**寫死的常數 `429`**（寫入時固定填入，不是上游原樣的狀態碼；額度耗盡事件也記為 `429`）。`responseBody` 為上游回應體，按**字元**截斷到 200 字。`createdAt` 為 RFC3339 UTC、秒精度、`Z` 結尾。

`GET /api/admin/credentials/{id}/failure-logs` 的請求與回應**欄位逐字相同**，差別在資料來源與兩個取值：那邊記的是 401/403 鑑權失敗，`statusCode` 是上游真實回的碼（不是常數），`responseBody` 截到 **2000** 字而非 200。

> **注意：** 事件日誌按帳號有 LRU 上限，極高頻失敗時最舊的事件會被淘汰，因此 `total` 是**下界**而非歷史全量。

### GET /api/admin/usage/daily/{date}/records

指定 CST 日期的用量記錄分頁（跨全部帳號），降序。`{date}` 為 `YYYY-MM-DD`，按 **UTC+8** 切日界線。查詢參數見上方[分頁約定](#pagination)。

**請求：**
```bash
curl "http://localhost:8080/api/admin/usage/daily/2026-07-26/records?page=1&page_size=20" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "records": [
    {
      "model": "claude-sonnet-4.5",
      "failed": false,
      "inputTokens": 100,
      "outputTokens": 200,
      "estimatedCost": 0.05,
      "creditsUsed": 0.069,
      "cacheReadInputTokens": 10,
      "cacheCreationInputTokens": 20,
      "createdAt": "2026-07-26T10:30:00Z",
      "credentialId": 12345,
      "credentialLabel": "a@x.io",
      "clientIp": "203.0.113.7"
    }
  ],
  "total": 1,
  "page": 1,
  "pageSize": 20,
  "totalPages": 1
}
```

`failed` 表示記錄的請求是否因上游例外幀、錯誤事件、傳輸中斷或串流截斷而失敗；用戶端主動斷開即使已有消耗也為 `false`，舊記錄預設為 `false`。此欄位也適用於 `GET /api/admin/credentials/{id}/usage/records`、`GET /api/admin/api-keys/{id}/usage/records`、`GET /api/admin/usage/daily/{date}/records` 與 `GET /api/user/usage/records` 的 `records[]`。

`credentialLabel` 由帳號池快照解析：暱稱 → 郵箱 → `#{id}`；池裡已無該帳號時該鍵**不出現**。`creditsUsed` / `cacheReadInputTokens` / `cacheCreationInputTokens` / `clientIp` 在無值時同樣**整個鍵不出現**（不是 `null`）。另有一個 `creditsSaved` 欄位恆為 `None`，**永遠不會出現**。

> **注意：** 該日記錄先裁到**最新 2000 條**再分頁，因此 `total` 最多 `2000`——高流量日的更早記錄查不到（`GET /api/admin/usage/daily` 的每日彙總不受此限，那邊才是完整口徑）。查無記錄的日期（含格式不合的日期字串）→ 空頁 `200`。

### GET /api/admin/usage/summary

跨全部帳號的**時間窗口**用量彙總 + 圖表分桶 + 執行健康指標。

**查詢參數**（二選一，都省略則預設 24 小時）：

| 參數 | 類型 | 說明 |
|------|------|------|
| `range` | string | 列舉 `6h` \| `24h` \| `3d` \| `7d` \| `30d`。**優先於 `hours`**；非法值 → `400` |
| `hours` | 正整數 | 任意小時數（僅在 `range` 缺省時採用）。`0` → `400` |

**請求：**
```bash
curl "http://localhost:8080/api/admin/usage/summary?range=24h" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "range": "24h",
  "windowSecs": 86400,
  "sinceUnix": 1785000000,
  "untilUnix": 1785086400,
  "bucketSecs": 3600,
  "totalRequests": 128,
  "totalInputTokens": 40960,
  "totalOutputTokens": 81920,
  "totalCost": 3.14159,
  "totalCredits": 4.36332,
  "dailyFallbackApplied": false,
  "series": [
    {
      "bucketStartUnix": 1785000000,
      "totalRequests": 12,
      "totalCost": 0.31,
      "totalCredits": 0.43
    }
  ],
  "successfulRequests": 128,
  "failedRequests": 3,
  "errorRate": 0.02290076335877863,
  "avgLatencyMs": 842.5,
  "rotationSuccessRate": 0.9770992366412214
}
```

- `range` 回顯規整後的窗口標籤：用 `range=` 時原樣回顯，用 `hours=N` 時為 `"<N>h"`，都缺省時為 `"24h"`。
- `windowSecs` / `sinceUnix` / `untilUnix` —— 窗口長度與**閉區間**端點（`untilUnix` = 當下）。
- `bucketSecs` —— 圖表分桶寬度：窗口 ≤ 24 小時為 `3600`（每小時），更長為 `86400`（每天）。`series` 按桶起始**升序**，空窗口 → 空陣列。
- 數值全為 f64/i64 **原始精度、未預先四捨五入**，格式化交給前端。
- `dailyFallbackApplied` —— 窗口 > 1 天時，原始記錄可能已被逐帳號上限淘汰，服務會逐個「完整落在窗口內的 CST 日」用每日彙總取 `max` 補齊 requests/cost/credits。此值為 `true` 表示真的補過。**tokens 沒有每日彙總可補**，故補齊發生時 `totalInputTokens` / `totalOutputTokens` 可能偏低。
- `successfulRequests` = 窗口內未標 `failed` 的用量記錄條數，不再總與 `totalRequests` 同值；`failedRequests` = 失敗日誌（401/403）+ 限流日誌（429）+ 其他標 `failed` 的用量記錄條數（如傳輸中斷、502、400）。401/403/429 的失敗記錄只計消耗、不重複計請求數，每個請求只算一次。token、積分、成本包含所有記錄。
- `errorRate` = `failedRequests / (successfulRequests + failedRequests)`，分母為 `0` 時為 `0.0`。
- `rotationSuccessRate` = `1 - errorRate`，分母為 `0` 時為 `1.0`。這是**近似值**：跨帳號重試鏈路本身沒有單獨埋點，服務以「最終有沒有落一筆成功用量記錄」當成功訊號來逼近。
- `avgLatencyMs` —— 窗口內**帶延遲樣本**的未失敗記錄均值（沒有 latency 的舊記錄不計入）；無樣本 → `0.0`。

> **注意：** 事件日誌有 LRU 上限，`failedRequests` 是下界，因此 `errorRate` 偏保守（只會低估、不會虛高）。空存儲 / 空窗口 → 全零 + 空 `series` 的 `200`，不會 `500`。

**錯誤（400）：**
```json
{
  "error": "invalid range",
  "allowed": ["6h", "24h", "3d", "7d", "30d"],
  "hint": "use ?range=<enum> or ?hours=<positive int>"
}
```

`hours=0` 的 `400` 則是另一種體：`{"error":"hours must be a positive integer"}`。

### GET /api/admin/credits/global

全池剩餘積分合計。**純讀共享餘額快取、零上游請求**——累加快取裡**全部**快照，**不按 TTL 過濾**。TTL(5 分鐘)回答的是「要不要去上游重查」，不該決定「要不要顯示」：此前只累加仍新鮮的條目，於是超過 5 分鐘沒打開過帳號頁，首頁全域積分就一片空白，逼使用者點一次刷新——而那次刷新正是這份快取本該避免的上游呼叫。快取 miss 的帳號仍直接跳過，不會為了湊數去打上游。`oldestCacheUnix` 為參與合計的快照中最早的抓取時刻，介面據此說明資料有多舊。

**請求：**
```bash
curl http://localhost:8080/api/admin/credits/global \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "globalCredits": 1234.5,
  "cachedCount": 8,
  "totalCount": 10,
  "oldestCacheUnix": 1785086100
}
```

- `globalCredits` —— 命中新鮮快取的各帳號 `remaining` 之和。
- `cachedCount` / `totalCount` —— 命中新鮮快取的帳號數 / 池內帳號總數。**兩者不等時代表這個合計是不完整的**（`totalCount - cachedCount` 個帳號沒被算進去），請照此在 UI 上提示，別當成全池真值。
- `oldestCacheUnix` —— 參與求和的快取條目裡最舊的抓取時刻（Unix 秒），供「更新於 X 前」展示；**一個都沒命中時為 `null`**（此時 `globalCredits` 為 `0`、`cachedCount` 為 `0`）。

快取的回填靠帳號頁自動查詢或儀表盤手動刷新（`GET /api/admin/credentials/{id}/balance`），本端點自己不觸發。只有 `200` 一種狀態碼。

### 配置與設定

- `GET /api/admin/config` —— 去敏配置檢視（僅布林 / 非密欄位）。**回應為 snake_case**：`{"host","port","region","load_balancing_mode","max_rpm_per_credential","kiro_version","system_version","node_version","credentials_path","api_key_set","admin_api_key_set"}`。
- `GET /api/admin/models` —— 帶 `display_name` / `type` / `max_tokens` 的模型列表，**同樣是 snake_case**。內容是各帳號上游 `ListAvailableModels` 的**動態並集**（快取命中即用；並集為空時回落到 18 條的內建目錄，並在背景惰性回填，回填是單飛 + 有界 + 60 秒冷卻的）。**與協議端點的 `/models` 同源但取捨不同**：協議側一律直接用那份 18 條內建目錄（模型發現要穩定可預期，不隨快取冷熱變動、也不為一次 `/models` 去打上游），本端點則**優先**回上游並集——那才反映各帳號檔位的真實可用性，內建目錄只是它的回落項。
- `GET /api/admin/config/load-balancing` · `PUT …` —— 執行期讀取 / 切換負載平衡模式（`priority` / `balanced`），落盤 `config.json`。
- `GET /api/admin/config/auth-keys` · `PUT …` —— 執行期讀取（去敏）/ 輪換 `apiKey` 與 `adminApiKey`；即時生效（無需重啟）。
- `GET /api/admin/server-info` —— `{masterApiKey,version,kiroVersion,rustVersion,…}` 外加執行期指標（`serverTime`、`serverTimeUnix`、`os`、`memoryUsedBytes`、`memoryTotalBytes`、`cpuPercent`、`runMode`、`pid`、`uptimeSecs`）；`masterApiKey` 為所設定 `apiKey` 的**完整明文**（未設定則 `null`），此處**不去敏**——前端在瀏覽器自行去敏顯示、「複製」按鈕取完整值；要去敏形式請用 `GET /api/admin/config/auth-keys`。`version` 為 kiro2api 版本，`kiroVersion` 為目前使用的 Kiro IDE 版本號。

### 即時日誌

需 `logCapacity > 0`，否則回傳 `503`。

- `GET /api/admin/logs/stream` —— SSE 流（先 history 事件，再逐條 log 事件帶心跳）。EventSource 無法設標頭，用 `?api_key=<admin key>` 驗證。
- `GET /api/admin/logs/snapshot` —— 目前緩衝的 JSON 陣列。
- `GET /api/admin/logs/download` —— 緩衝匯出為 `.txt` 附件。

### 版本檢查 / 更新 / 重啟

三支面板運維端點。**`/update` 不會自己動手更新，`/restart` 則真的會結束行程**——看清楚再打。

#### GET /api/admin/check-update

查 GitHub Releases 的最新版並與當前建置版本比對。**無查詢參數。**

**請求：**
```bash
curl http://localhost:8080/api/admin/check-update \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "current": "0.4.0",
  "latest": "0.4.1",
  "hasUpdate": true,
  "updateUrl": "https://github.com/xwteam/kiro2api/releases/tag/v0.4.1",
  "releaseNotes": "..."
}
```

- `current` —— 本次建置的 crate 版本（編譯期寫入）。
- `latest` —— `releases/latest` 的 `tag_name` **去掉前導 `v`** 後的值。
- `hasUpdate` —— 就是 `latest != current` 的字串比對，**不做語意化版本大小比較**（回退到舊版部署時它同樣會是 `true`）。
- `updateUrl` —— Release 的 `html_url`；缺該欄位時回落到 `https://github.com/xwteam/kiro2api/releases`。
- `releaseNotes` —— Release 的 `body`；缺省為空字串。

> **注意：** 出站查詢失敗一律**保守處理、不報錯**：網路不通、倉庫沒有任何 Release、私有倉回 404、應答無法解析——這些情形統統回 `200` 且 `latest = current`、`hasUpdate = false`、`updateUrl` 為倉庫 Release 頁、`releaseNotes` 為空字串。所以 `hasUpdate:false` 的含義是「沒查到更新」，不等於「已確認是最新版」。本端點只有 `200` 一種狀態碼。

#### POST /api/admin/update

**只回傳一段要你自己去伺服器上執行的命令，服務不會自動更新、也不會碰任何檔案。**

**無請求體、無查詢參數。** 回應三個欄位全是寫死的常數，與部署現場無關（也不會偵測你到底是不是用 Docker Compose 跑的）。

**請求：**
```bash
curl -X POST http://localhost:8080/api/admin/update \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{
  "status": "ok",
  "message": "请在服务器上执行以下命令完成更新:",
  "command": "docker compose pull && docker compose up -d"
}
```

`status` 恆為 `"ok"`；`message` 是寫死的**簡體中文**字面量（介面不隨語系變化，別拿翻譯後的文案去比對）；`command` 恆為 `docker compose pull && docker compose up -d`。只有 `200` 一種狀態碼。

#### POST /api/admin/restart

**真的會結束行程。** 需帶 `?confirm=true` 二次確認，防單擊誤觸中斷可用性。

**查詢參數：**

| 參數 | 類型 | 預設 | 說明 |
|------|------|------|------|
| `confirm` | boolean | `false` | 必須顯式 `true`，否則回 `400` 且**不重啟** |

**請求：**
```bash
curl -X POST "http://localhost:8080/api/admin/restart?confirm=true" \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{"status": "ok", "message": "Server restarting..."}
```

`status` 與 `message` 都是寫死的常數。回應**先送出**，隨後由背景任務延時 0.5 秒、把去抖存儲（統計、API-KEY、餘額快取、失敗/限流事件日誌四項）全部刷盤，再 `exit(0)`。

**缺 `confirm` 的回應（400，且行程不受影響）：**
```json
{
  "error": {
    "message": "重启需二次确认,请带查询参数 ?confirm=true",
    "type": "confirmation_required"
  }
}
```

> [!WARNING]
> 退出後**誰把它拉起來是部署方的事**。容器以 `restart: unless-stopped` 執行時等於重啟；裸機無守護行程時，這一下等於**停機**——請先確認有 systemd / supervisor 保活再打。
>
> 刷盤那一步不是可有可無的收尾：`exit(0)` 不跑解構子，不刷就會丟掉最近一個去抖週期（約 5 秒）內的寫入。最要命的是 API-KEY——管理員在面板上刪掉一把外洩的 key、順手點「重啟」，沒有刷盤的話行程會帶著舊的 `api_keys.json` 重新拉起，剛吊銷的 key 復活、照樣驗證通過。

### 舊管理端點（保留向後相容）

- `GET /admin/api/stats` —— `{accounts:[…], summary:{total,active,disabled,in_cooldown}}`。
- `GET /admin/api/config` —— 去敏配置。**與 `GET /api/admin/config` 是同一個 handler**，回應逐字相同（snake_case），不是另一份實作。

#### POST /admin/api/accounts/{id}/disable（與 `…/enable`）

手動啟停帳號。這一組是 [`POST /api/admin/credentials/{id}/disabled`](#post-apiadmincredentialsiddisabled) 的**舊別名**：底層改的是帳號池裡同一個 `disabled` 旗標，效果完全一致——差別只在**外形**，所以下面只列外形差異，不重複語意。

- **無請求體**：停 / 啟由路徑末段決定（`disable` 固定寫入 `true`，`enable` 固定寫入 `false`），不像新端點那樣讀 `{"disabled": bool}`。傳了 body 也會被忽略。
- **回應形狀不同**：這裡是 `{"ok":true,"id":"12345","disabled":true}`（`id` 為路徑上原樣回顯的字串），新端點回的是 `{"success":true,"message":"credential disabled"}`。

**請求：**
```bash
curl -X POST http://localhost:8080/admin/api/accounts/12345/disable \
  -H "Authorization: Bearer sk-your-admin-key"
```

**回應（200）：**
```json
{"ok": true, "id": "12345", "disabled": true}
```

未知 id → `404`，體為 `{"error":"account not found","id":"12345"}`（與新端點同一個 404 體）。

> **注意：** 兩支端點（含新版的 `…/disabled`）都會立即生效並寫入 `credentials.json`，重啟後保持不變。`PUT /api/admin/credentials/{id}` 的請求體**沒有** `disabled` 欄位，無法用它設定停用。

## 使用者 API（`/user` · `/api/user/*`）

`/user` 使用者面板（靜態，rust-embed 嵌入）由 `/api/user/*` 驅動。這些端點**不走** admin 閘——每次請求用呼叫方**自己的 API-KEY** 驗證：金鑰只從標頭提取，優先順序為 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key`，**不受理查詢參數**（與協議閘 / admin 閘的差別就在這裡）；`POST /api/user/login` 額外優先採用 body 裡的 `{apiKey}`，缺了才回退標頭。handler 校驗後把資料面限定到該 key。key 非法 → `401`，體 `{"error":"…"}`。回應 camelCase；`credits = cost / 0.72`。

### POST /api/user/login

校驗 key 並回傳額度概覽。

**請求：**
```bash
curl -X POST http://localhost:8080/api/user/login \
  -H "Content-Type: application/json" \
  -d '{"apiKey": "sk-your-api-key"}'
```

**回應：**
```json
{
  "id": 7,
  "name": "My Key",
  "spendingLimit": 100,
  "limitUnit": "usd",
  "totalCost": 12.5,
  "totalCredits": 17.36,
  "expiresAt": "2026-12-31T00:00:00Z",
  "durationDays": 365,
  "activatedAt": "2026-07-25T00:00:00Z"
}
```

### GET /api/user/usage

取得該 key 的用量彙總（含 `byModel[]`）。

**請求：**
```bash
curl http://localhost:8080/api/user/usage \
  -H "x-api-key: sk-your-api-key"
```

### GET /api/user/usage/records

取得**該 key 自己**的用量記錄，分頁、降序。查詢參數同上方[分頁約定](#pagination)，唯一差別是 **`page_size` 預設 `50`**（不是 admin 那邊的 `20`）。

**請求：**
```bash
curl "http://localhost:8080/api/user/usage/records?page=1&page_size=20" \
  -H "x-api-key: sk-your-api-key"
```

**回應（200）：**
```json
{
  "records": [
    {
      "model": "claude-sonnet-4.5",
      "failed": false,
      "inputTokens": 100,
      "outputTokens": 200,
      "estimatedCost": 0.05,
      "creditsUsed": 0.069,
      "cacheReadInputTokens": 10,
      "cacheCreationInputTokens": 20,
      "createdAt": "2026-07-26T10:30:00Z",
      "clientIp": "203.0.113.7"
    }
  ],
  "total": 5,
  "page": 1,
  "pageSize": 20,
  "totalPages": 3
}
```

`failed` 表示記錄的請求是否因上游例外幀、錯誤事件、傳輸中斷或串流截斷而失敗；用戶端主動斷開即使已有消耗也為 `false`，舊記錄預設為 `false`。此欄位也適用於 `GET /api/admin/credentials/{id}/usage/records`、`GET /api/admin/api-keys/{id}/usage/records`、`GET /api/admin/usage/daily/{date}/records` 與 `GET /api/user/usage/records` 的 `records[]`。

記錄只包含歸屬於這把 key 的流量（別的 key 的記錄不會混進來）。`creditsUsed` / `cacheReadInputTokens` / `cacheCreationInputTokens` / `clientIp` 無值時**整個鍵不出現**。另有 `credentialLabel` 與 `creditsSaved` 兩個欄位在使用者面**恆不填**，因此**永遠不會出現**——別去讀它們（帳號標籤屬於管理面資訊，只有 `/api/admin/*` 的記錄端點才給）。

key 校驗失敗 → `401`，體為 `{"error":"…"}`；key 有效但沒有記錄 → 空頁 `200`。

## 系統 API

### GET /health

健康檢查（Docker 探針適配，不需驗證）。

**請求：**
```bash
curl http://localhost:8080/health
```

**回應：**
```json
{"service":"kiro2api","status":"ok","version":"0.23.3"}
```

### GET /v1/ping

探活（不需驗證）。

**請求：**
```bash
curl http://localhost:8080/v1/ping
```

**回應：**
```json
{"pong": true}
```

## 錯誤碼

| 狀態碼 | 說明 |
|--------|------|
| 200 | 成功 |
| 400 | 參數錯誤；模型名在本地未對映到內部模型（訊息為「無法識別的模型名: …」，**不帶** `INVALID_MODEL_ID`）；或上游判定該模型對當前帳號檔位不可用（上游 reason 為 `INVALID_MODEL_ID`，回給客戶端的訊息以 ``Model `<m>` is not available on any account in the pool.`` 開頭），此時會先換帳號，全部帳號都不支援才回傳；③**請求體超過上游長度上限**——上游 reason 碼 `CONTENT_LENGTH_EXCEEDS_THRESHOLD`,訊息為「Input is too long…」並說明該錯誤不會自癒(客戶端每輪重發完整歷史,下一輪只會更長),需縮短上下文或新開工作階段。**此類不重試、不誤傷帳號**(v0.7.12 前被誤判為瞬時錯誤,會跨帳號重試並給每個帳號記一次失敗)；④**訊息裡有工具呼叫卻沒有工具定義**——上游 reason 碼 `TOOL_CONFIG_MISSING`。正常情況下不該出現:中樞會從對話歷史把呼叫過的工具名補成最小規格再發出,這一檔是兜底,同樣不重試、不誤傷帳號  ⑤**上游版本不受支援**：全域設定錯誤，不重試、不換帳號、不計帳號失敗，以協定原生格式回傳。⑥**`profileArn` 缺失、無效或查不到**：只關乎目前帳號，不懲罰帳號，先換下一個帳號再試，全池都不行才以 400 回傳說明。 |
| 401 | 未認證（驗證閘已收口時：金鑰缺失、無效、已停用或已過期。協議閘的收口條件是設了 `apiKey` **或**已建立任何一條 API-KEY） |
| 402 | API-KEY 消費已達上限，體為 `{"type":"error","error":{"type":"billing_error","message":"api key spending limit exceeded"}}`。判定含在途預留（USD 單位 `1.0`／credits 單位約 `1.39`），故**剩餘額度不足一次預留時就開始拒**，並非真的花到滿 |
| 403 | 禁止 |
| 404 | 找不到（路徑不存在；或管理端點傳入了池中不存在的帳號 / key id） |
| 422 | 請求體反序列化失敗（欄位缺失或型別不符）。四個協議的對話端點與 `/v1/messages/count_tokens` 已自行接管拒收、改回各自形狀的 `400`；`422` 主要出現在 `/api/admin/*` 與 `/api/user/login` 這類直接用 `Json` 提取器的端點 |
| 429 | **上游**回報限流（事件流裡的 `ThrottlingException` 例外幀，或 `throttlingError` / `ThrottlingException` 錯誤事件）。本服務自己的 `MAX_RPM_PER_CREDENTIAL` **不會**回 `429`——超限的帳號只是暫時不參與選號，全部帳號都選不出來時回的是 `503` |
| 502 | 上游 Kiro 失敗 |
| 503 | 服務不可用（無可用帳號：全冷卻 / 停用 / 超 RPM） |

**錯誤回應格式（依協議而異）：**

Anthropic 形狀：
```json
{
  "type": "error",
  "error": {"type": "invalid_request_error", "message": "..."}
}
```

OpenAI / Responses 形狀：
```json
{
  "error": {"message": "...", "type": "invalid_request_error", "code": "..."}
}
```

Gemini 形狀：
```json
{
  "error": {"code": 400, "message": "...", "status": "INVALID_ARGUMENT"}
}
```

> **例外：** 只有進到協議 handler 的錯誤才隨協議變形。驗證閘擋下的 `401` 與 `402` 掛在四個協議合併之後的同一層中介軟體上，因此**一律**回 Anthropic 形狀的 `{"type":"error","error":{"type":"authentication_error"|"billing_error","message":"…"}}`——OpenAI / Gemini 客戶端在這兩個狀態碼上讀不到 `error.code` / `error.status`。`/api/user/*` 的 `401` 又是另一種形狀：`{"error":"…"}`。

## 速率限制

每帳號可設每分鐘請求上限（`MAX_RPM_PER_CREDENTIAL`，`0` = 無限）。超過上限的帳號暫時不參與選號，若當下無其他可用帳號則回傳 `503`：

```json
{
  "type": "error",
  "error": {
    "type": "overloaded_error",
    "message": "no available upstream account"
  }
}
```

（訊息字面量就是小寫的 `no available upstream account`。OpenAI / Responses 形狀為 `{"error":{"message":"no available upstream account","type":"overloaded_error","code":null}}`；Gemini 形狀為 `{"error":{"code":503,"message":"no available upstream account","status":"UNAVAILABLE"}}`。）

多帳號調度（`priority` 持續使用目前帳號 / `balanced` 加權輪詢）搭配失敗冷卻，會自動繞開冷卻中的帳號。

## 最佳實踐

1. **「先列再用」可以，但別把 `/models` 當白名單**：協議端點的 `/models` 現在回的是完整的 18 條目錄、三個協議一致，且每個 id 本地都認得，照著列出的 id 呼叫不會撞上「無法識別的模型名」。但它是寫死的目錄、**不依帳號訂閱檔位過濾**，上游仍可能判定該模型對當前帳號不可用而回 `400`（`INVALID_MODEL_ID`），請務必處理 `400`；要看帳號實際授權的動態並集請用 `GET /api/admin/models`。
2. **實現重試邏輯**：對於 5xx 錯誤實現指數退避重試；服務內部遇到 `429`、`5xx` 或網路錯誤時，會退避後換帳號重試，一次請求最多嘗試 3 個帳號；請求本身有錯不重試。
3. **監控使用統計**：定期檢查 `/api/admin/usage/daily` 與各帳號 `/balance`（5 分鐘快取）了解服務狀態。
4. **多帳號提升可用性**：在池中放入多條 Kiro 憑證，令牌到期會自動內存刷新並原子落盤，失敗時會換帳號重試。
5. **使用流式輸出**：對於長回應，使用 `stream: true` 改善使用者體驗（四種協議均支援）。

---

> 更多用法與部署見 [USAGE](USAGE.md)、[DEPLOY](DEPLOY.md)，或根 [README](../../README.md)。
