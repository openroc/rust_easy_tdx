//! MAC 协议同步客户端。
//!
//! 与标准 `TdxClient` 的区别：
//!   * 候选节点来自 `config::get_mac_hosts()`；
//!   * 端口固定为 7709；
//!   * 请求帧使用 MAC 的 10 字节头（见 `crate::codec::mac_frame`），
//!     响应仍复用标准 16 字节帧头。

use std::thread;
use std::time::Duration;

use crate::commands::base::Command;
use crate::config::{get_mac_hosts, get_timeout, save_best_host};
use crate::error::{Result, TdxError};
use crate::transport::sync::{ping_all, TdxConnection, DEFAULT_HEARTBEAT_INTERVAL};

use super::{probe_timeout, RETRY_DELAYS};

/// MAC 协议端口。
pub const MAC_PORT: u16 = 7709;

/// MAC 协议同步客户端：封装连接生命周期与断线重连。
pub struct MacClient {
    host: String,
    port: u16,
    timeout: f64,
    conn: Option<TdxConnection>,
    auto_reconnect: bool,
    heartbeat_interval: f64,
    known_hosts: Vec<String>,
    failover: bool,
    /// 上次探测到的候选节点排名（按延迟升序）；断线重连时优先复用，
    /// 避免每轮重试都对全部节点重新做一遍完整握手（探测风暴）。
    candidate_cache: Vec<String>,
}

impl MacClient {
    /// 连接指定 MAC 服务器（立即建立连接）。
    ///
    /// 主节点不可达时自动回退到 `config::get_mac_hosts()` 中的其它节点。
    pub fn new(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true)
    }

    /// 连接指定 MAC 服务器，且**不做**主机故障转移。
    pub fn strict(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, false)
    }

    fn build(host: &str, port: u16, timeout: f64, failover: bool) -> Result<Self> {
        let known_hosts = if failover {
            get_mac_hosts()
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
            // 候选节点并行探测：串行尝试最坏要等 N × 超时。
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

    /// 用默认配置连接（`config::get_mac_hosts()` 首个节点 / 端口 7709 / 默认超时）。
    pub fn connect_default() -> Result<Self> {
        let hosts = get_mac_hosts();
        let host = hosts
            .first()
            .cloned()
            .unwrap_or_else(|| crate::config::FALLBACK_MAC_HOSTS[0].to_string());
        Self::new(&host, MAC_PORT, get_timeout())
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

    /// 测速所有候选 MAC 节点，选取延迟最低者连接，并写入配置文件。
    pub fn from_best_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_mac_hosts);
        let timeout = get_timeout();
        let results = ping_all(&hosts, MAC_PORT, timeout);
        let Some((host, _)) = results.first() else {
            return Err(TdxError::Connection("没有可用的 MAC 节点".to_string()));
        };
        // 保存失败必须让调用方知道（参考实现同样会抛错），不能只打印警告。
        save_best_host(host).map_err(TdxError::Io)?;
        Self::new(host, MAC_PORT, timeout)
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
        Err(super::combine_retry_error(first_err, last_err))
    }

    /// 重新建立连接：先试当前主机，失败则按候选排名连接其中可达的一个。
    ///
    /// 候选排名会被缓存并复用：每轮重试都重新探测全部节点会形成「探测风暴」。
    /// 缓存里的节点全部连不上时才重新探测一次。
    ///
    /// 全部候选都失败时恢复原主机，并返回**最后一个**错误。
    fn reconnect(&mut self) -> Result<()> {
        let original_host = self.host.clone();
        if let Err(err) = self.connect() {
            if !self.failover {
                return Err(err);
            }
            let mut last_err = err;
            // 探测用实际端口（自定义端口时不能一律用 MAC_PORT）。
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
            // 缓存里的节点都连不上 → 重新探测一次。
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
            self.host = original_host;
            self.close();
            return Err(last_err);
        }
        Ok(())
    }
}

/// 并行探测候选节点，按延迟升序返回（排除 `exclude` 指定的主机）。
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_port_is_7709() {
        assert_eq!(MAC_PORT, 7709);
    }

    #[test]
    fn connection_errors_are_retryable() {
        assert!(is_retryable(&TdxError::Connection("x".into())));
        assert!(is_retryable(&TdxError::Io(std::io::Error::other("x"))));
        assert!(!is_retryable(&TdxError::Decode("x".into())));
    }
}
