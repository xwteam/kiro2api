//! Kiro token 刷新。Social 走 Kiro auth 端点;IdC 走 AWS SSO-OIDC refresh_token grant。
use crate::kiro::credential::{AuthMethod, Credential};
use crate::kiro::login::LoginError;
use serde::Deserialize;

/// 刷新端点。region 走全项目唯一入口
/// [`crate::kiro::endpoint::effective_region`](profileArn > `cred.region` > `us-east-1`)。
///
/// 不要把 `cred.region` 原样拼进主机名:它可能是空串或只剩空白,会拼出
/// `https://oidc..amazonaws.com/token` 这种解析不了的主机名。
///
/// 本函数是刷新 region 的**唯一**产出口:[`refresh`] 用它,[`crate::kiro::ensure_fresh`]
/// 的刷新路径经 [`refresh`] 用它,keepalive 的提前续期又经 `ensure_fresh` 用它。
/// 不要另写第二份实现,否则同一枚凭据的刷新与数据面可能落到不同的 region。
pub fn endpoint(cred: &Credential) -> String {
    let region = crate::kiro::endpoint::effective_region(cred);
    match cred.auth {
        AuthMethod::Social => format!("https://prod.{region}.auth.desktop.kiro.dev/refreshToken"),
        AuthMethod::Idc => format!("https://oidc.{region}.amazonaws.com/token"),
        // API Key 没有刷新端点。调用方(ensure_fresh)在更上层就把这类凭据短路掉了,
        // 走到这里说明短路漏了;返回空串会让请求打到一个空 URL 上、错得莫名其妙,
        // 故给一个一眼能认出出处的哨兵值。
        AuthMethod::ApiKey => String::from("about:blank#api-key-never-refreshes"),
    }
}

#[derive(Deserialize)]
struct RefreshResp {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "refreshToken", default)]
    refresh_token: Option<String>,
    #[serde(rename = "expiresIn", default)]
    expires_in: u64,
    /// 若刷新响应回带 profileArn 则采纳(可缺省)。
    #[serde(rename = "profileArn", default)]
    profile_arn: Option<String>,
}

/// 令牌刷新请求的客户端身份头。
///
/// 两条链路的头形态完全不同,不能合并:
/// - Social:带 `Accept: application/json, text/plain, */*` 与
///   `Accept-Encoding: gzip, compress, deflate, br`,UA 是 `KiroIDE-{版本}-{machineId}`
///   这种自定义短串,**不是** aws-sdk 那套。
/// - IdC:走 AWS SSO-OIDC,带 `x-amz-user-agent` / `amz-sdk-invocation-id` /
///   `amz-sdk-request`,且 SDK 版本是 sso-oidc 自己的 3.980.0(不是数据面那个),
///   尾部也**不带** machineId。
///
/// 注意 `Accept-Encoding`:响应由 reqwest 自动解压,故它的 gzip/brotli/deflate 特性必须开着
/// (见 Cargo.toml)。声明的四种编码里,`compress` 不在自动解压范围内。
fn refresh_headers(
    cred: &Credential,
    imp: &crate::kiro::provider::Impersonation,
    base: &str,
) -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderMap, HeaderValue};
    let hv = |s: &str| HeaderValue::from_str(s).unwrap_or_else(|_| HeaderValue::from_static(""));
    // 插入次序固定,不要随意调整。`HeaderMap` 不保证按插入次序迭代,本链路也没有字节快照测试。
    let mut h = HeaderMap::new();
    match cred.auth {
        AuthMethod::Social => {
            h.insert(
                "accept",
                HeaderValue::from_static("application/json, text/plain, */*"),
            );
            h.insert("content-type", HeaderValue::from_static("application/json"));
            h.insert(
                reqwest::header::USER_AGENT,
                hv(&format!("KiroIDE-{}-{}", imp.kiro_version, imp.machine_id)),
            );
            h.insert(
                "accept-encoding",
                HeaderValue::from_static("gzip, compress, deflate, br"),
            );
        }
        _ => {
            crate::kiro::login::apply_sso_oidc_headers(&mut h, imp);
        }
    }
    if let Some(host) = crate::kiro::provider::host_of(base) {
        h.insert("host", hv(&host));
    }
    if cred.auth != AuthMethod::Social {
        h.insert(
            "amz-sdk-invocation-id",
            hv(&crate::kiro::provider::new_invocation_id()),
        );
        // 只是请求头里的声明值(刷新为 max=4,数据面为 max=3),不代表实际重试次数:
        // [`refresh_at`] 只发送一次。
        h.insert(
            "amz-sdk-request",
            HeaderValue::from_static("attempt=1; max=4"),
        );
    }
    h.insert("connection", HeaderValue::from_static("close"));
    h
}

