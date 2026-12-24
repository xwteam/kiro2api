<div align="center">

<img src="../logo.png" width="128" height="128" alt="kiro2api">

<h1>kiro2api</h1>
<h3>多协议 AI 中转 · Kiro 后端</h3>
<p>一套代码同时兼容 OpenAI / Anthropic / OpenAI-Responses / Gemini 四大 AI SDK，由 Kiro（CodeWhisperer）后端统一提供 Claude 系模型，纯异步 Rust 架构，Docker 快速部署。</p>

<p>
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/axum-0.8-000000?style=flat-square&logo=rust&logoColor=white" alt="axum">
  <img src="https://img.shields.io/badge/tokio-async-4E9A06?style=flat-square&logo=rust&logoColor=white" alt="tokio">
  <img src="https://img.shields.io/badge/Docker-20.10+-2496ED?style=flat-square&logo=docker&logoColor=white" alt="Docker">
  <img src="https://img.shields.io/badge/arch-amd64%20%7C%20arm64-4285F4?style=flat-square&logo=linux&logoColor=white" alt="Arch">
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License">
  <img src="https://img.shields.io/badge/version-v0.23.3-success?style=flat-square" alt="Version">
</p>

<p>
  <a href="#-最近更新">最近更新</a> &bull;
  <a href="#-核心功能">核心功能</a> &bull;
  <a href="#-系统要求">系统要求</a> &bull;
  <a href="#-快速部署">快速部署</a> &bull;
  <a href="#-接入示例">接入示例</a> &bull;
  <a href="#-api-端点">API 端点</a> &bull;
  <a href="#-配置说明">配置说明</a> &bull;
  <a href="#-注意事项">注意事项</a> &bull;
  <a href="#-开发路线">开发路线</a>
</p>

<p>
  📖 文档语言：简体中文 | <a href="../zh-TW/README.md">繁體中文</a> | <a href="../en/README.md">English</a> | <a href="../ja/README.md">日本語</a> | <a href="../ko/README.md">한국어</a>
</p>

<br>

<a href="https://github.com/xwteam/kiro2api/issues"><img src="https://img.shields.io/github/issues/xwteam/kiro2api?style=flat-square" alt="Issues"></a>
<a href="https://github.com/xwteam/kiro2api/stargazers"><img src="https://img.shields.io/github/stars/xwteam/kiro2api?style=flat-square" alt="Stars"></a>

</div>

---

> [!NOTE]
> 本项目仅供研究和学习用途，请合理使用，不要用于任何商业目的。

> [!WARNING]
> 本项目与 Amazon / AWS / Kiro 无任何关联或授权关系。项目把 Kiro（CodeWhisperer）后端封装为多协议兼容 API，可能不符合相关服务条款。使用风险自负，作者不对任何账号处罚或数据丢失承担责任。

> [!TIP]
> 后端为 Kiro（CodeWhisperer）账号池。**可用模型取决于账号订阅档位**：免费档（KIRO FREE）通常只授权 `claude-sonnet-4.5`，opus/GPT 等需更高档位，可获得更完整的模型访问权限。

> [!IMPORTANT]
> `apiKey`/`API_KEY` 为空时，协议端点**开放访问**（启动会告警），对外部署务必设置。管理接口 `/api/admin/*` 只有在配置了 `adminApiKey`（缺省回退 `apiKey`）之后才受保护——**两个 key 都不配时管理接口和面板一样是开放的**，任何人都能增删凭据、改鉴权密钥；`/admin`、`/user` 面板本体则始终不鉴权。部署到公网必须设置 `ADMIN_API_KEY`。容器镜像已内置 `HOST=0.0.0.0`；裸机部署请勿轻易把 `HOST` 改成 `0.0.0.0`。请求不支持的模型会明确返回 `400`（`INVALID_MODEL_ID`），而非静默失败。

---

## 📝 最近更新

> 下表只列**最近 10 次**更新;完整更新日志请查看 [CHANGELOG.md](../../CHANGELOG.md)。

