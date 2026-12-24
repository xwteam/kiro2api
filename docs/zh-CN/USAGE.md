# 使用指南

本文档详细说明如何使用 kiro2api 服务。

## Web 管理面板

### 访问面板

启动服务后，在浏览器中访问：

```
http://localhost:8080/admin
```

或使用服务器 IP：

```
http://服务器IP:8080/admin
```

### 登录

首次访问需要输入 `adminApiKey` 进行登录（未单独设置时回退使用 `apiKey`）。密钥在 `.env` 或 `config.json` 中配置，首次启动若为空会在日志中告警。

### 仪表盘

仪表盘显示服务的实时状态和概览信息。

#### 系统信息卡片

显示以下信息：
- **版本**：kiro2api 版本号
- **Rust 版本**：构建所用的 Rust 版本
- **操作系统**：服务器操作系统和内核版本
- **内存使用**：当前内存占用 / 总内存
- **CPU 使用率**：实时 CPU 使用百分比
- **进程 ID**：服务进程 ID
- **运行模式**：Docker 或直接运行
- **运行时间**：服务启动以来的实时计时

#### 二维码卡片

显示赞助二维码图片和文字配置，支持：
- 点击图片放大查看
- 实时拉取远程配置
- 修改无需重建容器

#### 账号状态总览

显示账号池的实时状态：
- 总账号数
- 活跃账号数
- 全局剩余积分
- 负载均衡策略
- 每个账号的状态、权重与请求计数

#### 检查更新

对比 GitHub Release，提示是否有新版本可用。

打开仪表盘时面板会**静默自动检查更新**。当 GitHub 上存在更新版本时，「检查更新」按钮会高亮为「更新到 vX」。点击后弹出「更新服务 vX」弹窗，在可滚动的框里展示**当前界面语言**对应的版本更新说明，并附上升级命令 `docker compose pull && docker compose up -d` 与一键复制按钮。弹窗只做提示/展示，**不会自动执行升级**。

### 账号管理（凭据）

#### 查看账号列表

显示所有已配置的 Kiro（CodeWhisperer）凭据及其状态：
- 账号 ID
- 标签
- 状态（健康度、是否冷却中）
- 权重与优先级
- 失败 / 限流计数
- 余额

#### 添加账号

kiro2api 支持三种交互式登录流，无需手动拼接凭据：

- **Builder ID**：设备码授权流
- **IAM Identity Center（SSO）**：授权码流
- **社交令牌**：直接导入社交登录凭据

也可以选择批量导入：每行一个 bearer / SSO token，或粘贴凭据数组 / `{accounts}` 对象。导入时 kiro2api 会**逐条添加**：每加一个账号，立即对它查一次余额（真实调用上游 `getUsageLimits`）以**验证账号存活**——存活的保留，失活的自动回滚删除并过滤掉。同时按 refresh token **去重**：账号池里已存在的直接跳过，绝不重复导入同一账号（否则两份凭据会争抢同一个轮换令牌，导致相互失效、白白消耗配额）。

导入弹窗会**实时展示逐条进度**：一条进度条 +「正在处理第 i/N 个账号」提示、成功 / 重复 / 失败的实时计数，以及一份逐账号状态列表——每行随处理进程实时更新（待处理 → 校验中 → 验证中 → 已验证并附该账号用量 / 重复 / 失败已排除）。验证通过的账号会**即时保存**，中途打断也能保留已成功的部分；导入过程中弹窗**无法关闭**。

#### 更新账号

选择账号可调整优先级 / 权重、启停、重置失败状态。修改立即生效并写入 `credentials.json`，无需重启服务。

#### 删除账号

选择账号，点击"删除"按钮确认删除。

> [!NOTE]
> 令牌到期无需手动更新：kiro2api 会自动内存刷新并原子落盘 `credentials.json`。只有真正的凭据失效才永久禁用；限流等瞬时失败冷却后自动恢复，额度耗尽或被上游停用的账号停止使用。

### 集成示例

设置页内置"集成示例"面板，按**协议 × 语言**组合生成可直接复制的代码片段（OpenAI / Anthropic / Gemini SDK 及 cURL），填好 `base_url` 与密钥即可使用。

