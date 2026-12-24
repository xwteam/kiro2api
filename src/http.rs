//! 共享 HTTP 客户端工厂。
//!
//! 全进程的出站 `reqwest::Client` 都应经此工厂构造,以保证每个生产客户端
//! 都带**有界超时**——避免上游卡死时连接无限期挂起。
//!
//! 三类客户端,按用途区分:
//!
//! * [`streaming`] —— 中转数据面(relay `provider::call`)。上游是 SSE/事件流,
//!   合法长流可持续数分钟,故**不设整请求超时**(`.timeout()` 会误杀长流);
//!   改用 `connect_timeout` 界定建连阶段 + `read_timeout` 界定单次读取停顿
//!   ——`read_timeout` 每成功读一段即重置,只掐"卡死不再吐字节"的连接,
//!   不影响仍在持续产出的长流。
//!
//! * [`unary`] —— 控制面一问一答(登录/余额/模型清单/IdC 令牌刷新等)。响应短小,
//!   加 `connect_timeout` + 整请求 `timeout` 硬顶,任何环节卡住都在上限内失败。
//!
//! * [`axios`] —— Social 令牌刷新。超时同 [`unary`],唯一开着自动解压的一个。
//!
//! 超时数值集中在此便于调优。

use std::time::Duration;

/// 建连阶段超时(TCP + TLS 握手)。各类客户端通用。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// 数据面单次读取停顿上限(每成功读一段即重置)。
/// 只掐"卡死不再吐字节"的流,不误杀仍在持续产出的合法长流。
const STREAM_READ_TIMEOUT: Duration = Duration::from_secs(120);

/// 控制面整请求硬顶(建连→发送→收全响应)。
const UNARY_TOTAL_TIMEOUT: Duration = Duration::from_secs(120);

/// 空闲连接在池中的存活上限,避免复用早已被上游/中间设备静默关闭的死连接。
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

/// 每主机保留的空闲连接数:**0 = 不复用连接**。
///
/// 数据面与控制面的每个请求都新建连接,代价是每次请求多一次 TLS 握手。取值由测试
/// `connections_are_never_reused` 锁定,不要为了省握手把复用加回来。
const POOL_MAX_IDLE_PER_HOST: usize = 0;

/// 运行时选定的 TLS 后端。进程启动时由配置灌入一次。
static TLS_BACKEND: std::sync::OnceLock<TlsBackend> = std::sync::OnceLock::new();

/// TLS 后端。两者的 CA 处理不同:native-tls 用系统证书库,rustls 用内置根证书。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsBackend {
    NativeTls,
    Rustls,
}

/// 进程启动时按配置选定 TLS 后端。重复调用无效(OnceLock 语义)。
///
/// 取值非法时回落默认并记 warn —— 不让服务因为一个拼错的配置起不来。
/// 未编译进 native-tls 时强制 rustls,并在配置要 native-tls 时明确告知,
/// 而不是静默换一个后端让运营者以为配置生效了。
pub fn init_tls_backend(cfg: &crate::config::Config) {
    let chosen = match cfg.tls_backend.as_deref().map(str::trim) {
        None | Some("") => default_backend(),
        Some(v) if v.eq_ignore_ascii_case("rustls") => TlsBackend::Rustls,
        Some(v) if v.eq_ignore_ascii_case("native-tls") || v.eq_ignore_ascii_case("native_tls") => {
            if cfg!(feature = "native-tls-backend") {
                TlsBackend::NativeTls
            } else {
                tracing::warn!(
                    "配置要求 native-tls,但本次构建未包含该后端,回落 rustls(需要 native-tls 请用默认特性重新构建)"
                );
                TlsBackend::Rustls
            }
        }
        Some(other) => {
            tracing::warn!(
                value = %other,
                "tlsBackend 取值无法识别(可选 native-tls / rustls),按默认处理"
            );
            default_backend()
        }
    };
    let _ = TLS_BACKEND.set(chosen);
}

