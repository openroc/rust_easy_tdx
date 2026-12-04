//! 异步 TCP 连接（tokio）。
//!
//! 与 [`super::sync`] 的同步连接保持**协议行为一致**（字节级相同的请求、相同
//! 的握手流程、相同的超时语义），区别只在底层用 tokio 的非阻塞 IO：
//! 一条连接不再独占线程，多个连接可以挂在同一个事件循环上。
//!
//! 握手要点（与同步实现一一对应）：
//!   * 发送 setup 命令并丢弃响应；服务器不回 setup 时，后续 setup 命令不再
//!     等待读取（把最坏耗时从「N × 超时」压到「1 × 超时」）；
//!   * 握手响应被截断时直接判定连接失败（流已经错位）；
//!   * 握手结束后丢弃残留字节，避免第一个业务命令读到错位的响应。

use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinHandle;

use crate::codec::frame::{decompress_body, parse_header, HEADER_SIZE};
use crate::commands::base::Command;
use crate::commands::setup::{SETUP_CMD3, SETUP_COMMANDS};
use crate::error::{Result, TdxError};

use super::sync::now_millis;
use super::timeout_duration;

/// 心跳读取响应的超时上限（秒）。
///
/// 与同步实现一致：心跳持有连接锁，服务器不回应心跳包时不能把用户的命令
/// 阻塞整个业务超时。
const HEARTBEAT_READ_TIMEOUT_CAP: f64 = 5.0;

/// 握手后丢弃残留字节时的空闲等待上限（毫秒）。
const SETUP_DRAIN_TIMEOUT: Duration = Duration::from_millis(100);

/// 连续心跳达到该次数后主动断开连接，交由上层重连。
const MAX_CONSECUTIVE_HEARTBEATS: u32 = 20;

/// 握手阶段读取一帧的结果。
enum SetupFrame {
    /// 完整读到一帧（帧体已校验，但握手响应会被丢弃）。
    Read,
    /// 服务器没有回应（读超时且一个字节都没读到）。
    Silent,
}

/// 一次读取的结果。
enum ReadOutcome {
    /// 读满缓冲区。
    Complete,
    /// 读超时且一个字节都没读到（服务器没回应）。
    Timeout,
    /// 读超时但已经读到部分字节（响应被截断，流已错位）。
    Partial,
    /// 对端关闭连接。
    Closed,
}

/// 异步 TCP 连接。
///
/// 底层 socket 以 `Arc<Mutex<_>>` 共享，使心跳任务与命令执行可以安全地交替
/// 使用同一条连接（与同步实现用 `Arc<Mutex<TcpStream>>` 的做法一致）。
pub struct AsyncTdxConnection {
    stream: Option<Arc<Mutex<TcpStream>>>,
    host: String,
    port: u16,
    timeout: f64,
    /// 最近一次命令执行时间（毫秒，自进程启动），心跳据此判断连接是否空闲。
    last_active: Arc<AtomicU64>,
    /// 连接是否已损坏（发生 IO 错误 / 心跳失败）。
    broken: Arc<AtomicBool>,
    heartbeat_stop: Option<Arc<AtomicBool>>,
    /// 心跳任务结束通知（让任务能立刻醒来退出，而不是等一个完整心跳周期）。
    heartbeat_notify: Option<Arc<Notify>>,
    heartbeat_task: Option<JoinHandle<()>>,
}

