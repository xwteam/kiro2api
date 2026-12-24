//! Kiro 多账号池:健康账号选择 + 失败分级冷却 + 负载均衡。
//! 错误按状态码与响应体的可观测语义分类,冷却时长为自设值;时钟以 now_unix 注入。
use crate::kiro::credential::{AuthMethod, Credential, ProxySettings};
use crate::server::auth::BoundCredentialIds;
use serde::Serialize;

/// 凭据可变字段的局部更新集合(Phase 3):字段为 `None` 即"不改动"。
/// 只承载可安全改写的元数据/凭据轮换字段;健康态计数(strikes/cooldown/用量)不在此。
#[derive(Debug, Default, Clone)]
pub struct CredentialUpdate {
    pub refresh_token: Option<String>,
    pub auth: Option<AuthMethod>,
    pub provider: Option<crate::kiro::credential::Provider>,
    pub email: Option<String>,
    pub nickname: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub profile_arn: Option<String>,
    pub machine_id: Option<String>,
    pub weight: Option<u32>,
    pub region: Option<String>,
    /// 账号级代理:`Some` 时三项(地址/用户名/密码)整体替换。
    pub proxy: Option<ProxySettings>,
}

/// 负载均衡方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LbMode {
    /// 优先:**粘住当前账号**,直到它不可用才换下一个。
    ///
    /// 这不是轮询:不会每请求换一个账号,而是一个账号一直用到它被判不可用,才切下一个。
    Priority,
    /// 均衡(按权重轮询)。
    Balanced,
}

/// 失败类别(按可观测语义)。
///
/// `Auth` 拆成两档,以避免"一个裸 401/403 状态码就把账号永久禁用"这一过激处置:
/// - [`FailureKind::AuthInvalid`]:响应体带有真凭据失效信号(令牌无效/授权作废等),
///   才做**永久禁用**(仅 admin 手工可复活);
/// - [`FailureKind::AuthAmbiguous`]:401/403 但响应体**没有**明确失效信号(瞬时/歧义,
///   如上游偶发权限抖动、网关 403),**累计 strike、达阈值后在本进程内停用**,不永久禁用。
///
/// 数据面若无法拿到响应体,应保守落在 [`FailureKind::AuthAmbiguous`] 而非永久禁用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// 额度耗尽(402,或响应体带配额标记;429 不在此列)→ 本进程内停用,并落盘恢复时刻:
    /// 重启后在该时刻之前仍不可选。本进程内的停用不随恢复时刻自动解除,靠「重置」、重启
    /// 或选不出账号时的自愈。
    Quota,
    /// 真凭据失效(响应体确认)→ 永久禁用。
    AuthInvalid,
    /// 401/403 但无明确失效信号 → 累计 strike,达阈值后在本进程内停用,不永久禁用。
    AuthAmbiguous,
    /// 瞬时错误(429 限流、5xx、传输层失败等)→ 累计 strike,达阈值后短冷却。
    Transient,
    /// 确定性**请求**错误(工具规格畸形 `REQUEST_BODY_INVALID`、缺工具定义
    /// `TOOL_CONFIG_MISSING`、上下文超长 `CONTENT_LENGTH_EXCEEDS_THRESHOLD`)。
    /// **非账号故障**:换任何账号都会同样失败,故不冷却/不禁用/不跨账号重试,
    /// 由上层直接以 400 把清晰的说明回给客户端。
    InvalidRequest,
    /// 该模型**对这个账号**不可用(`INVALID_MODEL_ID`)。
    ///
    /// 与 [`InvalidRequest`](Self::InvalidRequest) 的关键区别:它是**账号级**的,不是请求级的。
    /// 可用模型随订阅档位变化(FREE 与付费档、ksk 与 OAuth 各不相同),模型列表里有的模型,
    /// 选中的账号不一定支持。
    ///
    /// 处置:不罚账号(它没坏),但把它排除出**本次请求**的候选,换个账号再试;
    /// 全池都不支持时才回 400。
    ModelUnavailable,
    /// **这个账号**的配置不被上游接受(缺 profileArn、profileArn 无效、查不到可用 profile)。
    ///
    /// 与 [`InvalidRequest`](Self::InvalidRequest) 不同,它是账号级的:换个配置正确的账号可能成功。
    /// 与 [`ModelUnavailable`](Self::ModelUnavailable) 同样处置 —— 不罚账号、排除出本次候选、
    /// 换号再试,全池试尽才回 400 —— 但**不**写"该账号不支持某模型"的记忆。
    AccountConfig,
}

/// 下个自然月的 1 号 00:00 UTC(unix 秒)。
///
/// 额度耗尽时若没有上游给的真实 `nextResetAt`,用它兜底。这是按自然月的估计值,
/// 拿到真值后由 [`Pool::set_quota_reset`] 覆盖。
fn next_month_start(now_unix: u64) -> u64 {
    use chrono::Datelike;
    let now = chrono::DateTime::from_timestamp(now_unix as i64, 0)
        .unwrap_or_else(chrono::Utc::now)
        .naive_utc()
        .date();
    let (y, m) = if now.month() == 12 {
        (now.year() + 1, 1)
    } else {
        (now.year(), now.month() + 1)
    };
    chrono::NaiveDate::from_ymd_opt(y, m, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| dt.and_utc().timestamp() as u64)
        // 日期构造失败时回落"从现在起 30 天",不能返回 0 —— 那等于没有恢复门槛。
        .unwrap_or_else(|| now_unix.saturating_add(30 * 24 * 3600))
}

/// 自设冷却时长(秒)。
const TRANSIENT_COOLDOWN: u64 = 90; // 瞬时类:90 秒
/// 瞬时错误处理时,strike 累计到多少才冷却(自设)。strike 由瞬时类与歧义鉴权类共用。
const TRANSIENT_STRIKES: u32 = 3;
/// 歧义鉴权失败处理时,同一个 strike 计数到多少就停用(自设,比瞬时类更敏感;仅本进程内有效)。
const AUTH_AMBIGUOUS_STRIKES: u32 = 2;
/// RPM 滑动窗口宽度(秒,自设):按分钟粒度限流,窗口内选择次数达到
/// max_rpm 即视为该账号本分钟已用满,跳过等窗口滑出。
const RPM_WINDOW_SECS: u64 = 60;

/// 仅凭 HTTP 状态码的保守分类(拿不到响应体时用)。
///
/// 401/403 落在 [`FailureKind::AuthAmbiguous`],**不**因裸状态码就永久禁用;402 落在
/// [`FailureKind::Quota`];429 是临时限流,落在 [`FailureKind::Transient`]。要区分"真凭据失效
/// 永久禁用"需拿到响应体,见 [`classify_with_body`]。
pub fn classify(status: u16) -> FailureKind {
    classify_with_body(status, "")
}

/// 响应体感知的分类:在状态码基础上,用响应体的语义标记做升级判定。
///
/// - 400 且体里指明客户端配置问题([`client_config_error`])→ profileArn 缺失/无效为
///   [`FailureKind::AccountConfig`],客户端版本被停用为 [`FailureKind::InvalidRequest`]。
/// - 402 → [`FailureKind::Quota`](额度耗尽,如 `MONTHLY_REQUEST_COUNT`)。
/// - 429 → [`FailureKind::Transient`](临时限流,不看响应体)。
/// - 401/403:
///     - **先**做防御性短路([`body_signals_recoverable`]):体里出现 expired /
///       ExpiredTokenException / suspend / throttl / too many requests / rate exceeded /
///       quota / security precaution 等**可自愈**信号 → 一律 [`FailureKind::AuthAmbiguous`],
///       **不**永久禁用;
///     - 否则,响应体含**真凭据失效信号**([`body_signals_auth_invalid`]) →
///       [`FailureKind::AuthInvalid`](永久禁用);
///     - 再否则 → [`FailureKind::AuthAmbiguous`]。
/// - 其它 → 依次看响应体:模型不可用为 [`FailureKind::ModelUnavailable`],确定性请求错误为
///   [`FailureKind::InvalidRequest`],带配额标记为 [`FailureKind::Quota`],都不命中为
///   [`FailureKind::Transient`]。
///
/// `body` 传空串等价于"无响应体信息":401/403 保守落在 `AuthAmbiguous`。
///
/// 关键:`body` 应传**完整原始响应体**(而非只含 `message` 字段的有损摘要),否则活在
/// `__type` 里的机器稳定异常名(ExpiredTokenException/InvalidGrantException/…)会被漏看,
/// 分类退化(见 provider 的 `#6`)。本函数同时匹配 `__type` 与 `message` 措辞。
pub fn classify_with_body(status: u16, body: &str) -> FailureKind {
    if status == 400 && client_config_error(body).is_some() {
        // 账号级:profileArn 缺失/无效只说明这个账号没配好,换号可能成功。
        if body_signals_profile_error(body) {
            return FailureKind::AccountConfig;
        }
        // 全局:客户端版本被上游停用,换哪个账号都一样 → 请求级,直接回。
        if body
            .to_ascii_lowercase()
            .contains("this version of kiro is no longer supported")
        {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            LAST_UNSUPPORTED_VERSION.store(now, std::sync::atomic::Ordering::Relaxed);
            tracing::error!(
                event = "upstream_version_unsupported",
                "上游要求更新客户端版本"
            );
        }
        return FailureKind::InvalidRequest;
    }
    match status {
        // 402 = 额度耗尽,按配额处置。
        // 429 **不是**配额:它是上游临时限流,按瞬时错误累计 strike,由上层退避重试。
        402 => FailureKind::Quota,
        429 => FailureKind::Transient,
        401 | 403 => {
            // 防御性短路(defense-in-depth):任何"可自愈"信号(过期/暂停/限流/配额/临时拦截)
            // 一律降级为 AuthAmbiguous,永久禁用只保留给真正作废的凭据。
            // 必须**先于** invalid 判定,因为 "...is expired." 之类措辞可能与 invalid 标记
            // 在同一体里共存(如 ExpiredTokenException 的 message),优先按可恢复处置。
            if body_signals_recoverable(body) {
                FailureKind::AuthAmbiguous
            } else if body_signals_auth_invalid(body) {
                FailureKind::AuthInvalid
            } else {
                FailureKind::AuthAmbiguous
            }
        }
        _ => {
            if body_signals_model_unavailable(body) {
                // 该模型对**这个账号**不可用:账号没坏,但本次请求要换个账号试。
                FailureKind::ModelUnavailable
            } else if body_signals_invalid_request(body) {
                // 确定性请求错误(工具规格畸形/缺工具定义/上下文超长):换谁都一样,不重试。
                FailureKind::InvalidRequest
            } else if body_signals_quota(body) {
                FailureKind::Quota
            } else {
                FailureKind::Transient
            }
        }
    }
}

/// 响应体是否表示"该模型对这个账号不可用"(`INVALID_MODEL_ID`)。
///
/// 与 [`body_signals_invalid_request`] 分开:可用模型随订阅档位变化,
/// 这类失败换个账号就可能成功,不该像请求级错误那样直接回 400。
pub fn body_signals_model_unavailable(body: &str) -> bool {
    body.to_ascii_lowercase().contains("invalid_model_id")
}

/// 最近一次收到"客户端版本已停用"的时刻(unix 秒);0 = 没有。
static LAST_UNSUPPORTED_VERSION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn last_unsupported_version() -> Option<String> {
    let seconds = LAST_UNSUPPORTED_VERSION.load(std::sync::atomic::Ordering::Relaxed);
    if seconds == 0 {
        return None;
    }
    chrono::DateTime::from_timestamp(seconds as i64, 0).map(|time| {
        time.with_timezone(&chrono::FixedOffset::east_opt(8 * 3600).expect("valid timezone"))
            .to_rfc3339()
    })
}

/// 上游明确指出客户端版本或 profile 配置错误时给出说明;不得误当成账号暂时故障。
pub fn client_config_error(body: &str) -> Option<&'static str> {
    let text = body.to_ascii_lowercase();
    if text.contains("this version of kiro is no longer supported") {
        Some(
            "Upstream requires a client update: update the configured client version and restart the service.",
        )
    } else if body_signals_profile_error(body) {
        Some("Upstream rejected profileArn: configure a valid profileArn for this account.")
    } else {
        None
    }
}

/// 上游对**这个账号**的 profileArn 不满意(缺失或无效)。账号级,见 [`FailureKind::AccountConfig`]。
pub fn body_signals_profile_error(body: &str) -> bool {
    let text = body.to_ascii_lowercase();
    text.contains("profilearn is required") || text.contains("invalid profilearn")
}

/// 响应体是否为**确定性请求错误**(问题在请求本身,换账号重试也无用)。刻意只匹配机器稳定的
/// reason 码,不泛化到任意 400,避免把可重试的瞬时错误误判为永久。
///
/// - `CONTENT_LENGTH_EXCEEDS_THRESHOLD` —— 请求超过上游长度上限。
/// - `TOOL_CONFIG_MISSING` —— 消息里有 `toolUse`/`toolResult` 块却没有工具定义。转换层会从
///   历史补齐工具规格(见 `convert::tool_specs_with_history_fallback`),这一条是兜底。
/// - `REQUEST_BODY_INVALID` —— 请求体形状不合法(如工具规格畸形)。
///
/// 命中须当场以 400 告知,不能当成瞬时错误跨账号重试:那样每换一个账号就记一次 strike,
/// 可能让健康账号进冷却,而请求仍不会成功。
pub fn body_signals_invalid_request(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("content_length_exceeds_threshold")
        || lower.contains("tool_config_missing")
        || lower.contains("request_body_invalid")
}

/// 确定性请求错误回给客户端的说明。**必须按 reason 码分别给话**:同一档 `InvalidRequest`
/// 现在含义不止一种,笼统套一句"模型不可用"会把"上下文超长"讲成完全无关的另一回事,
/// 使用者照着去换模型,换多少次都没用。
pub fn invalid_request_message(body: &str, model: &str) -> String {
    if let Some(message) = client_config_error(body) {
        return message.to_string();
    }
    let lower = body.to_ascii_lowercase();
    if lower.contains("request_body_invalid") {
        return "Invalid request body: the upstream rejected the request shape, most often a \
                malformed tool specification (an empty tool description, or an input_schema \
                that is not a JSON Schema object). Retrying will not help -- fix the tools \
                in the request."
            .to_string();
    }
    if lower.contains("tool_config_missing") {
        return "Tool configuration missing: the conversation contains tool calls but the \
                request declared no tools. Resend the tool definitions along with the history."
            .to_string();
    }
    if lower.contains("content_length_exceeds_threshold") {
        // 讲清"为什么"和"怎么办":客户端每轮重发完整历史,下一轮只会更长,重试不会自愈,
        // 要缩短上下文或新开会话。
        "Input is too long: the request exceeds the upstream context limit. \
         This will not recover on its own -- each turn resends the whole conversation, \
         so the next one is larger still. Start a new conversation or trim the context."
            .to_string()
    } else {
        format!(
            "Invalid model '{model}': not available for the current account. \
             Please select a different model to continue."
        )
    }
}

/// 账号最近一次失败的**具体原因**,用于把笼统的"异常"拆成运维真正关心的几档。
///
/// 只有 [`Banned`](Self::Banned) 影响选号:命中 `suspend` 的账号不再被选中,也不计入可用数,
/// 直到「重置」清掉该结论(见 `Pool::is_active`)。其余取值只用于展示与筛选。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusReason {
    /// 无最近失败,或失败原因不属于下列任何一类。
    #[default]
    None,
    /// 上游响应体含 suspend/suspended:账号被上游暂停(封禁)。
    Banned,
    /// 配额/额度耗尽(响应体含 quota)。
    QuotaExhausted,
    /// 令牌过期类(ExpiredTokenException 等)。可由刷新自愈。
    TokenExpired,
    /// 限流 / 上游临时拦截。
    Throttled,
    /// **续期被上游拒绝**(如 `access_denied`):refreshToken 本身在,格式也对,是上游不给续。
    ///
    /// 与 [`StatusReason::TokenExpired`] 的区别:后者可由刷新自愈,这一档是上游不给续,
    /// 可能是授权在上游已经失效(权限收回 / 组织侧禁用 / 密钥轮换)。运维看到这一档
    /// 就该去核查账号本身,而不是继续等它自愈。
    RefreshDenied,
}

impl Entry {
    /// 设置结论,并同步到落盘那份。
    ///
    /// 两者必须一起改:只改内存,重启即丢(封禁账号会重新参与选号);只改落盘那份,
    /// 本轮判定不生效。
    fn set_status_reason(&mut self, r: StatusReason) {
        self.status_reason = r;
        self.cred.status_reason = match r {
            StatusReason::None => None,
            other => Some(other.as_str().to_string()),
        };
    }
}