/// 按编译特性选择默认 TLS 后端。
///
/// 默认 **native-tls(vendored OpenSSL)**,由测试 `native_tls_is_the_default_backend` 锁定。
///
/// 关掉 `native-tls-backend` 特性则回落 rustls(编译快、不需要 OpenSSL 工具链)。
fn default_backend() -> TlsBackend {
    if cfg!(feature = "native-tls-backend") {
        TlsBackend::NativeTls
    } else {
        TlsBackend::Rustls
    }
}

/// 当前生效的 TLS 后端(未初始化时取默认)。
pub fn tls_backend() -> TlsBackend {
    *TLS_BACKEND.get().unwrap_or(&default_backend())
}

fn with_tls(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    match tls_backend() {
        TlsBackend::Rustls => b.use_rustls_tls(),
        TlsBackend::NativeTls => {
            #[cfg(feature = "native-tls-backend")]
            {
                b.use_native_tls()
            }
            // 没编译进 native-tls 时 `init_tls_backend` 已经把它挡成 rustls,
            // 这条分支不可达;仍写成显式回落而不是 unreachable!,避免任何路径 panic。
            #[cfg(not(feature = "native-tls-backend"))]
            {
                b.use_rustls_tls()
            }
        }
    }
}

/// 构造中转数据面(流式)客户端。
///
/// 有 `connect_timeout` + `read_timeout`,**无**整请求超时——见模块文档。
/// 构造失败(TLS 后端初始化异常等)时回落到 `Client::new()`,保证不 panic、
/// 服务仍可起(只是该实例失去超时护栏)。
pub fn streaming() -> reqwest::Client {
    streaming_builder()
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// streaming 客户端的构造配置。抽出来是为了让"按代理分桶"的那份复用同一套设置——
/// 协议、连接池、解压这几项只能有一处定义。
fn streaming_builder() -> reqwest::ClientBuilder {
    with_tls(reqwest::Client::builder())
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(STREAM_READ_TIMEOUT)
        .pool_idle_timeout(POOL_IDLE_TIMEOUT)
        .pool_max_idle_per_host(POOL_MAX_IDLE_PER_HOST)
        // 固定 HTTP/1.1。`Connection: close` 是 HTTP/1.1 的头,h2 明确禁止它:不锁到 1.1、
        // 经 ALPN 协商到 h2 时,那个头只是摆设。
        .http1_only()
        // **不要**自动补 accept-encoding。开了 gzip/brotli/deflate 特性后 reqwest 会给每个
        // 没显式带该头的请求自动加一个。特性是为 Social 刷新那条链路开的(见 `axios`),
        // 数据面不声明这个头,必须关掉。
        .no_gzip()
        .no_brotli()
        .no_deflate()
}

/// 构造控制面(一问一答)客户端。
///
/// 有 `connect_timeout` + 整请求 `timeout` 硬顶。构造失败时回落 `Client::new()`。
pub fn unary() -> reqwest::Client {
    unary_builder()
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// unary 客户端的构造配置。抽出来是为了让"按代理分桶"的那份复用同一套设置——
/// 协议、连接池、解压这几项只能有一处定义。
fn unary_builder() -> reqwest::ClientBuilder {
    with_tls(reqwest::Client::builder())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(UNARY_TOTAL_TIMEOUT)
        // 控制面同样锁 1.1,与数据面一致。
        .http1_only()
        // 控制面同样不复用连接,与数据面一致。
        .pool_max_idle_per_host(POOL_MAX_IDLE_PER_HOST)
        // 同数据面:余额查询、模型清单、IdC 刷新一律不带 accept-encoding。
        .no_gzip()
        .no_brotli()
        .no_deflate()
}

/// Social 令牌刷新专用客户端:**开着解压**。
///
/// 这条链路固定声明 `Accept-Encoding: gzip, compress, deflate, br`,故只有它开着自动解压
/// (支持 gzip / deflate / br,不支持 `compress`);其余链路都关着,以免 reqwest 给它们
/// 自动补上这个头。
pub fn axios() -> reqwest::Client {
    axios_builder()
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// axios 客户端的构造配置。抽出来是为了让"按代理分桶"的那份复用同一套设置——
/// 协议、连接池、解压这几项只能有一处定义。
fn axios_builder() -> reqwest::ClientBuilder {
    with_tls(reqwest::Client::builder())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(UNARY_TOTAL_TIMEOUT)
        .http1_only()
        .pool_max_idle_per_host(POOL_MAX_IDLE_PER_HOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 工厂只需保证"能构造出客户端且不 panic";超时是否真生效不在此验证。
    #[test]
    fn streaming_client_builds() {
        let _ = streaming();
    }

    #[test]
    fn unary_client_builds() {
        let _ = unary();
    }

    /// 连接复用上限必须是 0 —— 数据面与控制面都不复用。
    ///
    /// 真正会出错的场景是有人为省一次 TLS 握手把复用加回来,故把 0 钉死在测试里。
    #[test]
    fn connections_are_never_reused() {
        assert_eq!(
            POOL_MAX_IDLE_PER_HOST, 0,
            "数据面与控制面都不复用连接,空闲连接数必须为 0"
        );
    }

    /// 数据面与控制面都必须锁 HTTP/1.1。
    ///
    /// `Connection: close` 是 HTTP/1.1 的头、h2 明确禁止它 —— 不锁到 1.1、经 ALPN 协商到
    /// h2 时,那个头就只是摆设。
    ///
    /// reqwest 不暴露该设置的读取接口,故这里只断言构造成功;`.http1_only()` 有没有被去掉由
    /// `all_clients_are_pinned_to_http1` 检查。
    #[test]
    fn both_clients_build_with_http1_locked() {
        // 构造不 panic 即说明 builder 链(含 http1_only 与 TLS 后端)有效。
        let _ = streaming();
        let _ = unary();
    }

    /// TLS 后端默认必须是 native-tls(OpenSSL)。
    ///
    /// 断言写成"只在未启用该特性时失败":clippy 会把 `assert!(cfg!(..))` 判成常量断言,
    /// 而它要守的东西是真的 —— 默认构建必须带 native-tls。
    #[test]
    #[cfg(not(feature = "native-tls-backend"))]
    fn native_tls_is_the_default_backend() {
        panic!("默认构建必须启用 native-tls");
    }

    /// `tlsBackend` 取值解析:合法值生效,非法值回落默认且**不 panic**。
    ///
    /// 为什么要能运行时切:native-tls 用系统证书库、rustls 用内置根证书,一旦走自签 CA 的
    /// 代理(企业出口、自建 MITM),可能只有其中一个握得上手,而现象是"刷不出令牌"或
    /// "直接连不上",与 TLS 毫无字面关系。
    ///
    /// 这里只测取值解析(`TLS_BACKEND` 是 OnceLock,进程内只能设一次,不便在测试里反复设)。
    #[test]
    fn tls_backend_values_are_parsed_and_bad_ones_fall_back() {
        // 解析规则与 `init_tls_backend` 内的分支一一对应
        let parse = |v: Option<&str>| -> TlsBackend {
            match v.map(str::trim) {
                None | Some("") => default_backend(),
                Some(x) if x.eq_ignore_ascii_case("rustls") => TlsBackend::Rustls,
                Some(x)
                    if x.eq_ignore_ascii_case("native-tls")
                        || x.eq_ignore_ascii_case("native_tls") =>
                {
                    if cfg!(feature = "native-tls-backend") {
                        TlsBackend::NativeTls
                    } else {
                        TlsBackend::Rustls
                    }
                }
                Some(_) => default_backend(),
            }
        };
        assert_eq!(parse(Some("rustls")), TlsBackend::Rustls);
        assert_eq!(parse(Some("RustLS")), TlsBackend::Rustls, "大小写无关");
        assert_eq!(
            parse(Some("  rustls  ")),
            TlsBackend::Rustls,
            "两端空白忽略"
        );
        assert_eq!(
            parse(Some("native_tls")),
            parse(Some("native-tls")),
            "下划线写法等价"
        );
        // 拼错 / 空 / 缺省 → 默认,绝不 panic 让服务起不来
        assert_eq!(parse(Some("rustl")), default_backend());
        assert_eq!(parse(Some("")), default_backend());
        assert_eq!(parse(None), default_backend());
        // 默认构建带 native-tls
        assert_eq!(default_backend(), TlsBackend::NativeTls);
    }

    /// 数据面、控制面、Social 刷新三个客户端都必须锁在 HTTP/1.1。
    ///
    /// `Connection: close` 是 HTTP/1.1 的头,h2 明确禁止它 —— 不锁到 1.1、经 ALPN 协商到
    /// h2 时,那个头只是摆设。
    #[test]
    fn all_clients_are_pinned_to_http1() {
        let src = include_str!("http.rs");
        // 只数真正的 builder 调用行(去掉缩进后以 `.http1_only()` 开头),
        // 不数文档注释里提到它的地方 —— 否则加一句注释就会把测试弄红。
        let calls = src
            .lines()
            .filter(|l| l.trim_start().starts_with(concat!(".http1", "_only()")))
            .count();
        assert_eq!(
            calls, 3,
            "数据面、控制面、axios 刷新三个客户端都必须锁 HTTP/1.1"
        );
    }

    /// 账号填了 `direct` 就不走任何代理,包括环境变量里的;什么都没填的账号照旧走环境变量。
    ///
    /// 环境变量是整个进程共用的,所以把自己当子进程再跑一遍,只在子进程里设置。
    #[test]
    fn direct_ignores_proxies_from_the_environment() {
        const CHILD: &str = "KIRO2API_TEST_DIRECT_TARGET";
        if let Ok(target) = std::env::var(CHILD) {
            let status = |proxy_url: Option<&str>| {
                let mut c = crate::kiro::credential::tests_support_cred();
                c.proxy_url = proxy_url.map(str::to_string);
                let clients = [
                    Some(unary_for(&c)),
                    Some(streaming_for(&c)),
                    Some(axios_for(&c)),
                    unary_if_own_exit(&c),
                ];
                let url = format!("http://{target}/ping");
                tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(async move {
                        let mut out = Vec::new();
                        for client in clients.into_iter().flatten() {
                            out.push(client.get(&url).send().await.unwrap().status().as_u16());
                        }
                        out
                    })
            };
            assert_eq!(status(Some("direct")), [204; 4], "direct 应当直连");
            assert_eq!(status(None), [299; 3], "没填的账号应当走环境变量里的代理");
            return;
        }
        // 既当目标又当代理:经代理来的请求行带完整地址,回 299;直连来的回 204。
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for stream in listener.incoming() {
                let mut s = stream.unwrap();
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let code = if buf[..n].starts_with(b"GET http://") {
                    "299 Proxied"
                } else {
                    "204 Direct"
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 {code}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
            }
        });
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "http::tests::direct_ignores_proxies_from_the_environment",
            ])
            .env(CHILD, &addr)
            .env("HTTP_PROXY", format!("http://{addr}"))
            .env("http_proxy", format!("http://{addr}"))
            .env_remove("REQUEST_METHOD")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }

    /// TLS 后端默认必须是 native-tls(OpenSSL)。
    #[test]
    fn native_tls_is_the_default_backend() {
        // 读 Cargo.toml 断言默认特性,而不是 `cfg!(...)` —— 后者在本次构建里是编译期常量,
        // 断言恒真、什么也守不住(clippy 会直接指出)。真正要守的是"默认构建带这个特性"。
        let manifest = include_str!("../Cargo.toml");
        assert!(
            manifest.contains(concat!("default = [\"native-tls", "-backend\"]")),
            "默认构建必须启用 native-tls-backend"
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 按代理分桶的客户端缓存
// ─────────────────────────────────────────────────────────────────────────────

use crate::kiro::credential::{PROXY_DIRECT, parse_proxy_url};

/// 客户端种类。三种在超时/协议/解压上的取值不同,不能混用同一个实例。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Streaming,
    Unary,
    Axios,
}

/// 缓存键:种类 + 代理(地址/用户名/密码)。同一个地址配不同凭证算作不同出口。
type CacheKey = (Kind, Option<(String, Option<String>, Option<String>)>);

static CLIENTS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<CacheKey, reqwest::Client>>,
> = std::sync::OnceLock::new();

fn build_kind(
    kind: Kind,
    proxy: Option<&(String, Option<String>, Option<String>)>,
) -> reqwest::Client {
    let base = match kind {
        Kind::Streaming => return with_proxy(streaming_builder(), proxy),
        Kind::Unary => unary_builder(),
        Kind::Axios => axios_builder(),
    };
    with_proxy(base, proxy)
}

fn with_proxy(
    b: reqwest::ClientBuilder,
    proxy: Option<&(String, Option<String>, Option<String>)>,
) -> reqwest::Client {
    let built = match proxy {
        None => b.build(),
        // 显式直连:连 HTTPS_PROXY 这类环境变量里的代理也不走。
        Some((url, _, _)) if url.eq_ignore_ascii_case(PROXY_DIRECT) => b.no_proxy().build(),
        Some((url, user, pass)) => match reqwest::Proxy::all(url) {
            Ok(mut p) => {
                match (user, pass) {
                    (Some(u), Some(pw)) => p = p.basic_auth(u, pw),
                    // 只有用户名也是合法的认证方式,按空密码发;地址里自带认证的以地址为准。
                    (Some(u), None)
                        if parse_proxy_url(url).is_some_and(|a| a.username.is_none()) =>
                    {
                        p = p.basic_auth(u, "");
                    }
                    _ => {}
                }
                b.proxy(p).build()
            }
            Err(_) => {
                // 代理地址不合法时**不静默直连**:那会让这个账号在运营者以为走代理的情况下
                // 从主 IP 发出去,是最糟的一种"看起来配好了"。这里大声报错并仍然直连,
                // 因为拒绝构造客户端会让整个账号不可用——两害相权,记日志更可诊断。
                // 不打印地址:解析不了的地址里可能夹着密码。
                tracing::error!(
                    "代理地址无法解析,该客户端将直连——请检查 proxyUrl(支持 http/https/socks5)"
                );
                b.build()
            }
        },
    };
    built.unwrap_or_else(|_| reqwest::Client::new())
}

/// 取(或构造并缓存)一个客户端。
fn client_of(
    kind: Kind,
    proxy: Option<(String, Option<String>, Option<String>)>,
) -> reqwest::Client {
    let cache = CLIENTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = (kind, proxy.clone());
    if let Ok(map) = cache.lock()
        && let Some(c) = map.get(&key)
    {
        return c.clone();
    }
    let client = build_kind(kind, proxy.as_ref());
    if let Ok(mut map) = cache.lock() {
        map.insert(key, client.clone());
    }
    client
}

/// 该凭据的数据面客户端(按其代理分桶)。
pub fn streaming_for(cred: &crate::kiro::credential::Credential) -> reqwest::Client {
    client_of(Kind::Streaming, effective_proxy_of(cred))
}

/// 该凭据的控制面客户端(令牌刷新、余额、模型清单)。
///
/// **必须与数据面走同一个出口**:账号配了代理时,这几类请求也得从同一个代理出去。
pub fn unary_for(cred: &crate::kiro::credential::Credential) -> reqwest::Client {
    client_of(Kind::Unary, effective_proxy_of(cred))
}

/// 该凭据的 Social 刷新客户端(开着解压)。出口同上。
pub fn axios_for(cred: &crate::kiro::credential::Credential) -> reqwest::Client {
    client_of(Kind::Axios, effective_proxy_of(cred))
}

/// 该账号有自己的出口(配了代理、经全局兜底,或显式直连)时返回它的控制面客户端;
/// 没有则返回 `None`,由调用方用默认客户端。
pub fn unary_if_own_exit(cred: &crate::kiro::credential::Credential) -> Option<reqwest::Client> {
    effective_proxy_of(cred).map(|p| client_of(Kind::Unary, Some(p)))
}

/// 选客户端用的代理键。显式直连记成 `"direct"`,与「没配代理」区分开:后者仍可能走环境变量
/// 里的代理,前者不走任何代理。
fn effective_proxy_of(
    cred: &crate::kiro::credential::Credential,
) -> Option<(String, Option<String>, Option<String>)> {
    if cred.forces_direct() {
        return Some((PROXY_DIRECT.to_string(), None, None));
    }
    cred.effective_proxy(crate::kiro::provider::config_proxy_url().as_deref())
}
