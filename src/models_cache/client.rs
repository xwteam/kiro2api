//! 上游 `ListAvailableModels` 客户端:拉取一个账号可用的模型清单。
//!
//! 主机、方法和请求体随客户端身份(`ide-runtime` / `ide` / `cli`)不同,
//! 见 [`fetch_available_models`] 与 [`fetch_at`] 的各分支。
//! 客户端身份(machine_id/kiro_version 等)复用与数据面一致的口径。

use crate::kiro::credential::Credential;
use crate::kiro::provider::Impersonation;
use crate::models_cache::model::AvailableModelsResponse;

/// 上游错误体里回带的说明文字截断上限(字符数),避免超长响应刷爆日志/响应。
const UPSTREAM_MSG_MAX: usize = 300;

/// 拉取模型清单时的失败原因。
#[derive(Debug)]
pub enum ModelsError {
    /// 网络/传输错误。
    Http,
    /// 上游非 2xx:携带状态码 + 从响应体解析出的说明文字(供管理员看清真因,
    /// 如 AWS "Your User ID ... temporarily is suspended")。
    Upstream { status: u16, message: String },
    /// 响应体解析失败。
    Decode,
}

impl std::fmt::Display for ModelsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModelsError::Http => write!(f, "models http error"),
            ModelsError::Upstream { status, message } => {
                write!(f, "models upstream HTTP {status}: {message}")
            }
            ModelsError::Decode => write!(f, "models decode error"),
        }
    }
}
impl std::error::Error for ModelsError {}

impl ModelsError {
    /// 是否为上游鉴权失败(401/403)——供"强制刷新令牌 + 重试一次"判定。
    /// 只看状态码,与错误体文字无关。
    pub fn is_auth(&self) -> bool {
        matches!(
            self,
            ModelsError::Upstream {
                status: 401 | 403,
                ..
            }
        )
    }
}

/// 从上游 amz-json 错误体里抽 `message` 字段;拿不到则回落到原始文本(去空白)。
/// 结果按 [`UPSTREAM_MSG_MAX`] 字符截断。
fn extract_amz_message(body: &str) -> String {
    let raw = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            // amz-json 错误体常见形态:{"__type":"...","message":"..."} 或 {"Message":"..."}。
            v.get("message")
                .or_else(|| v.get("Message"))
                .and_then(|m| m.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| body.trim().to_string());
    truncate_chars(&raw, UPSTREAM_MSG_MAX)
}

/// 按字符(非字节)截断,避免切断多字节 UTF-8;超长时以 `…` 收尾。
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// 旧 IDE 身份(`ide`)的 `X-Amz-Target`:`{service}.{operation}`。
const AMZ_TARGET: &str = "AmazonCodeWhispererService.ListAvailableModels";

/// 旧 IDE 身份(`ide`)的 base:`https://codewhisperer.{region}.amazonaws.com`(控制面/元数据同 host)。
fn region_base(region: &str) -> String {
    format!("https://codewhisperer.{region}.amazonaws.com")
}

/// 旧 IDE 身份(`ide`)的**备用**主机。
///
/// `codewhisperer.{region}` 并非每个 region 都有;主机不存在时只会得到传输层错误,
/// 面板上看不出原因。改打 `q.{region}` 再试一次,尽量拿到真实的 HTTP 应答,
/// 把上游给出的说明带给运营者。
fn region_base_fallback(region: &str) -> String {
    format!("https://q.{region}.amazonaws.com")
}

/// 由凭据 + 配置构造客户端身份。
fn impersonation_for(cred: &Credential, cfg: &crate::config::Config) -> Impersonation {
    // 收口到唯一入口,理由同 `balance::client`。
    Impersonation::for_credential(cred, cfg)
}

