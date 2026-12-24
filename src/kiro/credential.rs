//! Kiro 账号凭据模型与磁盘读写(credentials.json)。
//! 字段与 credentials.json 格式对齐(见契约 §7):
//! - `auth` 的 wire 名是 `authMethod`(非 `auth`)。
//! - `expiresAt` 在磁盘上是 RFC3339 字符串,内部仍存 unix 秒(`expires_at_unix`)。
//! - `id` 读取时兼容整数和字符串,内部及保存时都是字符串;管理接口按前端字段需要转换为数值。
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Context;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 账号鉴权方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthMethod {
    Social,
    Idc,
    /// Kiro API Key(`ksk_…`)。与前两者根本不同:它**本身就是数据面 bearer**,
    /// 不换取令牌、不刷新、不过期。故这类凭据不走 OAuth 刷新链路的任何一步。
    /// 认 `apikey` 与 `api_key` 两种写法(不同工具的落盘习惯不一致)。
    #[serde(alias = "api_key", alias = "API_KEY")]
    ApiKey,
}

/// 登录来源与令牌刷新协议分开记录;旧 IdC 凭据不能据此猜成 Builder ID。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Social,
    BuilderId,
    Idc,
    ApiKey,
}

/// 优先级缺省值:凭据没有指定优先级时用它。数字越小越优先。
pub const DEFAULT_PRIORITY: u32 = 999;

fn default_priority() -> u32 {
    DEFAULT_PRIORITY
}

/// region 缺省值(契约 §7:credentials.json 无 region 键时回落)。
fn default_region() -> String {
    "us-east-1".to_string()
}

/// 兼容整数或字符串形式的 `id`,内部统一存 String。
fn de_id_flexible<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum IdShape {
        Num(i64),
        Text(String),
    }
    match IdShape::deserialize(deserializer)? {
        IdShape::Num(n) => Ok(n.to_string()),
        IdShape::Text(s) => Ok(s),
    }
}

/// `expiresAt`(RFC3339 字符串)→ 内部 unix 秒。
fn de_expires_at_rfc3339<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    let dt = chrono::DateTime::parse_from_rfc3339(&s).map_err(serde::de::Error::custom)?;
    let secs = dt.timestamp();
    Ok(secs.max(0) as u64)
}

/// 内部 unix 秒 → `expiresAt`(RFC3339 字符串,UTC、秒精度、Z 后缀)。
fn se_expires_at_rfc3339<S>(secs: &u64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let dt = chrono::DateTime::from_timestamp(*secs as i64, 0)
        .ok_or_else(|| serde::ser::Error::custom("expires_at_unix 超出可表示范围"))?;
    serializer.serialize_str(&dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// 单个账号凭据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credential {
    #[serde(deserialize_with = "de_id_flexible")]
    pub id: String,
    pub access_token: String,
    pub refresh_token: String,
    /// 过期时刻(unix 秒;磁盘上是 RFC3339 字符串 `expiresAt`)。
    ///
    /// API Key 凭据没有这个概念,导入时通常也不带该键;缺省落 0,并由
    /// [`is_expired`](Self::is_expired) / [`expires_soon`](Self::expires_soon) 对这类凭据
    /// 恒答"未过期"——否则 0 会被读成早已过期。
    #[serde(
        default,
        rename = "expiresAt",
        deserialize_with = "de_expires_at_rfc3339",
        serialize_with = "se_expires_at_rfc3339"
    )]
    pub expires_at_unix: u64,
    /// 数据面 region;缺该键时回落 `us-east-1`(见契约 §7)。
    /// (credentials.json 携带的 `authRegion`/`subscriptionTitle` 等额外键由 serde 忽略,
    ///  不做别名映射。)
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(rename = "authMethod")]
    pub auth: AuthMethod,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_arn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(default)]
    pub weight: u32,
    /// 选号优先级:**数字越小越优先**。缺省 999。
    ///
    /// Priority 档换号时取**优先级最小**的可用账号(同级则按池内顺序)。这让"哪些号先用"
    /// 成为可运营的策略:比如把付费档/大额度的号设成 100,让它优先顶上。没指定的一律取缺省值
    /// —— 默认不猜、由运营者显式决定。
    ///
    /// 与 `weight` 无关:后者只在 `balanced` 档按权重铺开时起作用。
    #[serde(default = "default_priority")]
    pub priority: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub disabled: bool,
    /// Kiro API Key(`ksk_…`)。存在即视为 API Key 凭据。
    ///
    /// 与 `access_token` 分开存:后者是刷新换来的、会被覆写,而 ksk 是用户给的长期密钥,
    /// 一旦被刷新逻辑当成 access_token 覆写掉就再也拿不回来。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kiro_api_key: Option<String>,
    /// 最近一次失败的结论,落盘那份(取值见 `pool::StatusReason::as_str`)。
    ///
    /// 只有**结论**落盘,strike 计数与冷却截止时刻不落——后两者是计时器,重启后从零开始
    /// 无非是让账号早点重试一次,无害。结论不同:`banned` 会把账号挡在选号之外,若只活在内存里,
    /// 重启就会把它抹掉,账号重新变成可选,直到再失败一次才又被挡住。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_reason: Option<String>,
    /// 该账号出站走的代理(`http://` / `https://` / `socks5://`)。
    ///
    /// 优先级:**凭据级 > 全局 `proxyUrl` > 直连**。特殊值 `"direct"`(不分大小写)表示
    /// 这个账号**显式不走代理**,即便全局配了也不走。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_password: Option<String>,
    /// 配额恢复时刻(unix 秒)。**落盘**。
    ///
    /// 在此时刻之前账号不参与选号,重启后依然有效,不必拿用户的请求重新试出"谁没额度"。
    /// 取值优先用上游的 `nextResetAt`,拿不到时按下个自然月初估。
    ///
    /// 到点后这道门槛自动放行,故落盘不会把账号写死;它不负责解除本进程内的运行时停用,
    /// 见 `pool::FailureKind::Quota`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_reset_unix: Option<u64>,
    /// 凭据级上游客户端身份覆盖。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
}

#[cfg(test)]
pub(crate) fn tests_support_cred() -> Credential {
    Credential {
        id: "1".into(),
        access_token: "AT".into(),
        refresh_token: "RT".into(),
        kiro_api_key: None,
        expires_at_unix: 1000,
        region: "us-east-1".into(),
        auth: AuthMethod::Social,
        client_id: None,
        client_secret: None,
        profile_arn: None,
        machine_id: None,
        email: None,
        nickname: None,
        weight: 1,
        label: None,
        disabled: false,
        priority: DEFAULT_PRIORITY,
        status_reason: None,
        quota_reset_unix: None,
        endpoint: None,
        provider: None,
        proxy_url: None,
        proxy_username: None,
        proxy_password: None,
    }
}

/// 凭据级 `proxyUrl` 的特殊值:显式直连。
pub const PROXY_DIRECT: &str = "direct";

