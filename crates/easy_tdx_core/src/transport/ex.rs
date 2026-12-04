//! 扩展行情同步 TCP 连接（端口 7727）。
//!
//! 与 A 股协议的唯一区别是：**扩展行情服务器不需要 setup 握手**，连接建立后即可
//! 直接发送业务命令。

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use crate::codec::frame::{decompress_body, parse_header, HEADER_SIZE};
use crate::commands::base::Command;
use crate::commands::ex::instrument_count::GetExInstrumentCountCmd;
use crate::config::{get_best_ex_host, get_ex_hosts};
use crate::error::{Result, TdxError};

use super::timeout_duration;

/// 扩展行情默认端口。
pub const DEFAULT_EX_PORT: u16 = 7727;
/// 扩展行情默认超时（秒）。
pub const DEFAULT_EX_TIMEOUT: f64 = 15.0;

/// MAC EX 服务器要求的帧头标志位。
const MAC_EX_HEAD_FLAG: u8 = 0x01;
/// 普通 EX 命令的帧头标志位。
const NORMAL_HEAD_FLAG: u8 = 0x1c;

/// 扩展行情同步 TCP 连接。
///
/// `mac_ex_mode` 为 `true` 时，会把请求首字节从 `0x1C` 改写为 `0x01`，
/// 以兼容 MAC EX 服务器（与 Python 参考实现一致）。
pub struct ExConnection {
    stream: Option<Arc<Mutex<TcpStream>>>,
    host: String,
    port: u16,
    timeout: f64,
    mac_ex_mode: bool,
    /// 连接是否已损坏（发生 IO 错误）。
    broken: Arc<AtomicBool>,
}