/// 组装旧 IDE 身份(`ide`)的请求体:`{"origin":"AI_EDITOR"[,"profileArn":"<arn>"]}`。
fn build_body(profile_arn: Option<&str>) -> Vec<u8> {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "origin".to_string(),
        serde_json::Value::String("AI_EDITOR".to_string()),
    );
    if let Some(arn) = profile_arn
        && !arn.is_empty()
    {
        obj.insert(
            "profileArn".to_string(),
            serde_json::Value::String(arn.to_string()),
        );
    }
    serde_json::to_vec(&serde_json::Value::Object(obj)).unwrap_or_else(|_| b"{}".to_vec())
}

/// IDE 新服务路径的模型列表:新控制面主机上的
/// `GET /List-Available-Models?origin=AI_EDITOR[&profileArn=…][&nextToken=…]`,无请求体、
/// 不带 `x-amz-target`,最多翻 10 页。
async fn fetch_ide_runtime(
    client: &reqwest::Client,
    base: &str,
    cred: &Credential,
    imp: &Impersonation,
) -> Result<AvailableModelsResponse, ModelsError> {
    let suffix = crate::kiro::provider::ide_runtime_ua_suffix(imp);
    let mut all = AvailableModelsResponse::default();
    let mut next: Option<String> = None;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..10 {
        let mut url = format!(
            "{}/List-Available-Models?origin=AI_EDITOR",
            base.trim_end_matches('/')
        );
        if let Some(arn) = cred.profile_arn.as_deref().filter(|s| !s.is_empty()) {
            url.push_str(&format!(
                "&profileArn={}",
                crate::balance::client::pct_encode(arn)
            ));
        }
        if let Some(token) = &next {
            url.push_str(&format!(
                "&nextToken={}",
                crate::balance::client::pct_encode(token)
            ));
        }
        let mut req = client
            .get(&url)
            .header("connection", "close")
            .header("x-amz-user-agent", format!("aws-sdk-js/1.0.0 {suffix}"))
            .header(
                reqwest::header::USER_AGENT,
                format!(
                    "aws-sdk-js/1.0.0 ua/2.1 os/{} lang/js md/nodejs#{} api/kirocontrolplanebearer#1.0.0 m/N,E {suffix}",
                    imp.system_version, imp.node_version
                ),
            );
        if let Some(host) = crate::kiro::provider::host_of(&url) {
            req = req.header("host", host);
        }
        req = req
            .header("amz-sdk-invocation-id", new_invocation_id())
            .header("amz-sdk-request", "attempt=1; max=3")
            .header("authorization", format!("Bearer {}", cred.bearer()));
        if let Some(t) = crate::kiro::provider::ide_runtime_token_type(cred) {
            req = req.header("tokentype", t);
        }
        let resp = req.send().await.map_err(|_| ModelsError::Http)?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = crate::kiro::provider::read_body_capped(resp).await;
            return Err(ModelsError::Upstream {
                status,
                message: extract_amz_message(&text),
            });
        }
        let page: AvailableModelsResponse = resp.json().await.map_err(|_| ModelsError::Decode)?;
        if all.default_model.is_none() {
            all.default_model = page.default_model;
        }
        all.models.extend(page.models);
        match page.next_token.filter(|s| !s.is_empty()) {
            Some(token) if seen.insert(token.clone()) => next = Some(token),
            Some(_) => return Err(ModelsError::Decode),
            None => return Ok(all),
        }
    }
    Ok(all)
}

