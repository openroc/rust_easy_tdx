//! 异步客户端（tokio）。
//!
//! 与同步客户端（[`super::TdxClient`] / [`super::mac::MacClient`] /
//! [`super::ex::ExTdxClient`]）**语义一致**：同样的候选节点、同样的退避重试、
//! 同样的断线重连与故障转移策略；区别只是底层 IO 由 tokio 驱动，不再为每次
//! 调用分配线程。
//!
//! 所有方法都是 `async fn`，必须在 tokio 运行时里 `await`。

use std::time::Duration;

use crate::commands::base::Command;
use crate::commands::ex::login::MacExLoginCmd;
use crate::config::{
    get_ex_hosts, get_known_hosts, get_mac_ex_hosts, get_mac_hosts, get_timeout, save_best_ex_host,
    save_best_host, save_best_mac_ex_host,
};
use crate::error::{Result, TdxError};
use crate::transport::async_conn::{ping_all, AsyncTdxConnection};
use crate::transport::async_ex::{
    ping_ex_all, AsyncExConnection, DEFAULT_EX_PORT, DEFAULT_EX_TIMEOUT,
};
use crate::transport::sync::DEFAULT_HEARTBEAT_INTERVAL;

use super::{combine_retry_error, probe_timeout, RETRY_DELAYS};

/// MAC 协议端口。
pub const MAC_PORT: u16 = 7709;

/// 异步行情客户端（A 股 / MAC 协议共用同一套传输层）。
///
/// MAC 模式只影响「候选节点来自哪份列表」：MAC 节点来自 `config::get_mac_hosts()`，
/// A 股节点来自 `config::get_known_hosts()`；请求帧本身由命令对象构造
/// （MAC 命令使用 MAC 的 10 字节头），传输层无需区分。
pub struct AsyncTdxClient {
    host: String,
    port: u16,
    timeout: f64,
    conn: Option<AsyncTdxConnection>,
    auto_reconnect: bool,
    heartbeat_interval: f64,
    known_hosts: Vec<String>,
    failover: bool,
    /// MAC 模式：候选节点取 MAC 节点列表。
    mac_mode: bool,
    /// 是否已经成功连接过一次。
    ///
    /// 故障转移只发生在**首次**连接（对应同步客户端构造期的故障转移）；
    /// 之后断开重连只连当前主机，避免用户不知情地被换到别的行情节点。
    connected_once: bool,
    /// 上次探测到的候选节点排名（按延迟升序）；断线重连时优先复用，
    /// 避免每轮重试都对全部节点重新做一遍完整握手（探测风暴）。
    candidate_cache: Vec<String>,
}

