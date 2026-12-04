use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::codec::frame::{decompress_body, parse_header, HEADER_SIZE};
use crate::commands::base::Command;
use crate::commands::setup::{SETUP_CMD3, SETUP_COMMANDS};
use crate::config::{get_best_host, get_port, get_timeout};
use crate::error::{Result, TdxError};

use super::timeout_duration;

/// 心跳默认间隔（秒）。
pub const DEFAULT_HEARTBEAT_INTERVAL: f64 = 15.0;
/// 心跳读取响应的超时上限（秒）。
///
/// 心跳线程持有连接锁，若服务器不回应心跳包，读取会持续到超时。
/// 这里限制为 5 秒，避免用户命令被无意阻塞过长时间。
const HEARTBEAT_READ_TIMEOUT_CAP: f64 = 5.0;

/// 连续心跳达到该次数后主动断开连接，交由上层重连。
///
/// 与 Python 参考实现一致：`_MAX_CONSECUTIVE_HEARTBEATS = 20`，在连续发送 20 次保活包后关闭 socket，让下一次命令走「断线重连」路径。
const MAX_CONSECUTIVE_HEARTBEATS: u32 = 20;

/// 同步 TCP 连接。
///
/// 底层 socket 以 `Arc<Mutex<_>>` 共享，使心跳线程与命令执行线程可以安全地
/// 交替使用同一条连接（与原 Python 实现用 `threading.Lock` 的做法一致）。
pub struct TdxConnection {
    stream: Option<Arc<Mutex<TcpStream>>>,
    host: String,
    port: u16,
    timeout: f64,
    /// 最近一次命令执行时间（毫秒，自进程启动），心跳据此判断连接是否空闲。
    last_active: Arc<AtomicU64>,
    /// 连接是否已损坏（发生 IO 错误 / 心跳失败）。
    ///
    /// 一旦置位，`is_connected()` 立即返回 false，上层会重建连接；这与 Python
    /// 参考实现在心跳失败时 `sock.close()` + `self._sock = None` 的行为一致。
    broken: Arc<AtomicBool>,
    heartbeat_stop: Option<Arc<AtomicBool>>,
    heartbeat_thread: Option<JoinHandle<()>>,
}

impl TdxConnection {
    /// 连接服务器并完成握手（发送 setup 命令）。
    pub fn connect(host: &str, port: u16, timeout: f64) -> Result<Self> {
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

        let conn = Self {
            stream: Some(Arc::new(Mutex::new(stream))),
            host: host.to_string(),
            port,
            timeout,
            last_active: Arc::new(AtomicU64::new(now_millis())),
            broken: Arc::new(AtomicBool::new(false)),
            heartbeat_stop: None,
            heartbeat_thread: None,
        };
        conn.send_setup()?;
        Ok(conn)
    }