| 日期 | 更新内容 |
|------|----------|
| 2026-12-24 | v0.23.3 - 🛠️ **修复一批小问题**。限流日志不再漏记 429;额度耗尽的账号重启后不再显示为健康;批量导入会使用写明的优先级和权重;联网搜索支持流式返回;新增已存在的账号会说明没有保存;代理认证可以单独清除;用量弹窗跟随界面语言。 |
| 2026-12-24 | v0.23.2 - 🛠️ **修复编辑账号时改代理不生效**。改完立即生效并保存;编辑框能看到当前代理,也能清除;无法使用的代理地址会直接提示,不再显示保存成功。 |
| 2026-12-24 | v0.23.1 - 🛠️ **修正管理面板的 Gemini 接入示例**。旧示例照抄会返回 404;现在地址只填到端口,接口版本单独指定为 `v1beta`。同时精简源码注释,其余行为不变。 |
| 2026-12-12 | v0.23.0 - 🎯 **默认 Kiro CLI 版本更新到 3.10.2**。默认 `kiroCliVersion` `3.3.0` → `3.10.2`,其余行为不变。对话/模型列表/余额/联网搜索均已验证可用。CLI 端点仍为可选项,默认仍 ide-runtime。 |
| 2026-12-12 | v0.22.0 - 🎯 **默认 Kiro IDE 版本更新到 1.7.25**。默认 `kiroVersion` `1.4.178` → `1.7.25`、内置 agent 运行时(KAS) `0.66.102-hotfix.1` → `0.66.164`,其余行为不变。对话/模型列表/余额/联网搜索均已验证可用。 |
| 2026-11-15 | v0.21.0 - 🎯 **新增「IDE 新地址」端点并设为默认**。上游旧地址已停用,现改走新服务 `runtime`/`management.kiro.dev`;`upstreamEndpoint` 现为 `ide`(旧地址兜底)/`ide-runtime`(默认)/`cli`。对话/模型列表/余额/联网搜索均已验证可用;升级后未显式配置的部署自动从已停用的旧地址切到新服务。 |
| 2026-11-15 | v0.20.0 - 🛠️ **旧客户端版本已被上游停用，必须升级至本版本**。① 默认 IDE 版本改为 1.4.178；若配置中显式设置 `kiroVersion` 为 `0.11.107`，请修改或删除。② 自动补齐并保存 `profileArn`；版本被停用、profile 配置错误都不罚账号，profile 有问题的账号会换号再试。③ 可选 CLI 端点，管理面板支持查询官方版本和修改客户端身份，重启生效。 |
| 2026-11-06 | v0.19.0 - 🛠️ **修正流式账号状态与用量记录，统一开局换号**。① 流正常结束才记成功，中途出错只记失败，客户端断开不影响账号状态。② 四种协议预读只认内容，计量后报错或半帧断开也换号；全号开局被拒时返回非 200。③ 无输出且无上游计量的失败不写用量；有消耗的失败标记 `failed: true`，客户端断开已有消耗时记录为 `false`；汇总按失败状态去重。 |
| 2026-11-06 | v0.18.1 - 🛠️ **普通错误事件不再冒充成功；账号令牌保存正确**。① 上游错误事件与异常帧统一处理，四种协议返回错误，限流信号进入账号池。② IAM Identity Center / Builder ID 登录和刷新一律保存 `accessToken`，已有凭据下次刷新自动修正，无需迁移。 |
| 2026-11-06 | v0.18.0 - 🛡️ **上游拒答不再伪装成空的正常回答**。流式与非流式响应都按四种协议各自的方式标记拒答，已经输出的正文会保留。客户端应检查结束原因，不要执行被拒那一轮的工具调用。 |
| 2026-08-19 | v0.17.2 - 📄 **仅文档修正,代码与 v0.17.1 完全一致,无需重新部署**。①多语言 README 的「最近更新」有 9 行是错的语言(繁体拿到简体、日韩拿到英文),成因是拿两份文案去套六个文件、没有逐语言写,现已逐行核对全部 60 行;②5 份 API.md 缺版本契约——v0.15.0 在日/韩/繁三份里根本不存在,而那一版正是服务端内置搜索真正接上(新增 `server_tool_use`/`web_search_tool_result`),这三种语言的读者完全看不到,v0.16.0 则是五份全缺,现已齐全;③补上 v0.17 的契约文本并扫掉残留旧版本号 |
| 2026-08-11 | v0.17.1 - 🩹 **修 v0.17.0 引入的回归**:三个协议(OpenAI/Gemini/Responses)的流式出口会**吞掉结尾一小截内容**。上一版给它们补思考剥离时只接了切分器的"喂数据"、没接"流末吐净"——切分器为兜住跨块的半截 `<thinking` 会扣留结尾几个字节,靠流末一次 flush 吐出,少了这步,响应结尾只要出现一个 `<`(代码里的 `<div`、`<Component` 极常见)那一截就永远丢了。原生 Anthropic 出口一直是对的,这三个是新接时漏的 |
| 2026-08-10 | v0.17.0 - 🎯 **专查一件事:每处修复是不是真的落到了全部调用点**——公共函数改好了、某个调用点没用它,或者某个文件留了一份**同名私有实现**把共享实现遮蔽掉,于是全仓搜索时看着像"已统一"。这一轮找出 26 处、修完再复核又抓出 6 处只做了一半,一并修掉。重点:①**上游回 200 但流里带 exception 被记成成功**:成败在拿到 200 那一刻就落了,坏号永不被降权、也不换号重试,用户直接吃失败;②**旧启停接口改了池不落盘、正常停机(docker stop)根本不刷盘**——容器每重启一次就把配额/停用/machineId 这些结论忘光,再拿用户额度重学一遍;③令牌续期用了另一套可用性判据,少了"配额耗尽"那档,已被拒的账号仍在按点刷令牌;④**超长工具名还原只落在四条流式出口的一条**,另三个协议的客户端会收到自己没声明过的工具名。新增:三个协议可开 extended thinking(响应方向同步剥离思考,只开不切会混进正文)、带会话标识、Gemini 流式保活、CORS、`KIRO_API_KEY` 环境变量 |
| 2026-08-10 | v0.16.0 - 🔍 **又跑了一轮独立复核,找出 6 处——好几处是此前的修复只落了一半**。①请求编号的格式修复**只落了 3/5 个调用点**:balance 与 models_cache 各自私有一份同名旧生成器被局部遮蔽,搜索时看着像"已统一";②**登录流缺少请求头**,且与刷新链路不统一,现共用同一份;③**region 三条链路各算各的**(数据面按 profileArn、余额/模型用裸 cred.region)→ 余额恒查不出;④history 里的工具名没走缩短,与 tools 列表的短名对不上;⑤**改优先级不触发重新选号**,粘滞档下等于没改;⑥**全池被判停后无自愈**——上游抖一阵把所有号判停,池子就此彻底不可用直到有人重启。另:README 更新历史只留最近 10 条,完整看 CHANGELOG |
| 2026-08-10 | v0.15.0 - 🔁 **额度耗尽的账号不再每次重启都要重新学一遍**(用户直接问到:"额度用完的号不是已经禁用了吗,为什么还会请求到已禁用的账号?")。是禁用了,但只在**内存**里——v0.10.2 为免一次抖动把账号永久写死,让运行期停用不落盘;而配额恰恰是**有明确恢复时刻**的那类。于是每次发版重启就把"谁没额度"忘光,再拿**用户的请求**去重新发现(实测前 2 次 502、第 3 次才成)→ 现按恢复时刻落盘,重启仍记得、到点自动回池;恢复时刻优先取上游 `nextResetAt`,没有才按下月一号估。另:**服务端内置搜索 `web_search` 真正接上了** —— 此前只是"容忍"这个工具声明(不再 400),但从不真的搜索,模型照常回段文本、客户端以为搜过了。现在这类请求在进数据面前被截住,调上游 `/mcp` 端点拿结果再合成 `server_tool_use` + `web_search_tool_result` |

