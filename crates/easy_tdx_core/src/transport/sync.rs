use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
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

/// 等待心跳线程退出的上限（秒）。
///
/// 与参考实现 `thread.join(timeout=2.0)` 一致：心跳线程可能正阻塞在 socket
/// 读上，不能无限期等待，否则 `close()` 会被拖住整个 socket 超时。
const HEARTBEAT_JOIN_TIMEOUT: Duration = Duration::from_secs(2);

/// 握手后丢弃残留字节时的空闲等待上限（毫秒）。
///
/// 握手阶段还没有发出任何业务命令，流里残留的字节一定属于握手；
/// 读满这个空闲时间就认为没有更多残留。
const SETUP_DRAIN_TIMEOUT: Duration = Duration::from_millis(100);

/// 连续心跳达到该次数后主动断开连接，交由上层重连。
///
/// 与 Python 参考实现一致：`_MAX_CONSECUTIVE_HEARTBEATS = 20`，在连续发送 20 次保活包后关闭 socket，让下一次命令走「断线重连」路径。
const MAX_CONSECUTIVE_HEARTBEATS: u32 = 20;

/// 握手阶段读取一帧的结果。
enum SetupFrame {
    /// 完整读到一帧（帧体已校验，但握手响应会被丢弃）。
    Read,
    /// 服务器没有回应（读超时且一个字节都没读到）。
    Silent,
}

/// 心跳线程退出通知：Drop 时发送，保证所有退出路径都会通知等待方。
struct HeartbeatNotifier(Option<mpsc::Sender<()>>);