    /// 用默认配置连接（最佳主机 / 默认端口 / 默认超时）。
    pub fn connect_default() -> Result<Self> {
        Self::connect(&get_best_host(), get_port(), get_timeout())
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

    /// 连接是否仍然可用。
    ///
    /// 发生过 IO 错误或心跳失败后返回 false（连接已损坏，需要重建）。
    pub fn is_connected(&self) -> bool {
        self.stream.is_some() && !self.broken.load(Ordering::Relaxed)
    }

    /// 标记连接已损坏（后续 `is_connected()` 返回 false）。
    fn mark_broken(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    fn stream(&self) -> Result<&Arc<Mutex<TcpStream>>> {
        self.stream
            .as_ref()
            .ok_or_else(|| TdxError::Connection("连接已关闭".to_string()))
    }

    /// 发送 setup 命令并丢弃响应。
    ///
    /// 部分服务器对握手命令根本不返回内容；此时第一次读取会等到读超时。
    /// 一旦确认服务器不回应握手，后续的 setup 命令就不再尝试读取，
    /// 避免把最坏耗时从「N × 超时」压缩到「1 × 超时」，也避免迟到的响应
    /// 留在流里造成后续命令错位。
    fn send_setup(&self) -> Result<()> {
        let mut server_answers = true;
        for cmd in SETUP_COMMANDS {
            self.write_all(cmd)?;
            if server_answers {
                server_answers = self.try_read_frame().is_some();
            }
        }
        if crate::config::use_setup_cmd3() {
            self.write_all(SETUP_CMD3)?;
            if server_answers {
                let _ = self.try_read_frame();
            }
        }
        Ok(())
    }

    /// 读取一帧响应；发生 IO 错误时返回 `None` 且**不**把连接标记为损坏。
    ///
    /// 握手阶段专用：部分服务器对 setup 命令根本不返回内容，读超时属于正常现象，
    /// 不能因此判定连接已损坏（否则每次命令都会触发重连）。
    fn try_read_frame(&self) -> Option<Vec<u8>> {
        let mut stream = self.stream().ok()?.lock().ok()?;
        let mut header_buf = [0u8; HEADER_SIZE];
        stream.read_exact(&mut header_buf).ok()?;
        let header = parse_header(&header_buf).ok()?;
        let mut raw_body = vec![0u8; header.zipsize as usize];
        stream.read_exact(&mut raw_body).ok()?;
        decompress_body(header, &raw_body).ok()
    }

    fn write_all(&self, data: &[u8]) -> Result<()> {
        let mut stream = self
            .stream()?
            .lock()
            .map_err(|_| TdxError::Connection("连接锁已损坏".to_string()))?;
        stream.write_all(data).map_err(|e| self.io_error(e))?;
        stream.flush().map_err(|e| self.io_error(e))?;
        Ok(())
    }

    /// 执行一条命令：发送请求，读取响应并解析。
    pub fn execute<C: Command>(&self, cmd: &C) -> Result<C::Response> {
        // 发包前先校验参数，避免把非法请求写进 socket。
        cmd.validate()?;
        let request = cmd.build_request();
        self.last_active.store(now_millis(), Ordering::Relaxed);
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

    /// 把 socket IO 错误转换为连接类错误，并标记连接已损坏。
    fn io_error(&self, e: std::io::Error) -> TdxError {
        self.mark_broken();
        io_to_connection(e)
    }

    /// 关闭连接（并停止心跳线程）。
    pub fn close(&mut self) {
        self.stop_heartbeat();
        self.mark_broken();
        // 释放最后一个 Arc 引用即关闭 socket。
        self.stream = None;
    }

    /// 启动心跳线程：定期发送 setup 包保活（空闲时才会发）。
    pub fn start_heartbeat(&mut self, interval: f64) {
        if !interval.is_finite() || interval <= 0.0 {
            return;
        }
        self.stop_heartbeat();

        let Some(stream) = self.stream.clone() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let last_active = Arc::clone(&self.last_active);
        let broken = Arc::clone(&self.broken);
        let interval = match timeout_duration(interval) {
            Ok(d) => d,
            Err(_) => return,
        };
        let idle_ms = interval.as_millis() as u64;
        // 心跳的读取使用较短的超时，避免无响应的服务器把用户的命令阻塞
        // 整个 timeout（心跳线程持有连接锁）。
        let heartbeat_read_timeout =
            match timeout_duration(self.timeout.min(HEARTBEAT_READ_TIMEOUT_CAP)) {
                Ok(d) => d,
                Err(_) => return,
            };
        let socket_timeout = match timeout_duration(self.timeout) {
            Ok(d) => d,
            Err(_) => return,
        };

        let handle = thread::spawn(move || {
            let mut consecutive: u32 = 0;
            while !stop_flag.load(Ordering::Relaxed) {
                if !sleep_interruptible(interval, &stop_flag) {
                    break;
                }
                // 连接不空闲（刚执行过命令）时无需保活。
                if now_millis().saturating_sub(last_active.load(Ordering::Relaxed)) <= idle_ms {
                    consecutive = 0;
                    continue;
                }
                let Ok(mut guard) = stream.lock() else {
                    broken.store(true, Ordering::Relaxed);
                    return;
                };
                if guard.write_all(SETUP_COMMANDS[0]).is_err() {
                    broken.store(true, Ordering::Relaxed);
                    break;
                }
                // 临时放短超时，读完后再恢复原值。
                let _ = guard.set_read_timeout(Some(heartbeat_read_timeout));
                let mut header_buf = [0u8; HEADER_SIZE];
                let header_result = guard.read_exact(&mut header_buf).map_err(|_| ());
                let header = match header_result {
                    Ok(()) => parse_header(&header_buf),
                    Err(()) => Err(TdxError::Connection("heartbeat read".to_string())),
                };
                let _ = guard.set_read_timeout(Some(socket_timeout));
                let header = match header {
                    Ok(h) => h,
                    Err(_) => {
                        broken.store(true, Ordering::Relaxed);
                        break;
                    }
                };
                if header.zipsize > 0 {
                    let mut body = vec![0u8; header.zipsize as usize];
                    let _ = guard.set_read_timeout(Some(heartbeat_read_timeout));
                    let read_result = guard.read_exact(&mut body).map_err(|_| ());
                    let _ = guard.set_read_timeout(Some(socket_timeout));
                    if read_result.is_err() {
                        broken.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                consecutive += 1;
                if consecutive >= MAX_CONSECUTIVE_HEARTBEATS {
                    // 与 Python 参考实现一致：连续保活达到上限后主动断开连接，
                    // 让下一次命令走「断线重连」路径（连接已被服务器悄悄丢弃时尤其重要）。
                    broken.store(true, Ordering::Relaxed);
                    break;
                }
            }
        });

        self.heartbeat_stop = Some(stop);
        self.heartbeat_thread = Some(handle);
    }

    /// 停止心跳线程。
    pub fn stop_heartbeat(&mut self) {
        if let Some(stop) = self.heartbeat_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(handle) = self.heartbeat_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TdxConnection {
    fn drop(&mut self) {
        self.stop_heartbeat();
    }
}

/// 进程启动以来的毫秒数（用于心跳的空闲判断）。
fn now_millis() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_millis() as u64
}

/// 把 socket IO 错误转换为连接类错误（与原实现的"通信错误"语义一致）。
fn io_to_connection(e: std::io::Error) -> TdxError {
    TdxError::Connection(format!("通信错误: {e}"))
}

/// 睡眠指定时长；收到停止信号时提前返回 false。
fn sleep_interruptible(total: Duration, stop: &AtomicBool) -> bool {
    const STEP: Duration = Duration::from_millis(100);
    let mut waited = Duration::ZERO;
    while waited < total {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let remaining = total - waited;
        thread::sleep(remaining.min(STEP));
        waited += STEP.min(remaining);
    }
    !stop.load(Ordering::Relaxed)
}

/// 测量连接到指定服务器并完成握手所需的时间（秒）；失败返回 `None`。
pub fn ping_host(host: &str, port: u16, timeout: f64) -> Option<f64> {
    let started = Instant::now();
    match TdxConnection::connect(host, port, timeout) {
        Ok(mut conn) => {
            conn.close();
            Some(started.elapsed().as_secs_f64())
        }
        Err(_) => None,
    }
}

/// 并发测量多台服务器延迟，按延迟升序返回 `(host, latency)` 列表。
pub fn ping_all(hosts: &[String], port: u16, timeout: f64) -> Vec<(String, f64)> {
    let mut results: Vec<(String, f64)> = thread::scope(|scope| {
        let handles: Vec<_> = hosts
            .iter()
            .map(|host| {
                scope.spawn(move || ping_host(host, port, timeout).map(|t| (host.clone(), t)))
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
    fn connect_invalid_host_is_error() {
        assert!(TdxConnection::connect("127.0.0.1", 1, 0.2).is_err());
    }

    #[test]
    fn sleep_interruptible_stops_early() {
        let stop = AtomicBool::new(false);
        stop.store(true, Ordering::Relaxed);
        let started = Instant::now();
        assert!(!sleep_interruptible(Duration::from_secs(5), &stop));
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