---

## 🌟 核心功能

> 📖 详细使用文档：[USAGE.md](USAGE.md)

### 🔌 四协议前端，一套后端

- 一个服务同时提供 **OpenAI Chat**、**Anthropic Messages**、**OpenAI Responses**、**Gemini 原生** 四种 SDK 格式
- 内部以 **Anthropic Messages 为中枢母格式**，其余协议双向转换后复用同一条中转内核
- 每个协议都支持**流式（SSE）**、**函数调用（工具）真透传**、**图片输入（多模态）**
- **双前缀挂载**：每协议同时挂标准裸前缀与显式厂商前缀（`/openai/v1`、`/claude/v1`、`/gemini/v1beta`），主流 SDK 填 `base_url` 即插即用

### 🔐 安全与认证

- 六条通道任选其一，按 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > `?api_key=` > `?token=` > `?key=` 的优先级取第一条命中的；常量时间比较，失败即 `401`
- `adminApiKey`（缺省回退 `apiKey`）保护 `/api/admin/*`，两者都未配置时该闸为开放模式；持有者用自己的 **API-KEY** 访问 `/api/user/*`
- `/health`、`/v1/ping` 等探活端点不鉴权

### 🔄 账号池与令牌自愈

- **多账号调度**：`priority`（默认，持续使用当前账号，不可用时再切换，先选优先级数字小的）与 `balanced`（按 `weight` 加权轮询）两种策略，可在管理面板运行期切换
- 每账号独立 RPM 限流；失败按类别（永久失效 / 歧义鉴权 / 额度耗尽 / 瞬时）分别处置
- token 到期**自动内存刷新**（单飞协调，避免并发刷新级联 401），刷新成功原子落盘 `credentials.json`
- 支持 Builder ID 设备码 / IAM SSO 授权码 / 社交令牌三种登录流，凭据可 drop-in 现有 Kiro 数据