impl Drop for HeartbeatNotifier {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}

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
    /// 心跳线程结束通知（用于带超时地等待线程退出）。
    ///
    /// 用 `Mutex` 包一层：`mpsc::Receiver` 只 `Send`，而连接对象需要 `Sync`。
    heartbeat_done: Option<Mutex<mpsc::Receiver<()>>>,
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
            heartbeat_done: None,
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
    /// 避免把最坏耗时从「N × 超时」压缩到「1 × 超时」。
    ///
    /// 握手响应被**截断**（只回了一半）时直接失败：此时流已经错位，继续
    /// 用这条连接只会让第一个业务命令读到错位的响应。
    fn send_setup(&self) -> Result<()> {
        let mut server_answers = true;
        for cmd in SETUP_COMMANDS {
            self.write_all(cmd)?;
            if server_answers {
                match self.try_read_frame()? {
                    SetupFrame::Read => {}
                    SetupFrame::Silent => server_answers = false,
                }
            }
        }
        if crate::config::use_setup_cmd3() {
            self.write_all(SETUP_CMD3)?;
            if server_answers {
                // 结果无所谓：cmd3 之后统一 drain 残留字节。
                let _ = self.try_read_frame()?;
            }
        }
        // 握手阶段还没有发出任何业务命令，流里残留的字节一定属于握手，
        // 丢弃掉，避免第一个业务命令读到错位的响应。
        self.drain_input();
        Ok(())
    }

    /// 读取一帧响应。
    ///
    /// * [`SetupFrame::Read`]：完整读到一帧；
    /// * [`SetupFrame::Silent`]：服务器没有回应（读超时且一个字节都没读到）。
    ///
    /// 响应被截断（只回了一半）时返回错误：此时流已经错位，必须丢弃连接。
    fn try_read_frame(&self) -> Result<SetupFrame> {
        let mut stream = self
            .stream()?
            .lock()
            .map_err(|_| TdxError::Connection("连接锁已损坏".to_string()))?;
        let mut header_buf = [0u8; HEADER_SIZE];
        if read_upto(&mut stream, &mut header_buf)? == 0 {
            return Ok(SetupFrame::Silent);
        }
        let header = parse_header(&header_buf)?;
        let mut raw_body = vec![0u8; header.zipsize as usize];
        if !raw_body.is_empty() && read_upto(&mut stream, &mut raw_body)? == 0 {
            return Err(TdxError::Connection("握手响应体被截断".to_string()));
        }
        // 帧体会被丢弃，但仍然解压一次：解压失败说明响应损坏，流已错位。
        decompress_body(header, &raw_body)?;
        Ok(SetupFrame::Read)
    }

    /// 丢弃流里残留的字节（握手阶段专用）。
    ///
    /// 服务器对 setup 的响应可能只回了一半就被读超时打断，也可能迟到；
    /// 这些字节留在流里会让第一个业务命令读到**错位**的响应（把 setup 的
    /// 响应当成业务响应），解析出完全错误的数据且不报错。
    fn drain_input(&self) {
        let Ok(mut guard) = self.stream().and_then(|s| {
            s.lock()
                .map_err(|_| TdxError::Connection("连接锁已损坏".to_string()))
        }) else {
            return;
        };
        let Ok(restore) = timeout_duration(self.timeout) else {
            return;
        };
        if guard.set_read_timeout(Some(SETUP_DRAIN_TIMEOUT)).is_err() {
            return;
        }
        let mut buf = [0u8; 1024];
        loop {
            match guard.read(&mut buf) {
                Ok(0) => break,    // 对端关闭
                Ok(_) => continue, // 丢弃并继续读
                Err(_) => break,   // 没有更多数据（空闲超时）或出错
            }
        }
        let _ = guard.set_read_timeout(Some(restore));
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
        // 连接已被心跳判定为损坏时立即失败：继续往死 socket 写只会白等
        // 一个完整的读超时（参考实现此时 socket 已关闭，直接抛「未连接」）。
        if self.broken.load(Ordering::Relaxed) {
            return Err(TdxError::Connection("连接已损坏，请重连".to_string()));
        }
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
    ///
    /// 先关闭 socket：心跳线程可能正阻塞在读上，socket 关闭后它会立刻返回
    /// 错误，`stop_heartbeat` 就不必长时间等待（参考实现靠 `join(timeout=2)`
    /// 兜底，这里直接让 socket 失效）。
    pub fn close(&mut self) {
        self.mark_broken();
        if let Some(stream) = self.stream.take() {
            // 能拿到锁就立即 shutdown；拿不到说明心跳线程正阻塞在读上，
            // 它会在读超时（≤5 秒）后自行退出。
            if let Ok(guard) = stream.try_lock() {
                let _ = guard.shutdown(Shutdown::Both);
            }
            // 心跳线程可能仍持有 Arc，socket 会在它退出后真正关闭。
            drop(stream);
        }
        self.stop_heartbeat();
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

        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let _done = HeartbeatNotifier(Some(done_tx));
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
                if let Err(err) = guard.set_read_timeout(Some(heartbeat_read_timeout)) {
                    eprintln!("[easy_tdx] 设置心跳读超时失败: {err}");
                    broken.store(true, Ordering::Relaxed);
                    break;
                }
                let mut header_buf = [0u8; HEADER_SIZE];
                let header_result = guard.read_exact(&mut header_buf).map_err(|_| ());
                if let Err(err) = guard.set_read_timeout(Some(socket_timeout)) {
                    eprintln!("[easy_tdx] 恢复 socket 读超时失败: {err}");
                    broken.store(true, Ordering::Relaxed);
                    break;
                }
                let header = match header_result {
                    Ok(()) => parse_header(&header_buf),
                    Err(()) => Err(TdxError::Connection("heartbeat read".to_string())),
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
                    if let Err(err) = guard.set_read_timeout(Some(heartbeat_read_timeout)) {
                        eprintln!("[easy_tdx] 设置心跳读超时失败: {err}");
                        broken.store(true, Ordering::Relaxed);
                        break;
                    }
                    let read_result = guard.read_exact(&mut body).map_err(|_| ());
                    if let Err(err) = guard.set_read_timeout(Some(socket_timeout)) {
                        eprintln!("[easy_tdx] 恢复 socket 读超时失败: {err}");
                        broken.store(true, Ordering::Relaxed);
                        break;
                    }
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
        self.heartbeat_done = Some(Mutex::new(done_rx));
    }

    /// 停止心跳线程。
    ///
    /// 最多等待 2 秒（与参考实现 `thread.join(timeout=2.0)` 一致）：心跳线程
    /// 可能正阻塞在 socket 读上，无限期等待会把 `close()` 拖住整个超时。
    pub fn stop_heartbeat(&mut self) {
        if let Some(stop) = self.heartbeat_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        let Some(handle) = self.heartbeat_thread.take() else {
            self.heartbeat_done = None;
            return;
        };
        let finished = match self.heartbeat_done.take() {
            Some(done) => done
                .lock()
                .map(|rx| rx.recv_timeout(HEARTBEAT_JOIN_TIMEOUT).is_ok())
                .unwrap_or(false),
            None => false,
        };
        if finished {
            if let Err(payload) = handle.join() {
                eprintln!("[easy_tdx] 心跳线程异常退出: {}", describe_panic(payload));
            }
        } else {
            // 超时未退出：放弃等待，线程会在读超时后自行结束。
            drop(handle);
        }
    }
}

impl Drop for TdxConnection {
    fn drop(&mut self) {
        self.stop_heartbeat();
    }
}

/// 进程启动以来的毫秒数（用于心跳的空闲判断）。
pub(crate) fn now_millis() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_millis() as u64
}

