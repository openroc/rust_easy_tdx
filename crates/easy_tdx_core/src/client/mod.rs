use std::thread;
use std::time::Duration;

pub mod async_client;
pub mod ex;
pub mod mac;

use crate::commands::base::Command;
use crate::config::{get_best_host, get_known_hosts, get_port, get_timeout, save_best_host};
use crate::error::{Result, TdxError};
use crate::transport::sync::{ping_all, TdxConnection, DEFAULT_HEARTBEAT_INTERVAL};

/// 断线重连的指数退避序列（秒）；与原 Python 实现一致。
pub const RETRY_DELAYS: [f64; 4] = [0.1, 0.5, 1.0, 2.0];

/// 从测速结果中挑选一台主机，并返回选中的主机地址。
///
/// 策略与 Python 层 `easy_tdx._hosts.select_best_host` 保持一致：
///
/// * 候选列表为空 → 报错；
/// * 测速全部失败 → 回退到第一个候选（与参考实现一致，真正的连接失败
///   会在随后建连时暴露）；
/// * 测速成功 → 选延迟最低的那台。
pub(crate) fn select_best_host(hosts: &[String], results: &[(String, f64)]) -> Result<String> {
    if let Some((host, _)) = results.first() {
        return Ok(host.clone());
    }
    hosts
        .first()
        .cloned()
        .ok_or_else(|| TdxError::Connection("没有候选节点".to_string()))
}

/// 候选节点探测的超时上限（秒）。
///
/// 探测只是「筛选可用节点」，不应该按业务超时（默认 15 秒）等候每一个
/// 死节点；否则 50 个候选节点的最坏耗时是 50 × 15 秒。
pub const PROBE_TIMEOUT_CAP: f64 = 5.0;

/// 探测候选节点时使用的超时（不超过 [`PROBE_TIMEOUT_CAP`]）。
pub fn probe_timeout(timeout: f64) -> f64 {
    timeout.min(PROBE_TIMEOUT_CAP)
}

/// 同步客户端：封装连接生命周期与断线重连。
pub struct TdxClient {
    host: String,
    port: u16,
    timeout: f64,
    conn: Option<TdxConnection>,
    auto_reconnect: bool,
    heartbeat_interval: f64,
    known_hosts: Vec<String>,
    failover: bool,
    /// 上次探测到的候选节点排名（按延迟升序）。
    ///
    /// 断线重连时优先复用它，避免每次重连都对全部节点重新做一遍完整握手
    ///（4 轮重试 × N 个节点 = 探测风暴）。
    candidate_cache: Vec<String>,
}