impl AsyncTdxConnection {
    /// 连接服务器并完成握手（发送 setup 命令）。
    pub async fn connect(host: &str, port: u16, timeout: f64) -> Result<Self> {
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

        let conn = Self {
            stream: Some(Arc::new(Mutex::new(stream))),
            host: host.to_string(),
            port,
            timeout,
            last_active: Arc::new(AtomicU64::new(now_millis())),
            broken: Arc::new(AtomicBool::new(false)),
            heartbeat_stop: None,
            heartbeat_notify: None,
            heartbeat_task: None,
        };
        conn.send_setup().await?;
        Ok(conn)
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

    /// 连接是否仍然可用（发生过 IO 错误或心跳失败后返回 false）。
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
    async fn send_setup(&self) -> Result<()> {
        let mut server_answers = true;
        for cmd in SETUP_COMMANDS {
            self.write_all(cmd).await?;
            if server_answers {
                match self.try_read_frame().await? {
                    SetupFrame::Read => {}
                    SetupFrame::Silent => server_answers = false,
                }
            }
        }
        if crate::config::use_setup_cmd3() {
            self.write_all(SETUP_CMD3).await?;
            if server_answers {
                // 结果无所谓：cmd3 之后统一 drain 残留字节。
                let _ = self.try_read_frame().await?;
            }
        }
        // 握手阶段还没有发出任何业务命令，流里残留的字节一定属于握手，
        // 丢弃掉，避免第一个业务命令读到错位的响应。
        self.drain_input().await;
        Ok(())
    }

    /// 读取一帧响应。
    async fn try_read_frame(&self) -> Result<SetupFrame> {
        let stream = self.stream()?;
        let mut guard = stream.lock().await;
        let timeout = timeout_duration(self.timeout)?;
        let mut header_buf = [0u8; HEADER_SIZE];
        match read_full(&mut guard, &mut header_buf, timeout).await? {
            ReadOutcome::Complete => {}
            ReadOutcome::Timeout => return Ok(SetupFrame::Silent),
            ReadOutcome::Partial => return Err(TdxError::Connection("握手响应被截断".to_string())),
            ReadOutcome::Closed => {
                return Err(TdxError::Connection("连接被服务器关闭".to_string()))
            }
        }
        let header = parse_header(&header_buf)?;
        let mut raw_body = vec![0u8; header.zipsize as usize];
        if !raw_body.is_empty() {
            match read_full(&mut guard, &mut raw_body, timeout).await? {
                ReadOutcome::Complete => {}
                ReadOutcome::Timeout | ReadOutcome::Partial => {
                    return Err(TdxError::Connection("握手响应体被截断".to_string()))
                }
                ReadOutcome::Closed => {
                    return Err(TdxError::Connection("连接被服务器关闭".to_string()))
                }
            }
        }
        // 帧体会被丢弃，但仍然解压一次：解压失败说明响应损坏，流已错位。
        decompress_body(header, &raw_body)?;
        Ok(SetupFrame::Read)
    }

    /// 丢弃流里残留的字节（握手阶段专用）。
    async fn drain_input(&self) {
        let Ok(stream) = self.stream() else {
            return;
        };
        let mut guard = stream.lock().await;
        let mut buf = [0u8; 1024];
        loop {
            match tokio::time::timeout(SETUP_DRAIN_TIMEOUT, guard.read(&mut buf)).await {
                Ok(Ok(0)) => break,    // 对端关闭
                Ok(Ok(_)) => continue, // 丢弃并继续读
                Ok(Err(_)) => break,   // 出错
                Err(_) => break,       // 空闲超时：没有更多残留
            }
        }
    }

    async fn write_all(&self, data: &[u8]) -> Result<()> {
        let stream = self.stream()?;
        let mut guard = stream.lock().await;
        let timeout = timeout_duration(self.timeout)?;
        tokio::time::timeout(timeout, guard.write_all(data))
            .await
            .map_err(|_| {
                self.mark_broken();
                TdxError::Connection("通信错误: 写入超时".to_string())
            })?
            .map_err(|e| self.io_error(e))?;
        guard.flush().await.map_err(|e| self.io_error(e))?;
        Ok(())
    }

    /// 执行一条命令：发送请求，读取响应并解析。
    pub async fn execute<C: Command>(&self, cmd: &C) -> Result<C::Response> {
        // 连接已被心跳判定为损坏时立即失败：继续往死 socket 写只会白等
        // 一个完整的读超时。
        if self.broken.load(Ordering::Relaxed) {
            return Err(TdxError::Connection("连接已损坏，请重连".to_string()));
        }
        // 发包前先校验参数，避免把非法请求写进 socket。
        cmd.validate()?;
        let request = cmd.build_request();
        self.last_active.store(now_millis(), Ordering::Relaxed);
        let stream = self.stream()?;
        let mut guard = stream.lock().await;
        let timeout = timeout_duration(self.timeout)?;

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

    /// 把 socket IO 错误转换为连接类错误，并标记连接已损坏。
    fn io_error(&self, e: std::io::Error) -> TdxError {
        self.mark_broken();
        io_to_connection(e)
    }

    /// 关闭连接（并停止心跳任务）。
    pub async fn close(&mut self) {
        self.mark_broken();
        // 心跳任务持有 stream 的引用：必须等它真正结束（abort 生效），
        // socket 才能被释放，`await close()` 返回后连接才算真的关掉。
        if let Some(task) = self.stop_heartbeat() {
            let _ = task.await;
        }
        if let Some(stream) = self.stream.take() {
            if let Ok(mut guard) = stream.try_lock() {
                let _ = guard.shutdown().await;
            }
            drop(stream);
        }
    }

    /// 启动心跳任务：定期发送 setup 包保活（空闲时才会发）。
    ///
    /// 已经在运行时**不重启**：重启需要 abort 旧任务，而 abort 可能正好打断
    /// 写包（服务端会收到半截 setup 包，导致协议流错位）。心跳间隔在
    /// 建连时确定；要换间隔请重新建连。
    pub fn start_heartbeat(&mut self, interval: f64) {
        if !interval.is_finite() || interval <= 0.0 {
            return;
        }
        if self.heartbeat_task.is_some() {
            return;
        }

        let Some(stream) = self.stream.clone() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let notify = Arc::new(Notify::new());
        let stop_flag = Arc::clone(&stop);
        let notify_flag = Arc::clone(&notify);
        let last_active = Arc::clone(&self.last_active);
        let broken = Arc::clone(&self.broken);
        let interval = match timeout_duration(interval) {
            Ok(d) => d,
            Err(_) => return,
        };
        let idle_ms = interval.as_millis() as u64;
        // 心跳的读取使用较短的超时，避免无响应的服务器把用户的命令阻塞
        // 整个 timeout（心跳任务持有连接锁）。
        let heartbeat_read_timeout =
            match timeout_duration(self.timeout.min(HEARTBEAT_READ_TIMEOUT_CAP)) {
                Ok(d) => d,
                Err(_) => return,
            };
        // 写包也必须有时限：tokio 的 socket 没有 SO_SNDTIMEO，服务器不收数据
        // 时 write_all 会一直挂起并占着连接锁，导致所有业务命令无限期等待。
        let heartbeat_write_timeout = match timeout_duration(self.timeout) {
            Ok(d) => d,
            Err(_) => return,
        };

        let task = tokio::spawn(async move {
            let mut consecutive: u32 = 0;
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(interval) => {}
                    _ = notify_flag.notified() => break,
                }
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                // 连接不空闲（刚执行过命令）时无需保活。
                if now_millis().saturating_sub(last_active.load(Ordering::Relaxed)) <= idle_ms {
                    consecutive = 0;
                    continue;
                }
                let mut guard = stream.lock().await;
                let wrote = matches!(
                    tokio::time::timeout(
                        heartbeat_write_timeout,
                        guard.write_all(SETUP_COMMANDS[0])
                    )
                    .await,
                    Ok(Ok(()))
                );
                if !wrote {
                    broken.store(true, Ordering::Relaxed);
                    break;
                }
                let mut header_buf = [0u8; HEADER_SIZE];
                let header = match tokio::time::timeout(
                    heartbeat_read_timeout,
                    guard.read_exact(&mut header_buf),
                )
                .await
                {
                    Ok(Ok(_)) => parse_header(&header_buf),
                    _ => Err(TdxError::Connection("heartbeat read".to_string())),
                };
                let header = match header {
                    Ok(h) => h,
                    Err(_) => {
                        broken.store(true, Ordering::Relaxed);
                        break;
                    }
                };
                if header.zipsize > 0 {
                    let mut body = vec![0u8; header.zipsize as usize];
                    let read_result =
                        tokio::time::timeout(heartbeat_read_timeout, guard.read_exact(&mut body))
                            .await;
                    if !matches!(read_result, Ok(Ok(_))) {
                        broken.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                consecutive += 1;
                if consecutive >= MAX_CONSECUTIVE_HEARTBEATS {
                    // 与 Python 参考实现一致：连续保活达到上限后主动断开连接，
                    // 让下一次命令走「断线重连」路径。
                    broken.store(true, Ordering::Relaxed);
                    break;
                }
            }
        });

        self.heartbeat_stop = Some(stop);
        self.heartbeat_notify = Some(notify);
        self.heartbeat_task = Some(task);
    }

    /// 停止心跳任务。
    ///
    /// 返回被中止的任务句柄（调用方可以 `await` 它，确认任务真正结束）。
    pub fn stop_heartbeat(&mut self) -> Option<JoinHandle<()>> {
        if let Some(stop) = self.heartbeat_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(notify) = self.heartbeat_notify.take() {
            notify.notify_one();
        }
        if let Some(task) = self.heartbeat_task.take() {
            // 立刻取消：任务可能正阻塞在读上，不能让 close() 等它退出。
            task.abort();
            return Some(task);
        }
        None
    }
}

impl Drop for AsyncTdxConnection {
    fn drop(&mut self) {
        // Drop 里不能 await：直接中止任务，socket 随引用计数归零而释放。
        let _ = self.stop_heartbeat();
    }
}

/// 读取至多 `buf.len()` 字节，返回读取结果。
///
/// * [`ReadOutcome::Complete`]：读满缓冲区；
/// * [`ReadOutcome::Timeout`]：读超时且一个字节都没读到（服务器没回应）；
/// * [`ReadOutcome::Partial`]：读超时但已读到部分字节（响应被截断）；
/// * [`ReadOutcome::Closed`]：对端关闭连接。
async fn read_full(
    stream: &mut TcpStream,
    buf: &mut [u8],
    timeout: Duration,
) -> Result<ReadOutcome> {
    let mut read = 0usize;
    while read < buf.len() {
        match tokio::time::timeout(timeout, stream.read(&mut buf[read..])).await {
            Ok(Ok(0)) => return Ok(ReadOutcome::Closed),
            Ok(Ok(n)) => read += n,
            Ok(Err(e)) if e.kind() == ErrorKind::Interrupted => continue,
            Ok(Err(e)) => return Err(io_to_connection(e)),
            Err(_) => {
                return Ok(if read == 0 {
                    ReadOutcome::Timeout
                } else {
                    ReadOutcome::Partial
                })
            }
        }
    }
    Ok(ReadOutcome::Complete)
}

/// 读满缓冲区（业务命令路径用；读不满即报错并标记连接损坏）。
///
/// 超时按**每次读**计算（与同步实现的 socket 读超时语义一致），不是整块
/// 响应的总预算：服务器分多次慢慢吐数据时，同步版会继续等，异步版也必须
/// 一样，否则两边行为会漂移。
async fn read_exact(
    stream: &mut TcpStream,
    buf: &mut [u8],
    timeout: Duration,
) -> std::io::Result<()> {
    let mut read = 0usize;
    while read < buf.len() {
        match tokio::time::timeout(timeout, stream.read(&mut buf[read..])).await {
            Ok(Ok(0)) => return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof)),
            Ok(Ok(n)) => read += n,
            Ok(Err(e)) if e.kind() == ErrorKind::Interrupted => continue,
            Ok(Err(e)) => return Err(e),
            Err(_) => return Err(std::io::Error::from(std::io::ErrorKind::TimedOut)),
        }
    }
    Ok(())
}