### 实时日志

显示结构化日志，支持：
- **方向过滤**：查看最新日志或最早日志
- **文本搜索**：按关键词搜索日志
- **分页显示**：分页浏览记录
- **SSE 实时推送**：新日志实时滚动
- **快照下载**：导出 `.txt` 日志

> [!NOTE]
> 日志功能需 `logCapacity > 0`（默认 `5000`）。设为 `0` 时关闭日志捕获，日志端点返回 503。

### 使用统计

显示服务的使用统计信息：
- 每日维度用量汇总
- 单账号维度用量汇总（含客户端 IP 与账号标签）
- 失败 / 限流日志
- 实时 RPM 视图
- 按日下钻

### 模型测试

向任意可用模型发一条测试请求，直连中转并展示原始返回结果，便于验证某个账号/模型是否真正可用。

- 选择模型（可选指定端点），点击发送即可
- 请求用你已创建的某个 API-KEY 调用中转端点；**当尚未创建任何自定义 key 时，默认使用主 API-KEY（`adminApiKey` / `apiKey`）**，开箱即可测试
- 该 key 仅保存在浏览器本地（localStorage），只用于调用中转端点

### API Key 管理

集中管理发放给调用方的对外 API-KEY：

#### 添加 API Key

1. 点击"添加 Key"按钮
2. 设置消费上限 / 有效期（可选）
3. 设置标签（可选）
4. 点击保存

> [!NOTE]
> 消费上限与有效期在**四种协议前端**（Anthropic / OpenAI / OpenAI-Responses / Gemini）上统一计量并拦截：无论调用方走哪个端点，用量都记在同一个 key 上，超限或过期即被拒绝。

#### 用量与记录

- 查看或清零单个 key 的累计用量
- 按模型细分统计
- 浏览分页请求记录

#### 启用/禁用

点击 Key 行的开关按钮，可快速启用或禁用该 Key。

### 设置

可视化管理运行时配置，修改即时生效。

#### 负载均衡

- **负载均衡模式**：`priority`（持续使用当前账号，不可用时再切换，先选优先级数字小的）或 `balanced`（按 `weight` 加权轮询）
- 运行期切换，无需重启

#### 密钥轮换

- 运行期轮换 `apiKey` / `adminApiKey`，即时生效、无需重启
- 面板上这一栏的脱敏值来自 `GET /api/admin/config/auth-keys`（服务端就已经打码）

> [!WARNING]
> `GET /api/admin/server-info` 的 `masterApiKey` 是**完整明文、不打码**（面板拿全值是为了「复制」按钮，打码只发生在浏览器里）。**不要**把这个接口的响应贴进 issue、日志、截图或第三方工具——那等于直接泄露主 API Key。需要可安全外传的脱敏形态请改用 `GET /api/admin/config/auth-keys`。

### 主题切换

顶部控制栏点击主题按钮，在深色和浅色主题之间切换。

### 服务重启

顶部控制栏点击重启按钮，可一键重启服务。

重启与停机都走优雅退出：先停止接收新请求，再给在途请求一个**有上限的排空窗口（8 秒）**，到点即进入收尾流程。因此最后一次用量统计一定会落盘，不会被个别长连接拖住而丢账。

### 登出

顶部控制栏点击登出按钮，退出登录。

## 用户面板

除了管理面板，kiro2api 还内置面向 API-KEY 持有者的用户面板。

### 访问面板

把以下地址发给 key 持有者：

```
http://服务器IP:8080/user
```

### 登录

持有者用**自己的 API-KEY**（无需 admin 权限）登录。

### 功能

- 查看该 key 的额度与剩余量
- 按模型细分的累计用量
- 分页请求记录

由 `/api/user/*` 驱动，绝不暴露其它 key 或管理操作。

## 图片上传

kiro2api 支持多模态内容，包括图片输入。支持三种 API 格式的图片传输。

### OpenAI 格式

在 `messages` 数组中使用 `image_url` 类型。**只支持 Base64 Data URI**（`data:image/...;base64,...`）：