/// 向 `base` 请求 ListAvailableModels 并解析(`ide-runtime` / `cli` 会按 `nextToken` 翻页)。
/// 测试可注入 mock base;生产用 [`fetch_available_models`]。
pub async fn fetch_at(
    client: &reqwest::Client,
    base: &str,
    cred: &Credential,
    imp: &Impersonation,
) -> Result<AvailableModelsResponse, ModelsError> {
    if imp.endpoint == "ide-runtime" {
        return fetch_ide_runtime(client, base, cred, imp).await;
    }
    if imp.endpoint == "cli" {
        let url = format!("{}/", base.trim_end_matches('/'));
        let mut body = serde_json::json!({"origin":"KIRO_CLI"});
        if let Some(arn) = cred.profile_arn.as_deref().filter(|s| !s.is_empty()) {
            body["profileArn"] = arn.into();
        }
        let mut all = AvailableModelsResponse::default();
        let mut seen = std::collections::HashSet::new();
        loop {
            let headers = crate::kiro::provider::cli_headers(
                cred,
                imp,
                &url,
                "KiroControlPlaneBearerService.ListAvailableModels",
                "kirocontrolplanebearer/0.1.0",
                false,
            );
            let resp = client
                .post(&url)
                .headers(headers)
                .json(&body)
                .send()
                .await
                .map_err(|_| ModelsError::Http)?;
            if !resp.status().is_success() {
                let status = resp.status().as_u16();
                let text = crate::kiro::provider::read_body_capped(resp).await;
                return Err(ModelsError::Upstream {
                    status,
                    message: extract_amz_message(&text),
                });
            }
            let page: AvailableModelsResponse =
                resp.json().await.map_err(|_| ModelsError::Decode)?;
            if all.default_model.is_none() {
                all.default_model = page.default_model;
            }
            all.models.extend(page.models);
            match page.next_token.filter(|s| !s.is_empty()) {
                Some(token) if seen.insert(token.clone()) => body["nextToken"] = token.into(),
                Some(_) => return Err(ModelsError::Decode),
                None => return Ok(all),
            }
        }
    }
    let url = format!("{}/", base.trim_end_matches('/'));
    let body = build_body(cred.profile_arn.as_deref());
    let inv = new_invocation_id();
    let user_agent = format!(
        "aws-sdk-js/1.0.0 ua/2.1 os/{} lang/js md/nodejs#{} api/codewhispererruntime#1.0.0 m/N,E KiroIDE-{}-{}",
        imp.system_version, imp.node_version, imp.kiro_version, imp.machine_id
    );
    let amz_user_agent = format!(
        "aws-sdk-js/1.0.0 KiroIDE-{}-{}",
        imp.kiro_version, imp.machine_id
    );
    // 头次序与 `provider::build_headers` 的旧 IDE 分支一致,由本文件的头序测试与
    // `tests/upstream_snapshots.rs` 锁定,不能随意挪动。测试约束的是当前依赖组合的实际输出,
    // `HeaderMap` 不保证不同头名之间的迭代次序。
    let mut req = client
        .post(&url)
        .header("content-type", "application/x-amz-json-1.0")
        // 控制面同样每请求一条新连接,与数据面一致。
        .header("connection", "close")
        .header("x-amz-user-agent", amz_user_agent)
        .header(reqwest::header::USER_AGENT, user_agent);
    // 显式设 host。不设的话底层 HTTP 库会在序列化时把它补到头列**末尾** —— 取值一样,
    // 但落位与上面要求的次序不符。
    if let Some(host) = crate::kiro::provider::host_of(&url) {
        req = req.header("host", host);
    }
    // bearer 走 `cred.bearer()` + 配套 tokentype:ksk 凭据的令牌在 `kiro_api_key` 里,
    // 读 `access_token` 会发出空 Bearer,上游会按鉴权失败拒绝(理由同 `balance::client`)。
    req = req
        .header("amz-sdk-invocation-id", inv)
        .header("amz-sdk-request", "attempt=1; max=1")
        .header("authorization", format!("Bearer {}", cred.bearer()));
    if cred.is_api_key() {
        req = req.header("tokentype", "API_KEY");
    }
    // amz-json 的 target 头压在末尾,与数据面一致。
    req = req.header("x-amz-target", AMZ_TARGET);
    let resp = req.body(body).send().await.map_err(|_| ModelsError::Http)?;
    let status = resp.status();
    if !status.is_success() {
        // 读错误体并解析 amz-json 的 message(截断后),带进错误里供管理员看清真因。
        let body = resp.text().await.unwrap_or_default();
        let message = extract_amz_message(&body);
        return Err(ModelsError::Upstream {
            status: status.as_u16(),
            message,
        });
    }
    resp.json::<AvailableModelsResponse>()
        .await
        .map_err(|_| ModelsError::Decode)
}

