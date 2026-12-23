//! 集中式令牌保鲜:一个凭据即将过期时刷新一次,并把新令牌写回活池,
//! 使 relay / balance / models 等消费方共享同一份最新令牌。
//!
//! 背景(为何需要集中):刷新响应**可能**带回新的 refresh_token 替换旧的(不带则沿用旧值)。
//! 若各方各自独立刷新,仍拿着旧 refresh_token 的一方就可能被上游拒绝,形成级联 401/403。
//! 集中到本助手后:任一方触发刷新即把新 access/refresh/过期时刻写回 `Arc<Mutex<Pool>>`,
//! 后续各方从池取到的都是最新令牌。
//!
//! 并发纪律:**池锁不得跨网络 `.await` 持有**。取快照时短暂持锁 → 释放 → 网络刷新 →
//! 再短暂持锁写回。刷新走 [`crate::kiro::refresh::refresh`](上游端点由 auth 方式决定)。
//!
//! 不记录任何令牌明文。

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::kiro::credential::Credential;
use crate::kiro::login::LoginError;
use crate::kiro::pool::{FailureKind, Pool, classify_refresh_failure};

/// 单飞刷新协调器:按 `credential_id` 维护一把 per-credential 异步锁。
///
/// 目的(修 Bug A——无单飞锁的级联 401):`ensure_fresh`/`force_refresh` 取快照后释放池锁
/// 再走网络刷新。若多方**并发**刷新同一凭据,会各自拿着**同一个旧 refresh_token** 发刷新
/// 请求——先到者的响应若带回新的 refresh_token,后到者手里的旧值就可能已作废 → 401 级联。
///
/// 本协调器保证:**同一 credential_id 同一时刻至多一个在飞刷新**;并发的其余调用先在该锁上
/// 等待,拿到锁后**双检**池内快照——若赢家已刷新过(判据见 [`ensure_fresh`] 与
/// [`force_refresh`] 的双检),直接返回新令牌**不再重复刷新**。
///
/// 跨凭据无干扰:不同 credential_id 落在 HashMap 的不同 key,各自独立并发刷新。
/// per-credential 锁用 `Arc<Mutex<()>>` 承载,首次访问时惰性建、按 id 复用。
#[derive(Clone, Default)]
pub struct RefreshCoordinator {
    /// credential_id → 该凭据的刷新串行锁。外层 `Mutex` 只在"取/建 per-id 锁"这一极短临界区
    /// 持有,不跨网络 `.await`;真正的单飞临界区是取出的那把 `Arc<Mutex<()>>`。
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl RefreshCoordinator {
    /// 新建空协调器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 取出 `credential_id` 对应的刷新锁(不存在则建)。返回 `Arc<Mutex<()>>`,调用方随后
    /// `.lock().await` 进入单飞临界区。外层 map 锁只在此短暂持有,不跨网络。
    ///
    /// #10:取锁前顺手清理 map 中**无人引用**的陈旧条目(`strong_count == 1`,即只有 map 自己持有,
    /// 没有任何任务正持有它或处于"已 lock_for 拿到 Arc、尚未 lock" 的窗口内)。全程持 map 锁做,故
    /// 不会误删另一个任务即将使用的锁:任何并发任务要么已在 map 锁外持有它自己的 Arc 克隆
    /// (strong_count≥2 → 保留),要么还没进 lock_for(此刻被删也无妨,它进来会重建)。
    /// 由此避免为已删除凭据留下的锁条目无限堆积。
    async fn lock_for(&self, credential_id: &str) -> Arc<Mutex<()>> {
        let mut map = self.locks.lock().await;
        // 顺手回收:移除所有当前无人引用的条目(不含即将返回的这一个)。
        map.retain(|k, v| k == credential_id || Arc::strong_count(v) > 1);
        map.entry(credential_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    /// #10 测试辅助:当前 map 中缓存的 per-credential 锁条目数(用于断言陈旧条目被回收)。
    #[cfg(test)]
    async fn cached_lock_count(&self) -> usize {
        self.locks.lock().await.len()
    }
}

/// 刷新上下文:把单飞协调器 + 凭据落盘路径 + 落盘串行锁打包一处,便于以单参数穿过各调用方。
///
/// - `coordinator`:per-credential 单飞锁(修 Bug A)。
/// - `credentials_path`:kiro2api 自己的 credentials.json 路径,刷新成功后原子落盘(修 Bug B——
///   重启后加载到已被替换的旧 refresh_token → 401)。
/// - `persist_lock`:序列化并发落盘,防止两次写交错损坏文件。仅在"序列化 + 原子写"这一极短
///   临界区持有,不跨网络 `.await`。
#[derive(Clone)]
pub struct RefreshCtx {
    pub coordinator: RefreshCoordinator,
    pub credentials_path: String,
    pub persist_lock: Arc<Mutex<()>>,
}

impl RefreshCtx {
    /// 便捷构造:给定落盘路径,自建协调器与落盘锁。
    pub fn new(credentials_path: impl Into<String>) -> Self {
        Self {
            coordinator: RefreshCoordinator::new(),
            credentials_path: credentials_path.into(),
            persist_lock: Arc::new(Mutex::new(())),
        }
    }
}

/// 这类失败是否需要**当场落盘**:永久失效写 `cred.disabled`,额度耗尽写 `cred.quota_reset_unix`。
///
/// 其余类别不触发写盘:strike、冷却与运行期停用是纯内存态,重启本就该重来;`status_reason`
/// (含封禁)随下一次凭据落盘一起写出。为它们也写盘的话,热路径上每次瞬时失败都要写一遍全量凭据。
pub(crate) fn failure_kind_is_persistent(kind: FailureKind) -> bool {
    matches!(kind, FailureKind::AuthInvalid | FailureKind::Quota)
}

/// 刚反馈给池的失败若写进了持久字段,**当场**把池落盘。
///
/// 只写内存的话,进程被 kill 就会丢掉这些结论:重启后已被吊销、或额度尚未恢复的账号又以
/// 健康态参与选号,要拿用户的请求重新试出来。
///
/// best-effort:落盘失败不使调用失败(内存池已更新,本次请求不受影响)。
pub(crate) async fn persist_failure_conclusion(
    pool: &Arc<Mutex<Pool>>,
    ctx: Option<&RefreshCtx>,
    kind: FailureKind,
) {
    if !failure_kind_is_persistent(kind) {
        return;
    }
    if let Some(ctx) = ctx {
        persist_pool_credentials(pool, ctx).await;
    }
}

/// 把活池当前快照原子落盘到 `credentials_path`(修 Bug B)。刷新成功后、产生持久结论时调用。
///
/// 并发纪律:`persist_lock` 只在"取池快照 + 序列化 + 原子写"这段极短临界区持有,**不跨网络**。
/// `credential::save` 已做 tmp → rename 原子替换,故进程中途崩溃也不会留半写文件。
/// 落盘失败**不**使请求失败:内存池已更新,本次调用可用;仅记 warn(不含任何令牌明文)。
pub(crate) async fn persist_pool_credentials(pool: &Arc<Mutex<Pool>>, ctx: &RefreshCtx) {
    let _guard = ctx.persist_lock.lock().await;
    let (snapshot, next_id) = {
        let pool_lock = pool.lock().await;
        (pool_lock.snapshot_credentials(), pool_lock.next_id_hint())
    };
    // 落盘至多尝试 3 次(短暂退避),兜住瞬时 I/O 抖动;
    // 仍失败才 warn(内存池已更新,请求不受影响,下次刷新会再尝试)。
    let mut last_err = None;
    for attempt in 0..3 {
        let path = ctx.credentials_path.clone();
        let creds = snapshot.clone();
        // 写盘 + fsync 是阻塞 IO,挪到 blocking 线程池执行,不占 async 运行时的工作线程。
        let done = tokio::task::spawn_blocking(move || {
            crate::kiro::credential::save(&path, &creds)?;
            crate::kiro::credential::save_next_id(&path, next_id);
            Ok::<(), anyhow::Error>(())
        })
        .await;
        match done {
            Ok(Ok(())) => return,
            Ok(Err(e)) => {
                last_err = Some(e);
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
            Err(e) => {
                last_err = Some(anyhow::anyhow!("凭据落盘任务执行失败: {e}"));
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }
    }
    if let Some(e) = last_err {
        tracing::warn!(
            "刷新后持久化 credentials.json 失败(已重试3次,内存池已更新,下次请求会再刷新): {e}"
        );
    }
}

/// 刷新失败反馈账号池(保鲜路径)。
///
/// 反馈必须发生在本模块内部:调用方拿到 [`EnsureFreshError`] 只折成自己的错误返回,不调
/// `report_failure`。不反馈的话,refresh_token 已被吊销的账号会继续以健康态被选中。
///
/// 分类走 [`classify_refresh_failure`](token 端点用 400 + invalid_grant 表达授权作废,与数据面
/// 状态码语义不同),判定次序见该函数:确证作废禁用,额度耗尽按配额处置,其余累计 strike、
/// 达阈值后冷却或运行期停用。
/// 传输层错误(连接超时/DNS 失败,无 HTTP 应答)归瞬时类,并额外落一个"换新令牌未成行"的标记。
///
/// `ctx` 有值时,写进持久字段的结论(禁用 / 额度恢复时刻)当场落盘,见
/// [`persist_failure_conclusion`]。
async fn report_refresh_failure(
    pool: &Arc<Mutex<Pool>>,
    credential_id: &str,
    err: &LoginError,
    now_unix: u64,
    ctx: Option<&RefreshCtx>,
) {
    // 先把**为什么失败**记进日志,再反馈池:账号池只留分类,上游的原话(例如 access_denied)
    // 不记下来,就分不清是续期被上游拒绝、还是中转自己出了问题。
    let (status, detail) = match err {
        LoginError::UpstreamHttp { status, body } => (*status, body.as_str()),
        LoginError::Upstream(msg) => (0u16, msg.as_str()),
        _ => (0u16, ""),
    };
    let reason = crate::kiro::pool::refresh_reason_from(status, detail);
    tracing::warn!(
        event = "token_refresh_failed",
        credential_id = %credential_id,
        status = status,
        reason = reason.as_str(),
        // 响应体截断:上游错误体通常很短,但不能假设;不含令牌明文(错误体里没有)。
        detail = %detail.chars().take(300).collect::<String>(),
        "令牌刷新失败"
    );

    let kind = {
        let mut pool_lock = pool.lock().await;
        let kind = match err {
            LoginError::UpstreamHttp { status, body } => classify_refresh_failure(*status, body),
            // 无 HTTP 状态可依,只能据语义短标签判;命不中确证即落瞬时类。
            LoginError::Upstream(msg) => classify_refresh_failure(0, msg),
            _ => FailureKind::Transient,
        };
        pool_lock.report_failure_with_reason(credential_id, kind, reason, now_unix);
        if !matches!(
            err,
            LoginError::UpstreamHttp { .. } | LoginError::Upstream(_)
        ) {
            pool_lock.note_refresh_transport_failure(credential_id);
        }
        kind
    };
    // 持久结论(禁用 / 额度恢复时刻)当场落盘:进程随时可能被 kill,只写内存等于没写。
    persist_failure_conclusion(pool, ctx, kind).await;
}

/// 强制刷新失败反馈账号池(force 路径)。
///
/// 与 [`report_refresh_failure`] 的区别:relay 在强制刷新失败后会**带着原始数据面失败**反馈池,
/// 故这里只上报**确证的永久失效**(上游明说 invalid_grant 之类),其余不记 strike——否则同一次
/// 失败会被记两遍。
///
/// 传输层错误另落"换新令牌未成行"的标记:此时账号从未真的用新令牌重试过,relay 随后回落的
/// `AuthInvalid` 判定缺乏确证,由池降级为 `AuthAmbiguous`(见 `Pool::report_failure_with_reason`)。
async fn report_force_refresh_failure(
    pool: &Arc<Mutex<Pool>>,
    credential_id: &str,
    err: &LoginError,
    now_unix: u64,
    ctx: Option<&RefreshCtx>,
) {
    let mut reported: Option<FailureKind> = None;
    {
        let mut pool_lock = pool.lock().await;
        match err {
            LoginError::UpstreamHttp { status, body } => {
                let kind = classify_refresh_failure(*status, body);
                if kind == FailureKind::AuthInvalid {
                    pool_lock.report_failure(credential_id, kind, now_unix);
                    reported = Some(kind);
                }
            }
            LoginError::Upstream(_) => {}
            _ => {
                pool_lock.note_refresh_transport_failure(credential_id);
            }
        }
    }
    // 永久禁用是会落盘的结论,必须当场写盘 —— 只写内存的话,进程重启后这个号又会参与选号。
    if let Some(kind) = reported {
        persist_failure_conclusion(pool, ctx, kind).await;
    }
}

/// 保鲜失败原因。
#[derive(Debug)]
pub enum EnsureFreshError {
    /// 池中找不到该 id(已被删除等)。
    NotFound,
    /// 上游刷新失败(网络/非 2xx/解析)。[`ensure_fresh`] 返回本错误前已反馈账号池,调用方无需
    /// 再上报;[`force_refresh`] 只上报确证的永久失效(见 `report_force_refresh_failure`)。
    Refresh(LoginError),
}

impl std::fmt::Display for EnsureFreshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EnsureFreshError::NotFound => write!(f, "credential not found in pool"),
            EnsureFreshError::Refresh(e) => write!(f, "refresh failed: {e:?}"),
        }
    }
}
impl std::error::Error for EnsureFreshError {}

/// 确保 `credential_id` 的 access_token 新鲜:
/// 1. 短暂持锁取该凭据快照(找不到 → `NotFound`)。
/// 2. 未在 `margin_secs` 内过期 → 原样返回(不发网络)。
/// 3. 取该凭据的**单飞锁**(同一 id 串行);拿到后**双检**——赢家已换新则直接返回,不重复刷新。
/// 4. 否则(池锁已释放)向上游刷新一次;**失败先按响应体分类反馈账号池**再向上抛
///    (调用方拿到错误就直接 return,不会替我们上报)。
/// 5. 再短暂持锁把新 access/refresh/过期时刻写回池(写回前校验该编号上仍是同一账号),
///    并原子落盘 credentials.json。
/// 6. 返回刷新后的凭据供即时使用。
///
/// 池锁只在取快照/写回时短暂持有,网络 `.await` 期间不持锁;单飞锁(per-credential)可跨网络
/// 持有——那正是"同一凭据同一时刻至多一个在飞刷新"的临界区。
///
/// `ctx` 为 `Some` 时启用单飞 + 落盘(生产);为 `None` 时退化为原语义(测试/无协调器场景)。
pub async fn ensure_fresh(
    pool: &Arc<Mutex<Pool>>,
    credential_id: &str,
    client: &reqwest::Client,
    now_unix: u64,
    margin_secs: u64,
    ctx: Option<&RefreshCtx>,
) -> Result<Credential, EnsureFreshError> {
    // 1) 取快照(短暂持锁)。
    let cred_snapshot = {
        let pool_lock = pool.lock().await;
        pool_lock
            .snapshot_credentials()
            .into_iter()
            .find(|c| c.id == credential_id)
            .ok_or(EnsureFreshError::NotFound)?
    };

    // 1.5) API Key 凭据永不刷新:ksk 本身就是数据面 bearer,没有可换的东西。
    // 写成显式判断而非依赖 `expires_soon` 恒答否 —— 后者是同一事实的间接表达,
    // 哪天有人改了过期判定,这里会静默开始拿着不存在的 refresh_token 去刷新。
    if cred_snapshot.is_api_key() {
        return Ok(cred_snapshot);
    }

    // 2) 未即将过期 → 直接用(无网络,无需进单飞锁)。
    if !cred_snapshot.expires_soon(now_unix, margin_secs) {
        return Ok(cred_snapshot);
    }

    // 3) 进单飞锁(有 ctx 时)。拿到锁后双检:等待期间赢家可能已刷新过。
    let _flight = match ctx {
        Some(c) => Some(
            c.coordinator
                .lock_for(credential_id)
                .await
                .lock_owned()
                .await,
        ),
        None => None,
    };
    if ctx.is_some() {
        let after = {
            let pool_lock = pool.lock().await;
            pool_lock
                .snapshot_credentials()
                .into_iter()
                .find(|c| c.id == credential_id)
        };
        if let Some(after) = after {
            // 赢家刷新后,输家应直接返回赢家的新令牌,**不再重复刷新**。判据:
            //
            // #4:不能只看 refresh_token —— 刷新响应可能不带新的 refresh_token(此时沿用旧值),
            //     只看它会误判"没人刷过"而重复刷新。
            // #5:access_token 值变了 ⇒ 无条件返回,**不看**新令牌是否仍在 margin 内:新令牌的有效期
            //     可能比 margin 还短,再刷一次会多打一次上游,还可能替换掉赢家刚换出的 refresh_token。
            //     access_token 未变但过期时刻前进且已脱离 margin(同值续期),同样返回。
            // 其余情况才落到下方真正刷新。
            let token_changed = after.access_token != cred_snapshot.access_token;
            let expiry_advanced = after.expires_at_unix > cred_snapshot.expires_at_unix;
            if token_changed {
                // 赢家已换出新令牌值 → 直接返回,无论新过期时刻是否仍在 margin 内。
                return Ok(after);
            }
            if expiry_advanced && !after.expires_soon(now_unix, margin_secs) {
                // 令牌值未变但过期前进且已脱离 margin(同令牌续期)→ 也无需再刷。
                return Ok(after);
            }
        }
    }

    // 4) 刷新(仅持单飞锁,不持池锁)。失败必须先反馈池再向上抛:调用方拿到
    //    EnsureFreshError 就直接 return 了,不会替我们上报。
    let refreshed = match crate::kiro::refresh::refresh(client, &cred_snapshot, now_unix).await {
        Ok(c) => c,
        Err(e) => {
            report_refresh_failure(pool, credential_id, &e, now_unix, ctx).await;
            return Err(EnsureFreshError::Refresh(e));
        }
    };

    // 5) 写回(短暂持锁)。凭据可能在刷新期间被删,写回未命中不报错——
    //    刷新结果仍可供本次调用即时使用。身份校验见 `update_credential_tokens_checked`:
    //    该 id 可能已被新账号占用,盲写会把旧账号的令牌盖到新账号上。
    {
        let mut pool_lock = pool.lock().await;
        let written = pool_lock.update_credential_tokens_checked(
            credential_id,
            &cred_snapshot.refresh_token,
            refreshed.access_token.clone(),
            refreshed.refresh_token.clone(),
            refreshed.expires_at_unix,
        );
        if !written {
            tracing::warn!(
                event = "refresh_writeback_skipped",
                credential_id = %credential_id,
                "刷新写回未命中:该编号上的账号已变更,放弃写回"
            );
        }
    }

    // 6) 落盘(有 ctx 时;best-effort,失败不使请求失败)。
    if let Some(ctx) = ctx {
        persist_pool_credentials(pool, ctx).await;
    }

    Ok(refreshed)
}

/// 强制刷新 `credential_id` 的令牌:不看 expires_soon,向上游刷新一次并把新 access/refresh/
/// 过期时刻写回活池,返回刷新后的凭据。池内令牌已不是失败的那枚时直接复用,不再刷新。
///
/// 动机:上游可能对**尚未过期**的 access_token 返回 401/403。这类"未过期但已失效"的 token 靠
/// `ensure_fresh`(仅在 expires_soon 时刷新)无法自愈,故各消费方在收到上游 401/403 后调用
/// 本函数换新令牌再重试一次。
///
/// 并发纪律同 [`ensure_fresh`]:池锁只在取快照、双检与写回时短暂持有,网络 `.await` 期间
/// 不持锁。不记录任何令牌明文。
///
/// `failed_access_token` 为**调用方实际失败时所用的那个** access_token。
///
/// #5:双检基线必须是"失败令牌",而不是本函数入口处的池内快照。迟到者进入本函数时,池内可能
/// 已经是别人刚换好的令牌;若拿入口快照当基线,基线与池内当前值恒相等,双检放行 → 又把这枚
/// 刚换好的令牌刷新一遍,还可能替换掉别人手里的 refresh_token。
///
/// 故该参数**必填**、不设 `Option`:漏传即编译不过。调用方本就持有那枚失败令牌
/// (数据面 bearer 即 `cred.access_token`)。
pub async fn force_refresh(
    pool: &Arc<Mutex<Pool>>,
    credential_id: &str,
    client: &reqwest::Client,
    now_unix: u64,
    failed_access_token: &str,
    ctx: Option<&RefreshCtx>,
) -> Result<Credential, EnsureFreshError> {
    // 1) 取快照(短暂持锁)。
    let cred_snapshot = {
        let pool_lock = pool.lock().await;
        pool_lock
            .snapshot_credentials()
            .into_iter()
            .find(|c| c.id == credential_id)
            .ok_or(EnsureFreshError::NotFound)?
    };

    // API Key 凭据无可强刷:ksk 不是换来的,重来一次还是同一枚。数据面 401/403 若发生在
    // 这类凭据上,那就是这枚 key 本身不被接受(过期/吊销/额度),重试只会再吃一次同样的拒绝。
    // 明确报 `Refresh` 让上层按失败处置,而不是空转一轮再报一个含义不同的错。
    if cred_snapshot.is_api_key() {
        return Err(EnsureFreshError::Refresh(LoginError::Http));
    }

    // 双检基线:调用方失败时用的那个令牌(必填,故不再有退化分支)。
    let baseline_token = failed_access_token;

    // 1.5) 池内当前令牌已经不是失败令牌 → 别人已经换过新的,直接复用,不再发起刷新。
    if cred_snapshot.access_token != baseline_token {
        return Ok(cred_snapshot);
    }

    // 2) 进单飞锁(有 ctx 时)。拿到锁后双检:等待期间赢家可能已强制刷新过。
    //    #4:判"赢家刷过没"不能只看 refresh_token(刷新响应可能不带新值)。看 access_token 变了
    //    或 expires_at 前进——任一成立即说明赢家已把新令牌写回池,直接返回它,不再重复刷新。
    let _flight = match ctx {
        Some(c) => Some(
            c.coordinator
                .lock_for(credential_id)
                .await
                .lock_owned()
                .await,
        ),
        None => None,
    };
    if ctx.is_some() {
        let after = {
            let pool_lock = pool.lock().await;
            pool_lock
                .snapshot_credentials()
                .into_iter()
                .find(|c| c.id == credential_id)
        };
        if let Some(after) = after
            && (after.access_token != baseline_token
                || after.expires_at_unix > cred_snapshot.expires_at_unix)
        {
            return Ok(after);
        }
    }

    // 3) 刷新(仅持单飞锁,不持池锁),不看 expires_soon。
    let refreshed = match crate::kiro::refresh::refresh(client, &cred_snapshot, now_unix).await {
        Ok(c) => c,
        Err(e) => {
            report_force_refresh_failure(pool, credential_id, &e, now_unix, ctx).await;
            return Err(EnsureFreshError::Refresh(e));
        }
    };

    // 4) 写回(短暂持锁)。凭据可能在刷新期间被删,写回未命中不报错;身份不符(该编号已被
    //    新账号占用)则放弃写回,免得旧账号的令牌盖掉新账号的凭据并随后落盘。
    {
        let mut pool_lock = pool.lock().await;
        let written = pool_lock.update_credential_tokens_checked(
            credential_id,
            &cred_snapshot.refresh_token,
            refreshed.access_token.clone(),
            refreshed.refresh_token.clone(),
            refreshed.expires_at_unix,
        );
        if !written {
            tracing::warn!(
                event = "refresh_writeback_skipped",
                credential_id = %credential_id,
                "强制刷新写回未命中:该编号上的账号已变更,放弃写回"
            );
        }
    }

    // 5) 落盘(有 ctx 时;best-effort)。
    if let Some(ctx) = ctx {
        persist_pool_credentials(pool, ctx).await;
    }

    Ok(refreshed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kiro::credential::{AuthMethod, Credential};
    use crate::kiro::pool::LbMode;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn cred(id: &str, expires_at_unix: u64, region: &str) -> Credential {
        Credential {
            quota_reset_unix: None,
            endpoint: None,
            provider: None,
            priority: 999,
            proxy_url: None,
            proxy_username: None,
            proxy_password: None,
            id: id.into(),
            access_token: "old-at".into(),
            refresh_token: "old-rt".into(),
            kiro_api_key: None,
            expires_at_unix,
            region: region.into(),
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
            status_reason: None,
        }
    }

    /// 未过期 → 不刷新,原样返回(无网络)。
    #[tokio::test]
    async fn not_expiring_returns_as_is_without_network() {
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let out = ensure_fresh(&pool, "1", &client, 1000, 300, None)
            .await
            .unwrap();
        assert_eq!(out.access_token, "old-at");
        assert_eq!(out.expires_at_unix, u64::MAX);
    }

    /// 未知 id → NotFound。
    #[tokio::test]
    async fn unknown_id_yields_not_found() {
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let r = ensure_fresh(&pool, "nope", &client, 1000, 300, None).await;
        assert!(matches!(r, Err(EnsureFreshError::NotFound)));
    }

    /// 即将过期 → 刷新并把新令牌写回池;返回值与池内均更新。
    /// 通过给凭据一个能命中 mock 的 refresh 端点来验证写回。
    #[tokio::test]
    async fn expiring_refreshes_and_writes_back_to_pool() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
            })))
            .mount(&server)
            .await;

        // 生产端点由 auth 方式派生(无法直指 mock),故用 `ensure_fresh_with_base` 注入 mock
        // 刷新端点,验证等价逻辑:刷新 + 写回活池。生产 `ensure_fresh` 除端点来源外与其同构。
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let out = ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), None)
            .await
            .unwrap();
        assert_eq!(out.access_token, "fresh-at");
        assert_eq!(out.refresh_token, "fresh-rt");
        assert_eq!(out.expires_at_unix, 1000 + 3600);
        // 池内也已写回
        let snap = pool.lock().await.snapshot_credentials();
        assert_eq!(snap[0].access_token, "fresh-at");
        assert_eq!(snap[0].refresh_token, "fresh-rt");
        assert_eq!(snap[0].expires_at_unix, 1000 + 3600);
    }

    /// 强制刷新:即便**未即将过期**也刷新并写回池(模拟"未过期但被服务端失效"后的强制换新)。
    #[tokio::test]
    async fn force_refresh_refreshes_even_when_not_expiring() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        // 凭据 expires_at = u64::MAX(远未过期),ensure_fresh 会原样返回;force 仍刷新。
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let out = force_refresh_with_base(&pool, "1", &client, 1000, None, Some(&base), None)
            .await
            .unwrap();
        assert_eq!(out.access_token, "fresh-at");
        assert_eq!(out.refresh_token, "fresh-rt");
        assert_eq!(out.expires_at_unix, 1000 + 3600);
        let snap = pool.lock().await.snapshot_credentials();
        assert_eq!(snap[0].access_token, "fresh-at");
        assert_eq!(snap[0].refresh_token, "fresh-rt");
    }

    /// 强制刷新未知 id → NotFound。
    #[tokio::test]
    async fn force_refresh_unknown_id_yields_not_found() {
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let r = force_refresh_with_base(&pool, "nope", &client, 1000, None, None, None).await;
        assert!(matches!(r, Err(EnsureFreshError::NotFound)));
    }

    /// 测试专用:强制刷新版,允许注入刷新 base(mock 端点)。生产 [`force_refresh`] 用凭据自身端点。
    /// 与生产 [`force_refresh`] 同构:含失败令牌基线 + per-credential 单飞锁 +
    /// 双检 + 失败反馈池 + 身份校验写回 + 落盘(仅当 `ctx` 为 Some)。
    async fn force_refresh_with_base(
        pool: &Arc<Mutex<Pool>>,
        credential_id: &str,
        client: &reqwest::Client,
        now_unix: u64,
        failed_access_token: Option<&str>,
        base_override: Option<&str>,
        ctx: Option<&RefreshCtx>,
    ) -> Result<Credential, EnsureFreshError> {
        let cred_snapshot = {
            let pool_lock = pool.lock().await;
            pool_lock
                .snapshot_credentials()
                .into_iter()
                .find(|c| c.id == credential_id)
                .ok_or(EnsureFreshError::NotFound)?
        };
        let baseline_token = failed_access_token
            .map(|t| t.to_string())
            .unwrap_or_else(|| cred_snapshot.access_token.clone());
        if cred_snapshot.access_token != baseline_token {
            return Ok(cred_snapshot);
        }
        let _flight = match ctx {
            Some(c) => Some(
                c.coordinator
                    .lock_for(credential_id)
                    .await
                    .lock_owned()
                    .await,
            ),
            None => None,
        };
        if ctx.is_some() {
            let after = {
                let pool_lock = pool.lock().await;
                pool_lock
                    .snapshot_credentials()
                    .into_iter()
                    .find(|c| c.id == credential_id)
            };
            if let Some(after) = after
                && (after.access_token != baseline_token
                    || after.expires_at_unix > cred_snapshot.expires_at_unix)
            {
                return Ok(after);
            }
        }
        let attempt = match base_override {
            Some(base) => {
                let imp =
                    crate::kiro::provider::Impersonation::for_credential_global(&cred_snapshot);
                crate::kiro::refresh::refresh_at(client, base, &cred_snapshot, &imp, now_unix).await
            }
            None => crate::kiro::refresh::refresh(client, &cred_snapshot, now_unix).await,
        };
        let refreshed = match attempt {
            Ok(c) => c,
            Err(e) => {
                report_force_refresh_failure(pool, credential_id, &e, now_unix, ctx).await;
                return Err(EnsureFreshError::Refresh(e));
            }
        };
        {
            let mut pool_lock = pool.lock().await;
            pool_lock.update_credential_tokens_checked(
                credential_id,
                &cred_snapshot.refresh_token,
                refreshed.access_token.clone(),
                refreshed.refresh_token.clone(),
                refreshed.expires_at_unix,
            );
        }
        if let Some(ctx) = ctx {
            persist_pool_credentials(pool, ctx).await;
        }
        Ok(refreshed)
    }

    /// 测试专用:允许注入刷新 base(mock 端点),生产 [`ensure_fresh`] 用凭据自身端点。
    /// 与生产 [`ensure_fresh`] 同构:含 per-credential 单飞锁 + 双检 + 失败反馈池 +
    /// 身份校验写回 + 落盘(仅当 `ctx` 为 Some)。
    async fn ensure_fresh_with_base(
        pool: &Arc<Mutex<Pool>>,
        credential_id: &str,
        client: &reqwest::Client,
        now_unix: u64,
        margin_secs: u64,
        base_override: Option<&str>,
        ctx: Option<&RefreshCtx>,
    ) -> Result<Credential, EnsureFreshError> {
        let cred_snapshot = {
            let pool_lock = pool.lock().await;
            pool_lock
                .snapshot_credentials()
                .into_iter()
                .find(|c| c.id == credential_id)
                .ok_or(EnsureFreshError::NotFound)?
        };
        if !cred_snapshot.expires_soon(now_unix, margin_secs) {
            return Ok(cred_snapshot);
        }
        let _flight = match ctx {
            Some(c) => Some(
                c.coordinator
                    .lock_for(credential_id)
                    .await
                    .lock_owned()
                    .await,
            ),
            None => None,
        };
        if ctx.is_some() {
            let after = {
                let pool_lock = pool.lock().await;
                pool_lock
                    .snapshot_credentials()
                    .into_iter()
                    .find(|c| c.id == credential_id)
            };
            // #5:与生产 `ensure_fresh` 同构的双检门——access_token 值变了即无条件返回赢家令牌
            // (不因新令牌短命而误判需再刷);仅令牌值未变但过期前进且脱离 margin 时也返回不再刷。
            if let Some(after) = after {
                let token_changed = after.access_token != cred_snapshot.access_token;
                let expiry_advanced = after.expires_at_unix > cred_snapshot.expires_at_unix;
                if token_changed {
                    return Ok(after);
                }
                if expiry_advanced && !after.expires_soon(now_unix, margin_secs) {
                    return Ok(after);
                }
            }
        }
        let attempt = match base_override {
            Some(base) => {
                let imp =
                    crate::kiro::provider::Impersonation::for_credential_global(&cred_snapshot);
                crate::kiro::refresh::refresh_at(client, base, &cred_snapshot, &imp, now_unix).await
            }
            None => crate::kiro::refresh::refresh(client, &cred_snapshot, now_unix).await,
        };
        let refreshed = match attempt {
            Ok(c) => c,
            Err(e) => {
                report_refresh_failure(pool, credential_id, &e, now_unix, ctx).await;
                return Err(EnsureFreshError::Refresh(e));
            }
        };
        {
            let mut pool_lock = pool.lock().await;
            pool_lock.update_credential_tokens_checked(
                credential_id,
                &cred_snapshot.refresh_token,
                refreshed.access_token.clone(),
                refreshed.refresh_token.clone(),
                refreshed.expires_at_unix,
            );
        }
        if let Some(ctx) = ctx {
            persist_pool_credentials(pool, ctx).await;
        }
        Ok(refreshed)
    }

    // ==================== 单飞 + 双检并发测试(修 Bug A)====================

    /// (A) CONCURRENCY:对**同一凭据**并发发起 N 次 ensure_fresh_with_base,mock 刷新端点计数命中。
    /// 断言:上游刷新恰好被调用 **1 次**,且 N 个调用方都拿到了 fresh token(证明单飞 + 双检:
    /// 赢家刷一次,其余等待后从池读到新 token 直接返回,不再用旧 refresh_token 重复刷新)。
    #[tokio::test]
    async fn concurrent_ensure_fresh_refreshes_upstream_exactly_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_mock = hits.clone();
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(move |_req: &wiremock::Request| {
                hits_mock.fetch_add(1, Ordering::SeqCst);
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
                }))
            })
            .mount(&server)
            .await;

        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = Arc::new(format!("{}/refreshToken", server.uri()));
        let ctx = Arc::new(RefreshCtx::new(
            "/nonexistent/kiro2api_concurrency_test.json",
        ));

        let mut handles = Vec::new();
        for _ in 0..8 {
            let pool = pool.clone();
            let client = client.clone();
            let base = base.clone();
            let ctx = ctx.clone();
            handles.push(tokio::spawn(async move {
                ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), Some(&ctx))
                    .await
                    .unwrap()
            }));
        }
        for h in handles {
            let out = h.await.unwrap();
            assert_eq!(out.access_token, "fresh-at");
            assert_eq!(out.refresh_token, "fresh-rt");
        }
        // 单飞 + 双检 → 上游刷新恰好 1 次。
        assert_eq!(hits.load(Ordering::SeqCst), 1, "上游刷新应恰好被调用一次");
    }

    /// (A) 同上,但针对 force_refresh_with_base(无 expires_soon 门,双检看 access_token 变化
    /// 或过期时刻前进)。
    #[tokio::test]
    async fn concurrent_force_refresh_refreshes_upstream_exactly_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_mock = hits.clone();
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(move |_req: &wiremock::Request| {
                hits_mock.fetch_add(1, Ordering::SeqCst);
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
                }))
            })
            .mount(&server)
            .await;

        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = Arc::new(format!("{}/refreshToken", server.uri()));
        let ctx = Arc::new(RefreshCtx::new(
            "/nonexistent/kiro2api_concurrency_test2.json",
        ));

        let mut handles = Vec::new();
        for _ in 0..8 {
            let pool = pool.clone();
            let client = client.clone();
            let base = base.clone();
            let ctx = ctx.clone();
            handles.push(tokio::spawn(async move {
                force_refresh_with_base(&pool, "1", &client, 1000, None, Some(&base), Some(&ctx))
                    .await
                    .unwrap()
            }));
        }
        for h in handles {
            let out = h.await.unwrap();
            assert_eq!(out.refresh_token, "fresh-rt");
        }
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "force_refresh 上游刷新应恰好一次"
        );
    }

    /// (#4)刷新响应**不带 refreshToken** 时,并发 ensure_fresh 也必须恰好一次上游刷新。
    /// 用 IdC 端点(/token),mock 只换 accessToken + 推进 expiresIn。双检若只看 refresh_token,
    /// 输家会因它未变而重复刷新 → hits>1;看 access_token 变化 → 直接返回赢家令牌,hits==1。
    #[tokio::test]
    async fn concurrent_ensure_fresh_idc_non_rotating_refreshes_exactly_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_mock = hits.clone();
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(move |_req: &wiremock::Request| {
                hits_mock.fetch_add(1, Ordering::SeqCst);
                // 注意:无 refreshToken 字段 → 沿用旧 refresh_token。
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "accessToken": "fresh-at-idc", "expiresIn": 3600
                }))
            })
            .mount(&server)
            .await;

        let mut c = cred("1", 1000, "us-east-1");
        c.auth = AuthMethod::Idc;
        c.client_id = Some("cid".into());
        c.client_secret = Some("csec".into());
        let pool = Arc::new(Mutex::new(Pool::new(vec![c], LbMode::Priority)));
        let client = reqwest::Client::new();
        let base = Arc::new(format!("{}/token", server.uri()));
        let ctx = Arc::new(RefreshCtx::new(
            "/nonexistent/kiro2api_idc_concurrency_test.json",
        ));

        let mut handles = Vec::new();
        for _ in 0..8 {
            let pool = pool.clone();
            let client = client.clone();
            let base = base.clone();
            let ctx = ctx.clone();
            handles.push(tokio::spawn(async move {
                ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), Some(&ctx))
                    .await
                    .unwrap()
            }));
        }
        for h in handles {
            let out = h.await.unwrap();
            assert_eq!(out.access_token, "fresh-at-idc");
            assert_eq!(out.refresh_token, "old-rt"); // 响应没带新值:refresh_token 未变
        }
        // 关键:refresh_token 未变时,单飞 + 双检 → 上游刷新仍恰好 1 次。
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "IdC 非轮换上游刷新应恰好一次"
        );
    }

    /// (#5)赢家换来的**新令牌本身短命**(刷完仍落在 margin 内 → expires_soon 仍为 true)时,
    /// 输家的双检门**不得**因"新令牌仍即将过期"而再刷一次。判据应看 access_token 值是否变了:
    /// 令牌值变了即证明赢家已刷,直接返回,无论新过期时刻是否仍在 margin 内。
    ///
    /// 构造:now=1000、margin=300,mock 刷新只把 expiresIn 设为 100(新过期时刻 1100,仍 < 1000+300
    /// → expires_soon 仍 true)。双检若还要求 `!expires_soon`,输家会被放行再刷 → hits>1;
    /// access_token 变了即返回 → hits==1。
    #[tokio::test]
    async fn concurrent_ensure_fresh_shortlived_winner_token_still_refreshes_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_mock = hits.clone();
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(move |_req: &wiremock::Request| {
                hits_mock.fetch_add(1, Ordering::SeqCst);
                // expiresIn=100 → 新过期时刻 1100,仍在 now(1000)+margin(300) 内 → 刷完仍 expires_soon。
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 100
                }))
            })
            .mount(&server)
            .await;

        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = Arc::new(format!("{}/refreshToken", server.uri()));
        let ctx = Arc::new(RefreshCtx::new(
            "/nonexistent/kiro2api_shortlived_winner_test.json",
        ));

        let mut handles = Vec::new();
        for _ in 0..8 {
            let pool = pool.clone();
            let client = client.clone();
            let base = base.clone();
            let ctx = ctx.clone();
            handles.push(tokio::spawn(async move {
                ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), Some(&ctx))
                    .await
                    .unwrap()
            }));
        }
        for h in handles {
            let out = h.await.unwrap();
            // 所有输家都拿到赢家换出的短命新令牌(而非各自再刷一枪)。
            assert_eq!(out.access_token, "fresh-at");
            assert_eq!(out.refresh_token, "fresh-rt");
            assert_eq!(out.expires_at_unix, 1100);
        }
        // 关键:即便新令牌刷完仍 expires_soon,单飞仍恰好 1 次上游刷新。
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "短命新令牌下,输家应据 access_token 值变化直接返回赢家令牌,上游刷新仍恰好一次"
        );
    }

    // ==================== #10:锁 map 不无限增长 ====================

    /// (#10)完成一次单飞后其锁条目无人引用;再对**另一凭据** lock_for 时应把陈旧条目清掉,
    /// map 不随已用过/已删除的凭据无限堆积。
    #[tokio::test]
    async fn coordinator_prunes_idle_lock_entries() {
        let coord = RefreshCoordinator::new();
        // 对 "a" 完整走一次单飞:拿锁 → 进临界区 → 释放(guard+Arc 全部 drop)。
        {
            let arc = coord.lock_for("a").await;
            let _g = arc.lock_owned().await;
            // 临界区内:map 里有 "a"(此刻 strong_count≥2:map + arc/guard 持有)。
            assert_eq!(coord.cached_lock_count().await, 1);
        } // _g(含内部 Arc)在此 drop → "a" 的锁此后仅 map 持有(strong_count==1)。

        // 对另一凭据 "b" 取锁:lock_for 的 retain 顺手清掉无人引用的 "a",只保留 "b"。
        let arc_b = coord.lock_for("b").await;
        let _gb = arc_b.lock_owned().await;
        assert_eq!(
            coord.cached_lock_count().await,
            1,
            "陈旧的 a 条目应被回收,map 只剩正在使用的 b"
        );
    }

    /// (#10)竞争中的条目**不会**被误删:两个任务并发拿同一凭据的锁时,map 里该条目 strong_count≥2,
    /// retain 必须保留它(否则会破坏单飞正确性)。
    #[tokio::test]
    async fn coordinator_keeps_contended_lock_entry() {
        let coord = RefreshCoordinator::new();
        let held = coord.lock_for("a").await; // 任务1 已持有 Arc 克隆
        let _g = held.lock_owned().await;
        // 任务2 再次 lock_for 同一凭据:此时 map 里 "a" 的 strong_count≥2,不能被清掉。
        let again = coord.lock_for("a").await;
        assert!(Arc::strong_count(&again) >= 2);
        assert_eq!(coord.cached_lock_count().await, 1, "竞争中的条目必须保留");
    }

    // ==================== 落盘测试(修 Bug B)====================

    /// (B) PERSISTENCE:刷新成功后,从磁盘重新加载 credentials.json,断言其中是**新** refresh_token
    /// (而非已被替换的旧 refresh_token)——防止重启后加载旧 token 触发 401。
    #[tokio::test]
    async fn refresh_persists_new_refresh_token_to_disk() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
            })))
            .mount(&server)
            .await;

        let path = crate::test_tmp::file("kiro_persist_test", "credentials.json");
        let p = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&p);

        // 先把初始凭据落盘一份(模拟启动状态:磁盘上是旧 refresh_token)。
        crate::kiro::credential::save(&p, &[cred("1", 1000, "us-east-1")]).unwrap();
        assert_eq!(
            crate::kiro::credential::load(&p).unwrap()[0].refresh_token,
            "old-rt"
        );

        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let ctx = RefreshCtx::new(p.clone());

        let out = ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), Some(&ctx))
            .await
            .unwrap();
        assert_eq!(out.refresh_token, "fresh-rt");

        // 关键断言:磁盘上已是新 refresh_token(而非旧 old-rt)。
        let on_disk = crate::kiro::credential::load(&p).unwrap();
        assert_eq!(on_disk.len(), 1);
        assert_eq!(on_disk[0].refresh_token, "fresh-rt");
        assert_eq!(on_disk[0].access_token, "fresh-at");
        assert_eq!(on_disk[0].expires_at_unix, 1000 + 3600);

        let _ = std::fs::remove_file(&p);
    }

    // ==================== 刷新失败反馈账号池 ====================

    /// 刷新被上游以 invalid_grant 拒绝(refresh_token 已吊销)→ 保鲜内部必须把账号**永久禁用**。
    /// 调用方拿到 EnsureFreshError 不会再反馈池,这里漏了的话该账号会继续以健康态被选中。
    #[tokio::test]
    async fn refresh_invalid_grant_disables_account_in_pool() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string(r#"{"error":"invalid_grant"}"#),
            )
            .mount(&server)
            .await;
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let r = ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), None).await;
        assert!(matches!(r, Err(EnsureFreshError::Refresh(_))));
        let mut guard = pool.lock().await;
        assert_eq!(guard.active_count(1_000_000), 0, "吊销的账号必须被永久禁用");
        // 禁用态同步到待落盘凭据,重启后不会复活。
        assert!(guard.snapshot_credentials()[0].disabled);
        assert!(guard.select(1_000_000).is_none());
    }

    /// 刷新遇上游 5xx(无确证)→ 记 strike,**不**禁用;连续到阈值才冷却。
    #[tokio::test]
    async fn refresh_5xx_records_strike_without_disabling() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(503).set_body_string("upstream unavailable"))
            .mount(&server)
            .await;
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        for _ in 0..2 {
            let r = ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), None).await;
            assert!(matches!(r, Err(EnsureFreshError::Refresh(_))));
        }
        let guard = pool.lock().await;
        let st = guard.stats(1000);
        assert!(!st[0].disabled, "5xx 不得禁用账号");
        assert_eq!(st[0].failures, 2);
        assert_eq!(st[0].strikes, 2, "瞬时类累计 strike(阈值 3 前不冷却)");
    }

    /// 强制刷新因**传输层错误**未成行 → 池上落"换新令牌未成行"标记,使调用方随后回落的
    /// AuthInvalid 判定降级为 AuthAmbiguous:账号在从未用新令牌重试过的情况下不得被永久禁用。
    #[tokio::test]
    async fn force_refresh_transport_failure_downgrades_following_auth_invalid() {
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        // 不可达端口 → 传输层错误(无 HTTP 应答)。
        let base = "http://127.0.0.1:1/refreshToken".to_string();
        let r = force_refresh_with_base(&pool, "1", &client, 1000, None, Some(&base), None).await;
        assert!(matches!(r, Err(EnsureFreshError::Refresh(_))));
        {
            // 传输层失败本身不记 strike(调用方随后会带原始失败反馈池,避免双算)。
            let guard = pool.lock().await;
            assert_eq!(guard.stats(1000)[0].failures, 0);
        }
        // 调用方回落原判定 AuthInvalid → 因缺乏确证被降级为 AuthAmbiguous,不永久禁用。
        let mut guard = pool.lock().await;
        guard.report_failure("1", crate::kiro::pool::FailureKind::AuthInvalid, 1000);
        assert!(
            !guard.stats(1000)[0].disabled,
            "从未用新令牌重试过的账号不得被永久禁用"
        );
        assert!(guard.select(1000).is_some(), "首次降级只记 1 strike,仍可用");
    }

    /// 强制刷新被上游以 invalid_grant 拒绝(确证吊销)→ 即便调用方随后自己反馈池,
    /// 保鲜内部也要立刻禁用该账号。
    #[tokio::test]
    async fn force_refresh_invalid_grant_disables_account() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string(r#"{"error":"invalid_grant"}"#),
            )
            .mount(&server)
            .await;
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let r = force_refresh_with_base(&pool, "1", &client, 1000, None, Some(&base), None).await;
        assert!(matches!(r, Err(EnsureFreshError::Refresh(_))));
        assert_eq!(pool.lock().await.active_count(1_000_000), 0);
    }

    // ==================== #5:失败令牌基线 ====================

    /// (#5)迟到的失败者:它失败时用的是旧令牌,但进 force_refresh 时池内早已是别人换好的新令牌。
    /// 双检基线取"失败令牌"后,应直接复用池内新令牌返回,**一次上游刷新都不发**。
    /// 基线若取自入口快照(= 池内新令牌),两者恒相等 → 放行 → 把刚换好的令牌再刷新一遍。
    #[tokio::test]
    async fn force_refresh_reuses_pool_token_when_already_rotated_by_others() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_mock = hits.clone();
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(move |_req: &wiremock::Request| {
                hits_mock.fetch_add(1, Ordering::SeqCst);
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "accessToken": "yet-another-at", "refreshToken": "yet-another-rt",
                    "expiresIn": 3600
                }))
            })
            .mount(&server)
            .await;

        // 池内已是别人换好的新令牌("winner-at");本任务失败时用的是 "old-at"。
        let mut c = cred("1", u64::MAX, "us-east-1");
        c.access_token = "winner-at".into();
        let pool = Arc::new(Mutex::new(Pool::new(vec![c], LbMode::Priority)));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let ctx = RefreshCtx::new("/nonexistent/kiro2api_failed_token_baseline.json");

        let out = force_refresh_with_base(
            &pool,
            "1",
            &client,
            1000,
            Some("old-at"),
            Some(&base),
            Some(&ctx),
        )
        .await
        .unwrap();
        assert_eq!(out.access_token, "winner-at", "应复用池内已换好的新令牌");
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "池内令牌已不是失败令牌时不得再发起刷新"
        );
        // 池内令牌未被再次刷新。
        assert_eq!(
            pool.lock().await.snapshot_credentials()[0].access_token,
            "winner-at"
        );
    }

    /// (#5)失败令牌**仍是**池内当前令牌(没人换过)→ 照常刷新一次。
    #[tokio::test]
    async fn force_refresh_still_refreshes_when_failed_token_is_current() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());
        let out =
            force_refresh_with_base(&pool, "1", &client, 1000, Some("old-at"), Some(&base), None)
                .await
                .unwrap();
        assert_eq!(out.access_token, "fresh-at");
    }

    // ==================== #4:写回前校验身份 ====================

    /// (#4)刷新期间该编号上的账号被换成了另一个(旧账号删除、新账号复用编号):
    /// 写回必须**放弃**,不得用旧账号刷来的令牌覆盖新账号的凭据(否则新账号 refresh_token 静默丢失)。
    #[tokio::test]
    async fn refresh_writeback_is_skipped_when_account_identity_changed() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "fresh-at", "refreshToken": "fresh-rt", "expiresIn": 3600
            })))
            .mount(&server)
            .await;
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let client = reqwest::Client::new();
        let base = format!("{}/refreshToken", server.uri());

        // 模拟刷新在飞期间该编号换了账号:池内 1 号已是另一个账号(不同 refresh_token)。
        {
            let mut guard = pool.lock().await;
            assert!(guard.update_credential(
                "1",
                crate::kiro::pool::CredentialUpdate {
                    refresh_token: Some("newcomer-rt".into()),
                    ..Default::default()
                }
            ));
        }
        // 用"旧账号"的快照发起写回:身份不符 → 放弃写回。
        {
            let mut guard = pool.lock().await;
            assert!(!guard.update_credential_tokens_checked(
                "1",
                "old-rt",
                "fresh-at".into(),
                "fresh-rt".into(),
                4600,
            ));
            assert_eq!(guard.snapshot_credentials()[0].refresh_token, "newcomer-rt");
        }

        // 正常路径(身份一致)仍照常写回。
        let out = ensure_fresh_with_base(&pool, "1", &client, 1000, 300, Some(&base), None)
            .await
            .unwrap();
        assert_eq!(out.access_token, "fresh-at");
        assert_eq!(
            pool.lock().await.snapshot_credentials()[0].refresh_token,
            "fresh-rt"
        );
    }

    // ==================== 持久结论必须当场落盘 ====================

    /// 每个测试各用一份互不打架的凭据文件(同进程内多个测试并行跑)。
    fn tmp_creds_path(tag: &str) -> String {
        std::env::temp_dir()
            .join(format!(
                "kiro2api_persist_{}_{}_{}.json",
                tag,
                std::process::id(),
                crate::kiro::uuid_v4()
            ))
            .to_string_lossy()
            .to_string()
    }

    /// 保鲜路径判出的**永久失效**必须当场落盘。
    ///
    /// 只写内存的话,进程被 kill 就会丢掉这个结论,重启后 refresh_token 已被吊销的账号又会
    /// 以健康态参与选号。
    #[tokio::test]
    async fn refresh_path_writes_its_permanent_verdict_to_disk_at_once() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string(r#"{"error":"invalid_grant"}"#),
            )
            .mount(&server)
            .await;

        let path = tmp_creds_path("ensure_fresh");
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", 1000, "us-east-1")],
            LbMode::Priority,
        )));
        let ctx = RefreshCtx::new(path.clone());
        let base = format!("{}/refreshToken", server.uri());
        let r = ensure_fresh_with_base(
            &pool,
            "1",
            &reqwest::Client::new(),
            1000,
            300,
            Some(&base),
            Some(&ctx),
        )
        .await;
        assert!(matches!(r, Err(EnsureFreshError::Refresh(_))));
        assert!(
            pool.lock().await.snapshot_credentials()[0].disabled,
            "内存里该号应已判为永久失效"
        );

        let on_disk = crate::kiro::credential::load(&path).expect("凭据文件应可读");
        let _ = std::fs::remove_file(&path);
        assert_eq!(on_disk.len(), 1, "禁用结论根本没落盘");
        assert!(
            on_disk[0].disabled,
            "禁用结论没落盘:重启后这个号会以健康态回到池里被反复选中"
        );
    }

    /// 强制换新令牌路径上判出的**永久失效**同样必须当场落盘(与保鲜路径同一条纪律)。
    #[tokio::test]
    async fn force_refresh_path_writes_its_permanent_verdict_to_disk_at_once() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/refreshToken"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string(r#"{"error":"invalid_grant"}"#),
            )
            .mount(&server)
            .await;

        let path = tmp_creds_path("force_refresh");
        let pool = Arc::new(Mutex::new(Pool::new(
            vec![cred("1", u64::MAX, "us-east-1")],
            LbMode::Priority,
        )));
        let ctx = RefreshCtx::new(path.clone());
        let base = format!("{}/refreshToken", server.uri());
        let r = force_refresh_with_base(
            &pool,
            "1",
            &reqwest::Client::new(),
            1000,
            None,
            Some(&base),
            Some(&ctx),
        )
        .await;
        assert!(matches!(r, Err(EnsureFreshError::Refresh(_))));
        assert!(pool.lock().await.snapshot_credentials()[0].disabled);

        let on_disk = crate::kiro::credential::load(&path).expect("凭据文件应可读");
        let _ = std::fs::remove_file(&path);
        assert_eq!(on_disk.len(), 1, "禁用结论根本没落盘");
        assert!(on_disk[0].disabled, "强制刷新路径的禁用结论没落盘");
    }

    /// 只有永久失效与额度耗尽才当场写盘。
    ///
    /// 反向也要钉住:strike 与冷却纯属内存态,重启本就该重来。为它们也写盘的话,热路径上
    /// 每一次瞬时失败都变成一次全量凭据序列化 + fsync。
    #[test]
    fn only_persistent_verdicts_trigger_a_disk_write() {
        assert!(failure_kind_is_persistent(FailureKind::AuthInvalid));
        assert!(failure_kind_is_persistent(FailureKind::Quota));
        for k in [
            FailureKind::AuthAmbiguous,
            FailureKind::Transient,
            FailureKind::InvalidRequest,
            FailureKind::ModelUnavailable,
        ] {
            assert!(
                !failure_kind_is_persistent(k),
                "{k:?} 不写落盘字段,不该触发写盘"
            );
        }
    }
}