> [!IMPORTANT]
> **远程 http(s) 图片 URL 会被拒绝，不会被抓取。** 上游 Kiro 数据面只接受内联 base64，本服务遇到远程 URL 一律返回 `400`（`invalid_request_error`，体为「不支持远程图片 URL(…)；请把图片内联为 data: URL(base64)后再发送」），而不是静默丢图让模型答非所问。请在客户端先把图片下载并转成 base64 再发。
>
> 例外只在 OpenAI Responses 协议：`input_image` 里的非 `data:` URL 是**静默跳过**（不报错，但那张图不会进上游），同样不能指望服务端替你抓图。

**Base64 图片示例**：

```bash
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [
      {
        "role": "user",
        "content": [
          {"type": "text", "text": "这是什么"},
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

### Claude 格式

在 `content` 数组中使用 `image` 类型：

```bash
curl -X POST http://localhost:8080/v1/messages \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{
    "model": "claude-sonnet-4.5",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {"type": "text", "text": "这是什么"},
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

### Gemini 原生格式

在 `parts` 数组中使用 `inlineData`：

```bash
curl -X POST http://localhost:8080/v1beta/models/claude-sonnet-4.5:generateContent \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{
    "contents": [
      {
        "parts": [
          {"text": "这是什么"},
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

图片在四种协议间统一转换后进入 Anthropic 中枢母格式，再透传给 Kiro 后端。

## 支持的模型

### 模型可用性取决于订阅档位

kiro2api 的后端是 Kiro（CodeWhisperer）账号池，**可用模型取决于账号订阅档位**。注意协议侧的 `/v1/models`（以及 `/claude/v1/models`、`/v1beta/models`）返回同一份**内置模型目录**（目前 18 个模型），既不读账号池、也不按订阅档位过滤，因此**不能**用它来判定"实际可服务"。要看账号支持哪些模型，请用管理接口 `GET /api/admin/models`：它返回各账号上游模型的并集；并集为空时（没有账号刷新过或缓存全过期）先返回内置目录，后台会自动回填，稍后再查即可。

| 档位 | 通常可用模型 |
|---------|------|
| 免费档（KIRO FREE） | `claude-sonnet-4.5` |
| 更高档位 | 在 Sonnet 之外授权 opus / GPT 等更多模型 |

> [!IMPORTANT]
> 请求不支持的模型会明确返回 `400`（`INVALID_MODEL_ID`），而非静默失败。账号不支持所请求的模型时会换账号重试，全部不支持才返回 `400`，不影响账号状态。

### 模型名映射

- 客户端传入的模型名按**小写子串**匹配到 Kiro 内部模型，未匹配到返回 `400`
- 协议侧 `/models` 端点返回内置目录，不代表账号档位已授权；账号支持的模型见 `GET /api/admin/models`

## 第三方客户端接入

### ChatGPT-Next-Web

1. 部署 ChatGPT-Next-Web
2. 打开设置页面
3. 在"API 设置"中填入：
   - **API 地址**：`http://服务器IP:8080/v1`（或 `/openai/v1`）
   - **API Key**：`sk-你的API密钥`
4. 选择模型为 `claude-sonnet-4.5` 或其他可用模型
5. 开始对话

### LobeChat

1. 部署 LobeChat
2. 打开设置页面
3. 在"模型提供商"中选择"OpenAI"
4. 填入：
   - **API 地址**：`http://服务器IP:8080/v1`
   - **API Key**：`sk-你的API密钥`
5. 选择模型
6. 开始对话

### OpenCat

1. 打开 OpenCat 应用
2. 进入设置
3. 添加自定义 API 端点：
   - **API 地址**：`http://服务器IP:8080/v1`
   - **API Key**：`sk-你的API密钥`
4. 选择模型
5. 开始对话

### 通用 OpenAI 兼容客户端

任何支持自定义 API 端点的 OpenAI 兼容客户端都可以使用：

```python
from openai import OpenAI

client = OpenAI(
    api_key="sk-你的API密钥",
    base_url="http://服务器IP:8080/v1"
)

response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "Hello"}]
)
```

## 令牌自愈与容错