impl StatusReason {
    /// 从落盘的字符串还原;认不出的一律当 `None`。
    ///
    /// 与 [`as_str`](Self::as_str) 严格互逆:封禁结论要跨重启活下来,就必须能从盘上读回来。
    /// 认不出时回落 `None`(而非报错),是为了让旧版写下的、或将来新增而本版还不认识的取值
    /// 只丢一个标签,不至于让整份 credentials.json 加载失败、全池打不开。
    pub fn from_wire(s: &str) -> Self {
        match s {
            "banned" => StatusReason::Banned,
            "quota" => StatusReason::QuotaExhausted,
            "token_expired" => StatusReason::TokenExpired,
            "throttled" => StatusReason::Throttled,
            "refresh_denied" => StatusReason::RefreshDenied,
            _ => StatusReason::None,
        }
    }

    /// 出站线格式用的稳定短名(前端按它筛选)。
    pub fn as_str(self) -> &'static str {
        match self {
            StatusReason::None => "none",
            StatusReason::Banned => "banned",
            StatusReason::QuotaExhausted => "quota",
            StatusReason::TokenExpired => "token_expired",
            StatusReason::Throttled => "throttled",
            StatusReason::RefreshDenied => "refresh_denied",
        }
    }
}

/// 从上游原始响应体判定失败原因。
///
/// 顺序有讲究:`suspend` 优先于 `throttl`/`quota` —— 上游把账号停用时,响应体里可能同时
/// 带着限流措辞,先匹配限流会把封禁记成普通限流,账号就不会被挡在选号之外。
pub fn status_reason_from_body(body: &str) -> StatusReason {
    let lower = body.to_ascii_lowercase();
    if lower.contains("suspend") {
        StatusReason::Banned
    } else if lower.contains("quota") {
        StatusReason::QuotaExhausted
    } else if lower.contains("expired") {
        StatusReason::TokenExpired
    } else if lower.contains("throttl")
        || lower.contains("too many requests")
        || lower.contains("rate exceeded")
        || lower.contains("security precaution")
    {
        StatusReason::Throttled
    } else {
        StatusReason::None
    }
}

/// 从**令牌刷新**的失败结果判定原因。
///
/// 与 [`status_reason_from_body`](自 relay 数据面响应体判定)分开:刷新端点的措辞是 OAuth
/// 那一套(`access_denied` / `invalid_grant` / `expired_token`),和数据面的异常名不同源。
pub fn refresh_reason_from(status: u16, detail: &str) -> StatusReason {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("access_denied") || lower.contains("access denied") {
        StatusReason::RefreshDenied
    } else if lower.contains("invalid_grant") {
        // 授权已作废:与拒绝续期的处置动作一致,归入同一档。
        StatusReason::RefreshDenied
    } else if lower.contains("expired") {
        StatusReason::TokenExpired
    } else if lower.contains("throttl") || lower.contains("too many requests") || status == 429 {
        StatusReason::Throttled
    } else if lower.contains("quota") {
        StatusReason::QuotaExhausted
    } else {
        StatusReason::None
    }
}

/// 响应体是否带有**可自愈**信号:过期/暂停/限流/配额/临时拦截。命中 → 一律 `AuthAmbiguous`,
/// **不**永久禁用。作为 [`classify_with_body`] 401/403 分支的防御性短路(先于 invalid 判定)。
///
/// - `expired` / `expiredtokenexception`:令牌过期是**可刷新**的,不能因此永久禁用
///   (AWS `ExpiredTokenException` = "The security token included in the request is expired.")。
/// - `suspend`:被暂停账号仍可能恢复,非凭据作废;封禁结论另由 [`status_reason_from_body`]
///   判出,账号据此被挡在选号之外。
/// - `throttl` / `too many requests` / `rate exceeded`:限流,瞬时。
/// - `quota`:配额耗尽,靠时间/额度恢复。
/// - `security precaution`:上游临时拦截,非凭据失效。
///
/// 同时匹配 `__type`(机器稳定异常名)与 `message`(自然语措辞),故传**完整原始体**最稳。
pub fn body_signals_recoverable(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    const RECOVERABLE: [&str; 8] = [
        "expired", // 覆盖 expiredtokenexception / "...is expired." / token expired
        "expiredtokenexception",
        "suspend", // suspended / suspension
        "throttl", // throttled / throttlingexception
        "too many requests",
        "rate exceeded",
        "quota",
        "security precaution",
    ];
    RECOVERABLE.iter().any(|m| lower.contains(m))
}