impl AsyncTdxClient {
    /// 连接指定服务器（立即建立连接），主节点不可达时自动回退到候选节点。
    pub async fn new(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true, false, DEFAULT_HEARTBEAT_INTERVAL).await
    }

    /// 连接指定 MAC 服务器（立即建立连接）。
    pub async fn new_mac(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true, true, DEFAULT_HEARTBEAT_INTERVAL).await
    }

    /// 连接指定服务器，且**不做**主机故障转移（计算节点用）。
    pub async fn strict(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(
            host,
            port,
            timeout,
            false,
            false,
            DEFAULT_HEARTBEAT_INTERVAL,
        )
        .await
    }

    /// 创建一个**尚未连接**的客户端（首次执行命令时才真正连网）。
    ///
    /// 异步客户端不能在构造阶段阻塞调用方（构造是同步函数），因此连接推迟到
    /// 第一次 `execute` / `ensure_connected`。
    pub fn unconnected(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        heartbeat_interval: f64,
        failover: bool,
        mac_mode: bool,
    ) -> Self {
        Self {
            host: host.to_string(),
            port,
            timeout,
            conn: None,
            auto_reconnect,
            heartbeat_interval,
            known_hosts: if failover {
                candidate_hosts(mac_mode)
            } else {
                Vec::new()
            },
            failover,
            mac_mode,
            connected_once: false,
            candidate_cache: Vec::new(),
        }
    }

    /// 连接并显式指定重连策略、心跳间隔与是否允许主机故障转移。
    pub async fn with_full_options(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        heartbeat_interval: f64,
        failover: bool,
    ) -> Result<Self> {
        let mut client =
            Self::build(host, port, timeout, failover, false, heartbeat_interval).await?;
        client.auto_reconnect = auto_reconnect;
        Ok(client)
    }

    /// 连接 MAC 服务器，并显式指定重连策略、心跳间隔与是否允许主机故障转移。
    pub async fn with_full_options_mac(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        heartbeat_interval: f64,
        failover: bool,
    ) -> Result<Self> {
        let mut client =
            Self::build(host, port, timeout, failover, true, heartbeat_interval).await?;
        client.auto_reconnect = auto_reconnect;
        Ok(client)
    }

    async fn build(
        host: &str,
        port: u16,
        timeout: f64,
        failover: bool,
        mac_mode: bool,
        heartbeat_interval: f64,
    ) -> Result<Self> {
        let known_hosts = if failover {
            candidate_hosts(mac_mode)
        } else {
            Vec::new()
        };
        let mut client = Self {
            host: host.to_string(),
            port,
            timeout,
            conn: None,
            auto_reconnect: true,
            heartbeat_interval,
            known_hosts: known_hosts.clone(),
            failover,
            mac_mode,
            connected_once: false,
            candidate_cache: Vec::new(),
        };
        if let Err(err) = client.connect().await {
            if !failover {
                return Err(err);
            }
            // 候选节点并行探测：串行尝试最坏要等 N × 超时。
            let mut last_err = err;
            for (candidate, _) in rank_candidates(&known_hosts, port, timeout, host).await {
                client.host = candidate;
                match client.connect().await {
                    Ok(()) => return Ok(client),
                    Err(e) => last_err = e,
                }
            }
            client.close().await;
            return Err(last_err);
        }
        Ok(client)
    }

    /// 测速所有候选节点，选取延迟最低者连接，并写入配置文件。
    pub async fn from_best_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_known_hosts);
        let results = ping_all(&hosts, crate::config::get_port(), get_timeout()).await;
        let Some((host, _)) = results.first() else {
            return Err(TdxError::Connection("没有可用的行情节点".to_string()));
        };
        // 保存失败必须让调用方知道（参考实现同样会抛错）。
        save_best_host(host).map_err(TdxError::Io)?;
        Self::new(host, crate::config::get_port(), get_timeout()).await
    }

    /// 测速所有候选 MAC 节点，选取延迟最低者连接，并写入配置文件。
    pub async fn from_best_mac_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_mac_hosts);
        let results = ping_all(&hosts, MAC_PORT, get_timeout()).await;
        let Some((host, _)) = results.first() else {
            return Err(TdxError::Connection("没有可用的 MAC 行情节点".to_string()));
        };
        save_best_host(host).map_err(TdxError::Io)?;
        Self::new_mac(host, MAC_PORT, get_timeout()).await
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

    /// 是否处于 MAC 模式。
    pub fn is_mac_mode(&self) -> bool {
        self.mac_mode
    }

    /// 当前是否持有可用连接。
    pub fn is_connected(&self) -> bool {
        self.conn
            .as_ref()
            .map(|c| c.is_connected())
            .unwrap_or(false)
    }

    /// 建立连接（已连接时先关闭旧连接）。
    pub async fn connect(&mut self) -> Result<()> {
        self.close().await;
        let mut conn = AsyncTdxConnection::connect(&self.host, self.port, self.timeout).await?;
        conn.start_heartbeat(self.heartbeat_interval);
        self.conn = Some(conn);
        self.connected_once = true;
        Ok(())
    }

    /// 关闭连接。
    pub async fn close(&mut self) {
        if let Some(mut conn) = self.conn.take() {
            conn.close().await;
        }
    }

    /// 启动心跳任务。
    pub fn start_heartbeat(&mut self) {
        if let Some(conn) = self.conn.as_mut() {
            if self.heartbeat_interval.is_finite() && self.heartbeat_interval > 0.0 {
                conn.start_heartbeat(self.heartbeat_interval);
            }
        }
    }

    /// 确保连接可用；首次连接时按候选节点做故障转移（与同步客户端构造时一致）。
    pub async fn ensure_connected(&mut self) -> Result<()> {
        if self.is_connected() {
            return Ok(());
        }
        // 只有**从未成功连接过**时才做故障转移（对应同步客户端构造期的行为）；
        // 否则断线重连只连当前主机，不会把用户悄悄换到别的行情节点。
        if self.conn.is_none() && !self.connected_once && self.failover {
            return self.connect_with_failover().await;
        }
        self.connect().await
    }

    /// 首次连接：主节点不可达时回退到候选节点列表。
    async fn connect_with_failover(&mut self) -> Result<()> {
        let original_host = self.host.clone();
        if let Err(err) = self.connect().await {
            if !self.failover {
                return Err(err);
            }
            let mut last_err = err;
            for (candidate, _) in
                rank_candidates(&self.known_hosts, self.port, self.timeout, &original_host).await
            {
                self.host = candidate;
                match self.connect().await {
                    Ok(()) => return Ok(()),
                    Err(e) => last_err = e,
                }
            }
            self.host = original_host;
            self.close().await;
            return Err(last_err);
        }
        Ok(())
    }

    /// 执行命令；断线时按退避序列自动重连并重试。
    pub async fn execute<C: Command>(&mut self, cmd: &C) -> Result<C::Response> {
        self.ensure_connected().await?;

        let result = match self.conn.as_ref() {
            Some(conn) => conn.execute(cmd).await,
            None => Err(TdxError::Connection("未连接".to_string())),
        };
        match result {
            Ok(value) => Ok(value),
            Err(err) => {
                if !self.auto_reconnect || !is_retryable(&err) {
                    // 连接已损坏时清理掉，避免下一次调用复用半死的连接。
                    if is_retryable(&err) {
                        self.close().await;
                    }
                    return Err(err);
                }
                self.retry_with_reconnect(cmd, err).await
            }
        }
    }

    /// 断线重连并重试命令。
    async fn retry_with_reconnect<C: Command>(
        &mut self,
        cmd: &C,
        first_err: TdxError,
    ) -> Result<C::Response> {
        let mut last_err = None;
        for delay in RETRY_DELAYS {
            tokio::time::sleep(Duration::from_secs_f64(delay)).await;
            self.close().await;
            if let Err(err) = self.reconnect().await {
                last_err = Some(err);
                continue;
            }
            let result = match self.conn.as_ref() {
                Some(conn) => conn.execute(cmd).await,
                None => Err(TdxError::Connection("未连接".to_string())),
            };
            match result {
                Ok(value) => return Ok(value),
                Err(err) => last_err = Some(err),
            }
        }
        // 全部重试失败：清理连接，交给调用方处理错误。
        // 首个错误（真实原因）与最后一次失败一起报出来。
        self.close().await;
        Err(combine_retry_error(first_err, last_err))
    }

    /// 重新建立连接：先试当前主机，失败则按候选排名连接其中可达的一个。
    async fn reconnect(&mut self) -> Result<()> {
        let original_host = self.host.clone();
        if let Err(err) = self.connect().await {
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
                .await
                .into_iter()
                .map(|(host, _)| host)
                .collect();
            }
            for candidate in candidates.iter() {
                self.host = candidate.clone();
                match self.connect().await {
                    Ok(()) => {
                        self.candidate_cache = candidates;
                        return Ok(());
                    }
                    Err(e) => last_err = e,
                }
            }
            // 缓存里的节点都连不上 → 重新探测一次（节点列表可能已经变化）。
            if !candidates.is_empty() {
                let fresh: Vec<String> = rank_candidates(
                    &self.known_hosts,
                    self.port,
                    probe_timeout(self.timeout),
                    &original_host,
                )
                .await
                .into_iter()
                .map(|(host, _)| host)
                .collect();
                for candidate in fresh.iter() {
                    if candidates.contains(candidate) {
                        continue;
                    }
                    self.host = candidate.clone();
                    match self.connect().await {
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
            self.close().await;
            return Err(last_err);
        }
        Ok(())
    }
}

/// 异步扩展行情客户端（端口 7727）。
///
/// 连接建立后必须先发一次登录命令（msg 0x2454），否则服务器除
/// `get_instrument_count` 外的命令一律不应答。
pub struct AsyncExClient {
    host: String,
    port: u16,
    timeout: f64,
    conn: Option<AsyncExConnection>,
    auto_reconnect: bool,
    known_hosts: Vec<String>,
    failover: bool,
    /// MAC EX 模式：请求首字节由 `0x1C` 改写为 `0x01`。
    mac_ex_mode: bool,
    /// 是否已经成功连接过一次（故障转移只发生在首次连接）。
    connected_once: bool,
    /// 上次探测到的候选节点排名（按延迟升序）。
    candidate_cache: Vec<String>,
}

impl AsyncExClient {
    /// 连接指定扩展行情服务器（立即建立连接）。
    pub async fn new(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true, false).await
    }

    /// 连接指定扩展行情服务器，且**不做**主机故障转移。
    pub async fn strict(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, false, false).await
    }

    /// 连接指定 MAC EX 服务器（立即建立连接）。
    pub async fn new_mac(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true, true).await
    }

    /// 连接指定 MAC EX 服务器，且**不做**主机故障转移。
    pub async fn strict_mac(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, false, true).await
    }

    /// 创建一个**尚未连接**的客户端（首次执行命令时才真正连网）。
    pub fn unconnected(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        failover: bool,
        mac_ex_mode: bool,
    ) -> Self {
        Self {
            host: host.to_string(),
            port,
            timeout,
            conn: None,
            auto_reconnect,
            known_hosts: if failover {
                ex_candidate_hosts(mac_ex_mode)
            } else {
                Vec::new()
            },
            failover,
            mac_ex_mode,
            connected_once: false,
            candidate_cache: Vec::new(),
        }
    }

    /// 连接并显式指定重连策略与是否允许主机故障转移。
    pub async fn with_full_options(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        failover: bool,
    ) -> Result<Self> {
        let mut client = Self::build(host, port, timeout, failover, false).await?;
        client.auto_reconnect = auto_reconnect;
        Ok(client)
    }

    /// 连接 MAC EX 服务器，并显式指定重连策略与是否允许主机故障转移。
    pub async fn with_full_options_mac(
        host: &str,
        port: u16,
        timeout: f64,
        auto_reconnect: bool,
        failover: bool,
    ) -> Result<Self> {
        let mut client = Self::build(host, port, timeout, failover, true).await?;
        client.auto_reconnect = auto_reconnect;
        Ok(client)
    }

    async fn build(
        host: &str,
        port: u16,
        timeout: f64,
        failover: bool,
        mac_ex_mode: bool,
    ) -> Result<Self> {
        let known_hosts = if failover {
            ex_candidate_hosts(mac_ex_mode)
        } else {
            Vec::new()
        };
        let mut client = Self {
            host: host.to_string(),
            port,
            timeout,
            conn: None,
            auto_reconnect: true,
            known_hosts: known_hosts.clone(),
            failover,
            mac_ex_mode,
            connected_once: false,
            candidate_cache: Vec::new(),
        };
        if let Err(err) = client.connect().await {
            if !failover {
                return Err(err);
            }
            let mut last_err = err;
            for (candidate, _) in rank_ex_candidates(&known_hosts, port, timeout, host).await {
                client.host = candidate;
                match client.connect().await {
                    Ok(()) => return Ok(client),
                    Err(e) => last_err = e,
                }
            }
            client.close().await;
            return Err(last_err);
        }
        Ok(client)
    }

    /// 测速所有候选扩展行情节点，选取延迟最低者连接，并写入配置文件。
    pub async fn from_best_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_ex_hosts);
        let results = ping_ex_all(Some(&hosts), DEFAULT_EX_PORT, DEFAULT_EX_TIMEOUT).await;
        let Some((host, _)) = results.first() else {
            return Err(TdxError::Connection("没有可用的扩展行情节点".to_string()));
        };
        save_best_ex_host(host).map_err(TdxError::Io)?;
        Self::new(host, DEFAULT_EX_PORT, get_timeout()).await
    }

    /// 测速所有候选 MAC EX 节点，选取延迟最低者连接，并写入配置文件。
    pub async fn from_best_mac_host(hosts: Option<Vec<String>>) -> Result<Self> {
        let hosts = hosts.unwrap_or_else(get_mac_ex_hosts);
        let results = ping_ex_all(Some(&hosts), DEFAULT_EX_PORT, DEFAULT_EX_TIMEOUT).await;
        let Some((host, _)) = results.first() else {
            return Err(TdxError::Connection("没有可用的 MAC EX 节点".to_string()));
        };
        save_best_mac_ex_host(host).map_err(TdxError::Io)?;
        Self::new_mac(host, DEFAULT_EX_PORT, get_timeout()).await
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

    /// 是否处于 MAC EX 模式。
    pub fn is_mac_ex_mode(&self) -> bool {
        self.mac_ex_mode
    }

    /// 当前是否持有可用连接。
    pub fn is_connected(&self) -> bool {
        self.conn
            .as_ref()
            .map(|c| c.is_connected())
            .unwrap_or(false)
    }

    /// 建立连接（已连接时先关闭旧连接），连接后立即登录一次。
    pub async fn connect(&mut self) -> Result<()> {
        self.close().await;
        let conn = if self.mac_ex_mode {
            AsyncExConnection::connect_mac(&self.host, self.port, self.timeout).await?
        } else {
            AsyncExConnection::connect(&self.host, self.port, self.timeout).await?
        };
        conn.execute(&MacExLoginCmd)
            .await
            .map_err(|err| TdxError::Connection(format!("扩展行情登录失败: {err}")))?;
        self.conn = Some(conn);
        self.connected_once = true;
        Ok(())
    }

    /// 关闭连接。
    pub async fn close(&mut self) {
        if let Some(mut conn) = self.conn.take() {
            conn.close().await;
        }
    }

    /// 确保连接可用；首次连接时按候选节点做故障转移（与同步客户端构造时一致）。
    pub async fn ensure_connected(&mut self) -> Result<()> {
        if self.is_connected() {
            return Ok(());
        }
        // 只有**从未成功连接过**时才做故障转移（对应同步客户端构造期的行为）；
        // 否则断线重连只连当前主机，不会把用户悄悄换到别的行情节点。
        if self.conn.is_none() && !self.connected_once && self.failover {
            return self.connect_with_failover().await;
        }
        self.connect().await
    }

    /// 首次连接：主节点不可达时回退到候选节点列表。
    async fn connect_with_failover(&mut self) -> Result<()> {
        let original_host = self.host.clone();
        if let Err(err) = self.connect().await {
            if !self.failover {
                return Err(err);
            }
            let mut last_err = err;
            for (candidate, _) in
                rank_ex_candidates(&self.known_hosts, self.port, self.timeout, &original_host).await
            {
                self.host = candidate;
                match self.connect().await {
                    Ok(()) => return Ok(()),
                    Err(e) => last_err = e,
                }
            }
            self.host = original_host;
            self.close().await;
            return Err(last_err);
        }
        Ok(())
    }

    /// 执行命令；断线时按退避序列自动重连并重试。
    pub async fn execute<C: Command>(&mut self, cmd: &C) -> Result<C::Response> {
        self.ensure_connected().await?;

        let result = match self.conn.as_ref() {
            Some(conn) => conn.execute(cmd).await,
            None => Err(TdxError::Connection("未连接".to_string())),
        };
        match result {
            Ok(value) => Ok(value),
            Err(err) => {
                if !self.auto_reconnect || !is_retryable(&err) {
                    if is_retryable(&err) {
                        self.close().await;
                    }
                    return Err(err);
                }
                self.retry_with_reconnect(cmd, err).await
            }
        }
    }

    /// 断线重连并重试命令。
    async fn retry_with_reconnect<C: Command>(
        &mut self,
        cmd: &C,
        first_err: TdxError,
    ) -> Result<C::Response> {
        let mut last_err = None;
        for delay in RETRY_DELAYS {
            tokio::time::sleep(Duration::from_secs_f64(delay)).await;
            self.close().await;
            if let Err(err) = self.reconnect().await {
                last_err = Some(err);
                continue;
            }
            let result = match self.conn.as_ref() {
                Some(conn) => conn.execute(cmd).await,
                None => Err(TdxError::Connection("未连接".to_string())),
            };
            match result {
                Ok(value) => return Ok(value),
                Err(err) => last_err = Some(err),
            }
        }
        self.close().await;
        Err(combine_retry_error(first_err, last_err))
    }

    /// 重新建立连接：先试当前主机，失败则按候选排名连接其中可达的一个。
    async fn reconnect(&mut self) -> Result<()> {
        let original_host = self.host.clone();
        if let Err(err) = self.connect().await {
            if !self.failover {
                return Err(err);
            }
            let mut last_err = err;
            let mut candidates = std::mem::take(&mut self.candidate_cache);
            if candidates.is_empty() {
                candidates = rank_ex_candidates(
                    &self.known_hosts,
                    self.port,
                    probe_timeout(self.timeout),
                    &original_host,
                )
                .await
                .into_iter()
                .map(|(host, _)| host)
                .collect();
            }
            for candidate in candidates.iter() {
                self.host = candidate.clone();
                match self.connect().await {
                    Ok(()) => {
                        self.candidate_cache = candidates;
                        return Ok(());
                    }
                    Err(e) => last_err = e,
                }
            }
            if !candidates.is_empty() {
                let fresh: Vec<String> = rank_ex_candidates(
                    &self.known_hosts,
                    self.port,
                    probe_timeout(self.timeout),
                    &original_host,
                )
                .await
                .into_iter()
                .map(|(host, _)| host)
                .collect();
                for candidate in fresh.iter() {
                    if candidates.contains(candidate) {
                        continue;
                    }
                    self.host = candidate.clone();
                    match self.connect().await {
                        Ok(()) => {
                            self.candidate_cache = fresh;
                            return Ok(());
                        }
                        Err(e) => last_err = e,
                    }
                }
            }
            self.host = original_host;
            self.close().await;
            return Err(last_err);
        }
        Ok(())
    }
}