/// 已保存的代理地址不是受支持的格式时,列表用它代替原文:认不出的地址里可能夹着密码。
pub const PROXY_UNRECOGNIZED: &str = "unrecognized";

/// 代理地址用不了时给调用方的说明。
pub const PROXY_URL_HINT: &str =
    "proxyUrl must be \"direct\" or an http/https/socks4/socks5 address like http://host:port";
/// 给了代理用户名或密码,却没有可用的代理地址。
pub const PROXY_NEEDS_URL: &str =
    "proxyUsername/proxyPassword require a proxyUrl other than \"direct\"";
/// 给了代理密码,却没有用户名。
pub const PROXY_NEEDS_USERNAME: &str = "proxyPassword requires proxyUsername";
/// SOCKS4 协议没有用户名密码认证,HTTP 客户端不会发送。
pub const PROXY_SOCKS4_NO_AUTH: &str =
    "socks4 proxies do not support proxyUsername/proxyPassword; use socks5";

/// 凭据级代理三件套。地址、用户名、密码互相依赖,作为一个整体校验和替换。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProxySettings {
    pub url: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl ProxySettings {
    /// 在当前设置上叠加一次修改,返回修改后的完整设置;三项都没给时返回 `Ok(None)`(不改)。
    ///
    /// - 某一项为 `None` = 保持原样,`url` 与当前地址相同也算没改;
    /// - `url` 为空串 = 清除账号级代理(退回全局代理),为 `"direct"` = 显式直连,
    ///   这两种情况都不保留用户名和密码;
    /// - `username` 为空串 = 代理不需要认证,密码一并清除;`password` 为空串 = 只清除密码;
    /// - `url` 里内嵌的 `用户名:密码@` 会拆到对应字段,同时单独给了字段时以字段为准。
    ///
    /// 结果不会生效时返回 `Err`,不能当作成功收下:地址用不了,或者本次给的用户名、密码
    /// 用不上。换成直连或 SOCKS4 时,原先留下的用户名、密码只清掉,不算错误。
    pub fn patched(
        &self,
        url: Option<String>,
        username: Option<String>,
        password: Option<String>,
    ) -> Result<Option<Self>, &'static str> {
        // 地址和现在的一样、又没带认证信息,等于没改,不能因此改写已存的写法。
        let url = url.filter(|raw| {
            !parse_proxy_url(raw).is_some_and(|p| p.username.is_none() && p.url == self.url)
        });
        if url.is_none() && username.is_none() && password.is_none() {
            return Ok(None);
        }
        let mut next = self.clone();
        // 最终的用户名、密码是不是本次请求给的。
        let (mut new_username, mut new_password) = (false, false);
        if let Some(raw) = url {
            let raw = raw.trim();
            if raw.is_empty() {
                next.url = None;
            } else if raw.eq_ignore_ascii_case(PROXY_DIRECT) {
                next.url = Some(PROXY_DIRECT.to_string());
            } else {
                let given = parse_proxy_url(raw).ok_or(PROXY_URL_HINT)?;
                next.url = given.url;
                if given.username.is_some() {
                    (new_username, new_password) = (true, given.password.is_some());
                    (next.username, next.password) = (given.username, given.password);
                }
            }
        }
        if let Some(v) = username {
            next.username = Some(v.trim().to_string()).filter(|s| !s.is_empty());
            new_username = next.username.is_some();
            if !new_username {
                next.password = None;
                new_password = false;
            }
        }
        if let Some(v) = password {
            next.password = Some(v).filter(|s| !s.trim().is_empty());
            new_password = next.password.is_some();
        }
        let new_auth = new_username || new_password;

        let address = match next.url.as_deref() {
            Some(u) if u != PROXY_DIRECT => u,
            _ if new_auth => return Err(PROXY_NEEDS_URL),
            _ => {
                return Ok(Some(Self {
                    url: next.url,
                    ..Self::default()
                }));
            }
        };
        // 没换地址时,原来的地址可能是认不出的旧写法。
        if parse_proxy_url(address).is_none() {
            return Err(PROXY_URL_HINT);
        }
        if address.starts_with("socks4") {
            if new_auth {
                return Err(PROXY_SOCKS4_NO_AUTH);
            }
            (next.username, next.password) = (None, None);
        }
        if new_password && next.username.is_none() {
            return Err(PROXY_NEEDS_USERNAME);
        }
        Ok(Some(next))
    }
}

/// 严格解析代理地址:认得出就返回规整后的地址和内嵌的用户名、密码,认不出返回 `None`。
///
/// 只接受 `[协议://][用户名:密码@]主机[:端口][/]`,没写协议按 `http` 处理,但这时必须写明
/// 端口(否则随便一个词都会被当成主机名)。返回的地址只由协议、主机、端口拼成,不会夹带
/// 别的内容。用户名和密码保持地址里的写法(不做百分号解码),交给 HTTP 客户端时与内嵌等价;
/// 只写了密码时用户名是空串而不是 `None`,这种认证同样要发出去。
///
/// 用于管理面写入前的校验,以及列表展示已有的设置;出站用的是保存的原文,见
/// [`Credential::effective_proxy`]。
pub fn parse_proxy_url(raw: &str) -> Option<ProxySettings> {
    let raw = raw.trim();
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, rest) = match raw.split_once("://") {
        Some((scheme, rest)) => (Some(scheme.to_ascii_lowercase()), rest),
        None => (None, raw),
    };
    let has_scheme = scheme.is_some();
    let scheme = scheme.unwrap_or_else(|| "http".to_string());
    if !matches!(
        scheme.as_str(),
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) {
        return None;
    }
    // 先去掉末尾单独的 `/`;再出现路径、参数的分隔符就不是一个单纯的代理地址。
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.contains(['/', '\\', '?', '#']) {
        return None;
    }
    let (auth, host) = authority.rsplit_once('@').unwrap_or(("", authority));
    let has_port = host
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
    if !has_scheme && !has_port {
        return None;
    }
    let (username, password) = auth.split_once(':').unwrap_or((auth, ""));

    let address = format!("{scheme}://{host}");
    let parsed = url::Url::parse(&address).ok()?;
    let usable = parsed.host_str().is_some_and(|h| !h.is_empty())
        && parsed.port() != Some(0)
        && reqwest::Proxy::all(&address).is_ok();
    usable.then(|| ProxySettings {
        url: Some(address),
        username: (!auth.is_empty() && auth != ":").then(|| username.to_string()),
        password: (!password.is_empty()).then(|| password.to_string()),
    })
}

impl Credential {
    pub fn effective_provider(&self) -> Provider {
        if self.is_api_key() {
            return Provider::ApiKey;
        }
        self.provider.unwrap_or(match self.auth {
            AuthMethod::Social => Provider::Social,
            AuthMethod::Idc => Provider::Idc,
            AuthMethod::ApiKey => Provider::ApiKey,
        })
    }