/// 响应体是否带有**真凭据失效**信号(才允许永久禁用)。
///
/// 命中即认为该账号的 refresh/凭据已作废,单纯冷却无意义,应永久禁用等 admin 处置。
/// 标记刻意**精确**:只认无歧义的"凭据/授权已作废"信号,不认 expired(可刷新,已在
/// [`body_signals_recoverable`] 短路)、不认单纯 forbidden/unauthorized/AccessDenied
/// (可能只是上游抖动/临时权限/被暂停,归 `AuthAmbiguous`)。
///
/// 同时匹配 `__type`(机器稳定异常名,如 `InvalidGrantException`/`UnauthorizedException`)
/// 与 `message`(如 "...is invalid.");故调用方应传**完整原始响应体**(见 provider `#6`)。
pub fn body_signals_auth_invalid(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    const MARKERS: [&str; 6] = [
        // OAuth/OIDC 明确的授权作废(RFC 6749)。
        "invalid_grant",
        // AWS 机器稳定异常名(__type),明确指向不可自愈的凭据/授权失效。
        "invalidgrantexception",
        "unauthorizedexception",
        // AWS/上游常见精确措辞(完整):"The security token included in the request is invalid."
        // 注意刻意保留完整短语,避免误吞 "...is expired." 变体(那属可刷新,已被短路)。
        "security token included in the request is invalid",
        // OIDC/OAuth token 端点常见:"invalid_token"(machine-stable 参数值)。
        "invalid_token",
        // 明确的作废措辞(带尾句号):"...is invalid." —— 与 expired 变体互斥。
        "is invalid.",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

/// **刷新端点**(Kiro auth `/refreshToken`、AWS SSO-OIDC `/token`)失败的分类。
///
/// 不能直接复用 [`classify_with_body`]:OAuth/OIDC token 端点用 **400 + `error=invalid_grant`**
/// 表达"该授权已作废",而数据面的 400 是请求错误;若按数据面口径分类,refresh_token 被吊销的
/// 账号只会被记成一次瞬时失败,不会被禁用。
///
/// 判定顺序与 [`classify_with_body`] 一致地保守:
/// 1. 体带**可自愈**信号([`body_signals_recoverable`]:过期/暂停/限流/配额/临时拦截)→ `AuthAmbiguous`;
/// 2. **仅在 400/401/403** 上,体带**真凭据失效**信号([`body_signals_auth_invalid`]:invalid_grant
///    等)→ `AuthInvalid`(永久禁用);
/// 3. 402 → `Quota`(额度耗尽);429 → `Transient`(临时限流);401/403 但无确证 →
///    `AuthAmbiguous`(不永久禁用);
/// 4. 其余(5xx/网关错误/无体)→ `Transient`(记 strike);其中若体里恰好带失效字样,
///    归 `AuthAmbiguous` 而非永久禁用。
pub fn classify_refresh_failure(status: u16, body: &str) -> FailureKind {
    if body_signals_recoverable(body) {
        return FailureKind::AuthAmbiguous;
    }
    // 永久禁用的升级**必须**被状态码收口:只有上游真的在"报授权作废"的那几个码才算确证——
    // token 端点用 400 + error=invalid_grant(RFC 6749 §5.2)表达授权已作废,401/403 则是凭据被拒。
    // 其余状态码(5xx、网关/代理返回的 HTML 错误页、404、传输层无应答的 0)哪怕体里恰好出现
    // "invalid" 字样,也只是错误页文案的巧合,不足以证明凭据作废;不收口就会因上游一次抖动把
    // 完全健康的账号永久禁用。这与数据面 [`classify_with_body`] 把同一判定关在 401|403 分支内
    // 是同一条纪律。
    let signals_auth_invalid = body_signals_auth_invalid(body);
    if signals_auth_invalid && matches!(status, 400 | 401 | 403) {
        return FailureKind::AuthInvalid;
    }
    match status {
        // 402 = 额度耗尽,按配额处置。
        // 429 **不是**配额:它是上游临时限流,按瞬时错误累计 strike。
        402 => FailureKind::Quota,
        429 => FailureKind::Transient,
        401 | 403 => FailureKind::AuthAmbiguous,
        // 命中失效标记但状态码不构成确证 → 落 AuthAmbiguous,不永久禁用。
        _ if signals_auth_invalid => FailureKind::AuthAmbiguous,
        _ => FailureKind::Transient,
    }
}

/// 响应体是否带有**配额/额度耗尽**标记(供 401/402/403/429 以外的状态码识别配额)。
pub fn body_signals_quota(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("monthly_request_count")
        || lower.contains("quota")
        || lower.contains("request limit")
        || lower.contains("reached the limit")
}

struct Entry {
    cred: Credential,
    /// 运行时停用态。手工启停与确证的凭据失效**同时**写 `cred.disabled`(落盘的那份),否则
    /// 重启即丢;额度耗尽与鉴权失败达阈值只写这一份,不落盘。
    disabled: bool,
    cooldown_until: u64,
    strikes: u32,
    last_fault: Option<std::time::Instant>,
    /// 最近一次"换新令牌"的尝试因**传输层错误**(连接超时/DNS 失败,无 HTTP 应答)未成行。
    /// 此时账号从未真的用新令牌重试过,紧随其后的 [`FailureKind::AuthInvalid`] 判定缺乏确证,
    /// 按本模块"拿不到确证就不永久禁用"的纪律降级为 [`FailureKind::AuthAmbiguous`]。
    /// 一次性:被降级消费、或换新令牌成功写回、或调用成功后清除。
    unconfirmed_refresh: bool,
    /// 近 RPM_WINDOW_SECS 秒内被 select 选中的时刻集合。
    req_times: Vec<u64>,
    /// 累计被选中次数(用量统计)。
    requests: u64,
    /// 累计成功次数(用量统计)。
    successes: u64,
    /// 累计失败次数(用量统计)。
    failures: u64,
    /// 最近一次被选中的时刻(用量统计)。
    last_used_unix: u64,
    /// 最近一次失败的具体原因(`Banned` 会挡住选号,其余仅用于展示/筛选,见 [`StatusReason`])。
    /// 「重置」或有效的成功会清空(何为有效见 [`Pool::report_success_started`])。
    status_reason: StatusReason,
    /// 已知**这个账号不支持**的模型(上游回过 `INVALID_MODEL_ID` 的那些)。
    ///
    /// 可用模型由订阅档位决定,是这个账号的稳定属性,不是一次抖动。记下来之后,后续请求
    /// 直接跳过它,不必再花一次上游 400 去重新发现。
    ///
    /// 只存在内存里:档位会变(升级订阅、换周期),重启后重新学一遍即可,落盘反而会把
    /// 一个已经升级的账号长期错判。
    unsupported_models: std::collections::HashSet<String>,
}

/// 单账号用量快照(供管理面只读展示)。
/// 仅含非密元数据 + 计数;绝不携带 access_token/refresh_token/client_secret/client_id。
#[derive(Debug, Clone, Serialize)]
pub struct AccountStat {
    pub id: String,
    /// 选号优先级(数字越小越优先)。
    pub priority: u32,
    /// 该账号是否配了出站代理(凭据级或经全局兜底)。
    pub has_proxy: bool,
    /// 账号级代理的地址(不含内嵌的用户名密码,认不出的旧地址不回显)、用户名,以及有没有密码。
    /// 只供账号列表的编辑框使用,不随本结构序列化。
    #[serde(skip)]
    pub proxy_url: Option<String>,
    #[serde(skip)]
    pub proxy_username: Option<String>,
    #[serde(skip)]
    pub has_proxy_password: bool,
    /// 是否是 Priority 档当前粘住的那个账号。
    ///
    /// 粘滞选号之后"现在在用哪个号"是个真实存在、且运营者需要看见的状态:面板据它能一眼
    /// 看出流量集中在谁身上。
    pub is_current: bool,
    pub requests: u64,
    pub successes: u64,
    pub failures: u64,
    pub last_used_unix: u64,
    pub disabled: bool,
    pub cooldown_until: u64,
    pub in_cooldown: bool,
    /// 鉴权方式("social"/"idc"/"apikey"),由 `Credential.auth` 转小写串。
    pub auth_method: String,
    /// 数据面 region。
    pub region: String,
    /// 账号邮箱(非密,可能缺失)。
    pub email: Option<String>,
    /// 账号昵称(非密,可能缺失)。
    pub nickname: Option<String>,
    /// 负载均衡权重(下限 1 生效前的原始 weight;展示用)。
    pub weight: u32,
    /// 令牌过期时刻(unix 秒;非密元数据,展示"expiresAt"用)。
    pub expires_at_unix: u64,
    /// 是否携带 profile_arn(仅出布尔,绝不泄露 arn 明文)。
    pub has_profile_arn: bool,
    /// 当前累计的 strike(有效的成功、重置或达阈值处置后清零),不是累计失败数。
    pub strikes: u32,
    /// 最近一次失败的具体原因(见 [`StatusReason::as_str`]);无则 `"none"`。
    pub status_reason: &'static str,
    /// 额度耗尽且未到恢复时刻(不可选)。
    pub quota_exhausted: bool,
    /// 当前实时 RPM:近 RPM_WINDOW_SECS 秒内被 select 选中的次数(展示"RPM"用)。
    pub rpm: u32,
}

/// 账号池。
pub struct Pool {
    pub(crate) profile_coordinator: crate::kiro::profiles::ProfileCoordinator,
    entries: Vec<Entry>,
    mode: LbMode,
    cursor: usize,
    /// Priority 档粘住的当前账号 id。None = 尚未选过,下次取第一个可用账号。
    current: Option<String>,
    /// 每账号每分钟最大请求数;0 = 无限(默认,兼容既有行为)。
    max_rpm: u32,
    /// 下一个待分配的数值 id(单调递增,删除账号**不回收**其编号)。
    next_id: u64,
}

impl Pool {
    pub fn new(creds: Vec<Credential>, mode: LbMode) -> Self {
        Self::with_next_id(creds, mode, 0)
    }

    /// 带 id 高水位的构造:`persisted_next_id` 为上次落盘记下的"下一个可用 id"
    /// (见 [`crate::kiro::credential::load_next_id`]);无该记录时传 0。
    ///
    /// 实际起点取 `max(persisted_next_id, max(现有数值 id) + 1)`——旧数据没有高水位记录时
    /// 平滑退化为 `max+1`,有记录时则连"末号账号已被删除"也不会再复用其编号。
    pub fn with_next_id(creds: Vec<Credential>, mode: LbMode, persisted_next_id: u64) -> Self {
        let max_existing = creds
            .iter()
            .filter_map(|c| c.id.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        let entries = creds
            .into_iter()
            .map(|c| Entry {
                // 配置自相矛盾的凭据(声明 api_key 却没给 key)入池即禁用:它取不到 bearer,
                // 又被判定为 API Key 凭据(故不刷新),留在池里只会在跨账号重试中反复空转。
                disabled: c.disabled || c.is_invalid_api_key_config(),
                // 结论从盘上还原。strike 与冷却**故意不还原**:那两个是计时器,重启后从零
                // 开始无非让账号早重试一次;结论不还原则会让封禁账号重启后重新参与选号。
                status_reason: StatusReason::from_wire(c.status_reason.as_deref().unwrap_or("")),
                cooldown_until: 0,
                strikes: 0,
                last_fault: None,
                unconfirmed_refresh: false,
                req_times: Vec::new(),
                unsupported_models: std::collections::HashSet::new(),
                requests: 0,
                successes: 0,
                failures: 0,
                last_used_unix: 0,
                cred: c,
            })
            .collect();
        Self {
            profile_coordinator: Default::default(),
            entries,
            mode,
            cursor: 0,
            current: None,
            max_rpm: 0,
            next_id: persisted_next_id.max(max_existing.saturating_add(1)),
        }
    }

    /// 当前 id 高水位(下一个待分配的数值 id),供落盘时一并持久化
    /// (见 [`crate::kiro::credential::save_next_id`])。
    pub fn next_id_hint(&self) -> u64 {
        self.next_id
    }

    /// 无损 setter:设置每账号 RPM 上限(0 = 无限)。不改变 `new` 签名,
    /// 现有调用点(server/handler/live 测试)默认继承无限行为。
    pub fn set_max_rpm(&mut self, max_rpm: u32) {
        self.max_rpm = max_rpm;
    }

    /// 无损 setter:切换负载均衡模式。
    pub fn set_mode(&mut self, mode: LbMode) {
        self.mode = mode;
    }

    /// 可用 = 未停用 && 不在冷却 && 上一次的结论不是"被上游封禁" && 不在配额耗尽期内。
    ///
    /// 冷却与配额耗尽期有截止时刻,到点后这两项不再拦截;封禁是个**结论**,没有恢复时刻。
    /// 只看计时器的话,冷却一过封禁账号就会重新入选、再失败。故封禁账号不再被选中,也不计入
    /// 可用数,出口是面板的「重置」([`reset_failures`](Self::reset_failures),会一并清掉该结论)。
    fn is_active(e: &Entry, now_unix: u64) -> bool {
        !e.disabled
            && e.cooldown_until <= now_unix
            && e.status_reason != StatusReason::Banned
            // 配额未到恢复时刻 → 不可选。恢复时刻会**落盘**,故这一条重启后仍有效。
            && !Self::quota_still_exhausted(e, now_unix)
    }

    /// 该账号是否仍处在配额耗尽期内(有恢复时刻且尚未到)。
    fn quota_still_exhausted(e: &Entry, now_unix: u64) -> bool {
        e.cred.quota_reset_unix.is_some_and(|t| t > now_unix)
    }

    /// 该账号此刻是否被额度门槛挡住(见 [`quota_still_exhausted`](Self::quota_still_exhausted));
    /// 未知 id 返回 false。
    pub fn is_quota_exhausted(&self, id: &str, now_unix: u64) -> bool {
        self.entries
            .iter()
            .any(|e| e.cred.id == id && Self::quota_still_exhausted(e, now_unix))
    }

    /// 选不出账号时用来区分原因:有没有账号本来可用,只是已知不支持这个模型。
    ///
    /// 有的话该告诉客户端「没有账号支持这个模型」,而不是「没有可用账号」—— 后者会让人以为
    /// 等一等就好。
    pub fn lacks_only_model_support(
        &self,
        now_unix: u64,
        exclude_ids: &std::collections::HashSet<String>,
        allowed: Option<&BoundCredentialIds>,
        model: &str,
    ) -> bool {
        self.entries.iter().any(|e| {
            Self::is_active(e, now_unix)
                && Self::rpm_ok(e, now_unix, self.max_rpm)
                && !exclude_ids.contains(&e.cred.id)
                && allowed.is_none_or(|b| b.allows(&e.cred.id))
                && !Self::supports_model(e, Some(model))
        })
    }

    /// 展示用的失败原因。额度耗尽以恢复时刻为准:没到就是 `quota`,盖过之前留下的限流等提示性
    /// 原因(402 不带响应体,识别不出原因,旧原因会一直留着),只让位于封禁;到点后账号已经可选,
    /// 落盘留下的 `quota` 不再显示。
    fn shown_reason(e: &Entry, now_unix: u64) -> StatusReason {
        let exhausted = Self::quota_still_exhausted(e, now_unix);
        match e.status_reason {
            StatusReason::Banned => StatusReason::Banned,
            _ if exhausted => StatusReason::QuotaExhausted,
            StatusReason::QuotaExhausted if !exhausted && !e.disabled => StatusReason::None,
            other => other,
        }
    }

    /// 窗口内计数:近 RPM_WINDOW_SECS 秒(即 now_unix 起回溯的滑动窗口)内
    /// req_times 中仍未滑出的时刻数量。RPM 判定与只读展示共用此口径。
    fn window_count(e: &Entry, now_unix: u64) -> u32 {
        let window_start = now_unix.saturating_sub(RPM_WINDOW_SECS);
        e.req_times.iter().filter(|&&t| t > window_start).count() as u32
    }

    /// RPM 判定:max_rpm==0 视为无限;否则统计窗口内选择次数是否低于上限。
    fn rpm_ok(e: &Entry, now_unix: u64, max_rpm: u32) -> bool {
        if max_rpm == 0 {
            return true;
        }
        Self::window_count(e, now_unix) < max_rpm
    }

    /// 单账号当前实时 RPM:近 RPM_WINDOW_SECS 秒内被 select 选中的次数;
    /// 未知 id 返回 None。now_unix 注入(测试可控)。只读,不改动 req_times。
    pub fn rpm_of(&self, id: &str, now_unix: u64) -> Option<u32> {
        self.entries
            .iter()
            .find(|e| e.cred.id == id)
            .map(|e| Self::window_count(e, now_unix))
    }

    /// 全部账号当前实时 RPM 映射:id → 窗口内选择次数(只读展示用)。
    pub fn rpm_all(&self, now_unix: u64) -> Vec<(String, u32)> {
        self.entries
            .iter()
            .map(|e| (e.cred.id.clone(), Self::window_count(e, now_unix)))
            .collect()
    }

    /// 记录一次选择:push 当前时刻并剪掉滑出窗口的旧时刻;同步用量统计。
    fn record_request(&mut self, idx: usize, now_unix: u64) {
        let window_start = now_unix.saturating_sub(RPM_WINDOW_SECS);
        let e = &mut self.entries[idx];
        e.req_times.retain(|&t| t > window_start);
        e.req_times.push(now_unix);
        e.requests += 1;
        e.last_used_unix = now_unix;
    }

    /// 池内凭据总数(含禁用/冷却;跨账号重试用来计算自适应上限)。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 池是否为空(clippy `len_without_is_empty` 配套)。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 当前可用账号数。
    pub fn active_count(&self, now_unix: u64) -> usize {
        self.entries
            .iter()
            .filter(|e| Self::is_active(e, now_unix))
            .count()
    }

    /// 选一个健康账号(跳过禁用/冷却/RPM 超限),按当前 LB 模式选取;无则 None。
    pub fn select(&mut self, now_unix: u64) -> Option<Credential> {
        self.select_excluding(now_unix, |_| false)
    }

    /// 记下上游给的**真实**配额恢复时刻(来自余额接口的 `nextResetAt`),覆盖按月估的兜底值。
    /// 只写恢复时刻,不改运行时停用态。
    pub fn set_quota_reset(&mut self, id: &str, reset_unix: u64) {
        if let Some(e) = self.find(id) {
            e.cred.quota_reset_unix = Some(reset_unix);
        }
    }

    /// 记下"这个账号不支持这个模型"。见 [`Entry::unsupported_models`]。
    pub fn mark_model_unsupported(&mut self, id: &str, model: &str) {
        if let Some(e) = self.find(id) {
            e.unsupported_models.insert(model.to_string());
        }
    }

    /// 该账号是否已知不支持某模型。
    fn supports_model(e: &Entry, model: Option<&str>) -> bool {
        match model {
            Some(m) => !e.unsupported_models.contains(m),
            None => true,
        }
    }

    /// 同 [`select_with_exclude`](Self::select_with_exclude),但**跳过已知不支持该模型的账号**。
    ///
    /// 混着不同订阅档位时,不跳的话请求可能先落到不支持该模型的账号上,失败后再换号。
    pub fn select_for_model(
        &mut self,
        now_unix: u64,
        exclude_ids: &std::collections::HashSet<String>,
        allowed: Option<&BoundCredentialIds>,
        model: Option<&str>,
    ) -> Option<Credential> {
        self.select_excluding_for_model(
            now_unix,
            |c| exclude_ids.contains(&c.id) || allowed.is_some_and(|b| !b.allows(&c.id)),
            model,
        )
    }

    /// 选一个健康账号,但跳过 `exclude_ids` 中已试过的凭据 id(跨账号重试用),并在
    /// `allowed` 在场时只从它放行的凭据里选。除这两层过滤外,选择纪律与
    /// [`select`](Self::select) 完全一致。无满足条件的账号时返回 None。
    ///
    /// `allowed` 为本次请求的 store-key 绑定白名单(鉴权闸从命中的那条 key 上解析,经请求
    /// 扩展下传;`None` = 不受限)。绑定在选号层执行(本函数与
    /// [`select_for_model`](Self::select_for_model)):成员判定一律委托
    /// [`BoundCredentialIds::allows`],不在此处另写一份 id 解析,以免口径漂移。
    pub fn select_with_exclude(
        &mut self,
        now_unix: u64,
        exclude_ids: &std::collections::HashSet<String>,
        allowed: Option<&BoundCredentialIds>,
    ) -> Option<Credential> {
        self.select_excluding(now_unix, |c| {
            exclude_ids.contains(&c.id) || allowed.is_some_and(|b| !b.allows(&c.id))
        })
    }

    /// [`select`](Self::select) 与 [`select_with_exclude`](Self::select_with_exclude) 的共享内核:
    /// `excluded(&cred)` 返回 true 的凭据被视作不可选(等同临时不 active),其余选择纪律不变。
    fn select_excluding(
        &mut self,
        now_unix: u64,
        excluded: impl Fn(&Credential) -> bool,
    ) -> Option<Credential> {
        self.select_excluding_for_model(now_unix, excluded, None)
    }

    fn select_excluding_for_model(
        &mut self,
        now_unix: u64,
        excluded: impl Fn(&Credential) -> bool,
        model: Option<&str>,
    ) -> Option<Credential> {
        let n = self.entries.len();
        if n == 0 {
            return None;
        }
        let max_rpm = self.max_rpm;
        let eligible = |e: &Entry| {
            Self::is_active(e, now_unix)
                && Self::rpm_ok(e, now_unix, max_rpm)
                && Self::supports_model(e, model)
                && !excluded(&e.cred)
        };
        // 收集可用下标:disabled/cooldown/RPM 过滤之外再叠加排除集过滤
        let mut active: Vec<usize> = (0..n).filter(|&i| eligible(&self.entries[i])).collect();
        // **选不出账号时的自愈**。
        //
        // 运行期停用(鉴权失败达阈值 / 额度耗尽)不会自行解除,而服务是常驻的:上游抖一阵把账号
        // 都判停后,若没有这条出路,池子要等人重启或逐个点重置才能恢复。
        //
        // 故:没有可选账号时,把**仅因运行期判停**的账号放回来重试一轮(持久禁用、上游确证的
        // 封禁、以及尚未到恢复时刻的配额**一律不放**)。放回来的号若仍失败,按同样的阈值重新判停。
        if active.is_empty() {
            let revived: Vec<usize> = (0..n)
                .filter(|&i| {
                    let e = &self.entries[i];
                    e.disabled
                        && !e.cred.disabled
                        && e.status_reason != StatusReason::Banned
                        && !Self::quota_still_exhausted(e, now_unix)
                        && Self::rpm_ok(e, now_unix, max_rpm)
                        && Self::supports_model(e, model)
                        && !excluded(&e.cred)
                })
                .collect();
            if !revived.is_empty() {
                tracing::warn!(
                    event = "pool_self_heal",
                    revived = revived.len(),
                    "全池账号都已被运行期判停,放回一轮重试(持久禁用/封禁/未到期配额不在其列)"
                );
                for &i in &revived {
                    self.entries[i].disabled = false;
                    self.entries[i].strikes = 0;
                }
                active = revived;
            }
        }
        if active.is_empty() {
            return None;
        }
        let pick = match self.mode {
            LbMode::Priority => {
                // 粘滞:当前账号还能用就继续用它,**不换**。
                //
                // 只有它不再满足上面的 `eligible`(停用/冷却/封禁/超 RPM/被本次请求排除等)
                // 才换到另一个可用账号,并把它记成新的当前账号。
                let sticky = self
                    .current
                    .as_ref()
                    .and_then(|id| self.entries.iter().position(|e| &e.cred.id == id))
                    .filter(|&i| eligible(&self.entries[i]));
                let idx = match sticky {
                    Some(i) => i,
                    // 换人时取**优先级最小**的可用账号(同级按池内顺序);而不是 cursor 的
                    // 下一个 —— 后者会让每次换人都往后漂,长期看又退化成轮询。
                    //
                    // 优先级让"先用哪些号"成为可运营的策略:把付费档/大额度的号调小即可
                    // 让它优先顶上;没指定的取缺省值 999。
                    None => *active
                        .iter()
                        .min_by_key(|&&i| (self.entries[i].cred.priority, i))
                        .expect("active 非空"),
                };
                self.current = Some(self.entries[idx].cred.id.clone());
                idx
            }
            LbMode::Balanced => {
                // 按权重轮询(仅在可用 active 集合上展开):cursor 在"权重展开"序上前进
                let total: u32 = active
                    .iter()
                    .map(|&i| self.entries[i].cred.effective_weight())
                    .sum();
                let step = (self.cursor as u32 + 1) % total.max(1);
                self.cursor = step as usize;
                let mut acc = 0u32;
                let mut chosen = active[0];
                for &i in &active {
                    acc += self.entries[i].cred.effective_weight();
                    if step < acc {
                        chosen = i;
                        break;
                    }
                }
                chosen
            }
        };
        self.record_request(pick, now_unix);
        Some(self.entries[pick].cred.clone())
    }

    fn find(&mut self, id: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.cred.id == id)
    }

    // ======================================================================
    // Phase 3:凭据增删改(活池就地变更)。
    // 这些方法只改内存池;调用方拿到返回的凭据快照后自行原子落盘
    // (credential::save),使"活池变更"与"持久化"解耦、锁不跨 await。
    // ======================================================================

    /// 当前全部凭据快照(顺序即池内顺序),供调用方落盘 credentials.json。
    ///
    /// **落盘的 `disabled` 只取 `cred` 里那份(持久结论),不取运行时那份。**
    ///
    /// 两者是有意分开的:运行期的"停止使用"(额度耗尽、鉴权失败达阈值)只置内存态
    /// `Entry::disabled`,不写死在磁盘上 —— 这样上游一次权限抖动不会变成永久损失。额度耗尽
    /// 另有落盘的恢复时刻 `quota_reset_unix`,重启后在那之前仍不可选。
    ///
    /// 真正该持久化的两条路径(管理员手工停用 [`set_disabled`](Self::set_disabled)、响应体确证的
    /// 凭据失效 [`FailureKind::AuthInvalid`])**都会同时写 `cred.disabled`**,所以这里照实写出
    /// 即可。不要拿运行时那份覆写 `cred.disabled`,那会把运行期停用变成永久禁用。
    pub fn snapshot_credentials(&self) -> Vec<Credential> {
        self.entries.iter().map(|e| e.cred.clone()).collect()
    }

    /// 当前**可用**账号的凭据快照,口径与选号的可用判定一致(见 [`is_active`](Self::is_active):
    /// 排除禁用、冷却中、上游确证的封禁、配额未到恢复时刻)。
    ///
    /// 给"要拿账号去打上游"的旁路用(模型清单刷新、提前续期之类)。判"谁还能用"以池子为准,
    /// 旁路不要自己拼一套:只看持久 `disabled` 会漏掉运行期已判停、冷却中或没额度的账号。
    pub fn snapshot_active_credentials(&self, now_unix: u64) -> Vec<Credential> {
        self.entries
            .iter()
            .filter(|e| Self::is_active(e, now_unix))
            .map(|e| e.cred.clone())
            .collect()
    }

    /// 为新凭据分配数值 id:取单调递增计数器,并与"现有 id 最大值 +1"取较大者
    /// (兜住手工编辑 credentials.json 塞进更大 id 的情形)。分配后计数器前进。
    ///
    /// 单调:删除账号**不回收**其编号。若按 `max(现有 id)+1` 分配,删掉末号账号后新账号会复用
    /// 该编号,与"刷新完成后按 id 写回池""按 id 归属用量统计"叠加即张冠李戴。
    fn alloc_id(&mut self) -> String {
        let max_existing = self
            .entries
            .iter()
            .filter_map(|e| e.cred.id.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        let id = self.next_id.max(max_existing.saturating_add(1));
        self.next_id = id.saturating_add(1);
        id.to_string()
    }

    /// 池中是否已存在相同 `refresh_token` 的凭据(导入去重用);命中返回其 id。
    /// 同一 token 重复导入会产生两条共用同一令牌的凭据,其中一条刷新换出新令牌后,另一条
    /// 手里的旧值就可能作废,故导入前据此跳过已存在账号。
    pub fn find_id_by_refresh_token(&self, refresh_token: &str) -> Option<String> {
        if refresh_token.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|e| e.cred.refresh_token == refresh_token)
            .map(|e| e.cred.id.clone())
    }

    /// 池里是否已有同一个账号:API Key 凭据比 `kiro_api_key`,其余比 `refresh_token`。
    pub fn find_duplicate_id(&self, cred: &Credential) -> Option<String> {
        match cred.kiro_api_key.as_deref().filter(|k| !k.is_empty()) {
            Some(key) => self
                .entries
                .iter()
                .find(|e| e.cred.kiro_api_key.as_deref() == Some(key))
                .map(|e| e.cred.id.clone()),
            None => self.find_id_by_refresh_token(&cred.refresh_token),
        }
    }

    /// 新增一个凭据到活池:分配新数值 id(忽略入参 `cred.id`)、以默认健康态入池。
    /// 返回 (新 id, email);不落盘(调用方用 `snapshot_credentials` 落盘)。
    pub fn add_credential(&mut self, mut cred: Credential) -> (String, Option<String>) {
        let id = self.alloc_id();
        cred.id = id.clone();
        // 新账号入池即冻结机器 ID。
        //
        // 启动时的那一遍冻结只覆盖**已在文件里**的凭据;从管理面加进来的账号走的是这条路,
        // 不在这里补的话它们只能按当前 refreshToken 现算,刷新响应带回新的 refreshToken 时
        // 机器 ID 会随之改变。配置了全局 machineId 时不冻结(见 `credential::freeze_machine_ids`)。
        crate::kiro::credential::freeze_machine_id(&mut cred);
        crate::kiro::credential::fill_social_profile(&mut cred);
        // **必须解除粘滞**,理由与 [`set_priority`](Self::set_priority) 完全相同。
        //
        // Priority 档只有当前账号不可用才换人。新导入一个更高优先级的账号后不松开粘滞,
        // 它得一直等到在用的那个坏掉才轮得到——运营者刚把号加进来、面板上也列着,流量却
        // 纹丝不动。
        self.current = None;
        let email = cred.email.clone();
        self.entries.push(Entry {
            unsupported_models: std::collections::HashSet::new(),
            disabled: cred.disabled,
            cooldown_until: 0,
            strikes: 0,
            last_fault: None,
            unconfirmed_refresh: false,
            req_times: Vec::new(),
            requests: 0,
            successes: 0,
            failures: 0,
            last_used_unix: 0,
            status_reason: StatusReason::None,
            cred,
        });
        (id, email)
    }

    /// 局部更新一个凭据的可变字段(仅 `Some` 的字段生效;不动 access_token 与健康态计数)。
    /// `refresh_token` 若提供则更新(更换凭据)。返回是否命中该 id。
    pub fn update_credential(&mut self, id: &str, upd: CredentialUpdate) -> bool {
        let Some(e) = self.find(id) else {
            return false;
        };
        let c = &mut e.cred;
        if let Some(v) = upd.refresh_token {
            c.refresh_token = v;
        }
        if let Some(v) = upd.auth {
            if c.auth != v {
                c.provider = None;
            }
            c.auth = v;
        }
        if let Some(v) = upd.provider {
            c.provider = Some(v);
        }
        if let Some(v) = upd.email {
            c.email = Some(v);
        }
        if let Some(v) = upd.nickname {
            c.nickname = Some(v);
        }
        if let Some(v) = upd.client_id {
            c.client_id = Some(v);
        }
        if let Some(v) = upd.client_secret {
            c.client_secret = Some(v);
        }
        if let Some(v) = upd.profile_arn {
            c.profile_arn = Some(v);
        }
        if let Some(v) = upd.machine_id {
            c.machine_id = Some(v);
        }
        if let Some(v) = upd.weight {
            c.weight = v;
        }
        if let Some(v) = upd.region {
            c.region = v;
        }
        if let Some(v) = upd.proxy {
            c.proxy_url = v.url;
            c.proxy_username = v.username;
            c.proxy_password = v.password;
        }
        true
    }

    pub(crate) fn credential(&self, id: &str) -> Option<Credential> {
        self.entries
            .iter()
            .find(|e| e.cred.id == id)
            .map(|e| e.cred.clone())
    }

    /// 该账号的**身份**是否仍与快照一致(令牌链、登录来源、区域、端点)。异步查询期间管理员
    /// 可能改了这个账号;旧查询的结论(成功或失败)只能落在发起时的那份身份上。
    pub(crate) fn identity_matches(c: &Credential, expected: &Credential) -> bool {
        c.refresh_token == expected.refresh_token
            && c.auth == expected.auth
            && c.provider == expected.provider
            && c.client_id == expected.client_id
            && c.region == expected.region
            && c.endpoint == expected.endpoint
    }

    /// 只在身份未变时反馈失败;身份已变(管理员改了账号)则丢弃这条旧结论,返回 false。
    pub(crate) fn report_failure_if_unchanged(
        &mut self,
        expected: &Credential,
        kind: FailureKind,
        reason: StatusReason,
        now_unix: u64,
    ) -> bool {
        let unchanged = self
            .find(&expected.id)
            .is_some_and(|e| Self::identity_matches(&e.cred, expected));
        if unchanged {
            self.report_failure_with_reason(&expected.id, kind, reason, now_unix);
        }
        unchanged
    }

    /// 写回查询到的 profile;查询期间管理员已写入 profile 或已更换账号身份时不覆盖。
    /// 返回身份是否仍与快照一致。
    pub(crate) fn set_profile_if_unchanged(&mut self, expected: &Credential, arn: String) -> bool {
        let Some(e) = self.find(&expected.id) else {
            return false;
        };
        let c = &mut e.cred;
        if !Self::identity_matches(c, expected) {
            return false;
        }
        if c.profile_arn.as_deref().is_none_or(|s| s.trim().is_empty()) {
            c.profile_arn = Some(arn);
        }
        true
    }

    /// 就地更新一个已存凭据的 access_token / refresh_token / 过期时刻。不动健康态计数或其它
    /// 元数据,仅清掉"换新令牌未成行"标记。返回是否命中该 id。
    ///
    /// 本函数**不校验身份**;集中刷新助手(`kiro::ensure_fresh`)写回走
    /// [`update_credential_tokens_checked`](Self::update_credential_tokens_checked)。
    pub fn update_credential_tokens(
        &mut self,
        id: &str,
        access_token: String,
        refresh_token: String,
        expires_at_unix: u64,
    ) -> bool {
        if let Some(e) = self.find(id) {
            e.cred.access_token = access_token;
            e.cred.refresh_token = refresh_token;
            e.cred.expires_at_unix = expires_at_unix;
            e.unconfirmed_refresh = false;
            true
        } else {
            false
        }
    }

    /// 刷新写回(**带身份校验**):仅当目标 entry 的 `refresh_token` 仍等于发起刷新时持有的
    /// `expected_refresh_token` 才写回;不匹配返回 false 且**不改动**该 entry。
    ///
    /// 动机:刷新期间该 id 上的账号可能已被删除、并由新导入的账号占用同一编号。此时按 id 盲写
    /// 会把旧账号刷来的令牌盖到新账号头上并随后落盘,新账号的 refresh_token 就此静默丢失。
    /// 导入侧已按 `refresh_token` 去重(见 [`Self::find_id_by_refresh_token`]),故用发起刷新时
    /// 持有的那枚比对身份。
    pub fn update_credential_tokens_checked(
        &mut self,
        id: &str,
        expected_refresh_token: &str,
        access_token: String,
        refresh_token: String,
        expires_at_unix: u64,
    ) -> bool {
        let Some(e) = self.find(id) else {
            return false;
        };
        if e.cred.refresh_token != expected_refresh_token {
            return false;
        }
        e.cred.access_token = access_token;
        e.cred.refresh_token = refresh_token;
        e.cred.expires_at_unix = expires_at_unix;
        e.unconfirmed_refresh = false;
        true
    }

    /// 从活池移除一个凭据。返回是否命中并移除。
    pub fn remove_credential(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.cred.id != id);
        self.entries.len() != before
    }

    /// 设置选号优先级(数字越小越优先,负数按 0 计)。返回是否命中。
    ///
    /// 只写 `priority`,不动 `weight`(后者只在 `balanced` 档起作用)。
    pub fn set_priority(&mut self, id: &str, priority: i64) -> bool {
        if let Some(e) = self.find(id) {
            e.cred.priority = priority.clamp(0, u32::MAX as i64) as u32;
            // **必须解除粘滞**,否则改了等于没改。
            //
            // Priority 档是粘滞的:只有当前账号不可用才换人。把某个号调成最高优先级后,
            // 如果不松开粘滞,它要一直等到当前那个号坏掉才轮得到 —— 运营者点了按钮、
            // 面板也显示改了,流量却纹丝不动。
            self.current = None;
            true
        } else {
            false
        }
    }

    /// 「重置」:清零 strike、解除冷却与运行期停用,并清掉配额恢复时刻与失败结论,使凭据
    /// 可重新参与选择;持久化的 `disabled` 不动。只改内存池,由调用方落盘。
    /// 未知 id 或配置无效的 API Key 凭据返回 false。
    pub fn reset_failures(&mut self, id: &str) -> bool {
        if let Some(e) = self.find(id) {
            // 配置自相矛盾的凭据不得被"重置"救活:重置只清 strike/冷却/结论,
            // 改不了"声明了 api_key 却没有 key"这件事,复活后立刻重新走回同一条错误路径。
            // 出路是先把配置改对再重启,而不是反复点重置。
            if e.cred.is_invalid_api_key_config() {
                return false;
            }
            e.strikes = 0;
            e.cooldown_until = 0;
            // 运行期判下的"停止使用"(额度耗尽 / 鉴权失败达阈值)必须一并解除 —— 那是本进程
            // 的判断,重置就是推翻它。但**不**动持久化的 disabled:那是管理员或配置文件明确
            // 关掉的账号,重置按钮不该把它偷偷打开。回落到盘上的值,两者各归各位。
            e.disabled = e.cred.disabled;
            // 配额标记也要清:「重置」就是运营者在说"再试试这个号"。留着的话按钮对
            // 配额耗尽的账号是个空操作(它会被 `is_active` 一直挡在池外)。
            e.cred.quota_reset_unix = None;
            // 结论也要清。封禁账号被 `is_active` 挡在选号之外,等不到一次成功来清标签;
            // 只清计时器不清结论,这个按钮对封禁号就是个空操作。
            e.set_status_reason(StatusReason::None);
            true
        } else {
            false
        }
    }

    /// 手动启停:按 id 找账号设置 disabled;不动 cooldown/strikes。
    /// 返回是否找到该账号。
    ///
    /// 运行时停用态与待落盘凭据里的那份**一并**改写:只改运行时那份落不了盘(重启即复活),
    /// 只改凭据那份则本进程内不生效。
    pub fn set_disabled(&mut self, id: &str, disabled: bool) -> bool {
        if let Some(e) = self.find(id) {
            e.disabled = disabled;
            e.cred.disabled = disabled;
            true
        } else {
            false
        }
    }

    /// 记录一次因**传输层错误**(连接超时/DNS 失败,无 HTTP 应答)而未成行的换新令牌尝试。
    ///
    /// 该标记会让**紧随其后**的一次 [`FailureKind::AuthInvalid`] 反馈降级为
    /// [`FailureKind::AuthAmbiguous`]:账号从未真的用新令牌重试过,那次失效判定
    /// 没有确证。返回是否命中该账号。
    pub fn note_refresh_transport_failure(&mut self, id: &str) -> bool {
        if let Some(e) = self.find(id) {
            e.unconfirmed_refresh = true;
            e.last_fault = Some(std::time::Instant::now());
            true
        } else {
            false
        }
    }

    /// 上报成功:以当前时刻调用 [`report_success_started`](Self::report_success_started)。
    /// 本入口没有请求实际开始的时刻,辨别不出迟到的成功。
    pub fn report_success(&mut self, id: &str) {
        self.report_success_started(id, std::time::Instant::now());
    }

    /// 上报成功,`started` 为请求开始时刻。累加成功次数;账号已停用,或 `started` 不晚于最近
    /// 一次故障时到此为止,不清除故障状态;否则清掉 strike、配额恢复时刻与失败原因。
    pub fn report_success_started(&mut self, id: &str, started: std::time::Instant) {
        if let Some(e) = self.find(id) {
            e.successes += 1;
            if e.disabled || e.last_fault.is_some_and(|fault| started <= fault) {
                return;
            }
            e.strikes = 0;
            // 一次成功即说明额度回来了:清掉恢复时刻,免得一个已经能用的账号
            // 还挂着过期的配额标记(面板上看着像坏的)。
            e.cred.quota_reset_unix = None;
            e.unconfirmed_refresh = false;
            // 一次成功即说明上次那个原因(封禁/限流/过期…)已经过去,标签必须跟着清,
            // 否则面板会把一个已经恢复的账号一直挂在"封禁"那一档。
            e.set_status_reason(StatusReason::None);
        }
    }

    /// 失败:按类别分级处理,累加失败用量统计。
    ///
    /// 处置分级:
    /// - [`FailureKind::AuthInvalid`]:真凭据失效 → **永久禁用**(仅 admin 手工复活)。
    /// - [`FailureKind::Quota`]:额度耗尽 → **停止使用**(内存态),并把恢复时刻写进凭据供落盘:
    ///   重启后在该时刻之前仍不可选,「重置」可提前解除。
    /// - [`FailureKind::AuthAmbiguous`]:401/403 无失效信号 → 累计 strike,达
    ///   [`AUTH_AMBIGUOUS_STRIKES`] 次后**停止使用**(内存态,非持久化禁用)。
    /// - [`FailureKind::Transient`]:瞬时错误(含 429 限流)→ 累计 strike,达
    ///   [`TRANSIENT_STRIKES`] 次后进入 [`TRANSIENT_COOLDOWN`] 冷却。
    /// - 其余(请求错误 / 模型不可用 / 账号配置):不罚账号。
    ///
    /// 注意:调用方应尽量用 [`classify_with_body`] 依响应体分类,让"永久禁用"只在真凭据失效时发生;
    /// 拿不到响应体时用 [`classify`],401/403 会保守落在 `AuthAmbiguous` 而非永久禁用。
    pub fn report_failure(&mut self, id: &str, kind: FailureKind, now_unix: u64) {
        self.report_failure_with_reason(id, kind, StatusReason::None, now_unix);
    }

    /// 同 [`report_failure`](Self::report_failure),但额外记下**这次失败的具体原因**
    /// (由上游响应体判定,见 [`status_reason_from_body`]),供管理面把"异常"拆成
    /// 封禁 / 额度耗尽 / 令牌过期 / 限流几档展示。
    ///
    /// 冷却时长与禁用判定只看 `kind`,不看原因;但 [`StatusReason::Banned`] 会把账号挡在选号
    /// 之外(见 `is_active`),直到「重置」。其余原因只用于展示与筛选。
    pub fn report_failure_with_reason(
        &mut self,
        id: &str,
        kind: FailureKind,
        reason: StatusReason,
        now_unix: u64,
    ) {
        if let Some(e) = self.find(id) {
            e.failures += 1;
            e.last_fault = Some(std::time::Instant::now());
            if reason != StatusReason::None {
                e.set_status_reason(reason);
            }
            // 上一次换新令牌的尝试刚因传输层错误未成行 → 这次 AuthInvalid 背后并没有"用新令牌
            // 重试过"的确证(access_token 提前失效时也可能回失效措辞,换新令牌即可恢复)。
            // 降级为 AuthAmbiguous,标记一次性消费。
            let kind = if kind == FailureKind::AuthInvalid && e.unconfirmed_refresh {
                e.unconfirmed_refresh = false;
                FailureKind::AuthAmbiguous
            } else {
                kind
            };
            match kind {
                FailureKind::AuthInvalid => {
                    e.disabled = true;
                    e.cred.disabled = true;
                }
                // 额度耗尽 → **本进程内停用**,而不是冷却后回池。
                //
                // 只置内存态 disabled,**不**写 `cred.disabled`(那是永久禁用);跨重启靠下面
                // 落盘的恢复时刻挡住。
                FailureKind::Quota => {
                    e.disabled = true;
                    e.strikes = 0;
                    // 再记一个**落盘**的恢复时刻:重启后在此之前仍不可选。已有未到期的时刻
                    // (如上游给的真值,见 `set_quota_reset`)就保留,否则按"下月一号
                    // 00:00 UTC"估一个。
                    if e.cred.quota_reset_unix.is_none_or(|t| t <= now_unix) {
                        e.cred.quota_reset_unix = Some(next_month_start(now_unix));
                    }
                }
                // 401/403 但响应体没有明确失效信号 →
                // strike 达到 AUTH_AMBIGUOUS_STRIKES 时同样停用,而不是冷却后自动回池。
                // 计数与瞬时类共用一份:先记过瞬时失败的,这里会更早到阈值。
                //
                // 同样只置内存态,重启/重置可复活,避免把上游一次权限抖动变成永久损失。
                FailureKind::AuthAmbiguous => {
                    e.strikes = e.strikes.saturating_add(1);
                    if e.strikes >= AUTH_AMBIGUOUS_STRIKES {
                        e.disabled = true;
                        e.strikes = 0;
                    }
                }
                FailureKind::Transient => {
                    e.strikes = e.strikes.saturating_add(1);
                    if e.strikes >= TRANSIENT_STRIKES {
                        e.cooldown_until = now_unix.saturating_add(TRANSIENT_COOLDOWN);
                        e.strikes = 0;
                    }
                }
                // 确定性请求错误:非账号故障,不冷却、不禁用、不累计 strike。
                // (中转主路径在反馈池前就短路,不会带此类走到这里。)
                FailureKind::InvalidRequest => {}
                // 模型对该账号不可用:同样**不罚账号**——它没坏,只是档位不含这个模型。
                // 排除出本次请求候选是调用方的事(见 handler 的跨账号重试)。
                FailureKind::ModelUnavailable => {}
                // 账号配置(profileArn)不被接受:也不罚 —— 账号没坏,只是没配好。
                FailureKind::AccountConfig => {}
            }
        }
    }

    /// 每账号用量统计快照(供后续 admin 只读展示)。
    pub fn stats(&self, now_unix: u64) -> Vec<AccountStat> {
        self.entries
            .iter()
            .map(|e| (e, e.cred.proxy_settings()))
            .map(|(e, proxy)| AccountStat {
                priority: e.cred.priority,
                has_proxy: e
                    .cred
                    .effective_proxy(crate::kiro::provider::config_proxy_url().as_deref())
                    .is_some(),
                has_proxy_password: proxy.password.is_some(),
                proxy_url: proxy.url,
                proxy_username: proxy.username,
                is_current: self.current.as_deref() == Some(e.cred.id.as_str()),
                id: e.cred.id.clone(),
                requests: e.requests,
                successes: e.successes,
                failures: e.failures,
                last_used_unix: e.last_used_unix,
                disabled: e.disabled,
                cooldown_until: e.cooldown_until,
                in_cooldown: e.cooldown_until > now_unix,
                auth_method: auth_method_str(e.cred.auth).to_string(),
                region: e.cred.region.clone(),
                email: e.cred.email.clone(),
                nickname: e.cred.nickname.clone(),
                weight: e.cred.weight,
                expires_at_unix: e.cred.expires_at_unix,
                has_profile_arn: e.cred.profile_arn.is_some(),
                strikes: e.strikes,
                status_reason: Self::shown_reason(e, now_unix).as_str(),
                quota_exhausted: Self::quota_still_exhausted(e, now_unix),
                rpm: Self::window_count(e, now_unix),
            })
            .collect()
    }
}

/// `AuthMethod` → 小写串("social"/"idc"/"apikey"),供 `AccountStat` 展示用。
fn auth_method_str(auth: crate::kiro::credential::AuthMethod) -> &'static str {
    use crate::kiro::credential::AuthMethod;
    match auth {
        AuthMethod::Social => "social",
        AuthMethod::Idc => "idc",
        AuthMethod::ApiKey => "apikey",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kiro::credential::{AuthMethod, Credential};

    fn cred(id: &str, weight: u32) -> Credential {
        Credential {
            quota_reset_unix: None,
            endpoint: None,
            provider: None,
            priority: 999,
            proxy_url: None,
            proxy_username: None,
            proxy_password: None,
            id: id.into(),
            access_token: "at".into(),
            refresh_token: "rt".into(),
            kiro_api_key: None,
            expires_at_unix: u64::MAX,
            region: "us-east-1".into(),
            auth: AuthMethod::Social,
            client_id: None,
            client_secret: None,
            profile_arn: None,
            machine_id: None,
            email: None,
            nickname: None,
            weight,
            label: None,
            disabled: false,
            status_reason: None,
        }
    }

    #[test]
    fn classify_by_status() {
        // 无响应体:401/403 保守落在 AuthAmbiguous,不因裸状态码永久禁用。
        // 429 = 上游临时限流,**不是**额度耗尽。
        assert_eq!(classify(429), FailureKind::Transient);
        assert_eq!(classify(402), FailureKind::Quota); // 402 = 额度真的耗尽
        assert_eq!(classify(401), FailureKind::AuthAmbiguous);
        assert_eq!(classify(403), FailureKind::AuthAmbiguous);
        assert_eq!(classify(503), FailureKind::Transient);
    }

    #[test]
    fn invalid_model_id_is_account_level_not_request_level() {
        // `INVALID_MODEL_ID` 说的是"**这个账号**的档位不含该模型",不是"这条请求有问题"。
        //
        // 归进 `InvalidRequest` 的话上层会**不换账号直接回 400**:池里混着不同档位的账号时,
        // 请求一旦落到不支持该模型的账号上就报错,哪怕别的账号支持。
        let body = r#"{"message":"Invalid model. Please select a different model to continue.","reason":"INVALID_MODEL_ID"}"#;
        assert_eq!(classify_with_body(400, body), FailureKind::ModelUnavailable);
        assert!(body_signals_model_unavailable(body));
        // 大小写无关。
        assert_eq!(
            classify_with_body(400, r#"{"reason":"invalid_model_id"}"#),
            FailureKind::ModelUnavailable
        );
        // 且**不得**被误判成请求级错误——那会变成不换账号直接 400。
        assert!(!body_signals_invalid_request(body));

        // 其它 400(无该 reason 码)仍保守落 Transient(可重试),不误伤。
        assert_eq!(
            classify_with_body(400, "Bad Request"),
            FailureKind::Transient
        );
        assert_eq!(classify_with_body(400, ""), FailureKind::Transient);

        // 两档都不罚账号:账号没坏,坏的是"这个模型配这个账号"。
        for kind in [FailureKind::InvalidRequest, FailureKind::ModelUnavailable] {
            let mut pool = Pool::new(vec![cred("c1", 1)], LbMode::Priority);
            pool.report_failure("c1", kind, 1000);
            let e = pool.find("c1").unwrap();
            assert!(!e.disabled, "{kind:?} 不该禁用账号");
            assert_eq!(e.cooldown_until, 0, "{kind:?} 不该冷却账号");
            assert_eq!(e.strikes, 0, "{kind:?} 不该累计 strike");
        }
    }

    #[test]
    fn unsupported_version_and_profile_errors_are_deterministic_only_on_400() {
        for message in [
            "This version of Kiro is no longer supported. Please update to the latest version of Kiro to continue.",
            "profileArn is required for this request.",
            "Invalid profileArn.",
        ] {
            // 版本被停用是全局的(请求级);profileArn 缺失/无效只关这个账号(账号级,换号)。
            let expected = if message.starts_with("This version") {
                FailureKind::InvalidRequest
            } else {
                FailureKind::AccountConfig
            };
            assert_eq!(classify_with_body(400, message), expected);
            assert_eq!(classify_with_body(500, message), FailureKind::Transient);
            let friendly = invalid_request_message(message, "model");
            if message.starts_with("This version") {
                assert!(friendly.contains("update"));
            } else {
                assert!(friendly.contains("profileArn"));
            }
        }
    }

    #[test]
    fn classify_with_body_distinguishes_auth_invalid_from_ambiguous() {
        // 401/403 带真凭据失效信号 → AuthInvalid(永久禁用)。
        assert_eq!(
            classify_with_body(401, r#"{"error":"invalid_grant"}"#),
            FailureKind::AuthInvalid
        );
        assert_eq!(
            classify_with_body(
                403,
                "The security token included in the request is invalid."
            ),
            FailureKind::AuthInvalid
        );
        // 精确尾句号措辞 "...is invalid." 命中(与 "...is expired." 互斥)。
        assert_eq!(
            classify_with_body(401, "The refresh token is invalid."),
            FailureKind::AuthInvalid
        );
        // 401/403 无失效信号(纯 forbidden / 空体)→ AuthAmbiguous。
        assert_eq!(
            classify_with_body(403, "Forbidden"),
            FailureKind::AuthAmbiguous
        );
        assert_eq!(classify_with_body(401, ""), FailureKind::AuthAmbiguous);
    }

    #[test]
    fn body_signals_auth_invalid_is_precise_not_overbroad() {
        // #5 精确性:只有真正不可自愈的凭据/授权失效才算 AuthInvalid。
        // 命中集(真失效):
        assert!(body_signals_auth_invalid(
            "The security token included in the request is invalid."
        ));
        assert!(body_signals_auth_invalid(r#"{"error":"invalid_grant"}"#));
        assert!(body_signals_auth_invalid(r#"{"error":"invalid_token"}"#));
        assert!(body_signals_auth_invalid(
            r#"{"__type":"InvalidGrantException"}"#
        ));
        assert!(body_signals_auth_invalid("The refresh token is invalid."));
        // 非命中集(可恢复/非凭据失效)——不得永久禁用:
        // AccessDeniedException 单独出现≠失效(账号被暂停时也可能回它);throttl/quota/suspended 同理。
        assert!(!body_signals_auth_invalid(
            r#"{"__type":"AccessDeniedException","message":"forbidden"}"#
        ));
        assert!(!body_signals_auth_invalid("account suspended"));
        assert!(!body_signals_auth_invalid(
            "ThrottlingException: rate exceeded"
        ));
        assert!(!body_signals_auth_invalid(
            "MONTHLY_REQUEST_COUNT quota reached"
        ));
        assert!(!body_signals_auth_invalid("Forbidden"));
        assert!(!body_signals_auth_invalid("Bad Credentials")); // 太含糊,不再算失效
        assert!(!body_signals_auth_invalid(""));
        // #1 关键:ExpiredToken-类过期措辞**不得**被当作失效(可刷新)。
        assert!(!body_signals_auth_invalid(
            "The security token included in the request is expired."
        ));
        assert!(!body_signals_auth_invalid("token has expired"));
    }

    #[test]
    fn classify_with_body_does_not_permanent_disable_suspended_or_throttle() {
        // #5:403 + AccessDeniedException/suspended/throttle 落 AuthAmbiguous,不永久禁用。
        assert_eq!(
            classify_with_body(403, r#"{"__type":"AccessDeniedException"}"#),
            FailureKind::AuthAmbiguous
        );
        assert_eq!(
            classify_with_body(403, "account suspended"),
            FailureKind::AuthAmbiguous
        );
        assert_eq!(
            classify_with_body(401, "ThrottlingException"),
            FailureKind::AuthAmbiguous
        );
    }

    #[test]
    fn expired_token_exception_is_ambiguous_not_invalid() {
        // #1 回归:AWS ExpiredTokenException 的响应体(__type + message 都在)。
        // "The security token included in the request is expired." —— 过期是**可刷新**的,
        // 不得因它永久禁用。必须落 AuthAmbiguous。
        let raw = r#"{"__type":"ExpiredTokenException","message":"The security token included in the request is expired."}"#;
        assert!(body_signals_recoverable(raw));
        assert!(!body_signals_auth_invalid(raw));
        assert_eq!(classify_with_body(403, raw), FailureKind::AuthAmbiguous);
        assert_eq!(classify_with_body(401, raw), FailureKind::AuthAmbiguous);
    }

    #[test]
    fn suspended_access_denied_is_ambiguous_not_invalid() {
        // #2 回归:账号被暂停时的 403 + AccessDeniedException/suspended 措辞。
        // 这类**可恢复**,不得永久禁用 → AuthAmbiguous。
        let raw = r#"{"__type":"AccessDeniedException","message":"Your account has been suspended as a security precaution."}"#;
        assert!(body_signals_recoverable(raw)); // "suspend" + "security precaution"
        assert!(!body_signals_auth_invalid(raw));
        assert_eq!(classify_with_body(403, raw), FailureKind::AuthAmbiguous);
    }

    #[test]
    fn throttling_403_is_ambiguous_not_invalid() {
        // #2 回归:ThrottlingException / 429-语义出现在 403 体里 → AuthAmbiguous,不永久禁用。
        let raw = r#"{"__type":"ThrottlingException","message":"Rate exceeded"}"#;
        assert!(body_signals_recoverable(raw));
        assert_eq!(classify_with_body(403, raw), FailureKind::AuthAmbiguous);
        // 429 状态码本身归 Transient(与体无关):限流不等于账号坏了。
        assert_eq!(classify_with_body(429, raw), FailureKind::Transient);
    }

    #[test]
    fn genuine_invalid_grant_is_auth_invalid() {
        // 真作废:InvalidGrantException(__type)/ invalid_grant / "...is invalid." → AuthInvalid(永久)。
        assert_eq!(
            classify_with_body(
                400,
                r#"{"error":"invalid_grant","error_description":"refresh token revoked"}"#
            ),
            // 400 不是 401/403,invalid_grant 不在 quota 标记里 → Transient(状态码保守)。
            FailureKind::Transient
        );
        // 但在 401/403 上,真作废信号 → AuthInvalid。
        assert_eq!(
            classify_with_body(
                401,
                r#"{"__type":"InvalidGrantException","message":"The provided token grant is invalid."}"#
            ),
            FailureKind::AuthInvalid
        );
        assert_eq!(
            classify_with_body(
                403,
                "The security token included in the request is invalid."
            ),
            FailureKind::AuthInvalid
        );
        assert_eq!(
            classify_with_body(401, r#"{"error":"invalid_grant"}"#),
            FailureKind::AuthInvalid
        );
    }

    #[test]
    fn classify_with_body_maps_quota_markers() {
        // 402 一律配额。
        assert_eq!(
            classify_with_body(402, r#"{"reason":"MONTHLY_REQUEST_COUNT"}"#),
            FailureKind::Quota
        );
        // 其它状态码(如 400)但体里带配额标记 → 仍归 Quota。
        assert_eq!(
            classify_with_body(400, r#"{"reason":"MONTHLY_REQUEST_COUNT"}"#),
            FailureKind::Quota
        );
        // 其它状态码且无配额标记 → Transient。
        assert_eq!(
            classify_with_body(500, "internal error"),
            FailureKind::Transient
        );
    }

    /// 封禁必须能从"异常"里被单独识别出来 —— 否则账号多时运维分不清哪些是被上游
    /// 停用、哪些只是限流,而两者的处置完全不同(前者要换号,后者等一会儿就好)。
    #[test]
    fn status_reason_separates_ban_from_the_other_recoverable_failures() {
        // 优先级:上游停用账号时响应体可能同时带限流措辞,先匹配限流会把封禁误报成限流。
        assert_eq!(
            status_reason_from_body(
                r#"{"__type":"AccessDeniedException","message":"Your User ID is suspended. Too many requests"}"#
            ),
            StatusReason::Banned
        );
        assert_eq!(
            status_reason_from_body(r#"{"message":"Monthly quota exceeded"}"#),
            StatusReason::QuotaExhausted
        );
        assert_eq!(
            status_reason_from_body(r#"{"__type":"ExpiredTokenException"}"#),
            StatusReason::TokenExpired
        );
        assert_eq!(
            status_reason_from_body(r#"{"__type":"ThrottlingException"}"#),
            StatusReason::Throttled
        );
        assert_eq!(status_reason_from_body("{}"), StatusReason::None);
    }

    /// 刷新失败的原因必须能和"过期了刷一下就好"区分开。
    ///
    /// 上游拒绝续期时回 `access_denied`。不单列的话,运维无从判断是续期被上游拒绝、
    /// 还是中转自己出了问题。
    #[test]
    fn refresh_denial_is_distinguishable_from_a_merely_expired_token() {
        // 上游明确拒绝续期,必须单列。
        assert_eq!(
            refresh_reason_from(
                400,
                r#"{"error":"access_denied","error_description":"Access denied"}"#
            ),
            StatusReason::RefreshDenied
        );
        // 授权已作废,处置动作与上者一致(换号),归同一档。
        assert_eq!(
            refresh_reason_from(400, r#"{"error":"invalid_grant"}"#),
            StatusReason::RefreshDenied
        );
        // 令牌过期是可自愈的,不能和上面混为一档。
        assert_eq!(
            refresh_reason_from(400, r#"{"error":"expired_token"}"#),
            StatusReason::TokenExpired
        );
        assert_eq!(
            refresh_reason_from(429, "slow down"),
            StatusReason::Throttled
        );
        assert_eq!(refresh_reason_from(500, "internal"), StatusReason::None);
        assert_eq!(StatusReason::RefreshDenied.as_str(), "refresh_denied");
    }

    /// 原因进得去、出得来,而且**一次成功就清空** —— 否则恢复了的账号会一直挂在"封禁"档。
    #[test]
    fn status_reason_is_exposed_and_cleared_on_success() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        assert_eq!(p.stats(0)[0].status_reason, "none");

        p.report_failure_with_reason("a", FailureKind::AuthAmbiguous, StatusReason::Banned, 0);
        assert_eq!(p.stats(0)[0].status_reason, "banned");

        // 原因不改禁用判定:AuthAmbiguous 单次不置 disabled(选号由 Banned 结论另行挡住)。
        assert!(!p.stats(0)[0].disabled);

        p.report_success("a");
        assert_eq!(
            p.stats(0)[0].status_reason,
            "none",
            "成功一次就说明那个原因过去了,标签必须跟着清"
        );
    }

    /// `REQUEST_BODY_INVALID` 是**确定性**请求错误:不重试、不罚账号,直接把话说清。
    ///
    /// 归进可重试档的话,一条畸形请求会跨账号重试一遍,最后只回一个看不出原因的 502。
    #[test]
    fn request_body_invalid_is_deterministic_not_retryable() {
        let body = r#"{"message":"Invalid tool use format.","reason":"REQUEST_BODY_INVALID"}"#;
        assert!(body_signals_invalid_request(body));
        assert_eq!(
            classify_with_body(400, body),
            FailureKind::InvalidRequest,
            "必须落在不重试、不罚账号的那一档"
        );
        // 回给客户端的话要点出真实原因,而不是笼统一句"上游错误"
        let msg = invalid_request_message(body, "claude-sonnet-4.5");
        assert!(msg.contains("tool"), "应指向工具规格: {msg}");
        assert!(
            msg.to_lowercase().contains("retry"),
            "应说明重试无用: {msg}"
        );

        // 这一档不得冷却、不得禁用、不得累计 strike
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::InvalidRequest, 100);
        assert!(p.select(100).is_some(), "账号不该因请求畸形而被罚");
        assert_eq!(p.stats(100)[0].strikes, 0);
    }

    /// 改优先级必须**当场生效**,而不是等当前账号坏掉才轮到。
    ///
    /// 回归:Priority 档是粘滞的,只有当前账号不可用才换人。把某个号调成最高优先级后,
    /// 若不松开粘滞,它要一直等到当前那个号坏掉才轮得到 —— 运营者点了按钮、面板也显示
    /// 改了,流量却纹丝不动。
    #[test]
    fn changing_priority_takes_effect_immediately() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        assert_eq!(p.select(0).unwrap().id, "a", "先粘在 a 上");
        assert_eq!(p.select(0).unwrap().id, "a");

        // 把 b 调成更高优先级 → 下一次选号就该换过去
        assert!(p.set_priority("b", 1));
        assert_eq!(
            p.select(0).unwrap().id,
            "b",
            "改完优先级应当场换号,而不是等 a 坏掉"
        );
    }

    /// Priority 档换号时取**优先级最小**的账号(数字越小越优先)。
    ///
    /// `priority` 与 `weight` 互不影响:后者只在 balanced 档起作用。
    #[test]
    fn priority_decides_who_takes_over() {
        // 池内顺序故意与优先级相反,确保测的是优先级而不是顺序
        let mut a = cred("low", 1);
        a.priority = 999;
        let mut b = cred("high", 1);
        b.priority = 10;
        let mut p = Pool::new(vec![a, b], LbMode::Priority);
        let none = std::collections::HashSet::new();

        assert_eq!(
            p.select_for_model(0, &none, None, None).unwrap().id,
            "high",
            "应先用优先级数字更小的那个"
        );
        p.report_failure("high", FailureKind::AuthInvalid, 0);
        assert_eq!(p.select_for_model(0, &none, None, None).unwrap().id, "low");
    }

    /// 缺省优先级是 999:凭据没带 `priority` 时取这个值。
    #[test]
    fn imported_credentials_default_to_the_lowest_priority() {
        let json = r#"[{"id":1,"accessToken":"a","refreshToken":"r","authMethod":"social"}]"#;
        let creds: Vec<Credential> = serde_json::from_str(json).unwrap();
        assert_eq!(creds[0].priority, crate::kiro::credential::DEFAULT_PRIORITY);
        assert_eq!(crate::kiro::credential::DEFAULT_PRIORITY, 999);
    }

    /// 记下"某账号不支持某模型"后,后续选号直接跳过它。
    ///
    /// 动机:可用模型由订阅档位决定,是账号的稳定属性。不记的话,池里混着 FREE 与付费档时,
    /// opus 请求可能先落到不支持它的账号上,失败后再换号。
    #[test]
    fn accounts_known_not_to_support_a_model_are_skipped() {
        let mut p = Pool::new(vec![cred("free", 1), cred("power", 1)], LbMode::Priority);
        let none = std::collections::HashSet::new();

        // 一开始谁都可能被选中(粘滞会先挑第一个)
        assert_eq!(
            p.select_for_model(0, &none, None, Some("opus")).unwrap().id,
            "free"
        );

        // 上游说 free 不支持 opus → 记下
        p.mark_model_unsupported("free", "opus");

        // 此后 opus 请求直接跳过它
        assert_eq!(
            p.select_for_model(0, &none, None, Some("opus")).unwrap().id,
            "power",
            "已知不支持的账号必须被跳过"
        );
        // 但**别的模型**照旧可以用这个账号——记的是"这个模型",不是"这个账号坏了"。
        //(粘滞此刻停在 power 上,故先把它排除掉才能看出 free 仍然可选。)
        let mut ex = std::collections::HashSet::new();
        ex.insert("power".to_string());
        assert_eq!(
            p.select_for_model(0, &ex, None, Some("sonnet")).unwrap().id,
            "free"
        );
        // 不带模型时不过滤(控制面等路径)
        assert!(p.select_for_model(0, &none, None, None).is_some());

        // 全池都不支持 → 选不出来,由上层收口成一句说得清的 400
        p.mark_model_unsupported("power", "opus");
        assert!(p.select_for_model(0, &none, None, Some("opus")).is_none());
    }

    /// 额度耗尽要**按恢复时刻落盘**:重启后在该时刻之前仍不可选,过了该时刻恢复可选。
    ///
    /// 与封禁的区别:配额有恢复时刻,故落盘不会把账号写死。
    #[test]
    fn quota_exhaustion_persists_with_a_reset_time_and_self_heals() {
        let now = 1_700_000_000u64;
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::Quota, now);

        // 恢复时刻已写进**落盘快照**(而不是只在内存里)
        let snap = p.snapshot_credentials();
        let reset = snap[0].quota_reset_unix.expect("必须记下恢复时刻");
        assert!(reset > now, "恢复时刻应在将来");

        // 用这份快照重建池(等价于重启)——账号仍不可选
        let mut restarted = Pool::new(snap.clone(), LbMode::Priority);
        assert!(
            restarted.select(now + 60).is_none(),
            "重启后仍应记得它没额度"
        );

        // 展示要与选号一致:不可选就不能显示成健康,原因是额度耗尽。
        let st = &restarted.stats(now + 60)[0];
        assert!(st.quota_exhausted && !st.disabled);
        assert_eq!(st.status_reason, "quota");
        // 先被限流、再额度耗尽:旧原因还在,但挡住它的是额度,重启后也要这样显示。封禁除外。
        for (earlier, shown) in [
            (StatusReason::Throttled, "quota"),
            (StatusReason::Banned, "banned"),
        ] {
            let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
            p.report_failure_with_reason("a", FailureKind::Transient, earlier, now);
            p.report_failure("a", FailureKind::Quota, now);
            let p = Pool::new(p.snapshot_credentials(), LbMode::Priority);
            assert_eq!(p.stats(now + 60)[0].status_reason, shown);
        }

        // 上游响应体说明了原因时,`quota` 会随凭据落盘;到点后已可选,不该还挂着它。
        let mut known = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        known.report_failure_with_reason(
            "a",
            FailureKind::Quota,
            StatusReason::QuotaExhausted,
            now,
        );
        let snap = known.snapshot_credentials();
        assert_eq!(snap[0].status_reason.as_deref(), Some("quota"));
        let known = Pool::new(snap, LbMode::Priority);
        assert_eq!(known.stats(now + 60)[0].status_reason, "quota");
        let st = &known.stats(reset + 1)[0];
        assert!(!st.quota_exhausted);
        assert_eq!(st.status_reason, "none", "到点已可选,不该还挂着额度耗尽");

        // 重启后的池里到点即可选,不用手工重置
        assert!(
            restarted.select(reset + 1).is_some(),
            "过了恢复时刻应自动可用"
        );

        // 上游给了真实恢复时刻就用真的
        let mut p2 = Pool::new(vec![cred("b", 1)], LbMode::Priority);
        p2.report_failure("b", FailureKind::Quota, now);
        p2.set_quota_reset("b", now + 12345);
        assert_eq!(
            p2.snapshot_credentials()[0].quota_reset_unix,
            Some(now + 12345)
        );

        // 停用账号不会被迟到成功清掉配额标记。
        p2.report_success("b");
        assert_eq!(
            p2.snapshot_credentials()[0].quota_reset_unix,
            Some(now + 12345)
        );
    }

    /// 运行期的停用(`Entry::disabled`)**不得**写进落盘的 `cred.disabled`:否则一次额度耗尽
    /// 或两次 401/403 就把账号永久写死在磁盘上。
    #[test]
    fn runtime_stop_does_not_leak_into_the_persisted_snapshot() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);

        // 额度耗尽 → 运行期停用
        p.report_failure("a", FailureKind::Quota, 100);
        assert!(p.select(100).unwrap().id != "a", "a 本进程内不该再被选中");
        let snap = p.snapshot_credentials();
        let a = snap.iter().find(|c| c.id == "a").unwrap();
        assert!(!a.disabled, "运行期停用不得落盘");

        // 鉴权失败达阈值 → 同样只在内存
        p.report_failure("b", FailureKind::AuthAmbiguous, 100);
        p.report_failure("b", FailureKind::AuthAmbiguous, 100);
        let snap = p.snapshot_credentials();
        assert!(!snap.iter().find(|c| c.id == "b").unwrap().disabled);

        // 而这两条**该**持久化的路径必须照旧落盘
        p.set_disabled("a", true);
        assert!(
            p.snapshot_credentials()
                .iter()
                .find(|c| c.id == "a")
                .unwrap()
                .disabled,
            "管理员手工停用必须落盘"
        );
        let mut q = Pool::new(vec![cred("c", 1)], LbMode::Priority);
        q.report_failure("c", FailureKind::AuthInvalid, 100);
        assert!(
            q.snapshot_credentials()[0].disabled,
            "响应体确证的凭据失效必须落盘"
        );
    }

    /// 从管理面加进来的账号也必须在入池那一刻冻结机器 ID。
    ///
    /// 启动时的那一遍冻结只覆盖已在文件里的凭据。新增路径不补的话,后加账号的机器 ID 会随
    /// refreshToken 轮换而变。
    #[test]
    fn newly_added_credentials_get_a_frozen_machine_id() {
        let mut p = Pool::new(vec![], LbMode::Priority);
        let mut c = cred("ignored", 1);
        c.machine_id = None;
        let (id, _) = p.add_credential(c);
        let stored = p
            .snapshot_credentials()
            .into_iter()
            .find(|x| x.id == id)
            .unwrap();
        let mid = stored.machine_id.expect("入池即应冻结");
        assert_eq!(mid.len(), 64);
        assert!(mid.chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    /// 新加进来的账号必须**当场**参与选号,而不是等在用的那个坏掉才轮到。
    ///
    /// Priority 档是粘滞的:不解除粘滞的话,运营者新导入一个更高优先级的号(比如
    /// 大额度账号),池子仍旧粘在旧号上,要等旧号坏了才切——面板上号已经在了,流量却
    /// 纹丝不动。这与"改优先级必须当场生效"是同一条纪律。
    #[test]
    fn adding_a_higher_priority_account_takes_effect_immediately() {
        let mut p = Pool::new(vec![cred("old", 1)], LbMode::Priority);
        assert_eq!(p.select(0).unwrap().id, "old", "先粘在既有账号上");

        let mut fresh = cred("ignored", 1);
        fresh.priority = 1; // 比既有的 999 更优先
        let (new_id, _) = p.add_credential(fresh);
        assert_eq!(
            p.select(0).unwrap().id,
            new_id,
            "新导入的高优先级账号应当场顶上,而不是等旧号坏掉"
        );
    }

    /// `is_current` 必须如实反映粘住的那个账号。
    #[test]
    fn stats_report_which_account_is_current() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        assert!(
            p.stats(0).iter().all(|s| !s.is_current),
            "还没选过号时不该有 current"
        );
        let picked = p.select(0).unwrap().id;
        let cur: Vec<_> = p.stats(0).into_iter().filter(|s| s.is_current).collect();
        assert_eq!(cur.len(), 1, "有且只有一个 current");
        assert_eq!(cur[0].id, picked);
    }

    #[test]
    fn priority_sticks_to_one_account_instead_of_rotating() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        // 粘滞:连续挑 50 次必须**始终是同一个账号**。
        let first = p.select(0).unwrap().id;
        for _ in 0..50 {
            assert_eq!(
                p.select(0).unwrap().id,
                first,
                "Priority 档必须粘住同一个账号"
            );
        }
    }

    /// 粘住的账号一旦不可用,才切到下一个 —— 并且切过去之后同样粘住。
    #[test]
    fn priority_moves_on_only_when_the_current_account_becomes_unusable() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        let first = p.select(0).unwrap().id;
        // 让当前账号进入不可用(真凭据失效 → 禁用)
        p.report_failure(&first, FailureKind::AuthInvalid, 0);
        let second = p.select(0).unwrap().id;
        assert_ne!(second, first, "当前账号不可用后必须换人");
        for _ in 0..20 {
            assert_eq!(p.select(0).unwrap().id, second, "换人之后同样要粘住");
        }
    }

    #[test]
    fn select_with_exclude_skips_tried_ids() {
        use std::collections::HashSet;
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        // 排除 "a" → 只能选到 "b"(多次都一样)。
        let mut ex = HashSet::new();
        ex.insert("a".to_string());
        for _ in 0..5 {
            assert_eq!(p.select_with_exclude(0, &ex, None).unwrap().id, "b");
        }
        // 两个都排除 → None(即便都健康)。
        ex.insert("b".to_string());
        assert!(p.select_with_exclude(0, &ex, None).is_none());
        // 空排除集 → 行为等同 select(可选到任一健康账号)。
        let none: HashSet<String> = HashSet::new();
        assert!(p.select_with_exclude(0, &none, None).is_some());
    }

    /// 绑定必须在**选号层**生效,而不是"值传到了就算数",故这里直接断言选出来的账号。
    #[test]
    fn binding_restricts_selection_to_whitelisted_accounts() {
        use std::collections::HashSet;
        let none: HashSet<String> = HashSet::new();
        let mut p = Pool::new(
            vec![cred("3", 1), cred("7", 1), cred("9", 1)],
            LbMode::Priority,
        );
        // 只绑 7 号:选多少次都只能选到 7。
        let only7 = BoundCredentialIds(vec![7]);
        for _ in 0..10 {
            assert_eq!(
                p.select_with_exclude(0, &none, Some(&only7)).unwrap().id,
                "7"
            );
        }
        // 绑定 + 排除集叠加:绑 3/7 而 7 已试过 → 只剩 3。
        let three_seven = BoundCredentialIds(vec![3, 7]);
        let mut ex = HashSet::new();
        ex.insert("7".to_string());
        for _ in 0..10 {
            assert_eq!(
                p.select_with_exclude(0, &ex, Some(&three_seven))
                    .unwrap()
                    .id,
                "3"
            );
        }
        // 白名单指向池里不存在的账号 → 选不出(fail-closed,不回落到未授权账号)。
        let ghost = BoundCredentialIds(vec![4242]);
        assert!(p.select_with_exclude(0, &none, Some(&ghost)).is_none());
        // 白名单里唯一的账号因额度耗尽停用 → 同样选不出,不会漏给别的健康账号。
        p.report_failure("7", FailureKind::Quota, 100);
        assert!(p.select_with_exclude(200, &none, Some(&only7)).is_none());
        assert!(p.select_with_exclude(200, &none, None).is_some()); // 不受限时仍有健康账号
    }

    /// 非数值 id 在绑定在场时一律不放行(fail-closed);不受限时照选。
    #[test]
    fn binding_rejects_non_numeric_credential_ids() {
        use std::collections::HashSet;
        let none: HashSet<String> = HashSet::new();
        let mut p = Pool::new(vec![cred("uuid-abc", 1)], LbMode::Priority);
        assert!(
            p.select_with_exclude(0, &none, Some(&BoundCredentialIds(vec![1])))
                .is_none()
        );
        assert!(p.select_with_exclude(0, &none, None).is_some());
    }

    #[test]
    fn select_with_exclude_still_skips_disabled_and_cooldown() {
        use std::collections::HashSet;
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        // b 因额度耗尽停用;排除集为空但 b 仍不可选 → 只剩 a。
        p.report_failure("b", FailureKind::Quota, 100);
        let none: HashSet<String> = HashSet::new();
        for _ in 0..5 {
            assert_eq!(p.select_with_exclude(200, &none, None).unwrap().id, "a");
        }
        // 再把 a 也排除 → 无可选(b 已停用 + a 被排除)。
        let mut ex = HashSet::new();
        ex.insert("a".to_string());
        assert!(p.select_with_exclude(200, &ex, None).is_none());
    }

    #[test]
    fn auth_invalid_disables_permanently() {
        // 只有真凭据失效(响应体确认)才永久禁用。经 classify_with_body 得到 AuthInvalid。
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        let kind = classify_with_body(401, r#"{"error":"invalid_grant"}"#);
        assert_eq!(kind, FailureKind::AuthInvalid);
        p.report_failure("a", kind, 100);
        assert_eq!(p.active_count(100), 0); // 已禁用
        assert_eq!(p.active_count(1_000_000), 0); // 不随时间恢复
        assert!(p.select(1_000_000).is_none());
    }

    #[test]
    fn ambiguous_auth_stops_the_account_after_strikes_and_does_not_come_back() {
        // 裸 403(无失效信号)。
        //
        // 池里放**两个**账号:只有一个时,它停用后会触发"选不出账号"的自愈(见
        // `select_excluding_for_model`),那是另一条刻意的规则,会把这里要测的东西盖掉。
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        let kind = classify(403);
        assert_eq!(kind, FailureKind::AuthAmbiguous);
        p.report_failure("a", kind, 100);
        assert_eq!(p.select(100).unwrap().id, "a", "第 1 次还不该停用");
        p.report_failure("a", kind, 100);
        assert_eq!(
            p.select(100).unwrap().id,
            "b",
            "达阈值后停用,应换到另一个号"
        );
        // 关键:停用不随时间解除。有别的号可选时,判停的这个不会自行回池。
        assert_eq!(
            p.select(100 + 5 * 60 + 1).unwrap().id,
            "b",
            "被判不可用的账号不该在冷却后自行回池"
        );
        assert_eq!(p.select(100 + 86_400).unwrap().id, "b");
        // 只是内存态:重启或管理员重置可复活,避免把上游一次权限抖动变成永久损失。
        p.reset_failures("a");
        assert!(p.select(100 + 86_400).is_some(), "重置后应可复活");
    }

    /// 全池都被**运行期**判停时要有自愈:放回来重试一轮,而不是就此彻底不可用。
    ///
    /// 服务是常驻的。上游抖一阵把所有账号都判停后,若没有出路,池子要等人重启或逐个点重置
    /// 才能恢复。
    ///
    /// 但**三类不放**:持久禁用、上游确证的封禁、尚未到恢复时刻的配额。
    #[test]
    fn a_fully_stopped_pool_heals_itself_but_not_for_the_three_hard_verdicts() {
        let now = 1_000u64;
        // 运行期判停(鉴权歧义)→ 全池皆停 → 应放回来
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::AuthAmbiguous, now);
        p.report_failure("a", FailureKind::AuthAmbiguous, now);
        assert!(p.select(now).is_some(), "全池皆停时应放回来重试一轮");

        // 上游确证的封禁 → 不放
        let mut banned = Pool::new(vec![cred("b", 1)], LbMode::Priority);
        banned.report_failure_with_reason("b", FailureKind::AuthInvalid, StatusReason::Banned, now);
        assert!(banned.select(now).is_none(), "确证封禁的账号不得被自愈放回");

        // 管理员手工停用 → 不放
        let mut off = Pool::new(vec![cred("c", 1)], LbMode::Priority);
        off.set_disabled("c", true);
        assert!(off.select(now).is_none(), "手工停用的账号不得被自愈放回");

        // 配额未到恢复时刻 → 不放
        let mut q = Pool::new(vec![cred("d", 1)], LbMode::Priority);
        q.report_failure("d", FailureKind::Quota, now);
        assert!(q.select(now + 60).is_none(), "配额未到期不得被自愈放回");
    }

    #[test]
    fn quota_exhaustion_stops_using_the_account_instead_of_retrying_forever() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::Quota, 100);
        assert!(p.select(200).is_none());
        // 关键:恢复时刻之前**不会**像冷却那样过一会儿就自己回来。
        assert!(
            p.select(100 + 30 * 60 + 1).is_none(),
            "配额耗尽的账号不该自行回池"
        );
        assert!(p.select(100 + 86_400).is_none(), "一天后同样不该自行回池");
        // 管理员重置会同时清掉内存停用与恢复时刻,账号随即可选。
        p.reset_failures("a");
        assert!(p.select(100 + 86_400).is_some(), "重置后应可复活");
    }

    #[test]
    fn transient_cools_only_after_threshold() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::Transient, 100);
        p.report_failure("a", FailureKind::Transient, 100);
        assert!(p.select(100).is_some()); // 2 次还不冷却
        p.report_failure("a", FailureKind::Transient, 100);
        assert!(p.select(100).is_none()); // 第 3 次冷却
        assert!(p.select(100 + 91).is_some()); // 90 秒后恢复
        // 成功清零
        p.report_failure("a", FailureKind::Transient, 300);
        p.report_success("a");
        p.report_failure("a", FailureKind::Transient, 300);
        p.report_failure("a", FailureKind::Transient, 300);
        assert!(p.select(300).is_some()); // 清零后又要凑够 3 次
    }

    #[test]
    fn balanced_favors_higher_weight() {
        let mut p = Pool::new(vec![cred("a", 3), cred("b", 1)], LbMode::Balanced);
        let mut count_a = 0;
        let mut count_b = 0;
        for _ in 0..100 {
            match p.select(0).unwrap().id.as_str() {
                "a" => count_a += 1,
                "b" => count_b += 1,
                other => panic!("unexpected id: {other}"),
            }
        }
        assert_eq!(count_a + count_b, 100);
        assert!(count_a > count_b);
        assert!(count_a >= 2 * count_b);
    }

    /// set_mode 运行期切换即时改变选择行为:priority 下粘住同一个账号;
    /// 切到 balanced 后高权(a:3)明显多于低权(b:1)。证明 admin PUT load-balancing
    /// 调 pool.set_mode 后无需重建池即生效。
    #[test]
    fn set_mode_switches_selection_behavior_live() {
        let mut p = Pool::new(vec![cred("a", 3), cred("b", 1)], LbMode::Priority);
        // priority:粘滞 → 100 次全落在同一个账号上。
        let mut a0 = 0;
        for _ in 0..100 {
            if p.select(0).unwrap().id == "a" {
                a0 += 1;
            }
        }
        assert_eq!(a0, 100, "priority 是粘滞的,不该分散到两个账号");

        // 运行期切到 balanced → 高权 a 明显多于低权 b。
        p.set_mode(LbMode::Balanced);
        let mut a1 = 0;
        for _ in 0..100 {
            if p.select(0).unwrap().id == "a" {
                a1 += 1;
            }
        }
        assert!(a1 >= 70, "balanced should favor higher weight, got a={a1}");
    }

    #[test]
    fn disabled_credential_is_excluded_from_selection() {
        let mut disabled_cred = cred("bad", 1);
        disabled_cred.disabled = true;
        let mut p = Pool::new(vec![disabled_cred, cred("ok", 1)], LbMode::Priority);
        assert_eq!(p.active_count(0), 1);
        for _ in 0..5 {
            assert_eq!(p.select(0).unwrap().id, "ok");
        }
    }

    #[test]
    fn rpm_limit_blocks_after_threshold_then_recovers_outside_window() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.set_max_rpm(2);
        assert_eq!(p.select(1000).unwrap().id, "a");
        assert_eq!(p.select(1000).unwrap().id, "a");
        assert!(p.select(1000).is_none()); // 同窗口内第 3 次超限
        assert_eq!(p.select(1061).unwrap().id, "a"); // 超 60s 窗口,旧时刻滑出
    }

    #[test]
    fn rpm_readout_counts_window_and_slides_out() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        // 未知 id → None
        assert_eq!(p.rpm_of("nope", 1000), None);
        // 初始 0
        assert_eq!(p.rpm_of("a", 1000), Some(0));
        // 选 3 次:两账号的窗口计数之和为 3
        p.select(1000);
        p.select(1000);
        p.select(1000);
        let a = p.rpm_of("a", 1000).unwrap();
        let b = p.rpm_of("b", 1000).unwrap();
        assert_eq!(a + b, 3);
        // rpm_all 与逐个一致,且总和守恒
        let all: std::collections::HashMap<_, _> = p.rpm_all(1000).into_iter().collect();
        assert_eq!(all["a"], a);
        assert_eq!(all["b"], b);
        // 只读:重复读不改动计数
        assert_eq!(p.rpm_of("a", 1000), Some(a));
        // 越过 60s 窗口后旧时刻滑出 → 0
        assert_eq!(p.rpm_of("a", 1061), Some(0));
        assert_eq!(p.rpm_of("b", 1061), Some(0));
        // AccountStat.rpm 与 rpm_of 同口径
        let st = p.stats(1000);
        let sa = st.iter().find(|s| s.id == "a").unwrap();
        assert_eq!(sa.rpm, a);
    }

    #[test]
    fn zero_max_rpm_is_unlimited_regression() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        // 不 set_max_rpm,默认 0 = 无限
        for _ in 0..5 {
            assert!(p.select(1000).is_some());
        }
    }

    #[test]
    fn rpm_limit_spreads_across_accounts_then_exhausts() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        p.set_max_rpm(1);
        let first = p.select(1000).unwrap().id;
        let second = p.select(1000).unwrap().id;
        assert_ne!(first, second); // a 满后跳到 b
        assert!(p.select(1000).is_none()); // 两个都超限
    }

    #[test]
    fn stats_tracks_requests_and_last_used() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        let picked = p.select(500).unwrap().id;
        let stats = p.stats(500);
        assert_eq!(stats.len(), 2);
        let picked_stat = stats.iter().find(|s| s.id == picked).unwrap();
        assert!(picked_stat.requests > 0);
        assert_eq!(picked_stat.last_used_unix, 500);
        let other_stat = stats.iter().find(|s| s.id != picked).unwrap();
        assert_eq!(other_stat.requests, 0);
        assert_eq!(other_stat.last_used_unix, 0);
    }

    #[test]
    fn stats_reflects_success_count() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_success("a");
        let stats = p.stats(0);
        assert_eq!(stats[0].successes, 1);
    }

    #[test]
    fn stats_reflects_auth_failure() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::AuthInvalid, 100);
        let stats = p.stats(100);
        assert_eq!(stats[0].failures, 1);
        assert!(stats[0].disabled);
    }

    #[test]
    fn stats_reflects_quota_exhaustion_as_disabled() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure("a", FailureKind::Quota, 100);
        let stats = p.stats(100);
        assert_eq!(stats[0].failures, 1);
        // 额度耗尽是"停用"而不是"冷却中",面板不该显示冷却倒计时。
        assert!(stats[0].disabled);
        assert!(!stats[0].in_cooldown);
    }

    #[test]
    fn account_stat_serializes_to_json() {
        let p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        let stats = p.stats(0);
        let value = serde_json::to_value(&stats[0]).unwrap();
        assert_eq!(value["id"], "a");
        assert_eq!(value["requests"], 0);
        assert_eq!(value["successes"], 0);
        assert_eq!(value["failures"], 0);
        assert_eq!(value["last_used_unix"], 0);
        assert_eq!(value["disabled"], false);
        assert_eq!(value["cooldown_until"], 0);
        assert_eq!(value["in_cooldown"], false);
        assert_eq!(value["auth_method"], "social");
        assert_eq!(value["region"], "us-east-1");
        assert_eq!(value["email"], serde_json::Value::Null);
    }

    #[test]
    fn set_disabled_toggles_and_excludes_from_selection() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        assert!(p.set_disabled("a", true));
        let stats = p.stats(0);
        let a_stat = stats.iter().find(|s| s.id == "a").unwrap();
        assert!(a_stat.disabled);
        // select 只应挑到 b(a 被禁用)
        for _ in 0..5 {
            assert_eq!(p.select(0).unwrap().id, "b");
        }
        // 恢复
        assert!(p.set_disabled("a", false));
        let stats = p.stats(0);
        let a_stat = stats.iter().find(|s| s.id == "a").unwrap();
        assert!(!a_stat.disabled);
        // 不存在的账号返回 false
        assert!(!p.set_disabled("nope", true));
    }

    #[test]
    fn account_stat_metadata_matches_credential() {
        let mut idc_cred = cred("idc-acct", 1);
        idc_cred.auth = AuthMethod::Idc;
        idc_cred.region = "eu-west-1".into();
        idc_cred.email = Some("user@example.com".into());
        let p = Pool::new(vec![idc_cred], LbMode::Priority);
        let stats = p.stats(0);
        assert_eq!(stats[0].auth_method, "idc");
        assert_eq!(stats[0].region, "eu-west-1");
        assert_eq!(stats[0].email.as_deref(), Some("user@example.com"));
    }

    #[test]
    fn add_credential_assigns_sequential_numeric_ids() {
        let mut p = Pool::new(vec![cred("5", 1), cred("9", 1)], LbMode::Priority);
        // 空入参 id 会被忽略,分配 max(5,9)+1 = 10
        let mut new_cred = cred("ignored", 2);
        new_cred.email = Some("new@example.com".into());
        let (id, email) = p.add_credential(new_cred);
        assert_eq!(id, "10");
        assert_eq!(email.as_deref(), Some("new@example.com"));
        // 立即可被选择(健康态)
        assert_eq!(p.active_count(0), 3);
        // 快照包含新凭据且 id 已重写
        let snap = p.snapshot_credentials();
        assert!(snap.iter().any(|c| c.id == "10" && c.weight == 2));
    }

    #[test]
    fn add_credential_to_empty_pool_starts_at_one() {
        let mut p = Pool::new(vec![], LbMode::Priority);
        let (id, _) = p.add_credential(cred("x", 1));
        assert_eq!(id, "1");
        assert_eq!(p.snapshot_credentials().len(), 1);
    }

    #[test]
    fn update_credential_changes_only_provided_fields() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        let upd = CredentialUpdate {
            email: Some("changed@example.com".into()),
            weight: Some(7),
            refresh_token: Some("new-rt".into()),
            ..Default::default()
        };
        assert!(p.update_credential("a", upd));
        let snap = p.snapshot_credentials();
        let c = &snap[0];
        assert_eq!(c.email.as_deref(), Some("changed@example.com"));
        assert_eq!(c.weight, 7);
        assert_eq!(c.refresh_token, "new-rt");
        // 未提供的字段保持不变
        assert_eq!(c.access_token, "at");
        assert_eq!(c.region, "us-east-1");
        // 未知 id → false
        assert!(!p.update_credential("nope", CredentialUpdate::default()));
    }

    #[test]
    fn update_credential_tokens_rotates_in_place() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        assert!(p.update_credential_tokens("a", "new-at".into(), "new-rt".into(), 9999));
        let snap = p.snapshot_credentials();
        let c = &snap[0];
        assert_eq!(c.access_token, "new-at");
        assert_eq!(c.refresh_token, "new-rt");
        assert_eq!(c.expires_at_unix, 9999);
        // 其它字段不受影响
        assert_eq!(c.region, "us-east-1");
        assert_eq!(c.weight, 1);
        // 未知 id → false
        assert!(!p.update_credential_tokens("nope", "x".into(), "y".into(), 1));
    }

    #[test]
    fn remove_credential_drops_entry() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        assert!(p.remove_credential("a"));
        let snap = p.snapshot_credentials();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].id, "b");
        // 再删同一个 → false
        assert!(!p.remove_credential("a"));
        // 池只剩 b 可选
        assert_eq!(p.select(0).unwrap().id, "b");
    }

    #[test]
    fn set_priority_writes_priority_not_weight() {
        let mut p = Pool::new(vec![cred("a", 7)], LbMode::Priority);
        assert!(p.set_priority("a", 5));
        let c = &p.snapshot_credentials()[0];
        assert_eq!(c.priority, 5, "应写 priority");
        assert_eq!(
            c.weight, 7,
            "**不得**顺手改 weight —— 此前二者被混成一个字段,于是「设置优先级」\
             实际改的是权重,而 Priority 档根本不看权重,按钮等于空操作"
        );
        // 0 是合法的最高优先级(不再钳到 1);负数钳到 0
        assert!(p.set_priority("a", 0));
        assert_eq!(p.snapshot_credentials()[0].priority, 0);
        assert!(p.set_priority("a", -3));
        assert_eq!(p.snapshot_credentials()[0].priority, 0);
        // 未知 id → false
        assert!(!p.set_priority("nope", 2));
    }

    #[test]
    fn late_success_preserves_newer_faults() {
        let mut p = Pool::new(vec![cred("a", 0)], LbMode::Priority);
        let started = std::time::Instant::now();
        p.report_failure_with_reason("a", FailureKind::Transient, StatusReason::Throttled, 100);
        p.report_success_started("a", started);
        let stat = &p.stats(100)[0];
        assert_eq!(stat.successes, 1);
        assert_eq!(stat.strikes, 1);
        p.report_failure("a", FailureKind::Quota, 100);
        let reset = p.snapshot_credentials()[0].quota_reset_unix;
        p.report_success_started("a", started);
        assert_eq!(p.snapshot_credentials()[0].quota_reset_unix, reset);
        assert!(p.stats(100)[0].disabled);
    }

    #[test]
    fn reset_failures_clears_strikes_and_cooldown() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        // 打到配额停用
        p.report_failure("a", FailureKind::Quota, 100);
        assert!(p.select(200).is_none()); // 已停用
        assert!(p.reset_failures("a"));
        assert!(p.select(200).is_some()); // 重置后立即可选
        // strikes 也清零
        p.report_failure("a", FailureKind::Transient, 300);
        p.report_failure("a", FailureKind::Transient, 300);
        assert!(p.reset_failures("a"));
        let st = p.stats(300);
        assert_eq!(st[0].strikes, 0);
        // 未知 id → false
        assert!(!p.reset_failures("nope"));
    }

    #[test]
    fn classify_refresh_failure_uses_token_endpoint_semantics() {
        // OAuth/OIDC token 端点用 400 + invalid_grant 表达"授权已作废" → AuthInvalid(永久禁用)。
        assert_eq!(
            classify_refresh_failure(400, r#"{"error":"invalid_grant"}"#),
            FailureKind::AuthInvalid
        );
        assert_eq!(
            classify_refresh_failure(400, r#"{"__type":"InvalidGrantException"}"#),
            FailureKind::AuthInvalid
        );
        // 5xx / 网关错误 → Transient(记 strike,不禁用)。
        assert_eq!(
            classify_refresh_failure(503, "upstream unavailable"),
            FailureKind::Transient
        );
        assert_eq!(classify_refresh_failure(0, ""), FailureKind::Transient);
        // 可自愈信号优先短路 → AuthAmbiguous,不永久禁用。
        assert_eq!(
            classify_refresh_failure(400, r#"{"__type":"ThrottlingException"}"#),
            FailureKind::AuthAmbiguous
        );
        // 401/403 但无确证(上游只说 "Bad credentials")→ AuthAmbiguous,不永久禁用。
        assert_eq!(
            classify_refresh_failure(401, r#"{"message":"Bad credentials"}"#),
            FailureKind::AuthAmbiguous
        );
        // 刷新被限流是瞬时错误,不是账号额度耗尽。
        assert_eq!(classify_refresh_failure(429, ""), FailureKind::Transient);
    }

    /// 永久禁用只允许发生在上游"真的在报授权作废"的状态码(400/401/403)上;其余状态码
    /// 哪怕体里恰好带 invalid 字样(网关 HTML 错误页/代理文案),也不得永久禁用。
    #[test]
    fn classify_refresh_failure_confines_permanent_disable_to_auth_statuses() {
        // (a) 5xx + 看着像 invalid_grant 的体 → AuthAmbiguous,**不**永久禁用。
        for status in [500u16, 502, 503, 504] {
            assert_eq!(
                classify_refresh_failure(status, r#"{"error":"invalid_grant"}"#),
                FailureKind::AuthAmbiguous,
                "status {status} 不得因体里带 invalid_grant 就永久禁用"
            );
        }
        // 网关/代理返回的 HTML 错误页里出现 "...is invalid." 之类措辞,同样不永久禁用。
        assert_eq!(
            classify_refresh_failure(
                502,
                "<html><body>Bad Gateway: the upstream response is invalid.</body></html>"
            ),
            FailureKind::AuthAmbiguous
        );
        assert_eq!(
            classify_refresh_failure(404, r#"{"__type":"InvalidGrantException"}"#),
            FailureKind::AuthAmbiguous
        );
        // 传输层无 HTTP 应答(status=0,ensure_fresh 用 0 传短标签)→ 也不得禁用。
        assert_eq!(
            classify_refresh_failure(0, "connect error: invalid_token"),
            FailureKind::AuthAmbiguous
        );

        // (b) 真正的 invalid_grant 状态码(token 端点 400,以及 401/403)→ 仍然永久禁用。
        for status in [400u16, 401, 403] {
            assert_eq!(
                classify_refresh_failure(status, r#"{"error":"invalid_grant"}"#),
                FailureKind::AuthInvalid,
                "status {status} + invalid_grant 必须仍判永久失效"
            );
        }
        assert_eq!(
            classify_refresh_failure(401, r#"{"__type":"UnauthorizedException"}"#),
            FailureKind::AuthInvalid
        );

        // (c) 瞬时类判定不受影响:无失效标记的 5xx / 无体 / 传输层错误仍是 Transient。
        assert_eq!(
            classify_refresh_failure(500, "internal error"),
            FailureKind::Transient
        );
        assert_eq!(classify_refresh_failure(502, ""), FailureKind::Transient);
        assert_eq!(
            classify_refresh_failure(0, "connection timed out"),
            FailureKind::Transient
        );
        // 可自愈信号仍最先短路(即便状态码是 400/401/403)。
        assert_eq!(
            classify_refresh_failure(400, r#"{"__type":"ExpiredTokenException"}"#),
            FailureKind::AuthAmbiguous
        );
        assert_eq!(
            classify_refresh_failure(503, r#"{"__type":"ThrottlingException"}"#),
            FailureKind::AuthAmbiguous
        );
    }

    #[test]
    fn disabled_state_is_mirrored_into_persisted_snapshot() {
        // 手工停用与 AuthInvalid 永久禁用都必须同时进入待落盘的凭据,否则重启/下次落盘即丢失。
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        assert!(p.set_disabled("a", true));
        let snap = p.snapshot_credentials();
        assert!(snap.iter().find(|c| c.id == "a").unwrap().disabled);
        assert!(!snap.iter().find(|c| c.id == "b").unwrap().disabled);
        // 复活也要落到凭据上。
        assert!(p.set_disabled("a", false));
        assert!(!p.snapshot_credentials()[0].disabled);
        // AuthInvalid 触发的永久禁用同样同步。
        p.report_failure("b", FailureKind::AuthInvalid, 100);
        let snap = p.snapshot_credentials();
        assert!(snap.iter().find(|c| c.id == "b").unwrap().disabled);
        // 用快照重建池(模拟落盘 → 重启加载):禁用态仍在。
        let p2 = Pool::new(snap, LbMode::Priority);
        assert_eq!(p2.active_count(1_000_000), 1);
    }

    #[test]
    fn unconfirmed_refresh_downgrades_auth_invalid_to_cooldown() {
        // 换新令牌因传输层错误未成行 → 紧随其后的 AuthInvalid 缺乏确证,降级为 AuthAmbiguous。
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        assert!(p.note_refresh_transport_failure("a"));
        p.report_failure("a", FailureKind::AuthInvalid, 100);
        let st = p.stats(100);
        assert!(!st[0].disabled, "传输层刷新失败后不得永久禁用");
        assert!(p.select(100).is_some(), "首次降级只记 1 strike,账号仍可用");
        // 标记是一次性的:再来一次 AuthInvalid(此时已无未成行的刷新)照常永久禁用。
        p.report_failure("a", FailureKind::AuthInvalid, 100);
        assert!(p.stats(100)[0].disabled);
        // 未知 id → false。
        assert!(!p.note_refresh_transport_failure("nope"));
    }

    #[test]
    fn successful_refresh_writeback_clears_unconfirmed_refresh() {
        // 换新令牌成功写回 → 标记清除,后续真失效判定不再被误降级。
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.note_refresh_transport_failure("a");
        assert!(p.update_credential_tokens("a", "new-at".into(), "rt".into(), 9999));
        p.report_failure("a", FailureKind::AuthInvalid, 100);
        assert!(p.stats(100)[0].disabled, "标记已清除,应照常永久禁用");
    }

    #[test]
    fn next_id_is_monotonic_and_never_reuses_removed_numbers() {
        let mut p = Pool::new(vec![cred("1", 1), cred("2", 1)], LbMode::Priority);
        let (id3, _) = p.add_credential(cred("ignored", 1));
        assert_eq!(id3, "3");
        // 删掉末号账号后再新增:**不得**复用 3(按 max+1 分配就会复用)。
        assert!(p.remove_credential("3"));
        let (id4, _) = p.add_credential(cred("ignored", 1));
        assert_eq!(id4, "4", "已删除的编号不得被复用");
        // 全删空后仍继续递增。
        assert!(p.remove_credential("1"));
        assert!(p.remove_credential("2"));
        assert!(p.remove_credential("4"));
        let (id5, _) = p.add_credential(cred("ignored", 1));
        assert_eq!(id5, "5");
        assert_eq!(p.next_id_hint(), 6);
    }

    #[test]
    fn with_next_id_takes_persisted_high_water_mark() {
        // 持久化的高水位大于现有 id → 以高水位为准(重启后不复用已删除编号)。
        let mut p = Pool::with_next_id(vec![cred("2", 1)], LbMode::Priority, 9);
        assert_eq!(p.next_id_hint(), 9);
        assert_eq!(p.add_credential(cred("x", 1)).0, "9");
        // 无高水位记录(旧文件)→ 平滑退化为 max(现有 id)+1。
        let p2 = Pool::with_next_id(vec![cred("7", 1)], LbMode::Priority, 0);
        assert_eq!(p2.next_id_hint(), 8);
        // 高水位落后于现有 id(手工编辑过 credentials.json)→ 取现有 id 最大值 +1。
        let p3 = Pool::with_next_id(vec![cred("20", 1)], LbMode::Priority, 3);
        assert_eq!(p3.next_id_hint(), 21);
    }

    #[test]
    fn update_credential_tokens_checked_rejects_identity_mismatch() {
        let mut p = Pool::new(vec![cred("1", 1)], LbMode::Priority);
        // 身份一致 → 正常写回。
        assert!(p.update_credential_tokens_checked(
            "1",
            "rt",
            "new-at".into(),
            "new-rt".into(),
            9999
        ));
        assert_eq!(p.snapshot_credentials()[0].access_token, "new-at");
        // 该 id 上的账号已换人(refresh_token 不再是发起刷新时那个)→ 拒绝写回、不改动。
        assert!(!p.update_credential_tokens_checked(
            "1",
            "rt",
            "stale-at".into(),
            "stale-rt".into(),
            1
        ));
        let snap = p.snapshot_credentials();
        assert_eq!(snap[0].access_token, "new-at");
        assert_eq!(snap[0].refresh_token, "new-rt");
        assert_eq!(snap[0].expires_at_unix, 9999);
        // 未知 id → false。
        assert!(!p.update_credential_tokens_checked("nope", "rt", "x".into(), "y".into(), 1));
    }

    #[test]
    fn account_stat_never_leaks_secret_tokens() {
        let mut secret_cred = cred("secret-acct", 1);
        secret_cred.access_token = "SEKRET-AT".into();
        secret_cred.refresh_token = "SEKRET-RT".into();
        secret_cred.client_secret = Some("SEKRET-CS".into());
        let p = Pool::new(vec![secret_cred], LbMode::Priority);
        let stats = p.stats(0);
        let serialized = serde_json::to_string(&stats[0]).unwrap();
        assert!(!serialized.contains("SEKRET-AT"));
        assert!(!serialized.contains("SEKRET-RT"));
        assert!(!serialized.contains("SEKRET-CS"));
        assert!(!serialized.contains("accessToken"));
        assert!(!serialized.contains("refreshToken"));
    }

    /// 封禁不是计时器能解除的:无论过多久,封禁号都不得被选中,也不得计入可用数。
    #[test]
    fn banned_account_is_neither_active_nor_counted_nor_selected() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        assert_eq!(p.active_count(0), 2);

        p.report_failure_with_reason("a", FailureKind::AuthAmbiguous, StatusReason::Banned, 0);

        // 时间推到任何冷却都早已过期之后
        let long_after = 10_000_000;
        assert_eq!(
            p.active_count(long_after),
            1,
            "封禁号不得计入可用数,哪怕冷却已过"
        );
        for _ in 0..10 {
            let picked = p.select(long_after).expect("另一个健康号仍可选");
            assert_eq!(picked.id, "b", "封禁号不得被选中");
        }
    }

    /// 封禁号被挡在选号之外,等不到一次成功来清标签,要靠「重置」放回。
    /// 只清计时器不清结论的话,这个按钮对封禁号就是空操作。
    #[test]
    fn reset_clears_the_banned_verdict_so_the_account_can_come_back() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure_with_reason("a", FailureKind::AuthAmbiguous, StatusReason::Banned, 0);
        assert_eq!(p.active_count(10_000_000), 0);

        assert!(p.reset_failures("a"));

        assert_eq!(p.stats(0)[0].status_reason, "none", "重置须清掉封禁结论");
        assert_eq!(p.active_count(0), 1, "重置后账号回到可用池");
        assert!(p.select(0).is_some());
    }

    /// 封禁结论必须跨重启活下来。只活在内存里的话,重启就会把它抹掉,账号重新变成可选,
    /// 直到再失败一次才又被挡住。
    #[test]
    fn banned_verdict_survives_a_restart() {
        let mut p = Pool::new(vec![cred("a", 1), cred("b", 1)], LbMode::Priority);
        p.report_failure_with_reason("a", FailureKind::AuthAmbiguous, StatusReason::Banned, 0);

        // 模拟落盘 → 重启 → 从盘上重新加载
        let persisted = p.snapshot_credentials();
        let reloaded = Pool::new(persisted, LbMode::Priority);

        assert_eq!(
            reloaded.stats(0)[0].status_reason,
            "banned",
            "结论没落盘,重启后封禁账号会悄悄回池"
        );
        assert_eq!(
            reloaded.active_count(10_000_000),
            1,
            "重启后封禁号仍不计入可用"
        );
    }

    /// 反过来:重置清掉的结论也要落盘,否则重启后封禁标签又冒出来。
    #[test]
    fn reset_is_also_persisted() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        p.report_failure_with_reason("a", FailureKind::AuthAmbiguous, StatusReason::Banned, 0);
        p.reset_failures("a");

        let reloaded = Pool::new(p.snapshot_credentials(), LbMode::Priority);
        assert_eq!(reloaded.stats(0)[0].status_reason, "none");
        assert_eq!(reloaded.active_count(0), 1);
    }

    /// 上游对超长请求回 `400 CONTENT_LENGTH_EXCEEDS_THRESHOLD`。这是**请求本身**的问题,
    /// 换任何账号都同样失败,故必须判成 `InvalidRequest`(不重试/不冷却/不累计 strike)。
    ///
    /// 落进 `Transient` 的话,一个超长请求会跨账号重试一遍,**每换一个账号就记一次 strike**,
    /// 可能让健康账号进冷却。
    #[test]
    fn oversized_request_is_a_request_error_not_an_account_failure() {
        let body =
            r#"{"message":"Input is too long.","reason":"CONTENT_LENGTH_EXCEEDS_THRESHOLD"}"#;
        assert_eq!(classify_with_body(400, body), FailureKind::InvalidRequest);
        assert!(body_signals_invalid_request(body));
    }

    /// `InvalidRequest` 落到池里必须什么都不做:不禁用、不冷却、不攒 strike。
    /// 这是"一个坏请求不会打伤整池账号"的最后一道保障。
    #[test]
    fn invalid_request_leaves_the_account_untouched() {
        let mut p = Pool::new(vec![cred("a", 1)], LbMode::Priority);
        for _ in 0..10 {
            p.report_failure_with_reason("a", FailureKind::InvalidRequest, StatusReason::None, 0);
        }
        let st = &p.stats(0)[0];
        assert_eq!(st.strikes, 0, "确定性请求错误不得累计 strike");
        assert!(!st.disabled, "不得禁用");
        assert!(!st.in_cooldown, "不得进冷却");
        assert_eq!(p.active_count(0), 1, "账号必须仍然可用");
    }

    /// 不同 reason 的文案必须分开:笼统套一句"模型不可用"会把"上下文超长"
    /// 讲成完全无关的另一回事,使用者照着去换模型,换多少次都没用。
    #[test]
    fn message_names_the_actual_reason() {
        let too_long =
            r#"{"message":"Input is too long.","reason":"CONTENT_LENGTH_EXCEEDS_THRESHOLD"}"#;
        let m = invalid_request_message(too_long, "claude-sonnet-4.5");
        assert!(m.contains("too long"), "须点明是长度问题: {m}");
        assert!(!m.contains("Invalid model"), "不得误报成模型不可用: {m}");

        let bad_model = r#"{"reason":"INVALID_MODEL_ID"}"#;
        let m2 = invalid_request_message(bad_model, "claude-opus-4.6");
        assert!(m2.contains("claude-opus-4.6"), "须点名是哪个模型: {m2}");
        assert!(!m2.contains("too long"));
    }

    /// `TOOL_CONFIG_MISSING` 是兜底档:正常情况下中枢不该造出这种请求(转换层会从历史补齐
    /// 工具规格),但万一仍然发生,必须当场以 400 告知,而**不是**当成瞬时错误跨账号重试,
    /// 给健康账号记 strike。
    #[test]
    fn missing_tool_config_is_a_request_error_not_an_account_failure() {
        let body = r#"{"message":"Bedrock error message: The toolConfig field must be defined when using toolUse and toolResult content blocks.","reason":"TOOL_CONFIG_MISSING"}"#;
        assert_eq!(classify_with_body(400, body), FailureKind::InvalidRequest);
        assert!(body_signals_invalid_request(body));

        let m = invalid_request_message(body, "claude-sonnet-4.5");
        assert!(
            m.contains("Tool configuration missing"),
            "须点明是工具定义缺失: {m}"
        );
        assert!(!m.contains("too long"), "不得串成上下文超长: {m}");
        assert!(!m.contains("Invalid model"), "不得串成模型不可用: {m}");
    }

    /// 声明了 `authMethod=api_key` 却没给 `kiroApiKey` 的凭据,**入池即禁用**。
    ///
    /// 它取不到 bearer,又因为 `is_api_key()` 取并集而被判定为 API Key 凭据(故不刷新),
    /// 留在池里只会在跨账号重试里反复空转 —— 每次选中都在同一处失败。
    #[test]
    fn a_credential_claiming_api_key_without_one_is_disabled_on_load() {
        let mut c = cred("bad", 1);
        c.auth = crate::kiro::credential::AuthMethod::ApiKey;
        c.kiro_api_key = None;
        let p = Pool::new(vec![c], LbMode::Priority);
        assert_eq!(p.active_count(0), 0, "配置自相矛盾的凭据不得进入可用池");
        assert!(p.stats(0)[0].disabled);
    }

    /// 「重置」不得救活配置无效的凭据:重置只清 strike/冷却/结论,改不了"声明了
    /// api_key 却没有 key"这件事,复活后立刻重新走回同一条错误路径。
    #[test]
    fn reset_refuses_to_revive_an_invalid_api_key_config() {
        let mut c = cred("bad", 1);
        c.auth = crate::kiro::credential::AuthMethod::ApiKey;
        c.kiro_api_key = None;
        let mut p = Pool::new(vec![c], LbMode::Priority);

        assert!(!p.reset_failures("bad"), "重置须拒绝配置无效的凭据");
        assert_eq!(p.active_count(0), 0, "拒绝之后它仍不得回到可用池");
    }

    /// 对照:配置完整的 API Key 凭据照常入池可用。
    #[test]
    fn a_well_formed_api_key_credential_is_usable() {
        let mut c = cred("good", 1);
        c.auth = crate::kiro::credential::AuthMethod::ApiKey;
        c.kiro_api_key = Some("ksk_abc".into());
        let p = Pool::new(vec![c], LbMode::Priority);
        assert_eq!(p.active_count(0), 1);
    }
}