impl TdxClient {
    /// 连接指定服务器（立即建立连接）。
    ///
    /// 主节点不可达时自动回退到候选节点列表（`config::get_known_hosts`）。
    pub fn new(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true)
    }

    /// 连接指定服务器，且**不做**主机故障转移。
    ///
    /// 计算节点（财报服务器）只提供特定文件，故不能回退到行情节点。
    pub fn strict(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, false)
    }

    fn build(host: &str, port: u16, timeout: f64, failover: bool) -> Result<Self> {
        let known_hosts = if failover {
            get_known_hosts()
        } else {
            Vec::new()
        };
        let mut client = Self {
            host: host.to_string(),
            port,
            timeout,
            conn: None,
            auto_reconnect: true,
            heartbeat_interval: DEFAULT_HEARTBEAT_INTERVAL,
            known_hosts: known_hosts.clone(),
            failover,
            candidate_cache: Vec::new(),
        };
        if let Err(err) = client.connect() {
            if !failover {
                return Err(err);
            }
            // 候选节点并行探测：串行尝试 50 个节点最坏要等 50 × 超时。
            let mut last_err = err;
            for (candidate, _) in rank_candidates(&known_hosts, port, timeout, host) {
                client.host = candidate;
                match client.connect() {
                    Ok(()) => {
                        client.start_heartbeat();
                        return Ok(client);
                    }
                    Err(e) => last_err = e,
                }
            }
            client.close();
            return Err(last_err);
        }
        client.start_heartbeat();
        Ok(client)
    }

    /// 用默认配置连接（最佳主机 / 默认端口 / 默认超时）。
    pub fn connect_default() -> Result<Self> {
        Self::new(&get_best_host(), get_port(), get_timeout())
    }

    /// 连接并显式指定重连/心跳策略。
    pub fn with_options(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        heartbeat_interval: f64,
    ) -> Result<Self> {
        Self::with_full_options(
            host,
            port,
            timeout,
            auto_reconnect,
            heartbeat_interval,
            true,
        )
    }

    /// 连接并显式指定重连/心跳策略与是否允许主机故障转移。
    pub fn with_full_options(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        heartbeat_interval: f64,
        failover: bool,
    ) -> Result<Self> {
        let mut client = Self::build(host, port, timeout, failover)?;
        client.auto_reconnect = auto_reconnect;
        client.heartbeat_interval = heartbeat_interval;
        client.start_heartbeat();
        Ok(client)
    }

    /// 测速所有候选节点，选取延迟最低者连接，并写入配置文件。
    pub fn from_best_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_known_hosts);
        let port = get_port();
        let timeout = get_timeout();
        let results = ping_all(&hosts, port, timeout);
        let host = select_best_host(&hosts, &results)?;
        // 保存失败必须让调用方知道（参考实现同样会抛错），不能只打印警告后
        // 继续返回：否则用户以为主机已经记住，下次仍然连到旧节点。
        save_best_host(&host).map_err(TdxError::Io)?;
        Self::new(&host, port, timeout)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn timeout(&self) -> f64 {
        self.timeout
    }

    /// 当前是否持有可用连接。
    pub fn is_connected(&self) -> bool {
        self.conn
            .as_ref()
            .map(|c| c.is_connected())
            .unwrap_or(false)
    }

    /// 建立连接（已连接时先关闭旧连接）。
    pub fn connect(&mut self) -> Result<()> {
        self.close();
        let mut conn = TdxConnection::connect(&self.host, self.port, self.timeout)?;
        conn.start_heartbeat(self.heartbeat_interval);
        self.conn = Some(conn);
        Ok(())
    }

    /// 关闭连接。
    pub fn close(&mut self) {
        if let Some(mut conn) = self.conn.take() {
            conn.close();
        }
    }

    /// 确保连接可用；断开时重建连接。
    pub fn ensure_connected(&mut self) -> Result<()> {
        if self.is_connected() {
            return Ok(());
        }
        self.connect()
    }

    /// 启动心跳线程。
    ///
    /// `heartbeat_interval` 非有限值或 <= 0 时视为「关闭心跳」，并停止已在运行的
    /// 心跳线程（参考实现里 `interval > 0` 对 NaN 为 False，即 NaN 表示关闭）。
    pub fn start_heartbeat(&mut self) {
        if let Some(conn) = self.conn.as_mut() {
            if self.heartbeat_interval.is_finite() && self.heartbeat_interval > 0.0 {
                conn.start_heartbeat(self.heartbeat_interval);
            } else {
                conn.stop_heartbeat();
            }
        }
    }

    /// 停止心跳线程。
    pub fn stop_heartbeat(&mut self) {
        if let Some(conn) = self.conn.as_mut() {
            conn.stop_heartbeat();
        }
    }

    /// 执行命令；断线时按退避序列自动重连并重试。
    pub fn execute<C: Command>(&mut self, cmd: &C) -> Result<C::Response> {
        if !self.is_connected() {
            self.connect()?;
        }

        let result = self
            .conn
            .as_ref()
            .ok_or_else(|| TdxError::Connection("未连接".to_string()))?
            .execute(cmd);
        match result {
            Ok(value) => Ok(value),
            Err(err) => {
                if !self.auto_reconnect || !is_retryable(&err) {
                    // 连接已损坏时清理掉，避免下一次调用复用半死的连接。
                    if is_retryable(&err) {
                        self.close();
                    }
                    return Err(err);
                }
                self.retry_with_reconnect(cmd, err)
            }
        }
    }

    /// 断线重连并重试命令。
    fn retry_with_reconnect<C: Command>(
        &mut self,
        cmd: &C,
        first_err: TdxError,
    ) -> Result<C::Response> {
        let mut last_err = None;
        for delay in RETRY_DELAYS {
            thread::sleep(Duration::from_secs_f64(delay));
            self.close();
            if let Err(err) = self.reconnect() {
                last_err = Some(err);
                continue;
            }
            let result = self
                .conn
                .as_ref()
                .ok_or_else(|| TdxError::Connection("未连接".to_string()))?
                .execute(cmd);
            match result {
                Ok(value) => return Ok(value),
                Err(err) => last_err = Some(err),
            }
        }
        // 全部重试失败：清理连接，交给调用方处理错误。
        // 首个错误（真实原因）与最后一次失败一起报出来。
        self.close();
        Err(combine_retry_error(first_err, last_err))
    }

    /// 重新建立连接：先试当前主机，失败则按候选排名连接其中可达的一个。
    ///
    /// 候选排名会被缓存并复用：断线重连时若每次都对全部节点重新做一遍完整
    /// 握手，4 轮重试就会形成「探测风暴」（错误延迟以分钟计）。缓存里的节点
    /// 全部连不上时才重新探测一次。
    ///
    /// 全部候选都失败时恢复原主机，并返回**最后一个**错误（而不是首个）。
    fn reconnect(&mut self) -> Result<()> {
        let original_host = self.host.clone();
        if let Err(err) = self.connect() {
            if !self.failover {
                return Err(err);
            }
            let mut last_err = err;
            // 优先复用上次探测到的排名（没有缓存才探测）。
            let mut candidates = std::mem::take(&mut self.candidate_cache);
            if candidates.is_empty() {
                candidates = rank_candidates(
                    &self.known_hosts,
                    self.port,
                    probe_timeout(self.timeout),
                    &original_host,
                )
                .into_iter()
                .map(|(host, _)| host)
                .collect();
            }
            for candidate in candidates.iter() {
                self.host = candidate.clone();
                match self.connect() {
                    Ok(()) => {
                        self.candidate_cache = candidates;
                        return Ok(());
                    }
                    Err(e) => last_err = e,
                }
            }
            // 缓存里的节点都连不上 → 重新探测一次（节点列表可能已经变化）。
            // 刚刚探测过就没有必要再探一次（节点状态不会瞬间改变）。
            if !candidates.is_empty() {
                let fresh: Vec<String> = rank_candidates(
                    &self.known_hosts,
                    self.port,
                    probe_timeout(self.timeout),
                    &original_host,
                )
                .into_iter()
                .map(|(host, _)| host)
                .collect();
                for candidate in fresh.iter() {
                    if candidates.contains(candidate) {
                        continue;
                    }
                    self.host = candidate.clone();
                    match self.connect() {
                        Ok(()) => {
                            self.candidate_cache = fresh;
                            return Ok(());
                        }
                        Err(e) => last_err = e,
                    }
                }
            }
            // 全部失败：恢复原主机，避免把客户端「钉」在某个不可用节点上。
            self.host = original_host;
            self.close();
            return Err(last_err);
        }
        Ok(())
    }
}