### 🔀 失败重试

- 遇到 `429`、`5xx` 或网络错误，退避后换账号重试，一次请求最多尝试 3 个账号
- 额度耗尽、账号不支持所请求的模型时直接换账号，不占用上述次数；请求本身有错则不重试，也不影响账号，直接把原因回给客户端
- body-aware 失败分类：只有真正的凭据失效才永久禁用；限流等瞬时失败冷却后自动恢复，额度耗尽或被上游停用的账号停止使用

### 🖥 Web 管理面板

- 内置静态管理台（`/admin`），凭 `adminApiKey` 登录，`/api/admin/*` 富接口驱动
- **仪表盘**：运行时间实时计时、全局剩余积分、系统信息（版本/Rust/OS/内存/CPU/PID/运行模式）、赞助二维码卡（实时拉取远程配置）、**检查更新**（GitHub Release 比对，弹窗展示当前语言的版本更新说明 + 可一键复制的升级命令）
- **账号管理**：增删改查、三种交互式登录、批量导入（逐条验活 + 去重）、优先级/权重、余额查询
- **模型测试**：从面板向任意模型发一条测试请求验证连通性；未创建自定义 key 时默认用主 API-KEY
- **API-KEY 管理**：发放/禁用/改标签、消费上限与有效期（在四种协议前端统一计量并拦截）、按 key 用量与分页记录
- **用量统计**：每日/账号维度、含客户端 IP 与账号标签、按日下钻
- **实时日志**：结构化表格 + 方向过滤 + 搜索 + 分页 + SSE 实时推送 + 下载
- **设置**：运行期切负载均衡/鉴权密钥、集成示例（协议×语言可复制片段）、**一键重启服务**
- 顶部控制栏：运行状态徽章、GitHub、重启、深浅色主题、5 语言切换

### 👤 用户面板

- 内置用户台（`/user`），持有者用自己的 **API-KEY** 登录（无需 admin 权限）
- 查看该 key 的额度、累计用量与分页记录，由 `/api/user/*` 驱动

### 🧭 模型名映射

- 客户端传入的模型名按**小写子串**匹配到 Kiro 内部模型（未匹配到 → `400`）
- 三个协议的 `/models` 端点返回同一份**内置模型目录**（目前 18 个模型，顺序一致），不读账号池、不按订阅档位过滤。账号档位未授权的模型也会列出，请求时返回 `400`（`INVALID_MODEL_ID`）。`GET /api/admin/models` 返回各账号上游模型的并集，为空时才用这份内置目录

### ⚡ 高性能架构

- 基于 **Rust + axum 0.8 + tokio**，全链路异步非阻塞
- AWS eventstream 帧解码、账号池串行占锁最小临界区、网络发出即释放
- 强类型 serde 校验，每种协议独立适配器模块
- 多阶段 Docker 构建、非 root 运行（gosu）、多架构镜像、健康检查

---

## 📋 系统要求

| 依赖 | 版本 | 说明 |
|------|------|------|
| Rust | 2024 edition | 仅从源码构建时需要；Docker 部署无需本地安装 |
| Docker | 20.10+ | 推荐使用 Docker 部署 |
| Kiro 账号 | — | 需有效的 Kiro（CodeWhisperer）凭据（Builder ID / IdC / 社交登录） |
| 架构 | amd64 / arm64 | 官方镜像多架构，二选一自动匹配 |

> [!TIP]
> 使用 Docker 部署无需本地安装 Rust 环境，只需 Docker 和有效的 Kiro 凭据即可。

---

## ⚡ 快速部署

> 📖 详细部署文档：[DEPLOY.md](DEPLOY.md)

> **前置条件**：你需要一份有效的 Kiro（CodeWhisperer）账号凭据。

### 1. 获取 Kiro 凭据

从你的 Kiro 客户端 / 已有 Kiro 凭据中导出以下字段，或使用管理面板的三种交互式登录（Builder ID 设备码 / IAM SSO 授权码 / 社交令牌）现场获取：