    /// 账号级代理设置,供列表展示和作为修改的起点。内嵌在地址里的用户名、密码已拆到对应
    /// 字段;认不出的地址用 [`PROXY_UNRECOGNIZED`] 代替,不带出原文。
    ///
    /// 地址里和单独字段里都有认证信息时,按实际生效的取:单独的用户名和密码齐全就用它们,
    /// 否则用内嵌的。内嵌的只有用户名时,单独存着的密码虽然没有生效也要带上,免得修改别的
    /// 项时把它弄丢。
    pub fn proxy_settings(&self) -> ProxySettings {
        let own = ProxySettings {
            url: None,
            username: self.proxy_username.clone(),
            password: self.proxy_password.clone(),
        };
        let Some(raw) = self.proxy_url.as_deref().filter(|u| !u.is_empty()) else {
            return own;
        };
        if self.forces_direct() {
            return ProxySettings {
                url: Some(PROXY_DIRECT.to_string()),
                ..own
            };
        }
        let Some(stored) = parse_proxy_url(raw) else {
            return ProxySettings {
                url: Some(PROXY_UNRECOGNIZED.to_string()),
                ..own
            };
        };
        let own_complete = own.username.is_some() && own.password.is_some();
        if stored.username.is_some() && !own_complete {
            return ProxySettings {
                password: stored.password.or(own.password),
                ..stored
            };
        }
        ProxySettings {
            url: stored.url,
            ..own
        }
    }

    /// 是否显式直连(`proxyUrl` 填了 `"direct"`)。
    pub fn forces_direct(&self) -> bool {
        self.proxy_url
            .as_deref()
            .is_some_and(|u| u.eq_ignore_ascii_case(PROXY_DIRECT))
    }

    /// 定出该账号实际使用的代理:**凭据级 > 全局 > 直连**;`"direct"` 显式直连。
    ///
    /// 返回的三元组直接用于构造客户端缓存的键,故这里把用户名/密码一并带出 —— 同一个
    /// 代理地址配不同凭证要算作不同出口。三项都是保存的原文,不在这里改写。
    ///
    /// 显式直连和什么都没配都返回 `None`,两者的区别见 [`forces_direct`](Self::forces_direct)。
    pub fn effective_proxy(
        &self,
        global: Option<&str>,
    ) -> Option<(String, Option<String>, Option<String>)> {
        match self.proxy_url.as_deref() {
            Some(u) if u.eq_ignore_ascii_case(PROXY_DIRECT) => None,
            Some(u) if !u.is_empty() => Some((
                u.to_string(),
                self.proxy_username.clone(),
                self.proxy_password.clone(),
            )),
            _ => global
                .filter(|g| !g.is_empty() && !g.eq_ignore_ascii_case(PROXY_DIRECT))
                .map(|g| (g.to_string(), None, None)),
        }
    }

    /// 是否为 API Key 凭据:带 `kiroApiKey`,或 `authMethod` 显式声明。
    ///
    /// 两个条件取并集是刻意的:导入时只填 key 不填 authMethod 是最自然的用法,
    /// 而只声明 authMethod 却没有 key 是配置错误——后者由取 bearer 的那一步报出来,
    /// 不在这里静默回落成 OAuth(回落会让它拿着空 token 去打上游,错得更远)。
    pub fn is_api_key(&self) -> bool {
        self.kiro_api_key.is_some() || self.auth == AuthMethod::ApiKey
    }
    /// 配置是否自相矛盾:声明了 `authMethod=api_key` 却没给 `kiroApiKey`。
    ///
    /// 这类凭据取不到 bearer,又因为 [`is_api_key`](Self::is_api_key) 取并集而通过了
    /// "是 API Key 凭据"的判定,于是每次被选中都在同一处失败 —— 不刷新(API Key 本就不刷)、
    /// 也没有可用的 token,只能在跨账号重试里空转。故必须在**入池那一刻**就判出来并禁用,
    /// 而不是留给运行时反复触发。
    pub fn is_invalid_api_key_config(&self) -> bool {
        self.auth == AuthMethod::ApiKey && self.kiro_api_key.is_none()
    }
    /// 数据面 bearer:API Key 凭据用 ksk 本身,其余用刷新换来的 access_token。
    pub fn bearer(&self) -> &str {
        match &self.kiro_api_key {
            Some(k) if self.is_api_key() => k,
            _ => &self.access_token,
        }
    }
    /// 是否已过期(到点即算)。API Key 无过期概念,恒答否。
    pub fn is_expired(&self, now_unix: u64) -> bool {
        !self.is_api_key() && self.expires_at_unix <= now_unix
    }
    /// 是否即将在 margin_secs 内过期。API Key 无过期概念,恒答否。
    pub fn expires_soon(&self, now_unix: u64, margin_secs: u64) -> bool {
        !self.is_api_key() && self.expires_at_unix <= now_unix.saturating_add(margin_secs)
    }
    /// 负载均衡权重下限 1。
    pub fn effective_weight(&self) -> u32 {
        self.weight.max(1)
    }
}

/// 社交登录的默认 profile;已有值不得覆盖。
pub const SOCIAL_DEFAULT_PROFILE: &str =
    "arn:aws:codewhisperer:us-east-1:699475941385:profile/EHGA3GRVQMUK";
/// Builder ID 默认 profile。
pub const BUILDER_ID_DEFAULT_PROFILE: &str =
    "arn:aws:codewhisperer:us-east-1:638616132270:profile/AAAACCCCXXXX";

/// 兼容旧调用名;离线来源迁移统一经 fill_offline_profile。
pub fn fill_social_profile(cred: &mut Credential) -> bool {
    fill_offline_profile(cred)
}

/// 只补有可靠来源的默认值;未知来源的 IdC 必须在线查询。
pub fn fill_offline_profile(cred: &mut Credential) -> bool {
    if cred
        .profile_arn
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        return false;
    }
    let arn = match cred.effective_provider() {
        Provider::Social => SOCIAL_DEFAULT_PROFILE,
        Provider::BuilderId => BUILDER_ID_DEFAULT_PROFILE,
        Provider::Idc | Provider::ApiKey => return false,
    };
    cred.profile_arn = Some(arn.into());
    true
}

