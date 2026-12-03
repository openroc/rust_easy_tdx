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
use crate::config::{get_mac_hosts, get_timeout};
use crate::error::{Result, TdxError};
use crate::transport::sync::{ping_all, TdxConnection};

use super::RETRY_DELAYS;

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
        match TdxConnection::connect(host, port, timeout) {
            Ok(conn) => Ok(Self {
                host: host.to_string(),
                port,
                timeout,
                conn: Some(conn),
                auto_reconnect: true,
                heartbeat_interval: 0.0,
                known_hosts,
                failover,
            }),
            Err(err) => {
                if !failover {
                    return Err(err);
                }
                for candidate in &known_hosts {
                    if candidate == host {
                        continue;
                    }
                    if let Ok(conn) = TdxConnection::connect(candidate, port, timeout) {
                        return Ok(Self {
                            host: candidate.clone(),
                            port,
                            timeout,
                            conn: Some(conn),
                            auto_reconnect: true,
                            heartbeat_interval: 0.0,
                            known_hosts,
                            failover,
                        });
                    }
                }
                Err(err)
            }
        }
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

    /// 测速所有候选 MAC 节点，选取延迟最低者连接。
    pub fn from_best_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_mac_hosts);
        let timeout = get_timeout();
        let results = ping_all(&hosts, MAC_PORT, timeout);
        let Some((host, _)) = results.first() else {
            return Err(TdxError::Connection("没有可用的 MAC 节点".to_string()));
        };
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
        if self.heartbeat_interval > 0.0 {
            conn.start_heartbeat(self.heartbeat_interval);
        }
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
    pub fn start_heartbeat(&mut self) {
        if self.heartbeat_interval <= 0.0 {
            return;
        }
        if let Some(conn) = self.conn.as_mut() {
            conn.start_heartbeat(self.heartbeat_interval);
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

        let result = self.conn.as_ref().expect("刚完成连接").execute(cmd);
        match result {
            Ok(value) => Ok(value),
            Err(err) => {
                if !self.auto_reconnect || !is_retryable(&err) {
                    return Err(err);
                }
                self.retry_with_reconnect(cmd)
            }
        }
    }

    /// 断线重连并重试命令。
    fn retry_with_reconnect<C: Command>(&mut self, cmd: &C) -> Result<C::Response> {
        let mut last_err = None;
        for delay in RETRY_DELAYS {
            thread::sleep(Duration::from_secs_f64(delay));
            self.close();
            if let Err(err) = self.reconnect() {
                last_err = Some(err);
                continue;
            }
            let result = self.conn.as_ref().expect("刚完成连接").execute(cmd);
            match result {
                Ok(value) => return Ok(value),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err.unwrap_or_else(|| TdxError::Connection("重连失败".to_string())))
    }

    /// 重新建立连接：先试当前主机，失败则轮换候选主机。
    fn reconnect(&mut self) -> Result<()> {
        if let Err(err) = self.connect() {
            if !self.failover {
                return Err(err);
            }
            for host in self.known_hosts.clone() {
                if host == self.host {
                    continue;
                }
                self.host = host.clone();
                if self.connect().is_ok() {
                    return Ok(());
                }
            }
            return Err(err);
        }
        Ok(())
    }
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