/// 并行探测候选节点，按延迟升序返回（排除 `exclude` 指定的主机）。
///
/// 串行尝试全部节点时，50 个不可达节点最坏需要 `50 × 超时`；
/// 并行探测把最坏耗时降到约一个超时。
fn rank_candidates(hosts: &[String], port: u16, timeout: f64, exclude: &str) -> Vec<(String, f64)> {
    let candidates: Vec<String> = hosts
        .iter()
        .filter(|h| h.as_str() != exclude)
        .cloned()
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    ping_all(&candidates, port, timeout)
}

/// 是否属于"连接类"错误（值得重试）。
fn is_retryable(err: &TdxError) -> bool {
    matches!(err, TdxError::Connection(_) | TdxError::Io(_))
}

/// 合并「首个错误」与「最后一次失败」，得到一条可诊断的错误。
///
/// 首个错误才是真实原因（例如「读超时」）；重连失败只是后果。只报最后一个
/// 错误会让调用方误判原因：实盘上曾出现「读超时」被重连时的「连接超时」
/// 覆盖，用户完全看不出是服务器没回数据还是连不上。
pub(crate) fn combine_retry_error(first: TdxError, last: Option<TdxError>) -> TdxError {
    let Some(last) = last else {
        return first;
    };
    let msg = format!("首次失败：{first}；重试后仍失败：{last}");
    match first {
        TdxError::Connection(_) => TdxError::Connection(msg),
        TdxError::Decode(_) => TdxError::Decode(msg),
        TdxError::Command(_) => TdxError::Command(msg),
        TdxError::InvalidArgument(_) => TdxError::InvalidArgument(msg),
        TdxError::Io(_) => TdxError::Io(std::io::Error::other(msg)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delays_match_python() {
        assert_eq!(RETRY_DELAYS, [0.1, 0.5, 1.0, 2.0]);
    }

    #[test]
    fn connection_errors_are_retryable() {
        assert!(is_retryable(&TdxError::Connection("x".into())));
        assert!(is_retryable(&TdxError::Io(std::io::Error::other("x"))));
        assert!(!is_retryable(&TdxError::Decode("x".into())));
    }

    #[test]
    fn probe_timeout_is_capped() {
        // 探测只是筛选可用节点，不应该按业务超时（默认 15 秒）等候死节点。
        assert_eq!(probe_timeout(15.0), PROBE_TIMEOUT_CAP);
        assert_eq!(probe_timeout(1.0), 1.0);
    }

    #[test]
    fn retry_error_keeps_first_cause() {
        // 只报最后一个错误时，「读超时」会被重连时的「连接超时」盖掉。
        let first = TdxError::Connection("读超时".into());
        let last = TdxError::Connection("连接超时".into());
        let combined = combine_retry_error(first, Some(last));
        match &combined {
            TdxError::Connection(msg) => {
                assert!(msg.contains("读超时"), "首个原因丢失: {msg}");
                assert!(msg.contains("连接超时"), "最后一次失败丢失: {msg}");
            }
            other => panic!("错误类型被改变: {other:?}"),
        }
    }

    #[test]
    fn retry_error_without_last_failure_keeps_first() {
        let combined = combine_retry_error(TdxError::Connection("读超时".into()), None);
        assert!(matches!(&combined, TdxError::Connection(msg) if msg == "读超时"));
    }

    #[test]
    fn select_best_host_picks_fastest() {
        let hosts = vec!["a".to_string(), "b".to_string()];
        let results = vec![("b".to_string(), 0.1), ("a".to_string(), 0.2)];
        assert_eq!(select_best_host(&hosts, &results).unwrap(), "b");
    }

    #[test]
    fn select_best_host_falls_back_to_first_candidate() {
        // 测速全失败时回退到第一个候选（与参考实现一致）。
        let hosts = vec!["a".to_string(), "b".to_string()];
        assert_eq!(select_best_host(&hosts, &[]).unwrap(), "a");
    }

    #[test]
    fn select_best_host_without_candidates_fails() {
        let err = select_best_host(&[], &[]).unwrap_err();
        assert!(matches!(&err, TdxError::Connection(msg) if msg == "没有候选节点"));
    }
}