/// 读取至多 `buf.len()` 字节，返回实际读到的字节数。
///
/// * 返回 `Ok(0)`：读超时且一个字节都没读到（服务器没回应）；
/// * 返回 `Ok(n)`：读满了 `buf`；
/// * 返回 `Err`：读到一半被截断（流已错位）或连接异常。
fn read_upto(stream: &mut TcpStream, buf: &mut [u8]) -> Result<usize> {
    let mut read = 0usize;
    while read < buf.len() {
        match stream.read(&mut buf[read..]) {
            Ok(0) => {
                return Err(TdxError::Connection("连接被服务器关闭".to_string()));
            }
            Ok(n) => read += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if read == 0 {
                    return Ok(0);
                }
                return Err(TdxError::Connection(format!(
                    "响应被截断（只读到 {read} / {} 字节）",
                    buf.len()
                )));
            }
            Err(e) => return Err(TdxError::Connection(format!("读取失败: {e}"))),
        }
    }
    Ok(read)
}

/// 把线程 panic 的载荷转成可读文本。
fn describe_panic(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "未知 panic".to_string()
    }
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
    use std::net::TcpListener;

    /// 只接受连接、读掉请求但不回应的本地服务器。
    fn spawn_silent_server() -> (String, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 1024];
                loop {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => continue,
                    }
                }
            }
        });
        ("127.0.0.1".to_string(), port)
    }

    /// 回应握手（前两个请求各回一个空帧）、之后不再回应的本地服务器。
    ///
    /// 握手命令固定 13 字节，可以逐个请求读出来；之后的请求（心跳）保持沉默，
    /// 让心跳线程阻塞在读上。
    fn spawn_setup_only_server() -> (String, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut request = [0u8; 13];
            for index in 0..3 {
                if stream.read_exact(&mut request).is_err() {
                    break;
                }
                if index >= 2 {
                    continue; // 心跳：保持沉默
                }
                let mut frame = Vec::with_capacity(HEADER_SIZE);
                frame.extend_from_slice(&0u32.to_le_bytes()); // magic
                frame.extend_from_slice(&0u32.to_le_bytes()); // seq_id
                frame.extend_from_slice(&0u32.to_le_bytes()); // method
                frame.extend_from_slice(&0u16.to_le_bytes()); // zipsize
                frame.extend_from_slice(&0u16.to_le_bytes()); // unzipsize
                if stream.write_all(&frame).is_err() {
                    break;
                }
            }
            // 保持连接，直到客户端关闭。
            let mut buf = [0u8; 1024];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
            }
        });
        ("127.0.0.1".to_string(), port)
    }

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

    #[test]
    fn execute_on_broken_connection_fails_fast() {
        // 服务器不回应任何请求 → 第一次执行超时失败并把连接判为损坏；
        // 之后的执行必须立即失败，而不是再白等一个完整的读超时。
        let (host, port) = spawn_silent_server();
        let conn = TdxConnection::connect(&host, port, 0.2).unwrap();
        assert!(conn.execute(&DummyCmd).is_err());

        let started = Instant::now();
        let err = conn.execute(&DummyCmd).unwrap_err();
        assert!(started.elapsed() < Duration::from_millis(100));
        assert!(err.to_string().contains("连接已损坏"), "{err}");
    }

    #[test]
    fn close_does_not_wait_for_a_stalled_heartbeat() {
        // 心跳线程阻塞在读上（服务器不回应）时，close() 不能一直等到
        // 读超时（5 秒）结束。
        let (host, port) = spawn_setup_only_server();
        let mut conn = TdxConnection::connect(&host, port, 10.0).unwrap();
        conn.start_heartbeat(0.05);
        thread::sleep(Duration::from_millis(200)); // 让心跳线程进入读阻塞

        let started = Instant::now();
        conn.close();
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(3500),
            "close() 等待了 {elapsed:?}"
        );
    }

    #[test]
    fn truncated_handshake_response_fails_the_connect() {
        // 服务器只回半截帧头：流已经错位，继续用这条连接会让第一个
        // 业务命令读到错位的响应，因此必须让连接失败。
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 64];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(&[0u8; 8]);
            let _ = stream.flush();
            thread::sleep(Duration::from_secs(2));
        });

        let err = match TdxConnection::connect("127.0.0.1", port, 0.5) {
            Ok(_) => panic!("截断的握手响应必须让连接失败"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("截断"), "{err}");
    }
}