kiro2api 会自动刷新令牌，并按失败类型处理账号。

### 令牌自动刷新

- token 到期**自动内存刷新**，采用单飞协调，避免并发刷新级联 401
- 刷新成功后原子落盘 `credentials.json`
- 无需手动更新 accessToken

### 失败重试

- 遇到 `429`、`5xx` 或网络错误，退避后换账号重试，一次请求最多尝试 3 个账号
- 额度耗尽、账号不支持所请求的模型时直接换账号，不占用上述次数；请求本身有错则不重试，也不影响账号，直接把原因回给客户端

### 失败分类（body-aware）

服务按类别处置失败：

| 类别 | 处置 |
|------|------|
| 永久失效（真正的凭据失效） | 永久禁用账号 |
| 瞬时失败（`429`、`5xx`、网络错误） | 连续 3 次后冷却 90 秒，到点自动恢复 |
| 歧义鉴权（没有明确原因的 `401` / `403`） | 连续 2 次后停用，「重置」或重启后恢复；没有其他账号可选时也会自动重试 |
| 额度耗尽 | 恢复时刻之前不可选，到点自动恢复；处理请求时因此被停用的账号，还需「重置」或重启，或等到没有其他账号可选时自动重试 |
| 被上游停用 | 停用，只能用「重置」解除 |

只有真正的凭据失效才永久禁用，其他情况的恢复条件见上表。

## 多语言支持

Web 面板支持多种语言，点击顶部控制栏切换：
- 简体中文
- 繁體中文
- English
- 日本語
- 한국어

## 对话上下文

### 客户端自行维护历史

kiro2api **无服务端会话记忆**，请把完整对话历史随每次请求带上。客户端 SDK 会自动维护对话历史：

```python
messages = [
    {"role": "user", "content": "第一条消息"},
    {"role": "assistant", "content": "回复"},
    {"role": "user", "content": "第二条消息"}
]
```

### Responses 的 previous_response_id

OpenAI Responses 协议的 `previous_response_id` **不支持（会返回 400）**：本服务不保存服务端会话，请在 `input` / `messages` 中携带完整上下文。

## 流式和非流式请求

### 流式请求

设置 `stream: true` 获取实时流式响应：

```bash
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [{"role": "user", "content": "写一首诗"}],
    "stream": true
  }'
```

OpenAI Chat 流式返回 `chat.completion.chunk` 行并以 `data: [DONE]` 收尾；Anthropic / Gemini / Responses 各按自身协议输出（Responses 为命名事件 + 单调 `sequence_number`，无 `[DONE]`）。

> [!NOTE]
> 上游报错，或流传输中途被中断（连接断开、上游提前收尾）时，流会以该协议自身的错误事件收尾，**绝不会伪装成一次正常完成**，客户端可以据此判断本次输出不完整；**上游**命中自身输出预算或上下文耗尽时，则如实回报对应的截断原因（`stop_reason:"max_tokens"` / `finish_reason:"length"`、`model_context_window_exceeded`），而不是标成正常结束。注意这类截断由上游决定，**不受**你在请求里传的 `max_tokens` 控制——那个参数不下发（见 [API.md](API.md) 的生成参数说明）。

### 非流式请求

设置 `stream: false` 获取完整响应：

```bash
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{
    "model": "claude-sonnet-4.5",
    "messages": [{"role": "user", "content": "写一首诗"}],
    "stream": false
  }'
```

> [!NOTE]
> `stream: false` 时服务内部仍解码 AWS eventstream 事件流，收集完毕后一次性返回完整 JSON。

## 函数调用

支持四种协议的工具调用，且在协议间**真透传**（Anthropic `tool_use` / OpenAI `tool_calls` / Gemini `functionCall`），不做模拟：

```python
response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "北京今天天气怎么样"}],
    tools=[{
        "type": "function",
        "function": {
            "name": "get_weather",
            "description": "获取指定城市的天气",
            "parameters": {
                "type": "object",
                "properties": {
                    "city": {"type": "string", "description": "城市名称"}
                },
                "required": ["city"]
            }
        }
    }]
)
```

## 常见使用场景