/// 生产入口:按凭据 region 组 base + 客户端身份头,拉该账号可用模型清单。
pub async fn fetch_available_models(
    client: &reqwest::Client,
    cfg: &crate::config::Config,
    cred: &Credential,
) -> Result<AvailableModelsResponse, ModelsError> {
    let imp = impersonation_for(cred, cfg);
    // region 只算一次并贯穿"主机 / 备用主机 / 日志"三处:`effective_region` 优先取 profileArn
    // 里编码的 region,可能与 `cred.region` 不同,日志必须打请求实际用的那个。
    let region = crate::kiro::endpoint::effective_region(cred);
    if imp.endpoint == "cli" || imp.endpoint == "ide-runtime" {
        return fetch_at(
            client,
            &format!("https://management.{region}.kiro.dev"),
            cred,
            &imp,
        )
        .await;
    }
    match fetch_at(client, &region_base(&region), cred, &imp).await {
        // 传输层失败(例如主机在该 region 不存在)→ 换备用主机再试一次。
        // 只对传输失败回落:已拿到 HTTP 应答的失败原样返回。
        Err(ModelsError::Http) => {
            let fb = region_base_fallback(&region);
            tracing::debug!(
                region = %region,
                fallback = %fb,
                "模型清单主机不可达,改用备用主机"
            );
            fetch_at(client, &fb, cred, &imp).await
        }
        other => other,
    }
}

/// 集中保鲜版:调 ListAvailableModels 前先经 [`crate::kiro::ensure_fresh`] 确保 access_token
/// 新鲜(即将过期则刷新并写回活池,令牌与 relay/balance 共享),再用刷新后的凭据实拉。
///
/// 不能直接用池内令牌:它可能已过期,上游会按鉴权失败拒绝。
/// 保鲜失败(池内已无该 id / 刷新失败)映射为 [`ModelsError::Http`]。不记录任何令牌明文。
pub async fn fetch_available_models_fresh(
    client: &reqwest::Client,
    cfg: &crate::config::Config,
    pool: &std::sync::Arc<tokio::sync::Mutex<crate::kiro::pool::Pool>>,
    cred_id: &str,
    now_unix: u64,
    ctx: Option<&crate::kiro::ensure_fresh::RefreshCtx>,
) -> Result<AvailableModelsResponse, ModelsError> {
    // 出口按该账号自己的代理取:它的数据面走哪个出口,余额/模型清单就得走哪个。
    // 只有配了代理才覆盖调用方传入的客户端。
    let per_cred = {
        let g = pool.lock().await;
        g.snapshot_credentials()
            .into_iter()
            .find(|c| c.id == cred_id)
    }
    .filter(|c| {
        c.effective_proxy(crate::kiro::provider::config_proxy_url().as_deref())
            .is_some()
    })
    .map(|c| crate::http::unary_for(&c));
    let client = per_cred.as_ref().unwrap_or(client);
    crate::kiro::ensure_fresh::ensure_fresh(pool, cred_id, client, now_unix, 300, ctx)
        .await
        .map_err(|_| ModelsError::Http)?;
    let cred = crate::kiro::profiles::ensure_profile(pool, cred_id, client, cfg, now_unix, ctx)
        .await
        .map_err(|e| ModelsError::Upstream {
            status: if e.status == 0 { 502 } else { e.status },
            message: e.message,
        })?;
    match fetch_available_models(client, cfg, &cred).await {
        // 401/403:该 access_token 可能已被服务端失效(哪怕尚未过期)。强制刷新令牌后重试一次。
        Err(e) if e.is_auth() => {
            // 传本次失败请求实际用的 access_token 作双检基线:池内若已换过新的,
            // 说明别人刚刷完,直接复用而不再刷一次(再刷可能作废他人在用的令牌)。
            let fresh = match crate::kiro::ensure_fresh::force_refresh(
                pool,
                cred_id,
                client,
                now_unix,
                &cred.access_token,
                ctx,
            )
            .await
            {
                Ok(c) => c,
                // 强制刷新失败(refresh_token 也失效/网络):回传原 401/403,不再重试。
                Err(_) => return Err(e),
            };
            fetch_available_models(client, cfg, &fresh).await
        }
        other => other,
    }
}