| 字段 | 说明 |
|------|------|
| `accessToken` / `refreshToken` | 访问令牌与刷新令牌（到期自动刷新） |
| `expiresAt` | 令牌过期时间（RFC3339） |
| `authMethod` | `social`（带 `profileArn`）或 `idc`（带 `clientId`/`clientSecret`） |
| `machineId` | 机器标识（社交登录凭据附带） |

> [!TIP]
> 三种登录流均可在管理面板「账号管理」页交互式完成，无需手工拼装凭据。

### 2. Docker 部署

```bash
# 克隆仓库
git clone https://github.com/xwteam/kiro2api.git
cd kiro2api

# 创建环境变量文件
cp .env.example .env
```

编辑 `.env`，至少填一个对外调用密钥 `API_KEY`：

```env
API_KEY=sk-你的对外调用密钥
# 管理端独立密钥；公网部署必填（不设则 /api/admin/* 回退用 API_KEY 鉴权，两者都不设即开放）。
# 不需要就把整行注释掉——写成空值会覆盖 config.json 里已配的密钥。
ADMIN_API_KEY=sk-你的管理端密钥
```

> [!IMPORTANT]
> 注意事项：
> - `API_KEY` 留空时协议端点开放访问（启动会告警），对外部署务必设置
> - `ADMIN_API_KEY` 与 `API_KEY` 都留空时 `/api/admin/*` 也是开放的，公网部署必须设置
> - 值不需要加引号，不要有多余的空格或换行
> - 裸机部署请勿轻易把 `HOST` 改成 `0.0.0.0`（面板本体尚未接鉴权）

把 Kiro 账号凭据放到 `data/credentials.json`（数组，可直接 drop-in 现有 Kiro 凭据）：

```json
[
  {
    "id": 12345,
    "accessToken": "...",
    "refreshToken": "...",
    "expiresAt": "2026-07-25T12:00:00Z",
    "authMethod": "social",
    "profileArn": "arn:aws:codewhisperer:us-east-1:...:profile/...",
    "machineId": "..."
  }
]
```

启动服务：

```bash
mkdir -p data
docker compose up -d
```

查看日志确认启动成功：

```bash
docker compose logs -f
# 看到账号池就绪、监听端口即表示启动成功
```

### 多账号配置（可选）

`credentials.json` 是一个数组，追加多个对象即启用多账号调度。每账号可带 `weight`（配合 `balanced` 策略加权）与标签；负载均衡策略由 `LOAD_BALANCING_MODE`（`priority` / `balanced`）控制，也可在管理面板运行期切换。

> [!TIP]
> 单账号即可跑通；追加账号后自动启用多账号调度，单账号被限流或额度耗尽时自动切到下一个可用账号。

### 令牌自愈

kiro2api 内置令牌自愈机制：token 到期**自动内存刷新**（单飞协调，避免并发刷新级联 401），刷新成功原子落盘 `credentials.json`，无需重启服务。只有真正的凭据失效才永久禁用；限流等瞬时失败冷却后自动恢复，额度耗尽或被上游停用的账号停止使用。

> [!NOTE]
> 遇到 `429`、`5xx` 或网络错误，退避后换账号重试；请求本身有错则不重试，也不影响账号。

### 3. 验证

```bash
# 健康检查
curl http://localhost:8080/health
# {"service":"kiro2api","status":"ok","version":"0.23.3"}

# 查看内置模型目录（不代表账号档位已授权）
curl http://localhost:8080/v1/models \
  -H "Authorization: Bearer sk-你的API密钥"

# 发送测试请求
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"你好"}]}'
```

看到 AI 回复的文字即部署成功。如果返回 401，请检查 API Key 是否正确。

---

## 🧪 接入示例

> [!NOTE]
> 所有 API 请求都需要携带 API Key。鉴权闸接受六条通道，按 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > `?api_key=` > `?token=` > `?key=` 的优先级取第一条命中的：
> - `Authorization: Bearer sk-xxx`（推荐，兼容 OpenAI/Anthropic SDK）
> - `x-api-key: sk-xxx`
> - `x-goog-api-key: sk-xxx`（Gemini 官方 SDK 默认走它）
> - URL query：`?api_key=sk-xxx`、`?token=sk-xxx` 或 `?key=sk-xxx`（无法设请求头的场景，如浏览器 `EventSource`）
>
> base URL 用**标准裸前缀**：OpenAI = `{host}/v1`，Anthropic = `{host}`（SDK 自动补 `/v1/messages`），Gemini = `{host}` 并把接口版本指定为 `v1beta`（见下方示例）。也可用显式厂商前缀 `/openai/v1`、`/claude/v1`、`/gemini/v1beta`。