/// 把 socket IO 错误转换为连接类错误。
fn io_to_connection(e: std::io::Error) -> TdxError {
    TdxError::Connection(format!("通信错误: {e}"))
}

/// 测量连接到指定服务器并完成握手所需的时间（秒）；失败返回 `None`。
pub async fn ping_host(host: &str, port: u16, timeout: f64) -> Option<f64> {
    let started = std::time::Instant::now();
    match AsyncTdxConnection::connect(host, port, timeout).await {
        Ok(mut conn) => {
            conn.close().await;
            Some(started.elapsed().as_secs_f64())
        }
        Err(_) => None,
    }
}

/// 并发测量多台服务器延迟，按延迟升序返回 `(host, latency)` 列表。
pub async fn ping_all(hosts: &[String], port: u16, timeout: f64) -> Vec<(String, f64)> {
    let mut set = tokio::task::JoinSet::new();
    for host in hosts {
        let host = host.clone();
        set.spawn(async move { ping_host(&host, port, timeout).await.map(|t| (host, t)) });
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
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    /// 最小可用的命令（用于测试连接层）。
    struct DummyCmd;

    impl Command for DummyCmd {
        type Response = ();

        fn build_request(&self) -> Vec<u8> {
            vec![0u8; 16]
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
        assert!(AsyncTdxConnection::connect("127.0.0.1", 1, 0.2)
            .await
            .is_err());
    }

    /// 异步连接发出的字节必须与同步连接**完全一致**（握手 + 业务命令）。
    #[tokio::test]
    async fn async_connection_sends_same_bytes_as_sync() {
        let (host, port, rx) = spawn_recording_server(2);

        // 同步连接
        {
            let mut conn =
                crate::transport::sync::TdxConnection::connect(&host, port, 2.0).unwrap();
            conn.execute(&DummyCmd).unwrap();
            conn.close();
        }
        // 异步连接
        {
            let mut conn = AsyncTdxConnection::connect(&host, port, 2.0).await.unwrap();
            conn.execute(&DummyCmd).await.unwrap();
            conn.close().await;
        }

        let first = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("第一次连接应被记录");
        let second = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("第二次连接应被记录");
        assert_eq!(first, second, "异步连接发出的字节与同步连接不一致");
        // 握手（2 条 setup 命令，可选的 cmd3）+ 1 条业务命令。
        let mut expected: Vec<u8> = Vec::new();
        for cmd in SETUP_COMMANDS {
            expected.extend_from_slice(cmd);
        }
        if crate::config::use_setup_cmd3() {
            expected.extend_from_slice(SETUP_CMD3);
        }
        expected.extend_from_slice(&[0u8; 16]);
        assert_eq!(first, expected, "请求字节不对");
    }

    /// 服务器完全不应答时，握手不应把连接判死（与同步实现一致），
    /// 但随后的业务命令必须在超时内失败，不能永久挂起。
    #[tokio::test]
    async fn silent_server_connects_but_commands_time_out() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
            let mut buf = [0u8; 64];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
            }
        });

        // 服务器完全不应答：握手读超时后仍然可以建立连接。
        let mut conn = AsyncTdxConnection::connect("127.0.0.1", port, 0.3)
            .await
            .unwrap();
        assert!(conn.is_connected());

        // 静默服务器不会回应命令：必须在超时内报错，而不是一直挂着。
        let result = tokio::time::timeout(Duration::from_secs(5), conn.execute(&DummyCmd)).await;
        assert!(
            result.is_ok() && result.unwrap().is_err(),
            "静默服务器下命令必须在超时内失败"
        );

        conn.close().await;
    }
}