/// 随机请求关联 id(UUID v4),供 amz-sdk-invocation-id 使用。
fn new_invocation_id() -> String {
    // 收口到唯一实现:这个头必须是 UUID v4,与数据面用同一份生成逻辑,不要在这里另写一份
    // `hex(16 字节)`(32 位无连字符十六进制)。
    crate::kiro::provider::new_invocation_id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kiro::credential::{AuthMethod, Credential};
    use wiremock::matchers::{body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn cli_models_sends_control_plane_request() {
        use wiremock::matchers::body_partial_json;
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/"))
            .and(header(
                "x-amz-target",
                "KiroControlPlaneBearerService.ListAvailableModels",
            ))
            .and(body_partial_json(serde_json::json!({"origin":"KIRO_CLI"})))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"models":[]})),
            )
            .expect(1)
            .mount(&server)
            .await;
        let mut i = imp();
        i.endpoint = "cli".into();
        fetch_at(&reqwest::Client::new(), &server.uri(), &cred(), &i)
            .await
            .unwrap();
    }

    fn cred() -> Credential {
        Credential {
            quota_reset_unix: None,
            endpoint: None,
            provider: None,
            priority: 999,
            proxy_url: None,
            proxy_username: None,
            proxy_password: None,
            id: "7".into(),
            access_token: "AT".into(),
            refresh_token: "rt".into(),
            kiro_api_key: None,
            expires_at_unix: u64::MAX,
            region: "us-east-1".into(),
            auth: AuthMethod::Social,
            client_id: None,
            client_secret: None,
            profile_arn: Some("arn:aws:codewhisperer:us-east-1:111:profile/ABC".into()),
            machine_id: Some("mid".into()),
            email: None,
            nickname: None,
            weight: 1,
            label: None,
            disabled: false,
            status_reason: None,
        }
    }
    fn imp() -> Impersonation {
        Impersonation {
            machine_id: "mid".into(),
            kiro_version: "0.0.1".into(),
            agent_mode: "vibe".into(),
            system_version: "win32#10.0.22631".into(),
            node_version: "22.22.0".into(),
            endpoint: "ide".into(),
            cli_version: "3.3.0".into(),
        }
    }

    /// 采集接收端读到的头名次序,只保留 `want` 里点名的头 —— 过滤掉
    /// reqwest 自动补的 `content-length`/`accept-encoding` 等不由本模块决定的项。
    fn ordered(req: &wiremock::Request, want: &[&str]) -> Vec<String> {
        req.headers
            .iter()
            .map(|(k, _)| k.as_str().to_ascii_lowercase())
            .filter(|k| want.contains(&k.as_str()))
            .collect()
    }

    fn want_vec(want: &[&str]) -> Vec<String> {
        want.iter().map(|s| s.to_string()).collect()
    }

    /// 模型清单的头次序必须与数据面一致,且 `host` **显式**设置
    /// (不显式设的话底层 HTTP 库会在序列化时把它补到头列末尾)。
    #[tokio::test]
    async fn models_headers_follow_the_data_plane_order_with_explicit_host() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "models": [] })),
            )
            .mount(&server)
            .await;
        fetch_at(&reqwest::Client::new(), &server.uri(), &cred(), &imp())
            .await
            .unwrap();
        let reqs = server.received_requests().await.unwrap();
        let want = [
            "content-type",
            "connection",
            "x-amz-user-agent",
            "user-agent",
            "host",
            "amz-sdk-invocation-id",
            "amz-sdk-request",
            "authorization",
            "x-amz-target",
        ];
        assert_eq!(
            ordered(&reqs[0], &want),
            want_vec(&want),
            "模型清单头序须与 provider::build_headers 逐项对齐"
        );
    }

    /// ksk 凭据的 `tokentype` 落位同样照数据面:紧跟 `authorization`,在 `x-amz-target` 之前。
    #[tokio::test]
    async fn models_tokentype_sits_right_after_authorization_for_api_key() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "models": [] })),
            )
            .mount(&server)
            .await;
        let mut c = cred();
        c.auth = AuthMethod::ApiKey;
        c.kiro_api_key = Some("ksk_TESTKEY".into());
        c.access_token = String::new();
        fetch_at(&reqwest::Client::new(), &server.uri(), &c, &imp())
            .await
            .unwrap();
        let reqs = server.received_requests().await.unwrap();
        let want = [
            "content-type",
            "connection",
            "x-amz-user-agent",
            "user-agent",
            "host",
            "amz-sdk-invocation-id",
            "amz-sdk-request",
            "authorization",
            "tokentype",
            "x-amz-target",
        ];
        assert_eq!(
            ordered(&reqs[0], &want),
            want_vec(&want),
            "ksk 的 tokentype 须紧跟 authorization"
        );
    }

    /// 采日志用的写入端:把 fmt 层的输出攒在内存里供断言。
    #[derive(Clone, Default)]
    struct LogBuf(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for LogBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuf {
        type Writer = LogBuf;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    /// 回落备用主机时,日志里的 region 必须是**这次请求实际用的** region:两个 base 都由
    /// [`crate::kiro::endpoint::effective_region`] 算(优先取 profileArn 里编码的 region),
    /// 可能与 `cred.region` 不同。
    #[test]
    fn fallback_log_reports_the_region_actually_used() {
        let mut c = cred();
        c.region = "us-east-1".into();
        c.profile_arn = Some("arn:aws:codewhisperer:eu-central-1:111:profile/ABC".into());
        // 出口指向一个必然拒连的端口:两次请求都在传输层失败,既不做真实 DNS 解析也不出网,
        // 但回落前那条日志照样会打 —— 这里要看的正是它。
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .build()
            .unwrap();
        let buf = LogBuf::default();
        let sub = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(buf.clone())
            .finish();
        tracing::subscriber::with_default(sub, || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            // 两主机回落是旧 q 路径(ide)的机制,显式用它。
            let cfg = crate::config::Config {
                upstream_endpoint: "ide".into(),
                ..Default::default()
            };
            let _ = rt.block_on(fetch_available_models(&client, &cfg, &c));
        });
        let logs = String::from_utf8_lossy(&buf.0.lock().unwrap()).to_string();
        assert!(logs.contains("备用主机"), "应打出回落日志: {logs}");
        assert!(
            logs.contains("region=eu-central-1"),
            "日志须打实际用的 region: {logs}"
        );
    }

    #[test]
    fn body_carries_origin_and_profile_arn() {
        let b = build_body(Some("arn:aws:x/y"));
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["origin"], "AI_EDITOR");
        assert_eq!(v["profileArn"], "arn:aws:x/y");
    }

    #[test]
    fn body_omits_profile_arn_when_absent() {
        let b = build_body(None);
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["origin"], "AI_EDITOR");
        assert!(v.get("profileArn").is_none());
    }

    #[tokio::test]
    async fn fetch_at_parses_response_and_sends_target_and_bearer() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/"))
            .and(header("x-amz-target", AMZ_TARGET))
            .and(header("content-type", "application/x-amz-json-1.0"))
            .and(header("authorization", "Bearer AT"))
            .and(body_string_contains("AI_EDITOR"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "defaultModel": { "modelId": "auto" },
                "models": [
                    { "modelId": "claude-sonnet-5", "modelName": "Claude Sonnet 5",
                      "rateMultiplier": 1.3,
                      "tokenLimits": { "maxOutputTokens": 64000 } }
                ]
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let r = fetch_at(&client, &server.uri(), &cred(), &imp())
            .await
            .unwrap();
        let infos = r.to_model_infos();
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0].id, "auto");
        assert_eq!(infos[1].id, "claude-sonnet-5");
    }

    /// ksk(API Key)凭据刷新模型清单时必须带 **ksk 本身**作 bearer,并配套 `tokentype: API_KEY`。
    ///
    /// ksk 的令牌在 `kiroApiKey` 里、`access_token` 为空,直接读后者会发出空 Bearer。
    #[tokio::test]
    async fn api_key_credentials_refresh_models_with_the_ksk_itself() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(header("authorization", "Bearer ksk_TESTKEY"))
            .and(header("tokentype", "API_KEY"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{ "modelId": "claude-sonnet-4.5", "modelName": "Claude Sonnet 4.5" }]
            })))
            .mount(&server)
            .await;
        let mut c = cred();
        c.auth = AuthMethod::ApiKey;
        c.kiro_api_key = Some("ksk_TESTKEY".into());
        c.access_token = String::new();
        let r = fetch_at(&reqwest::Client::new(), &server.uri(), &c, &imp())
            .await
            .expect("ksk 必须能刷新模型清单");
        assert!(!r.models.is_empty());
    }

    /// 非 ksk 凭据不得带 `tokentype`。
    #[tokio::test]
    async fn oauth_credentials_do_not_send_tokentype_on_models() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": []
            })))
            .mount(&server)
            .await;
        let _ = fetch_at(&reqwest::Client::new(), &server.uri(), &cred(), &imp()).await;
        let reqs = server.received_requests().await.unwrap();
        assert!(!reqs[0].headers.contains_key("tokentype"));
    }

    /// 主机连不上时 `fetch_at` 须报 [`ModelsError::Http`] —— 这是 [`fetch_available_models`]
    /// 回落备用主机的触发条件;换到可达主机后同一请求能正常取回清单。
    #[tokio::test]
    async fn unreachable_primary_host_falls_back() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{ "modelId": "m1", "modelName": "M1" }]
            })))
            .mount(&server)
            .await;
        // 主主机指向一个必然连不上的端口 → 传输失败 → 改打 mock
        let r = match fetch_at(
            &reqwest::Client::new(),
            "http://127.0.0.1:1",
            &cred(),
            &imp(),
        )
        .await
        {
            Err(ModelsError::Http) => {
                fetch_at(&reqwest::Client::new(), &server.uri(), &cred(), &imp()).await
            }
            other => other,
        };
        assert!(r.is_ok(), "回落后应成功");
        assert_eq!(r.unwrap().models.len(), 1);
    }

    #[tokio::test]
    async fn fetch_at_maps_non_success_to_upstream() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let r = fetch_at(&client, &server.uri(), &cred(), &imp()).await;
        assert!(matches!(r, Err(ModelsError::Upstream { status: 403, .. })));
    }

    #[tokio::test]
    async fn fetch_at_carries_amz_message_in_error_display() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
                "__type": "AccessDeniedException",
                "message": "Your User ID abc temporarily is suspended"
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let r = fetch_at(&client, &server.uri(), &cred(), &imp()).await;
        let e = r.unwrap_err();
        assert!(e.is_auth());
        let d = e.to_string();
        assert!(d.contains("403"), "display should carry status: {d}");
        assert!(
            d.contains("temporarily is suspended"),
            "display should carry message: {d}"
        );
    }

    #[test]
    fn extract_amz_message_prefers_message_field_and_falls_back_to_raw() {
        assert_eq!(
            extract_amz_message(r#"{"__type":"X","message":"boom"}"#),
            "boom"
        );
        assert_eq!(extract_amz_message("plain text error"), "plain text error");
    }

    #[test]
    fn extract_amz_message_truncates_long_body() {
        let long = "a".repeat(1000);
        let out = extract_amz_message(&long);
        assert_eq!(out.chars().count(), UPSTREAM_MSG_MAX + 1); // 300 chars + '…'
        assert!(out.ends_with('…'));
    }

    #[tokio::test]
    async fn fetch_at_maps_bad_json_to_decode() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let r = fetch_at(&client, &server.uri(), &cred(), &imp()).await;
        assert!(matches!(r, Err(ModelsError::Decode)));
    }
}