impl ExConnection {
    /// 连接扩展行情服务器（普通 EX 协议）。
    pub fn connect(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, false)
    }

    /// 连接扩展行情服务器（MAC EX 协议：首字节改写为 `0x01`）。
    pub fn connect_mac(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true)
    }

    fn build(host: &str, port: u16, timeout: f64, mac_ex_mode: bool) -> Result<Self> {
        let timeout_duration = timeout_duration(timeout)?;
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| TdxError::Connection(format!("无法解析主机 {host}:{port}: {e}")))?
            .next()
            .ok_or_else(|| TdxError::Connection(format!("无法解析主机 {host}:{port}")))?;
        let stream = TcpStream::connect_timeout(&addr, timeout_duration)
            .map_err(|e| TdxError::Connection(format!("无法连接 {host}:{port}: {e}")))?;
        stream.set_read_timeout(Some(timeout_duration))?;
        stream.set_write_timeout(Some(timeout_duration))?;
        // TCP_NODELAY 只是传输优化，失败不影响协议正确性，
        // 但需要可见（不用 `.ok()` 静默吞掉）。
        if let Err(err) = stream.set_nodelay(true) {
            eprintln!("[easy_tdx] 设置 TCP_NODELAY 失败（不影响协议正确性）: {err}");
        }

        Ok(Self {
            stream: Some(Arc::new(Mutex::new(stream))),
            host: host.to_string(),
            port,
            timeout,
            mac_ex_mode,
            broken: Arc::new(AtomicBool::new(false)),
        })
    }

    /// 用默认配置连接（最佳扩展行情主机 / 默认端口 / 默认超时）。
    pub fn connect_default() -> Result<Self> {
        Self::connect(&get_best_ex_host(), DEFAULT_EX_PORT, DEFAULT_EX_TIMEOUT)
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

    /// 连接是否仍然可用（发生过 IO 错误后返回 false）。
    pub fn is_connected(&self) -> bool {
        self.stream.is_some() && !self.broken.load(Ordering::Relaxed)
    }

    /// 标记连接已损坏。
    fn mark_broken(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    /// 把 socket IO 错误转换为连接类错误，并标记连接已损坏。
    fn io_error(&self, e: std::io::Error) -> TdxError {
        self.mark_broken();
        io_to_connection(e)
    }

    fn stream(&self) -> Result<&Arc<Mutex<TcpStream>>> {
        self.stream
            .as_ref()
            .ok_or_else(|| TdxError::Connection("连接已关闭".to_string()))
    }

    /// 执行一条命令：发送请求，读取响应并解析。
    pub fn execute<C: Command>(&self, cmd: &C) -> Result<C::Response> {
        // 连接已损坏时立即失败，不要往死 socket 上写（白等一个完整超时）。
        if self.broken.load(Ordering::Relaxed) {
            return Err(TdxError::Connection("连接已损坏，请重连".to_string()));
        }
        // 发包前先校验参数，避免把非法请求写进 socket。
        cmd.validate()?;
        let mut request = cmd.build_request();
        if self.mac_ex_mode && !request.is_empty() && request[0] == NORMAL_HEAD_FLAG {
            request[0] = MAC_EX_HEAD_FLAG;
        }
        let mut stream = self
            .stream()?
            .lock()
            .map_err(|_| TdxError::Connection("连接锁已损坏".to_string()))?;
        stream.write_all(&request).map_err(|e| self.io_error(e))?;
        stream.flush().map_err(|e| self.io_error(e))?;

        let mut header_buf = [0u8; HEADER_SIZE];
        stream
            .read_exact(&mut header_buf)
            .map_err(|e| self.io_error(e))?;
        let header = parse_header(&header_buf)?;
        let mut raw_body = vec![0u8; header.zipsize as usize];
        stream
            .read_exact(&mut raw_body)
            .map_err(|e| self.io_error(e))?;
        let body = decompress_body(header, &raw_body)?;
        cmd.parse_response(&body)
    }

    /// 关闭连接。
    pub fn close(&mut self) {
        self.mark_broken();
        // 释放最后一个 Arc 引用即关闭 socket。
        self.stream = None;
    }
}

/// 把 socket IO 错误转换为连接类错误。
fn io_to_connection(e: std::io::Error) -> TdxError {
    TdxError::Connection(format!("通信错误: {e}"))
}

/// 测量连接到扩展行情服务器并完成一次查询所需的时间（秒）；失败返回 `None`。
pub fn ping_ex_host(host: &str, port: u16, timeout: f64) -> Option<f64> {
    let started = Instant::now();
    let timeout_duration = timeout_duration(timeout).ok()?;
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout_duration).ok()?;
    stream.set_read_timeout(Some(timeout_duration)).ok()?;
    stream.set_write_timeout(Some(timeout_duration)).ok()?;

    let request = GetExInstrumentCountCmd.build_request();
    stream.write_all(&request).ok()?;
    stream.flush().ok()?;

    let mut header_buf = [0u8; HEADER_SIZE];
    stream.read_exact(&mut header_buf).ok()?;
    let header = parse_header(&header_buf).ok()?;
    if header.zipsize > 0 {
        let mut body = vec![0u8; header.zipsize as usize];
        stream.read_exact(&mut body).ok()?;
    }
    Some(started.elapsed().as_secs_f64())
}

/// 并发测量多台扩展行情服务器延迟，按延迟升序返回 `(host, latency)` 列表。
pub fn ping_ex_all(hosts: Option<&[String]>, port: u16, timeout: f64) -> Vec<(String, f64)> {
    let default_hosts;
    let hosts: &[String] = match hosts {
        Some(list) => list,
        None => {
            default_hosts = get_ex_hosts();
            &default_hosts
        }
    };
    let mut results: Vec<(String, f64)> = thread::scope(|scope| {
        let handles: Vec<_> = hosts
            .iter()
            .map(|host| {
                scope.spawn(move || ping_ex_host(host, port, timeout).map(|t| (host.clone(), t)))
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    });
    results.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_matches_python() {
        assert_eq!(DEFAULT_EX_PORT, 7727);
    }

    #[test]
    fn ping_invalid_host_is_none() {
        assert!(ping_ex_host("127.0.0.1", 1, 0.2).is_none());
    }

    #[test]
    fn ping_all_on_empty_list() {
        assert!(ping_ex_all(Some(&[]), DEFAULT_EX_PORT, 0.2).is_empty());
    }
}