<details>
<summary><b>OpenAI SDK（Python）</b></summary>

```python
from openai import OpenAI

client = OpenAI(
    base_url="http://localhost:8080/v1",
    api_key="sk-你的API密钥",
)

resp = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "Hello"}],
)
print(resp.choices[0].message.content)
```

</details>

<details>
<summary><b>Anthropic SDK（Python）</b></summary>

```python
import anthropic

client = anthropic.Anthropic(
    base_url="http://localhost:8080",
    api_key="sk-你的API密钥",
)

msg = client.messages.create(
    model="claude-sonnet-4.5",
    max_tokens=1024,
    messages=[{"role": "user", "content": "Hello"}],
)
print(msg.content[0].text)
```

</details>

<details>
<summary><b>Gemini SDK（Python）</b></summary>

```python
from google import genai

client = genai.Client(
    api_key="sk-你的API密钥",
    http_options={"base_url": "http://localhost:8080", "api_version": "v1beta"},
)

resp = client.models.generate_content(
    model="claude-sonnet-4.5",
    contents="Hello",
)
print(resp.text)
```

</details>

<details>
<summary><b>cURL</b></summary>

```bash
# 非流式请求
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"Hi"}]}'

# 流式请求
curl -X POST http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer sk-你的API密钥" \
  -d '{"model":"claude-sonnet-4.5","messages":[{"role":"user","content":"Hi"}],"stream":true}'
```

</details>

<details>
<summary><b>函数调用（工具）</b></summary>

```python
resp = client.chat.completions.create(
    model="claude-sonnet-4.5",
    messages=[{"role": "user", "content": "北京今天天气怎么样"}],
    tools=[{
        "type": "function",
        "function": {
            "name": "get_weather",
            "description": "获取指定城市的天气",
            "parameters": {
                "type": "object",
                "properties": {"city": {"type": "string"}},
                "required": ["city"]
            }
        }
    }]
)
```

> 工具调用在四种协议间**真透传**（Anthropic `tool_use` / OpenAI `tool_calls` / Gemini `functionCall`），不做模拟。

</details>

---

## 📡 API 端点

> 📖 详细 API 文档：[API.md](API.md)

> **双前缀并存**：每协议同时提供「标准裸路径」和「显式厂商前缀路径」。裸路径让官方 SDK 填 `base_url` 时无需加后缀，开箱即用；厂商前缀用于四家明确区分。

### OpenAI 兼容（`/v1` 或 `/openai/v1`）

| 方法 | 端点 | 功能 |
|------|------|------|
| GET | `/models` | 模型列表（内置目录，不按账号订阅档位过滤） |
| POST | `/chat/completions` | 对话补全（流式返回 `chat.completion.chunk` + `[DONE]`，含工具/图片） |

### OpenAI Responses（`/v1/responses` 或 `/openai/v1/responses`）

| 方法 | 端点 | 功能 |
|------|------|------|
| POST | `/responses` | Responses API（流式为命名事件 + 单调 `sequence_number`，无 `[DONE]`；`previous_response_id` 返回 400） |

### Anthropic 兼容（`/v1` 对话入口；`/claude/v1` 显式前缀）

| 方法 | 端点 | 功能 |
|------|------|------|
| POST | `/v1/messages` | Messages（流式/工具/图片） |
| POST | `/v1/messages/count_tokens` | token 估算 |
| GET | `/claude/v1/models` | 模型列表（Anthropic 形状，内置目录，不按账号订阅档位过滤；避开与 OpenAI `/v1/models` 冲突） |
| POST | `/claude/v1/messages` · `.../count_tokens` | 显式前缀变体 |

### Gemini 原生（`/v1beta` 或 `/gemini/v1beta`）

| 方法 | 端点 | 功能 |
|------|------|------|
| GET | `/models` | 模型列表（内置目录，不按账号订阅档位过滤） |
| POST | `/models/{m}:generateContent` | 内容生成（非流式） |
| POST | `/models/{m}:streamGenerateContent` | 流式生成（`?alt=sse`，camelCase） |

### 管理 / 用户 / 运维

| 方法 | 端点 | 功能 |
|------|------|------|
| GET | `/admin` · `/api/admin/*` | 管理面板 + 管理接口（凭 `adminApiKey`，未配置任何 key 时开放：凭据 CRUD / 登录 / API-KEY / 用量 / 日志 / 余额 / 设置 / 检查更新 / 重启） |
| GET | `/user` · `/api/user/*` | 用户面板 + 接口（凭自身 API-KEY） |
| GET | `/health` · `/v1/ping` | 探活（不鉴权） |