/// 读取 credentials.json(数组);文件不存在返回空。
pub fn load(path: &str) -> anyhow::Result<Vec<Credential>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(serde_json::from_str(&s).with_context(|| "解析 credentials.json")?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// 每次写盘的临时文件后缀计数器,保证并发写各用独立 tmp 文件(不共享、不互相截断)。
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 生成本次写盘专用的唯一临时路径:`{path}.tmp.{pid}.{counter}`。
/// pid 隔离多进程、进程内单调计数器隔离并发写,使两个写者不共享同一 tmp 文件
/// (避免 fixed `{path}.tmp` 的交错写/rename 竞态损坏 credentials.json)。
fn unique_tmp_path(path: &str) -> String {
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{path}.tmp.{}.{n}", std::process::id())
}

/// 陈旧 tmp 判定阈值:比这更久没被动过的 `{path}.tmp.*` 视为进程崩溃遗留的孤儿,可清。
/// 取 5 分钟,远大于一次正常 save(写+fsync+rename)的预期耗时,避免误删并发写者正在写的 tmp。
const STALE_TMP_AGE_SECS: u64 = 300;

/// #11:清理同目录下遗留的孤儿 `{path}.tmp.*` 文件(进程在 tmp 写完与 rename 之间崩溃留下的)。
///
/// best-effort:任何 IO 错误都忽略(不使 save 失败)。只删**足够旧**(mtime 早于 `STALE_TMP_AGE_SECS`)
/// 的 tmp,从而不会碰到另一并发写者此刻正在写的新 tmp(其 mtime 是当下)。前缀严格匹配
/// `{basename}.tmp.` 以免误伤同目录其它文件。
fn sweep_stale_tmp(path: &str) {
    let p = std::path::Path::new(path);
    let (dir, file_name) = match (p.parent(), p.file_name()) {
        (Some(d), Some(f)) => (d, f.to_string_lossy().into_owned()),
        _ => return,
    };
    let dir = if dir.as_os_str().is_empty() {
        std::path::Path::new(".")
    } else {
        dir
    };
    let prefix = format!("{file_name}.tmp.");
    let now = std::time::SystemTime::now();
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(&prefix) {
            continue;
        }
        // 仅清足够旧的:mtime 距今 >= 阈值。取不到 mtime 则保守跳过(不删)。
        let stale = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|mtime| now.duration_since(mtime).ok())
            .map(|age| age.as_secs() >= STALE_TMP_AGE_SECS)
            .unwrap_or(false);
        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// 给**单条**凭据补冻结机器 ID,返回是否写入(已有合法值则不动)。配置级 machineId 的抑制
/// 规则同 [`freeze_machine_ids`],取值从进程级默认值读(新增账号的路径拿不到 `Config`)。
pub fn freeze_machine_id(cred: &mut Credential) -> bool {
    let cfg_mid = crate::kiro::provider::config_machine_id();
    freeze_machine_ids(std::slice::from_mut(cred), cfg_mid.as_deref()) == 1
}

/// 给没有合法 `machineId` 的凭据一次性派生并**写入**机器 ID,返回补了几条。
///
/// 合法与否以 `machine_id::normalize` 能否归一为准(32/64 位十六进制):合法的既有值原样保留,
/// 不合法的既有值换成派生值。
///
/// 为什么必须冻结:OAuth 凭据的派生材料是 `refreshToken`,刷新响应带回新的 refreshToken 时
/// 会覆盖旧值。不冻结的话机器 ID 会跟着变,而它必须在账号的整个使用期内保持不变。
///
/// `config_machine_id` 为合法值时**不冻结**:没有合法自带值的凭据此时用配置值,而凭据级优先级
/// 高于配置级,把派生值固化进凭据会让配置失效。
///
/// 派生材料为空(API Key 凭据缺 ksk、OAuth 凭据缺 refreshToken)时用按凭据 id 的稳定兜底,
/// 不落到"空串派生"那个固定常量上。
pub fn freeze_machine_ids(creds: &mut [Credential], config_machine_id: Option<&str>) -> usize {
    if config_machine_id
        .and_then(crate::kiro::machine_id::normalize)
        .is_some()
    {
        return 0;
    }
    let mut n = 0;
    for c in creds.iter_mut() {
        // 只有**合法**的既有值才跳过;不合法的旧值(例如带连字符的 36 位 UUID)在下面换成派生值。
        // 留着它的话,消费方只能按当前 refreshToken 现算,机器 ID 会随 refreshToken 轮换而变。
        if c.machine_id
            .as_deref()
            .and_then(crate::kiro::machine_id::normalize)
            .is_some()
        {
            continue;
        }
        let mid = crate::kiro::machine_id::for_credential(
            None,
            None,
            c.is_api_key(),
            c.kiro_api_key.as_deref(),
            &c.refresh_token,
        )
        .unwrap_or_else(|| crate::kiro::machine_id::fallback_for(&c.id));
        c.machine_id = Some(mid);
        n += 1;
    }
    n
}

/// 原子写 credentials.json:写唯一临时文件 → fsync(落数据到盘)→ rename 覆盖(见 [`atomic_write`])。
///
/// rename 前对 tmp 文件 `sync_all`,使目标文件要么是完整旧内容、要么是完整新内容,不会半写。
/// tmp 路径按 pid+计数器唯一化,并发写彼此隔离,不会交错污染。
///
/// #11:每次 save 顺手清理同目录下遗留的**孤儿** `{path}.tmp.*`(此前进程在 tmp 写完与 rename
/// 之间崩溃留下的),仅清足够旧的,不碰并发写者正在写的新 tmp。
pub fn save(path: &str, creds: &[Credential]) -> anyhow::Result<()> {
    let data = serde_json::to_vec_pretty(creds)?;
    atomic_write(path, &data).map_err(Into::into)
}

/// 原子写一个文件:唯一 tmp(0600)→ 写 → fsync → rename 顶替,失败清 tmp,顺手清孤儿 tmp。
///
/// 抽成独立函数是为了让**所有**落到凭据目录的持久化写共用同一套规矩:除 credentials.json 本体外,
/// 旁挂的 `{path}.next-id`(账号 id 高水位)也必须走这条路径 —— 裸 `fs::write` 是「先截断到 0
/// 再写」,崩溃/掉电正好落在这个窗口就留下 0 字节或半截文件,读回来解析不出 → 高水位丢失 →
/// 已删除账号的编号被复用(见 [`save_next_id`])。
fn atomic_write(path: &str, data: &[u8]) -> std::io::Result<()> {
    let tmp = unique_tmp_path(path);
    // 写失败/中途 panic 时清理残留 tmp,避免堆积;成功 rename 后 tmp 已消失。
    let res = (|| -> std::io::Result<()> {
        // 目标文件权限继承自 tmp(rename 顶替)。unix 下按 0600 建 tmp:文件里是全部账号的
        // 明文 access/refresh token,若用 `File::create`(0666 & ~umask,通常落 0644),
        // 用户手动 chmod 600 过的凭据文件每写一次就被改回全局可读。
        #[cfg(unix)]
        let f = {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?
        };
        #[cfg(not(unix))]
        let f = std::fs::File::create(&tmp)?;
        {
            use std::io::Write;
            let mut w = std::io::BufWriter::new(&f);
            w.write_all(data)?;
            w.flush()?;
        }
        f.sync_all()?; // fsync:确保数据真正落盘,再做 rename
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    // best-effort 清理孤儿 tmp(不影响本次写结果)。
    sweep_stale_tmp(path);
    res
}

/// 账号 id 高水位的旁挂文件路径:`{path}.next-id`。
///
/// 刻意**不**改动 credentials.json 自身的形状——它是与 Kiro 原生凭据文件 drop-in 互通的裸 JSON
/// 数组(见部署文档),换成对象信封会破坏互通。故把池的 id 高水位写在同目录的旁挂小文件里,
/// 与凭据在同一次落盘临界区内一起写。
fn next_id_path(path: &str) -> String {
    format!("{path}.next-id")
}

/// 读取持久化的账号 id 高水位;文件缺失或内容非法 → `None`。
/// 旧安装没有该文件,调用方据此退化为"`max(现有 id)+1`"的原语义(见 [`crate::kiro::pool::Pool::with_next_id`])。
pub fn load_next_id(path: &str) -> Option<u64> {
    std::fs::read_to_string(next_id_path(path))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
}

/// 落盘账号 id 高水位。best-effort:写失败只记 warn、不使凭据落盘失败——退化后果仅是
/// 重启后可能复用已删除账号的编号,而凭据本身必须先写成功。
///
/// **必须与 credentials.json 本体同规格走 [`atomic_write`]**(tmp + fsync + rename),不能用裸
/// `std::fs::write`:后者先把目标文件截断到 0 再写,而本函数随每次凭据落盘一起调用
/// (令牌刷新、管理面增删改都会触发),崩溃/掉电落在那个窗口就留下 0 字节或半截文件。
/// 读回时 [`load_next_id`] 解析不出 → 回落 `None` → 池退化成 `max(现有 id)+1`:若被删掉的
/// 恰是编号最大的账号,下一个新账号就拿回它的编号,继承其用量记录、并可能被旧令牌写回覆盖。
/// fsync 后 rename 则读到的要么是旧值、要么是新值,不会是半截。
pub fn save_next_id(path: &str, next_id: u64) {
    if let Err(e) = atomic_write(&next_id_path(path), next_id.to_string().as_bytes()) {
        tracing::warn!("持久化账号 id 高水位失败(重启后可能复用已删除的账号编号): {e}");
    }
}

/// 序列化持久化活池凭据:在 `persist_lock` 临界区内取池快照 + 原子落盘,单一序列化点。
///
/// #13(lost update):管理面增删改与停机刷盘都经此函数,并与刷新路径共用同一把
/// `persist_lock`,把「取快照 → 序列化 → 原子写」收敛成同一个临界区。因此:
/// - 两个并发落盘不会交错(save 已是唯一 tmp + fsync + rename 原子);
/// - 快照在持锁时才取,晚到的写不会用过期快照覆盖新状态(先改池、后在锁内重新快照 → 落最新)。
///
/// 并发纪律:`persist_lock` 只覆盖「锁池取快照 + 落盘」这段极短同步区,**不跨网络 await**。
/// 调用方须先在各自的 pool 锁临界区内完成池变更(add/update/remove),再调用本函数落盘。
///
/// 与刷新路径的协调:刷新路径(`ensure_fresh::persist_pool_credentials`)持有同一把
/// `RefreshCtx.persist_lock`;admin 侧传入 `state.refresh_ctx.persist_lock` 即与其互斥,
/// 二者不会并发写 credentials.json。
pub async fn persist_pool_credentials_serialized(
    pool: &std::sync::Arc<tokio::sync::Mutex<crate::kiro::pool::Pool>>,
    persist_lock: &std::sync::Arc<tokio::sync::Mutex<()>>,
    path: &str,
) -> anyhow::Result<()> {
    let _guard = persist_lock.lock().await;
    let (snapshot, next_id) = {
        let pool_lock = pool.lock().await;
        (pool_lock.snapshot_credentials(), pool_lock.next_id_hint())
    };
    let owned_path = path.to_string();
    // 写盘 + fsync 是阻塞 IO,不能占着 async 运行时的工作线程做(期间该线程上的其它任务
    // 都被卡住)。挪到 blocking 线程池执行。
    tokio::task::spawn_blocking(move || {
        save(&owned_path, &snapshot)?;
        save_next_id(&owned_path, next_id);
        Ok::<(), anyhow::Error>(())
    })
    .await
    .map_err(|e| anyhow::anyhow!("凭据落盘任务执行失败: {e}"))?
}

#[cfg(test)]
mod tests {
    /// 代理优先级:凭据级 > 全局 > 直连;`"direct"` 显式直连。
    #[test]
    fn effective_proxy_precedence() {
        let mut c = super::tests_support_cred();
        // 都没配 → 直连
        assert_eq!(c.effective_proxy(None), None);
        // 只有全局 → 用全局
        assert_eq!(
            c.effective_proxy(Some("http://g:1")),
            Some(("http://g:1".into(), None, None))
        );
        // 凭据级压过全局
        c.proxy_url = Some("socks5://c:2".into());
        assert_eq!(
            c.effective_proxy(Some("http://g:1")),
            Some(("socks5://c:2".into(), None, None))
        );
        // 带凭证
        c.proxy_username = Some("u".into());
        c.proxy_password = Some("p".into());
        assert_eq!(
            c.effective_proxy(None),
            Some(("socks5://c:2".into(), Some("u".into()), Some("p".into())))
        );
        // "direct" 显式直连,压过全局
        c.proxy_url = Some("DIRECT".into());
        assert_eq!(c.effective_proxy(Some("http://g:1")), None);
        // 空串当没配
        c.proxy_url = Some(String::new());
        assert_eq!(
            c.effective_proxy(Some("http://g:1")),
            Some(("http://g:1".into(), None, None))
        );
    }

    /// 文件里已有的代理:展示按严格解析的结果来,出站原样交出保存的内容。
    #[test]
    fn stored_proxy_is_shown_safely_and_used_verbatim() {
        let s = |v: &str| Some(v.to_string());
        for (url, user, pass, shown) in [
            (
                "1.2.3.4:8080",
                None,
                None,
                (s("http://1.2.3.4:8080"), None, None),
            ),
            ("HTTP://h:1/", None, None, (s("http://h:1"), None, None)),
            (
                "[::1]:1080",
                None,
                None,
                (s("http://[::1]:1080"), None, None),
            ),
            (
                "http://u:p@h:1",
                None,
                None,
                (s("http://h:1"), s("u"), s("p")),
            ),
            (
                "http://u:p@x@h:1",
                None,
                None,
                (s("http://h:1"), s("u"), s("p@x")),
            ),
            (
                "http://u:p@h:1",
                s("x"),
                None,
                (s("http://h:1"), s("u"), s("p")),
            ),
            (
                "http://u:p@h:1",
                s("x"),
                s("y"),
                (s("http://h:1"), s("x"), s("y")),
            ),
            ("http://h:1", None, s("y"), (s("http://h:1"), None, s("y"))),
            ("", s("x"), None, (None, s("x"), None)),
            (
                "http://:p@h:1",
                None,
                None,
                (s("http://h:1"), s(""), s("p")),
            ),
            (
                "http://u@h:1",
                None,
                s("y"),
                (s("http://h:1"), s("u"), s("y")),
            ),
            ("http://:@h:1", None, None, (s("http://h:1"), None, None)),
        ] {
            let mut c = super::tests_support_cred();
            c.proxy_url = s(url);
            (c.proxy_username, c.proxy_password) = (user.clone(), pass.clone());
            let got = c.proxy_settings();
            assert_eq!((got.url, got.username, got.password), shown, "{url}");
            let want = if url.is_empty() {
                ("http://g:1".to_string(), None, None)
            } else {
                (url.to_string(), user, pass)
            };
            assert_eq!(c.effective_proxy(Some("http://g:1")), Some(want), "{url}");
        }
    }

    /// 严格解析认不出的写法:路径、参数、空主机、缺斜杠、不支持的协议,以及 URL 解析器会
    /// 悄悄消解掉的 `..`。
    #[test]
    fn odd_proxy_addresses_are_not_recognized() {
        for raw in [
            "http://p.example:8080/user:PW@other.example/..",
            "http://p.example:8080/path@other.example:3128",
            "http://u:pw@/p.example:8080",
            "http://u:pw@",
            "https:/p.example:8080",
            "http:\\\\p.example:8080",
            "http://u:p/x@h:1",
            "http://h:1?x",
            "http://h:1#x",
            "http://h:1//",
            "http://h:0",
            "http://h:99999",
            "1.2.3.4:8080:user:pw",
            "http://h :1",
            "file://u:pw@h/",
            "ftp://h:21",
            "http://",
            "none",
            "u:pw@h",
            "[::1]",
            "h:",
            "",
        ] {
            assert_eq!(super::parse_proxy_url(raw), None, "{raw}");
        }
    }

    /// 机器 ID 一次冻结之后,**refreshToken 轮换也不再改变它**。
    ///
    /// 不冻结时 machineId 按 `sha256("KotlinNativeAPI/" + 当前 refreshToken)` 现算,刷新响应
    /// 带回新的 refreshToken 后就会改变。
    #[test]
    fn frozen_machine_id_survives_refresh_token_rotation() {
        let mut c = super::tests_support_cred();
        assert!(c.machine_id.is_none());
        let n = super::freeze_machine_ids(std::slice::from_mut(&mut c), None);
        assert_eq!(n, 1);
        let frozen = c.machine_id.clone().expect("应已冻结");
        assert_eq!(frozen.len(), 64);

        // 模拟一次带回新 refreshToken 的刷新
        c.refresh_token = "rotated-refresh-token".into();
        // 再冻结一次不应改动已有值(幂等)
        assert_eq!(
            super::freeze_machine_ids(std::slice::from_mut(&mut c), None),
            0
        );
        assert_eq!(
            c.machine_id.as_deref(),
            Some(frozen.as_str()),
            "轮换后机器 ID 必须不变"
        );
    }

    /// 冻结必须换掉**用不了**的既有 machineId,而不是见到"有值"就跳过。
    ///
    /// 不合法的值(例如带连字符的 36 位 UUID,`normalize` 只认 32/64 位十六进制)若原样留着,
    /// 消费方只能按当前 refreshToken 现算,机器 ID 会随 refreshToken 轮换而变。
    #[test]
    fn freezing_replaces_a_machine_id_that_cannot_be_used() {
        let mut c = super::tests_support_cred();
        c.machine_id = Some("550e8400-e29b-41d4-a716-446655440000".into());
        let n = super::freeze_machine_ids(std::slice::from_mut(&mut c), None);
        assert_eq!(n, 1, "非法值必须被换掉");
        assert_eq!(
            c.machine_id.as_deref(),
            Some(crate::kiro::machine_id::derive(&c.refresh_token).as_str()),
            "换成按凭据自己派生的稳定值"
        );

        // 合法值照旧不动(幂等,轮换 refreshToken 也不改)。
        let legal = "b".repeat(64);
        c.machine_id = Some(legal.clone());
        assert_eq!(
            super::freeze_machine_ids(std::slice::from_mut(&mut c), None),
            0
        );
        assert_eq!(c.machine_id.as_deref(), Some(legal.as_str()));
    }

    /// 配置里设了合法的全局 machineId 时**不冻结**:没有合法自带值的凭据此时用配置值,
    /// 而凭据级优先级高于配置级,把派生值固化进凭据会让配置失效。
    #[test]
    fn config_level_machine_id_suppresses_freezing() {
        let mut c = super::tests_support_cred();
        let n = super::freeze_machine_ids(std::slice::from_mut(&mut c), Some(&"a".repeat(64)));
        assert_eq!(n, 0);
        assert!(c.machine_id.is_none());
        // 非法的配置值不算数,照常冻结
        let n2 = super::freeze_machine_ids(std::slice::from_mut(&mut c), Some("not-hex"));
        assert_eq!(n2, 1);
        assert!(c.machine_id.is_some());
    }

    /// ksk 凭据没有 `expiresAt`,导入时通常也不带该键 → 缺省落 0。过期判定照常按 0 比的话
    /// 会读成早已过期,故必须对这类凭据恒答"未过期"。
    #[test]
    fn api_key_credential_never_looks_expired() {
        let mut c = super::tests_support_cred();
        c.kiro_api_key = Some("ksk_abc".into());
        c.expires_at_unix = 0;
        assert!(!c.is_expired(9_999_999_999));
        assert!(!c.expires_soon(9_999_999_999, 300));
        assert!(c.is_api_key());
        assert_eq!(c.bearer(), "ksk_abc", "数据面 bearer 必须是 ksk 本身");
    }

    /// 没有 ksk 的凭据一律走原路:bearer 仍是刷新换来的 access_token,过期判定照旧。
    #[test]
    fn oauth_credential_is_unaffected() {
        let c = super::tests_support_cred();
        assert!(!c.is_api_key());
        assert_eq!(c.bearer(), c.access_token);
        assert!(c.is_expired(9_999_999_999));
    }
    use super::*;

    fn sample() -> Credential {
        Credential {
            quota_reset_unix: None,
            endpoint: None,
            provider: None,
            priority: 999,
            proxy_url: None,
            proxy_username: None,
            proxy_password: None,
            id: "a1".into(),
            access_token: "at".into(),
            refresh_token: "rt".into(),
            kiro_api_key: None,
            expires_at_unix: 1000,
            region: "us-east-1".into(),
            auth: AuthMethod::Social,
            client_id: None,
            client_secret: None,
            profile_arn: None,
            machine_id: None,
            email: None,
            nickname: None,
            weight: 0,
            label: Some("acct".into()),
            disabled: false,
            status_reason: None,
        }
    }

    #[test]
    fn legacy_credentials_infer_provider_without_guessing_builder_id() {
        for (auth, expected) in [
            (AuthMethod::Social, Provider::Social),
            (AuthMethod::Idc, Provider::Idc),
            (AuthMethod::ApiKey, Provider::ApiKey),
        ] {
            let mut c = tests_support_cred();
            c.auth = auth;
            let value = serde_json::to_value(&c).unwrap();
            assert!(value.get("provider").is_none());
            let loaded: Credential = serde_json::from_value(value).unwrap();
            assert_eq!(loaded.effective_provider(), expected);
        }
        let mut c = tests_support_cred();
        c.auth = AuthMethod::Idc;
        c.provider = Some(Provider::BuilderId);
        assert!(fill_offline_profile(&mut c));
        assert_eq!(c.profile_arn.as_deref(), Some(BUILDER_ID_DEFAULT_PROFILE));
        c.profile_arn = Some("admin".into());
        assert!(!fill_offline_profile(&mut c));
        let value = serde_json::to_value(&c).unwrap();
        assert_eq!(value["provider"], "builder_id");
        assert_eq!(serde_json::from_value::<Credential>(value).unwrap(), c);
    }

    #[test]
    fn social_profile_default_preserves_existing_and_skips_idc_and_api_key() {
        let mut social = sample();
        assert!(fill_social_profile(&mut social));
        assert_eq!(social.profile_arn.as_deref(), Some(SOCIAL_DEFAULT_PROFILE));
        social.profile_arn = Some("existing".into());
        assert!(!fill_social_profile(&mut social));
        assert_eq!(social.profile_arn.as_deref(), Some("existing"));
        let mut idc = sample();
        idc.auth = AuthMethod::Idc;
        assert!(!fill_social_profile(&mut idc));
        let mut key = sample();
        key.kiro_api_key = Some("ksk_test".into());
        assert!(!fill_social_profile(&mut key));
    }

    #[test]
    fn expiry_and_weight() {
        let c = sample();
        assert!(c.is_expired(1000)); // <= 视为过期
        assert!(!c.is_expired(999));
        assert!(c.expires_soon(940, 60)); // 940+60=1000 >= 1000
        assert_eq!(c.effective_weight(), 1); // weight 0 -> 1
    }

    #[test]
    fn serde_roundtrip_camel_and_authmethod() {
        let json = serde_json::to_string(&sample()).unwrap();
        assert!(json.contains("\"accessToken\""));
        assert!(json.contains("\"authMethod\":\"social\""));
        let back: Credential = serde_json::from_str(&json).unwrap();
        assert_eq!(back, sample());
        // idc 也能解析
        let idc: Credential = serde_json::from_str(&json.replace("\"social\"", "\"idc\"")).unwrap();
        assert_eq!(idc.auth, AuthMethod::Idc);
    }

    #[test]
    fn load_missing_is_empty_then_save_roundtrip() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("kiro2api_cred_test_{}.json", std::process::id()));
        let p = path.to_str().unwrap();
        let _ = std::fs::remove_file(p);
        assert!(load(p).unwrap().is_empty());
        save(p, &[sample()]).unwrap();
        let got = load(p).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0], sample());
        let _ = std::fs::remove_file(p);
    }

    /// credentials.json 的最小样例(见契约 §7):
    /// `id` 写成整数、`authMethod`(非 `auth`)、`expiresAt` 为 RFC3339 字符串、`machineId` 可带。
    const REAL_SAMPLE: &str = r#"{
        "id": 12345,
        "accessToken": "real-at",
        "refreshToken": "real-rt",
        "expiresAt": "2026-07-19T12:00:00Z",
        "region": "us-east-1",
        "authMethod": "social",
        "profileArn": "arn:aws:codewhisperer:us-east-1:111111111111:profile/ABCDEF",
        "machineId": "deadbeef",
        "email": "acct@example.com",
        "nickname": "acct-nick",
        "disabled": false
    }"#;

    #[test]
    fn parses_real_credentials_json_shape() {
        let c: Credential = serde_json::from_str(REAL_SAMPLE).unwrap();
        assert_eq!(c.id, "12345"); // 整数 id 兼容存成 String
        assert_eq!(c.access_token, "real-at");
        assert_eq!(c.auth, AuthMethod::Social);
        assert_eq!(c.machine_id.as_deref(), Some("deadbeef"));
        assert_eq!(c.email.as_deref(), Some("acct@example.com"));
        assert_eq!(c.nickname.as_deref(), Some("acct-nick"));
        // 2026-07-19T12:00:00Z 的 unix 秒
        assert_eq!(c.expires_at_unix, 1_784_462_400);
    }

    #[test]
    fn real_sample_id_as_string_also_parses() {
        let as_string = REAL_SAMPLE.replacen("\"id\": 12345", "\"id\": \"12345\"", 1);
        let c: Credential = serde_json::from_str(&as_string).unwrap();
        assert_eq!(c.id, "12345");
    }

    #[test]
    fn expires_at_rfc3339_roundtrips_through_serialize() {
        let c: Credential = serde_json::from_str(REAL_SAMPLE).unwrap();
        let out = serde_json::to_string(&c).unwrap();
        assert!(out.contains("\"expiresAt\":\"2026-07-19T12:00:00Z\""));
        assert!(out.contains("\"authMethod\":\"social\""));
    }

    #[test]
    fn real_sample_is_expired_relative_to_known_instant() {
        let c: Credential = serde_json::from_str(REAL_SAMPLE).unwrap();
        assert!(c.is_expired(1_784_462_400)); // 到点算过期
        assert!(!c.is_expired(1_784_462_399)); // 差一秒未到期
    }

    /// 唯一 tmp:同一 path 连续两次 save 各自用不同的 tmp 文件名(pid+counter),
    /// 且成功后不残留任何 `{path}.tmp.*`(rename 掉了),最终文件内容为最后一次写入。
    #[test]
    fn save_uses_unique_tmp_and_leaves_no_residue() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "kiro2api_cred_unique_tmp_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = path.to_str().unwrap();

        // 两次生成的 tmp 路径必须不同(计数器单调)。
        let t1 = unique_tmp_path(p);
        let t2 = unique_tmp_path(p);
        assert_ne!(t1, t2);

        let mut a = sample();
        a.id = "1".into();
        let mut b = sample();
        b.id = "2".into();
        save(p, &[a]).unwrap();
        save(p, std::slice::from_ref(&b)).unwrap();

        // 最终内容为最后一次写入。
        let got = load(p).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "2");

        // 无 tmp 残留。
        let mut residue = false;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let prefix = format!("{}.tmp.", path.file_name().unwrap().to_string_lossy());
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    residue = true;
                    break;
                }
            }
        }
        assert!(
            !residue,
            "no {{path}}.tmp.* residue expected after successful save"
        );
        let _ = std::fs::remove_file(p);
    }

    /// #11:save 时清理**陈旧**孤儿 `{path}.tmp.*`(崩溃遗留),但保留**新近**的 tmp
    /// (并发写者正在写的,mtime 是当下,不能误删)。
    #[test]
    fn save_sweeps_stale_orphan_tmp_but_keeps_fresh() {
        use std::time::SystemTime;
        let dir = std::env::temp_dir();
        let base = format!(
            "kiro2api_cred_sweep_{}_{}.json",
            std::process::id(),
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let path = dir.join(&base);
        let p = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&p);

        // 造一个"陈旧"孤儿 tmp:用 `touch -d` 把 mtime 回拨到远超阈值(无第三方 crate 依赖)。
        let stale_tmp = dir.join(format!("{base}.tmp.99999.0"));
        std::fs::write(&stale_tmp, b"orphan").unwrap();
        let backdated = std::process::Command::new("touch")
            .arg("-d")
            .arg("2000-01-01 00:00:00")
            .arg(&stale_tmp)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        // 造一个"新近"孤儿 tmp:mtime 为当下,必须被保留。
        let fresh_tmp = dir.join(format!("{base}.tmp.99999.1"));
        std::fs::write(&fresh_tmp, b"in-flight").unwrap();

        // 一个无关的同目录文件(前缀不匹配)必须不受影响。
        let unrelated = dir.join(format!("{base}.other"));
        std::fs::write(&unrelated, b"keep").unwrap();

        save(&p, &[sample()]).unwrap();

        // 陈旧 tmp 被清(仅当 mtime 成功回拨,即 touch 可用时才断言,避免无 touch 环境误报)。
        if backdated {
            assert!(!stale_tmp.exists(), "陈旧孤儿 tmp 应被 save 清理");
        }
        assert!(fresh_tmp.exists(), "新近(并发写者的)tmp 必须保留");
        assert!(unrelated.exists(), "前缀不匹配的无关文件必须保留");

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&stale_tmp);
        let _ = std::fs::remove_file(&fresh_tmp);
        let _ = std::fs::remove_file(&unrelated);
    }

    /// #13:序列化持久化助手在持锁下取活池快照 + 原子落盘,落到磁盘的是池当前状态。
    #[tokio::test]
    async fn serialized_persist_writes_current_pool_snapshot() {
        use crate::kiro::pool::{LbMode, Pool};
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "kiro2api_cred_serialized_persist_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = path.to_str().unwrap().to_string();

        let mut seed = sample();
        seed.id = "1".into();
        let pool = std::sync::Arc::new(tokio::sync::Mutex::new(Pool::new(
            vec![seed],
            LbMode::Priority,
        )));
        let lock = std::sync::Arc::new(tokio::sync::Mutex::new(()));

        persist_pool_credentials_serialized(&pool, &lock, &p)
            .await
            .unwrap();
        let got = load(&p).unwrap();
        assert_eq!(got.len(), 1);
        // 凭据与 id 高水位在同一次落盘里一起写出,重启后不会复用已删除账号的编号。
        assert_eq!(load_next_id(&p), Some(2));
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(next_id_path(&p));
    }

    /// 原子写不得放宽凭据文件权限:tmp 按 0600 创建,rename 后目标文件也必须是 0600
    /// (文件里是全部账号的明文 access/refresh token)。即便目标文件此前是 0644 也要收紧。
    #[cfg(unix)]
    #[test]
    fn save_keeps_credentials_file_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "kiro2api_cred_mode_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&p);

        save(&p, &[sample()]).unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "凭据文件必须仅属主可读写,实际 {mode:o}");

        // 覆盖写(rename 顶替)后依然是 0600,不会被 tmp 的默认权限放宽回 0644。
        save(&p, &[sample()]).unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "覆盖写后权限不得被放宽,实际 {mode:o}");

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(next_id_path(&p));
    }

    /// 账号 id 高水位旁挂落盘:写入后可读回;文件缺失时返回 None(旧安装平滑降级)。
    /// credentials.json 本体仍是裸数组,drop-in 互通不受影响。
    #[test]
    fn next_id_sidecar_roundtrips_and_degrades_when_absent() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "kiro2api_cred_nextid_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(next_id_path(&p));

        assert_eq!(load_next_id(&p), None); // 无旁挂文件 → 降级
        save_next_id(&p, 42);
        assert_eq!(load_next_id(&p), Some(42));
        save_next_id(&p, 43);
        assert_eq!(load_next_id(&p), Some(43));

        // 内容非法 → 视作无记录(不 panic)。
        std::fs::write(next_id_path(&p), "not-a-number").unwrap();
        assert_eq!(load_next_id(&p), None);

        // 凭据本体仍是裸 JSON 数组。
        save(&p, &[sample()]).unwrap();
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(
            raw.trim_start().starts_with('['),
            "credentials.json 必须保持裸数组"
        );

        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(next_id_path(&p));
    }

    /// 关键回归:账号 id 高水位必须**原子**落盘(tmp + fsync + rename),不能用裸 `fs::write`。
    ///
    /// 判据取 inode:rename 顶替会换一个 inode,就地截断写(`fs::write`/`File::create`)则 inode 不变。
    /// 就地写意味着"先截断到 0 再写"——本函数随每次凭据落盘都跑,崩溃/掉电落在那个窗口就留下 0 字节
    /// 文件,重启后高水位丢失、已删除账号的编号被复用(新账号继承旧账号的用量,并可能被旧令牌覆盖)。
    #[cfg(unix)]
    #[test]
    fn save_next_id_replaces_atomically_instead_of_truncating_in_place() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir();
        let path = dir.join(format!(
            "kiro2api_cred_nextid_atomic_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = path.to_str().unwrap().to_string();
        let sidecar = next_id_path(&p);
        let _ = std::fs::remove_file(&sidecar);

        save_next_id(&p, 41);
        let ino_first = std::fs::metadata(&sidecar).unwrap().ino();
        save_next_id(&p, 42);
        let ino_second = std::fs::metadata(&sidecar).unwrap().ino();
        assert_ne!(
            ino_first, ino_second,
            "覆盖写必须经 tmp+rename 顶替;inode 不变 = 就地截断写,崩溃窗口内会留下 0 字节高水位文件"
        );
        assert_eq!(load_next_id(&p), Some(42), "内容仍须是最新高水位");

        // 成功路径不得留下 tmp 残渣(否则会随每次落盘堆积)。
        let prefix = format!(
            "{}.tmp.",
            std::path::Path::new(&sidecar)
                .file_name()
                .unwrap()
                .to_string_lossy()
        );
        let residue = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(prefix.as_str()));
        assert!(!residue, "落盘成功后不应残留 {prefix}*");

        let _ = std::fs::remove_file(&sidecar);
    }

    /// 契约 §7:缺 `region` 键时须回落到 us-east-1;`authRegion`/`subscriptionTitle` 等
    /// 额外键被忽略。
    #[test]
    fn absent_region_defaults_to_us_east_1() {
        let no_region = r#"{
            "id": 7,
            "accessToken": "at",
            "refreshToken": "rt",
            "expiresAt": "2026-07-19T12:00:00Z",
            "authMethod": "idc",
            "authRegion": "eu-west-1",
            "subscriptionTitle": "ignored",
            "clientId": "cid",
            "clientSecret": "csec",
            "disabled": false
        }"#;
        let c: Credential = serde_json::from_str(no_region).unwrap();
        assert_eq!(c.region, "us-east-1"); // 缺 region → 默认;不别名 authRegion
    }
}
