//! 扩展行情异步 TCP 连接（端口 7727）。
//!
//! 与 A 股协议的唯一区别是：**扩展行情服务器不需要 setup 握手**，连接建立后即可
//! 直接发送业务命令。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;

use crate::codec::frame::{decompress_body, parse_header, HEADER_SIZE};
use crate::commands::base::Command;
use crate::commands::ex::instrument_count::GetExInstrumentCountCmd;
use crate::config::get_ex_hosts;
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

/// 扩展行情异步 TCP 连接。
///
/// `mac_ex_mode` 为 `true` 时，会把请求首字节从 `0x1C` 改写为 `0x01`，
/// 以兼容 MAC EX 服务器（与 Python 参考实现一致）。
pub struct AsyncExConnection {
    stream: Option<Arc<Mutex<TcpStream>>>,
    host: String,
    port: u16,
    timeout: f64,
    mac_ex_mode: bool,
    /// 连接是否已损坏（发生 IO 错误）。
    broken: Arc<AtomicBool>,
}

impl AsyncExConnection {
    /// 连接扩展行情服务器（普通 EX 协议）。
    pub async fn connect(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, false).await
    }

    /// 连接扩展行情服务器（MAC EX 协议：首字节改写为 `0x01`）。
    pub async fn connect_mac(host: &str, port: u16, timeout: f64) -> Result<Self> {
        Self::build(host, port, timeout, true).await
    }

    async fn build(host: &str, port: u16, timeout: f64, mac_ex_mode: bool) -> Result<Self> {
        let timeout_duration = timeout_duration(timeout)?;
        let stream =
            match tokio::time::timeout(timeout_duration, TcpStream::connect((host, port))).await {
                Ok(Ok(stream)) => stream,
                Ok(Err(err)) => {
                    return Err(TdxError::Connection(format!(
                        "无法连接 {host}:{port}: {err}"
                    )))
                }
                Err(_) => {
                    return Err(TdxError::Connection(format!(
                        "无法连接 {host}:{port}: 连接超时"
                    )))
                }
            };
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
    pub async fn execute<C: Command>(&self, cmd: &C) -> Result<C::Response> {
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
        let timeout = timeout_duration(self.timeout)?;
        let stream = self.stream()?;
        let mut guard = stream.lock().await;

        tokio::time::timeout(timeout, guard.write_all(&request))
            .await
            .map_err(|_| {
                self.mark_broken();
                TdxError::Connection("通信错误: 写入超时".to_string())
            })?
            .map_err(|e| self.io_error(e))?;
        guard.flush().await.map_err(|e| self.io_error(e))?;

        let mut header_buf = [0u8; HEADER_SIZE];
        read_exact(&mut guard, &mut header_buf, timeout)
            .await
            .map_err(|e| self.io_error(e))?;
        let header = parse_header(&header_buf)?;
        let mut raw_body = vec![0u8; header.zipsize as usize];
        read_exact(&mut guard, &mut raw_body, timeout)
            .await
            .map_err(|e| self.io_error(e))?;
        let body = decompress_body(header, &raw_body)?;
        cmd.parse_response(&body)
    }

    /// 关闭连接。
    pub async fn close(&mut self) {
        self.mark_broken();
        if let Some(stream) = self.stream.take() {
            if let Ok(mut guard) = stream.try_lock() {
                let _ = guard.shutdown().await;
            }
            drop(stream);
        }
    }
}

/// 把 socket IO 错误转换为连接类错误。
fn io_to_connection(e: std::io::Error) -> TdxError {
    TdxError::Connection(format!("通信错误: {e}"))
}

/// 读满缓冲区（读不满即报错）。
async fn read_exact(
    stream: &mut TcpStream,
    buf: &mut [u8],
    timeout: Duration,
) -> std::io::Result<()> {
    match tokio::time::timeout(timeout, stream.read_exact(buf)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(std::io::Error::from(std::io::ErrorKind::TimedOut)),
    }
}

/// 测量连接到扩展行情服务器并完成一次查询所需的时间（秒）；失败返回 `None`。
pub async fn ping_ex_host(host: &str, port: u16, timeout: f64) -> Option<f64> {
    let started = Instant::now();
    let timeout_duration = timeout_duration(timeout).ok()?;
    let stream =
        match tokio::time::timeout(timeout_duration, TcpStream::connect((host, port))).await {
            Ok(Ok(stream)) => stream,
            _ => return None,
        };

    let request = GetExInstrumentCountCmd.build_request();
    let mut stream = stream;
    if stream.write_all(&request).await.is_err() {
        return None;
    }
    let mut header_buf = [0u8; HEADER_SIZE];
    let header =
        match tokio::time::timeout(timeout_duration, stream.read_exact(&mut header_buf)).await {
            Ok(Ok(_)) => parse_header(&header_buf).ok()?,
            _ => return None,
        };
    if header.zipsize > 0 {
        let mut body = vec![0u8; header.zipsize as usize];
        // 注意：这里必须匹配 `Ok(Ok(_))`：`.is_err()` 只判断外层 Result，
        // 「读失败（例如对端中途断开）」会被误当成成功，把坏节点评成可用。
        match tokio::time::timeout(timeout_duration, stream.read_exact(&mut body)).await {
            Ok(Ok(_)) => {}
            _ => return None,
        }
    }
    Some(started.elapsed().as_secs_f64())
}