/// 向 `base` 发刷新请求,返回更新后的 Credential。
pub async fn refresh_at(
    client: &reqwest::Client,
    base: &str,
    cred: &Credential,
    imp: &crate::kiro::provider::Impersonation,
    now_unix: u64,
) -> Result<Credential, LoginError> {
    let body = match cred.auth {
        AuthMethod::Social => serde_json::json!({ "refreshToken": cred.refresh_token }),
        AuthMethod::Idc => serde_json::json!({
            "clientId": cred.client_id, "clientSecret": cred.client_secret,
            "refreshToken": cred.refresh_token, "grantType": "refresh_token",
        }),
        // ksk 本身就是数据面 bearer,没有可换的东西。走到这里是上层短路失效,
        // 明确报错而不是拿着空 body 去打上游——后者会得到一个与真实病因无关的 4xx。
        AuthMethod::ApiKey => return Err(LoginError::Http),
    };
    // Social 要声明 Accept-Encoding,故必须用开着解压的那个客户端;
    // 其余(IdC)沿用调用方传入的控制面客户端(不带该头)。
    // 两者都按该账号自己的代理取,出口与它的数据面一致。
    let axios;
    let client = match cred.auth {
        AuthMethod::Social => {
            axios = crate::http::axios_for(cred);
            &axios
        }
        _ => client,
    };
    let resp = client
        .post(base)
        .headers(refresh_headers(cred, imp, base))
        .json(&body)
        .send()
        .await
        .map_err(|_| LoginError::Http)?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        // 非 2xx 必须把**响应体**一并带出:"该 refresh_token 已作废"的确证(invalid_grant /
        // InvalidGrantException)只活在体里。丢掉体,账号池就只剩一个状态码可看,无从把
        // "凭据已吊销(应禁用)"与"上游 5xx 抖动(应冷却)"区分开。
        // 体按数据面既有约定有界读取(≤ERROR_BODY_CAP),避免超大/恶意错误体被无界缓冲。
        let body = crate::kiro::provider::read_body_capped(resp).await;
        return Err(LoginError::UpstreamHttp { status, body });
    }
    let r: RefreshResp = resp.json().await.map_err(|_| LoginError::Http)?;
    let mut out = cred.clone();
    // IdC 和 Social 使用相同的令牌字段,都保存 accessToken。
    out.access_token = r.access_token;
    // 响应带了新的 refreshToken 才替换,没带则沿用旧值。
    if let Some(rt) = r.refresh_token {
        out.refresh_token = rt;
    }
    // 刷新响应若回带 profileArn 且与当前不同,则采纳;缺省时保留旧值。
    if let Some(pa) = r.profile_arn
        && out.profile_arn.as_deref() != Some(pa.as_str())
    {
        out.profile_arn = Some(pa);
    }
    out.expires_at_unix = now_unix.saturating_add(r.expires_in);
    Ok(out)
}