/// 并行探测候选节点，按延迟升序返回（排除 `exclude` 指定的主机）。
async fn rank_candidates(
    hosts: &[String],
    port: u16,
    timeout: f64,
    exclude: &str,
) -> Vec<(String, f64)> {
    let candidates: Vec<String> = hosts
        .iter()
        .filter(|h| h.as_str() != exclude)
        .cloned()
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    ping_all(&candidates, port, timeout).await
}

/// EX 协议专用的候选节点探测。
///
/// 必须用 EX 查询握手探测：扩展行情服务器不认 A 股的 setup 握手，用错协议
/// 会把所有候选节点都探测成「不可用」，导致故障转移完全失效。
async fn rank_ex_candidates(
    hosts: &[String],
    port: u16,
    timeout: f64,
    exclude: &str,
) -> Vec<(String, f64)> {
    let candidates: Vec<String> = hosts
        .iter()
        .filter(|h| h.as_str() != exclude)
        .cloned()
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    ping_ex_all(Some(&candidates), port, timeout).await
}

/// 候选节点列表（按协议模式选择）。
fn candidate_hosts(mac_mode: bool) -> Vec<String> {
    if mac_mode {
        get_mac_hosts()
    } else {
        get_known_hosts()
    }
}

/// 是否属于"连接类"错误（值得重试）。
fn is_retryable(err: &TdxError) -> bool {
    matches!(err, TdxError::Connection(_) | TdxError::Io(_))
}

/// 扩展行情候选节点列表（按协议模式选择）。
fn ex_candidate_hosts(mac_ex_mode: bool) -> Vec<String> {
    if mac_ex_mode {
        get_mac_ex_hosts()
    } else {
        get_ex_hosts()
    }
}