> URL 里的 `localhost:8080` 只是示例；端口由 `PORT`/`config.json` 配置，按你的部署替换。
>
> 密钥可走鉴权闸接受的任意通道，优先级为 `Authorization: Bearer` > `x-api-key` > `x-goog-api-key` > query（`?api_key=` > `?token=` > `?key=`）。Gemini 原生的 `x-goog-api-key` 与 `?key=` 同样被接受，官方 `google-genai` SDK 只换 `base_url` 就能用；要换的是**值**——一律传本服务的 API-KEY，不是真的 Google/OpenAI 厂商密钥。

---

## ⚙ 配置说明

优先级：**命令行参数 > 环境变量 > `config.json` > 内置默认**。命令行只有两个参数：`-c/--config`（配置文件路径）与 `--credentials`（凭据文件路径，不给则由 `CREDENTIALS_PATH`/`config.json`/默认值决定）。挂载卷 `./data` 存放 `config.json`、`credentials.json`、日志与运行态。

> 凭据路径同时决定用量统计（`stats/`）、API-KEY 存储（`api_keys.json`）与余额缓存的落盘目录——它们都取 `credentials.json` 的父目录。内置默认值解析在 `-c` 指定的配置文件所在目录下，容器以 `-c /app/data/config.json` 启动，因此默认落点就是 `/app/data/credentials.json`，这些数据默认就落在挂载卷里；自定义路径时请一并指向挂载卷，否则容器重建即丢。

**环境变量**（见 `.env.example`）：

| 变量 | 必填 | 默认值 | 说明 |
|------|------|--------|------|
| `API_KEY` | ✅ | — | 对外调用密钥（留空则协议端点开放访问，启动告警） |
| `ADMIN_API_KEY` | ❌ | 回退 `API_KEY` | 管理端独立鉴权 key；与 `API_KEY` 都不设时 `/api/admin/*` 开放，公网部署必填 |
| `HOST` | ❌ | `127.0.0.1`（镜像内置 `0.0.0.0`） | 监听地址 |
| `PORT` | ❌ | `8080` | 服务端口（compose 的端口映射与健康检查都跟随该值） |
| `REGION` | ❌ | `us-east-1` | 默认 AWS region（账号 `profileArn` 内的 region 优先） |
| `LOAD_BALANCING_MODE` | ❌ | `priority` | 负载均衡：`priority`（持续使用当前账号，不可用时再切换，先选优先级数字小的）/ `balanced`（按 weight 加权轮询） |
| `MAX_RPM_PER_CREDENTIAL` | ❌ | `0` | 每账号每分钟请求上限，`0` = 无限 |
| `CREDENTIALS_PATH` | ❌ | `credentials.json`，解析在 `-c` 配置文件所在目录（容器内即 `/app/data/credentials.json`） | 凭据文件路径；被命令行 `--credentials` 覆盖 |
| `KIRO_API_KEY` | ❌ | 无 | 用一个 Kiro API Key（`ksk_` 开头）直接起服务：启动时并入账号池并落盘，同名 key 不重复导入。挂载卷里没有凭据文件时靠它就能跑 |

**`data/config.json`**（camelCase，均可选；`logCapacity` 仅在此配置）：

```json
{
  "host": "0.0.0.0",
  "port": 8080,
  "region": "us-east-1",
  "apiKey": "sk-你的对外调用密钥",
  "adminApiKey": "可选,管理端",
  "credentialsPath": "/app/data/credentials.json",
  "loadBalancingMode": "priority",
  "maxRpmPerCredential": 0,
  "logCapacity": 5000,
  "kiroVersion": "1.7.25",
  "upstreamEndpoint": "ide-runtime",
  "kiroCliVersion": "3.10.2",
  "systemVersion": "win32#10.0.22631",
  "nodeVersion": "24.22.1"
}
```

`upstreamEndpoint` 可设为 `ide-runtime`（默认）、`cli` 或 `ide`（旧地址，已被上游停用，仅作兜底）；`kiroCliVersion` 默认 `3.10.2`。凭据文件可选 `provider`（`social`、`builder_id`、`idc`、`api_key`）、`profileArn` 和账号级 `endpoint`（取值同上，覆盖全局设置）。

- `logCapacity`：实时日志环形缓冲条数，`>0` 启用日志捕获（管理面板日志页回放/SSE），`0` 关闭（日志端点返回 503）；默认 `5000`。
- `kiroVersion`/`systemVersion`/`nodeVersion`：请求上游时使用的客户端版本号，从配置注入。