/// 便捷刷新:用 `endpoint(cred)` 作 base。
pub async fn refresh(
    client: &reqwest::Client,
    cred: &Credential,
    now_unix: u64,
) -> Result<Credential, LoginError> {
    let base = endpoint(cred);
    let imp = crate::kiro::provider::Impersonation::for_credential_global(cred);
    refresh_at(client, &base, cred, &imp, now_unix).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kiro::credential::{AuthMethod, Credential};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// Social 刷新必须带齐它自己那套头(含 User-Agent、`Accept`、`Accept-Encoding`)。
    #[tokio::test]
    async fn social_refresh_sends_the_axios_headers() {
        let server = MockServer::start().await;
        let c = cred(AuthMethod::Social);
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "new", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let out = refresh_at(
            &reqwest::Client::new(),
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .expect("请求应成功");
        assert_eq!(out.access_token, "new");

        // 逐条核实际发出的头。
        //
        // 不用 wiremock 的 `header()` 匹配器:它把逗号分隔的取值拆成多个值再比,而
        // `Accept`、`Accept-Encoding` 这两个头本来就是**一行里带逗号**的单值,匹配器对不上。
        let reqs = server.received_requests().await.unwrap();
        let h = &reqs[0].headers;
        let get = |k: &str| h[k].to_str().unwrap().to_string();
        assert_eq!(get("accept"), "application/json, text/plain, */*");
        assert_eq!(get("accept-encoding"), "gzip, compress, deflate, br");
        assert_eq!(get("content-type"), "application/json");
        assert_eq!(get("connection"), "close");
        assert!(h.contains_key("host"), "必须显式带 host");

        // UA 从实际请求里核。**不**拿 imp_for 现算的值去比:那份读的是进程级 OnceLock,
        // 而并行跑的 server 测试可能在两次读之间把它灌上,比对就会随执行顺序飘。
        // 这里只钉住形状 —— 必须是 `KiroIDE-<版本>-<64 位十六进制 machineId>`,
        // 且**绝不能**是 aws-sdk 那套。
        let reqs = server.received_requests().await.unwrap();
        let ua = reqs[0].headers["user-agent"].to_str().unwrap();
        assert!(ua.starts_with("KiroIDE-"), "UA 形态不对: {ua}");
        assert!(
            !ua.contains("aws-sdk-js"),
            "Social 刷新不该用 aws-sdk 形态: {ua}"
        );
        let mid = ua.rsplit('-').next().unwrap();
        assert_eq!(mid.len(), 64, "UA 尾部应是 64 位 machineId: {ua}");
        assert!(mid.chars().all(|c| c.is_ascii_hexdigit()), "{ua}");
    }

    /// Social 刷新声明了 `Accept-Encoding`,上游回 gzip 压缩的响应时必须能解开。
    ///
    /// 只验证 gzip;deflate / br 没有对应用例,`compress` 不支持自动解压。
    #[tokio::test]
    async fn social_refresh_decodes_a_gzipped_response() {
        // {"accessToken":"AT2","expiresIn":3600} 的 gzip 字节(固定,便于确定性重放)
        const GZ: &[u8] = &[
            31, 139, 8, 0, 0, 0, 0, 0, 2, 3, 171, 86, 74, 76, 78, 78, 45, 46, 14, 201, 207, 78,
            205, 83, 178, 82, 114, 12, 49, 82, 210, 81, 74, 173, 40, 200, 44, 74, 45, 246, 4, 138,
            24, 155, 25, 24, 212, 2, 0, 63, 51, 10, 91, 38, 0, 0, 0,
        ];
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(GZ)
                    .insert_header("content-encoding", "gzip")
                    .insert_header("content-type", "application/json"),
            )
            .mount(&server)
            .await;
        let c = cred(AuthMethod::Social);
        let out = refresh_at(
            &reqwest::Client::new(),
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .expect("压缩响应必须能解开");
        assert_eq!(out.access_token, "AT2");
        assert_eq!(out.expires_at_unix, 1000 + 3600);
    }

    /// 测试夹具:按被测凭据取客户端身份(生产同一入口)。
    fn imp_for(c: &Credential) -> crate::kiro::provider::Impersonation {
        crate::kiro::provider::Impersonation::for_credential_global(c)
    }

    fn cred(auth: AuthMethod) -> Credential {
        Credential {
            quota_reset_unix: None,
            endpoint: None,
            provider: None,
            priority: 999,
            proxy_url: None,
            proxy_username: None,
            proxy_password: None,
            id: "a".into(),
            access_token: "old".into(),
            refresh_token: "rt".into(),
            kiro_api_key: None,
            expires_at_unix: 0,
            region: "us-east-1".into(),
            auth,
            client_id: Some("cid".into()),
            client_secret: Some("csec".into()),
            profile_arn: None,
            machine_id: None,
            email: None,
            nickname: None,
            weight: 1,
            label: None,
            disabled: false,
            status_reason: None,
        }
    }

    #[tokio::test]
    async fn social_refresh_updates_token_and_expiry() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "new", "refreshToken": "rt2", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Social);
        let out = refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .unwrap();
        assert_eq!(out.access_token, "new");
        assert_eq!(out.refresh_token, "rt2");
        assert_eq!(out.expires_at_unix, 1000 + 3600);
    }

    #[tokio::test]
    async fn idc_refresh_keeps_old_refresh_when_absent() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "new", "expiresIn": 1800
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Idc);
        let out = refresh_at(
            &client,
            &format!("{}/token", server.uri()),
            &c,
            &imp_for(&c),
            500,
        )
        .await
        .unwrap();
        assert_eq!(out.access_token, "new");
        assert_eq!(out.refresh_token, "rt"); // 响应未带则保留旧的
        assert_eq!(out.expires_at_unix, 500 + 1800);
    }

    #[tokio::test]
    async fn idc_refresh_uses_access_token_when_id_token_is_present() {
        // 同时返回两种令牌时仍须保存 accessToken。
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "portal-session-token",
                "idToken": "jwt-data-plane",
                "refreshToken": "rt2", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Idc);
        let out = refresh_at(
            &client,
            &format!("{}/token", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .unwrap();
        assert_eq!(out.access_token, "portal-session-token");
        assert_eq!(out.refresh_token, "rt2");
    }

    #[tokio::test]
    async fn idc_refresh_uses_access_token_when_no_id_token() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "only-access", "expiresIn": 1800
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Idc);
        let out = refresh_at(
            &client,
            &format!("{}/token", server.uri()),
            &c,
            &imp_for(&c),
            500,
        )
        .await
        .unwrap();
        assert_eq!(out.access_token, "only-access");
    }

    #[tokio::test]
    async fn social_refresh_ignores_id_token_and_uses_access_token() {
        // Social 数据面用 accessToken;即便响应误带 idToken 也不采纳。
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "social-at", "idToken": "should-be-ignored",
                "refreshToken": "rt2", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Social);
        let out = refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .unwrap();
        assert_eq!(out.access_token, "social-at");
    }

    #[tokio::test]
    async fn refresh_adopts_profile_arn_when_returned() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "new",
                "profileArn": "arn:aws:codewhisperer:us-east-1:222222222222:profile/NEW",
                "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Social); // profile_arn 初始 None
        let out = refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .unwrap();
        assert_eq!(
            out.profile_arn.as_deref(),
            Some("arn:aws:codewhisperer:us-east-1:222222222222:profile/NEW")
        );
    }

    #[tokio::test]
    async fn refresh_keeps_profile_arn_when_absent() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "new", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let mut c = cred(AuthMethod::Social);
        c.profile_arn = Some("arn:existing".into());
        let out = refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        .unwrap();
        assert_eq!(out.profile_arn.as_deref(), Some("arn:existing")); // 响应未带则保留旧值
    }

    /// 非 2xx 必须带出状态码 + 响应体:invalid_grant 这类"refresh_token 已作废"的确证只在体里,
    /// 丢掉它账号池就无从把永久失效与瞬时故障区分开(会把已吊销账号一直当健康账号选)。
    #[tokio::test]
    async fn refresh_non_2xx_carries_status_and_body() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(
                ResponseTemplate::new(400)
                    .set_body_string(r#"{"error":"invalid_grant","error_description":"revoked"}"#),
            )
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Social);
        let r = refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await;
        match r {
            Err(LoginError::UpstreamHttp { status, body }) => {
                assert_eq!(status, 400);
                assert!(body.contains("invalid_grant"), "原始体必须保留: {body}");
                // 调用方契约:status + body 一并可用 → 刷新端点分类得 AuthInvalid(永久禁用)。
                assert_eq!(
                    crate::kiro::pool::classify_refresh_failure(status, &body),
                    crate::kiro::pool::FailureKind::AuthInvalid
                );
            }
            other => panic!("expected UpstreamHttp with body, got {other:?}"),
        }
    }

    /// 5xx 无确证 → 分类落瞬时类(记 strike / 冷却),不禁用账号。
    #[tokio::test]
    async fn refresh_5xx_classifies_as_transient() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(503).set_body_string("upstream unavailable"))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Social);
        match refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        {
            Err(LoginError::UpstreamHttp { status, body }) => {
                assert_eq!(status, 503);
                assert_eq!(
                    crate::kiro::pool::classify_refresh_failure(status, &body),
                    crate::kiro::pool::FailureKind::Transient
                );
            }
            other => panic!("expected UpstreamHttp, got {other:?}"),
        }
    }

    /// 错误体读取有上限(与数据面同一约定),超大错误体不会被无界缓冲。
    #[tokio::test]
    async fn refresh_error_body_is_capped() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(500).set_body_string("A".repeat(64 * 1024)))
            .mount(&server)
            .await;
        let client = reqwest::Client::new();
        let c = cred(AuthMethod::Social);
        match refresh_at(
            &client,
            &format!("{}/refreshToken", server.uri()),
            &c,
            &imp_for(&c),
            1000,
        )
        .await
        {
            Err(LoginError::UpstreamHttp { body, .. }) => {
                assert!(
                    body.len() <= 8 * 1024,
                    "体必须被截断,实际 {} 字节",
                    body.len()
                );
            }
            other => panic!("expected UpstreamHttp, got {other:?}"),
        }
    }

    #[test]
    fn endpoint_by_auth() {
        assert_eq!(
            endpoint(&cred(AuthMethod::Social)),
            "https://prod.us-east-1.auth.desktop.kiro.dev/refreshToken"
        );
        assert_eq!(
            endpoint(&cred(AuthMethod::Idc)),
            "https://oidc.us-east-1.amazonaws.com/token"
        );
    }

    /// #12:有 profileArn 时刷新端点 region 取自 arn(与数据面一致),而非 cred.region。
    #[test]
    fn endpoint_region_prefers_profile_arn() {
        let mut c = cred(AuthMethod::Idc);
        c.region = "us-east-1".into(); // cred.region 与 arn 不同
        c.profile_arn = Some("arn:aws:codewhisperer:ap-northeast-1:123:profile/X".into());
        assert_eq!(
            endpoint(&c),
            "https://oidc.ap-northeast-1.amazonaws.com/token"
        );

        let mut s = cred(AuthMethod::Social);
        s.region = "us-east-1".into();
        s.profile_arn = Some("arn:aws:codewhisperer:eu-west-1:123:profile/X".into());
        assert_eq!(
            endpoint(&s),
            "https://prod.eu-west-1.auth.desktop.kiro.dev/refreshToken"
        );
    }

    /// 刷新端点的 region 必须与数据面**同一个来源**。
    ///
    /// 重点是 `region` 为空串/只剩空白、又没有 profileArn 的凭据:两边都要回落 us-east-1,
    /// 不能拼出 `https://oidc..amazonaws.com/token` 这种少一段的主机名。
    #[test]
    fn refresh_endpoint_region_comes_from_the_single_source() {
        // 同一枚凭据,刷新端点与数据面端点的 region 段必须逐字相同。
        let same_region_as_data_plane = |c: &Credential| {
            let want = crate::kiro::endpoint::effective_region(c);
            let data_plane = crate::kiro::endpoint::all(&want)[0].url.clone();
            let refresh_host = crate::kiro::provider::host_of(&endpoint(c)).unwrap_or_default();
            let data_host = crate::kiro::provider::host_of(&data_plane).unwrap_or_default();
            assert!(
                refresh_host.contains(&format!(".{want}.")),
                "刷新主机 {refresh_host} 里没有 region 段 {want}"
            );
            assert!(data_host.contains(&format!(".{want}.")), "{data_host}");
            assert!(
                !refresh_host.contains(".."),
                "主机名里出现空 region 段(DNS 必然解析失败): {refresh_host}"
            );
        };

        for auth in [AuthMethod::Social, AuthMethod::Idc] {
            // region 空/只剩空白且无 profileArn:回落 us-east-1。
            let mut c = cred(auth);
            c.profile_arn = None;
            c.region = "   ".into();
            same_region_as_data_plane(&c);
            c.region = String::new();
            same_region_as_data_plane(&c);

            // profileArn 合法时以它为准(与数据面一致)。
            let mut c = cred(auth);
            c.region = "us-east-1".into();
            c.profile_arn = Some("arn:aws:codewhisperer:eu-central-1:1:profile/A".into());
            same_region_as_data_plane(&c);

            // profileArn 畸形 → 回落 cred.region,同样两边一致。
            let mut c = cred(auth);
            c.region = "ap-northeast-1".into();
            c.profile_arn = Some("arn:aws:codewhisperer:NOT_A_REGION:1:profile/A".into());
            same_region_as_data_plane(&c);
        }
    }

    /// #12:profileArn 缺省或不含合法 region 段时回落 cred.region。
    #[test]
    fn endpoint_region_falls_back_to_cred_region() {
        let mut c = cred(AuthMethod::Idc);
        c.region = "eu-central-1".into();
        c.profile_arn = None;
        assert_eq!(
            endpoint(&c),
            "https://oidc.eu-central-1.amazonaws.com/token"
        );

        // arn 的第 4 段不像 region → 回落 cred.region
        c.profile_arn = Some("arn:aws:codewhisperer::123:profile/X".into());
        assert_eq!(
            endpoint(&c),
            "https://oidc.eu-central-1.amazonaws.com/token"
        );
    }
}