### 场景 1：简单对话

```python
from openai import OpenAI

client = OpenAI(
    api_key="sk-你的API密钥",
    base_url="http://localhost:8080/v1"
)

response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "你好"}]
)

print(response.choices[0].message.content)
```

### 场景 2：流式对话

```python
for chunk in client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "写一个 Python 快速排序"}],
    stream=True
):
    if chunk.choices[0].delta.content:
        print(chunk.choices[0].delta.content, end="")
```

### 场景 3：多轮对话

```python
messages = []

# 第一轮
messages.append({"role": "user", "content": "什么是机器学习"})
response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=messages
)
messages.append({"role": "assistant", "content": response.choices[0].message.content})

# 第二轮
messages.append({"role": "user", "content": "能举个例子吗"})
response = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=messages
)
messages.append({"role": "assistant", "content": response.choices[0].message.content})

print(messages[-1]["content"])
```

### 场景 4：使用 Claude SDK

```python
import anthropic

client = anthropic.Anthropic(
    api_key="sk-你的API密钥",
    base_url="http://localhost:8080"
)

message = client.messages.create(
    model="claude-sonnet-4.5",
    max_tokens=1024,
    messages=[{"role": "user", "content": "Hello"}]
)

print(message.content[0].text)
```

### 场景 5：使用 Gemini SDK

```python
from google import genai

client = genai.Client(
    api_key="sk-你的API密钥",
    http_options={"base_url": "http://localhost:8080", "api_version": "v1beta"}
)

resp = client.models.generate_content(
    model="claude-sonnet-4.5",
    contents="Hello"
)

print(resp.text)
```

## 故障排查

### 请求返回 401

**原因**：API Key 无效或未提供

**解决**：
1. 检查 API Key 是否正确
2. 确保密钥走了鉴权闸接受的六条通道之一：请求头 `Authorization: Bearer sk-xxx`、`x-api-key: sk-xxx`、`x-goog-api-key: sk-xxx`，或 URL query `?api_key=sk-xxx`、`?token=sk-xxx`、`?key=sk-xxx`（优先级即此顺序，取第一条命中的）
3. 检查 API Key 是否在 `.env` 或 `config.json` 中正确配置

### 请求返回 400（INVALID_MODEL_ID）

**原因**：请求的模型不在当前账号订阅档位授权范围内

**解决**：
1. 用管理接口 `GET /api/admin/models` 查询各账号上游模型的并集（协议侧 `GET /v1/models` 返回内置目录，不反映档位）。注意**并集为空时返回的也是内置目录**，同样不反映档位授权——以实际请求的返回为准
2. 免费档（KIRO FREE）通常只授权 `claude-sonnet-4.5`
3. 需要 opus / GPT 等更高档模型时，升级账号订阅

### 所有账号不可用

**原因**：账号在冷却、已停用或凭据失效

**解决**：
1. 打开管理面板查看账号状态；冷却到点自动恢复，额度耗尽或被上游停用的账号可「重置」
2. 令牌到期会自动内存刷新并原子落盘，一般无需干预
3. 若真正凭据失效被永久禁用，通过三种交互式登录流重新纳入账号

### 响应缓慢

**原因**：
1. 网络延迟（需能访问 `*.kiro.dev` 和 `*.amazonaws.com`）
2. 账号被限流进入冷却
3. 服务器资源不足

**解决**：
1. 增加账号数量
2. 调整 `MAX_RPM_PER_CREDENTIAL` 与负载均衡策略
3. 增加服务器资源

### 对话上下文丢失

**原因**：本服务无服务端会话记忆，未在请求中携带完整历史

**解决**：
1. 在客户端维护完整的 `messages` 历史并随每次请求带上
2. OpenAI Responses 的 `previous_response_id` 不支持（会 400），请改带完整上下文

## 获取帮助

- 查看 [DEPLOY.md](DEPLOY.md) 了解部署方法
- 查看 [API.md](API.md) 了解 API 文档
- 查看 [README.md](../../README.md) 了解项目概况
- 提交 Issue：[GitHub Issues](https://github.com/xwteam/kiro2api/issues)