/// 并发测量多台扩展行情服务器延迟，按延迟升序返回 `(host, latency)` 列表。
pub async fn ping_ex_all(hosts: Option<&[String]>, port: u16, timeout: f64) -> Vec<(String, f64)> {
    let default_hosts;
    let hosts: &[String] = match hosts {
        Some(list) => list,
        None => {
            default_hosts = get_ex_hosts();
            &default_hosts
        }
    };
    let mut set = tokio::task::JoinSet::new();
    for host in hosts {
        let host = host.clone();
        set.spawn(async move { ping_ex_host(&host, port, timeout).await.map(|t| (host, t)) });
    }
    let mut results: Vec<(String, f64)> = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(Some(item)) = res {
            results.push(item);
        }
    }
    results.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::base::Command;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    /// 最小可用的命令（用于测试连接层）。
    struct DummyCmd;

    impl Command for DummyCmd {
        type Response = ();

        fn build_request(&self) -> Vec<u8> {
            // 首字节用 EX 的普通帧头标志，便于验证 MAC EX 模式的改写。
            vec![NORMAL_HEAD_FLAG; 16]
        }

        fn parse_response(&self, _body: &[u8]) -> Result<()> {
            Ok(())
        }
    }

    /// 记录每个连接收到的全部请求字节，并对每次请求回一个空帧。
    ///
    /// 用 channel 而不是共享 Vec：连接处理完就立刻通知，测试不必猜测服务端
    /// 线程什么时候把记录写进去（那个时间点与客户端 `close()` 之间的竞态会让
    /// 测试偶发失败）。
    fn spawn_recording_server(conns: usize) -> (String, u16, mpsc::Receiver<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for _ in 0..conns {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut buf = [0u8; 64];
                let mut bytes: Vec<u8> = Vec::new();
                loop {
                    match stream.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            bytes.extend_from_slice(&buf[..n]);
                            let frame = empty_frame();
                            if stream.write_all(&frame).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let _ = tx.send(bytes);
            }
        });
        ("127.0.0.1".to_string(), port, rx)
    }

    /// 空响应帧（16 字节帧头，帧体为空）。
    fn empty_frame() -> Vec<u8> {
        let mut frame = Vec::with_capacity(HEADER_SIZE);
        frame.extend_from_slice(&0u32.to_le_bytes()); // magic
        frame.extend_from_slice(&0u32.to_le_bytes()); // seq_id
        frame.extend_from_slice(&0u32.to_le_bytes()); // method
        frame.extend_from_slice(&0u16.to_le_bytes()); // zipsize
        frame.extend_from_slice(&0u16.to_le_bytes()); // unzipsize
        frame
    }

    #[tokio::test]
    async fn connect_invalid_host_is_error() {
        assert!(AsyncExConnection::connect("127.0.0.1", 1, 0.2)
            .await
            .is_err());
    }

    /// 异步 EX 连接发出的字节必须与同步连接**完全一致**（EX 不做 setup 握手）。
    #[tokio::test]
    async fn async_ex_connection_sends_same_bytes_as_sync() {
        let (host, port, rx) = spawn_recording_server(2);

        {
            let conn = crate::transport::ex::ExConnection::connect(&host, port, 2.0).unwrap();
            conn.execute(&DummyCmd).unwrap();
        }
        {
            let mut conn = AsyncExConnection::connect(&host, port, 2.0).await.unwrap();
            conn.execute(&DummyCmd).await.unwrap();
            conn.close().await;
        }

        let first = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("第一次连接应被记录");
        let second = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("第二次连接应被记录");
        assert_eq!(first, second, "异步 EX 连接发出的字节与同步连接不一致");
        // EX 协议没有 setup 握手：只有一条业务命令。
        assert_eq!(first, vec![NORMAL_HEAD_FLAG; 16], "请求字节不对");
    }

    /// MAC EX 模式：请求首字节由 0x1C 改写为 0x01（与同步实现一致）。
    #[tokio::test]
    async fn mac_ex_mode_rewrites_first_byte() {
        let (host, port, rx) = spawn_recording_server(1);
        let mut conn = AsyncExConnection::connect_mac(&host, port, 2.0)
            .await
            .unwrap();
        conn.execute(&DummyCmd).await.unwrap();
        conn.close().await;

        let recorded = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("连接应被记录");
        let mut expected = vec![NORMAL_HEAD_FLAG; 16];
        expected[0] = MAC_EX_HEAD_FLAG;
        assert_eq!(recorded, expected, "MAC EX 首字节改写不对");
    }
}