---

## ⚠ 注意事项

1. **对外部署务必设置 `API_KEY` 与 `ADMIN_API_KEY`**：`API_KEY` 留空时协议端点开放访问（启动会告警）；`adminApiKey`/`apiKey` 都不配时 `/api/admin/*` 同样开放，凭据、API-KEY、鉴权设置都能被任意改写。`/admin`、`/user` 面板本体始终不鉴权（真正的闸在其 `/api/**` 接口上）；裸机部署慎改 `HOST=0.0.0.0`。

2. **可用模型取决于账号订阅档位**：免费档（KIRO FREE）通常只授权 `claude-sonnet-4.5`；账号不支持所请求的模型时会换账号重试，全部不支持才返回 `400`，不影响账号状态。

3. **令牌自愈**：token 到期自动内存刷新并原子落盘 `credentials.json`。只有真正的凭据失效才永久禁用；限流等瞬时失败冷却后自动恢复，额度耗尽或被上游停用的账号停止使用。

4. **流式输出**：四种协议均支持流式；`stream:false` 时服务内部仍解码事件流，收集完毕后一次性返回完整 JSON。上游报错或流传输中途中断时，流会以该协议自身的错误事件收尾，绝不会伪装成一次正常完成；**上游**命中自身输出预算或上下文耗尽时，如实回报截断原因。注意 `max_tokens` / `tool_choice` / `temperature` 等生成参数**接受但不生效**（上游线格式无对应字段，故意不转发），详见 [API.md](API.md)。

5. **网络环境**：部署服务器需能访问 `*.kiro.dev`（默认入口）和 `*.amazonaws.com`；交互登录还会用到 `*.awsapps.com`。

---

## 🗺 开发路线

- [x] 四协议前端（OpenAI / Anthropic / OpenAI-Responses / Gemini）
- [x] Anthropic Messages 中枢母格式 + 统一中转内核
- [x] 流式（SSE）+ 函数调用真透传 + 图片多模态
- [x] Kiro 账号池（多账号调度、失败冷却、负载均衡）
- [x] 令牌单飞自动刷新 + 原子落盘
- [x] 失败退避 + 跨账号重试
- [x] body-aware 失败分类（凭据失效永久禁用，瞬时失败冷却后恢复，额度耗尽停止使用）
- [x] 统一鉴权闸（Bearer / x-api-key / x-goog-api-key / `?api_key=` / `?token=` / `?key=`）
- [x] Web 管理面板（凭据/登录/API-KEY/用量/日志/余额/设置）
- [x] 用户面板（持有者用自身 API-KEY 登录）
- [x] 三种交互式登录流（Builder ID / IAM SSO / 社交令牌）
- [x] 每日/账号用量统计（含客户端 IP 与账号标签）
- [x] 实时日志（SSE）+ 余额缓存 + 动态模型清单
- [x] 集成示例（协议×语言可复制片段）
- [x] 服务重启 + 版本检查更新（GitHub Release 比对）
- [x] Docker 多架构（amd64/arm64）交付 + CI
- [ ] `/admin`、`/user` 面板本体鉴权
- [ ] GitHub Actions 自动构建并发布镜像

---

## ☕ 赞赏 & 共享

觉得有帮助？请作者喝杯咖啡，或加入微信交流群获取使用帮助。二维码见管理面板仪表盘。完整内容请查看 [SPONSORS.md](SPONSORS.md)。

欢迎 PR 和 Issue。

1. Fork 本仓库
2. 创建分支 `git checkout -b feature/your-feature`
3. 提交代码 `git commit -m "feat: add something"`
4. 推送并创建 Pull Request

---

## 🙏 致谢

感谢所有在 [Issues](https://github.com/xwteam/kiro2api/issues) 里提交 bug 复现、日志、兼容性反馈和功能建议的用户。这些反馈直接推动了账号池、令牌自愈、失败重试、多协议兼容、Web 面板等核心能力的迭代。

---

## 📄 许可协议

本项目采用 [MIT 许可](../../LICENSE)：

- **允许**：个人学习、研究、自用部署、二次开发
- **要求**：保留版权与许可声明

本项目与 Amazon / AWS / Kiro 无关联。使用者需自行承担风险并遵守相关服务条款。

---

<div align="center">
  <sub>Built with Rust + axum + tokio | Powered by Kiro (CodeWhisperer)</sub>
</div>
