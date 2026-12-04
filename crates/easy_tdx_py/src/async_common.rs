//! 异步客户端（PyO3）的公共设施。
//!
//! 架构：
//!   * Python 侧的协程由 PyO3 的 `experimental-async` 支持直接驱动（`async fn`
//!     会被包装成 Python 协程，由 asyncio 事件循环 poll）；
//!   * 真正的 socket IO 跑在扩展模块自带的 tokio 运行时上（tokio 的反应器负责
//!     IO 就绪通知），因此调用方写 `await` 时不会阻塞自己的线程（也不占 GIL）；
//!     该运行时是多线程的，自带一组 worker 线程；
//!   * 命令执行结果通过 `oneshot` 通道送回 Python 侧。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex as StdMutex;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use easy_tdx_core::commands::base::Command;
use easy_tdx_core::error::Result as CoreResult;

/// 全局 tokio 运行时（多线程）。
///
/// 整个扩展模块共用一个运行时：所有异步连接都挂在它上面，IO 由它的反应器驱动。
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("easy-tdx-async")
            .build()
            .expect("无法创建 tokio 运行时")
    })
}

/// 在 tokio 运行时上执行一条命令，并把结果送回调用方。
///
/// `f` 负责真正执行命令（通常是「加锁 → 调用客户端的 execute」）。
pub async fn exec_async<C, Fut, F>(cmd: C, f: F) -> PyResult<C::Response>
where
    C: Command + Send + Sync + 'static,
    C::Response: Send + 'static,
    Fut: std::future::Future<Output = CoreResult<C::Response>> + Send + 'static,
    F: FnOnce(C) -> Fut + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = runtime().spawn(async move {
        let result = f(cmd).await;
        let _ = tx.send(result);
    });
    match rx.await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(err)) => Err(crate::py_err(err)),
        // oneshot 被丢弃有两种成因：任务被取消，或任务 panic（sender 随栈展开
        // 被 drop）。保留 JoinHandle 才能把两者区分开，否则 panic 会被误报成
        // 「异步任务已取消」，真实原因丢失。
        Err(_) => Err(PyRuntimeError::new_err(task_end_error(handle).await)),
    }
}

/// 任务异常结束时给出可诊断的错误信息。
async fn task_end_error(handle: tokio::task::JoinHandle<()>) -> String {
    match handle.await {
        Ok(()) => "异步任务已取消".to_string(),
        Err(err) => format!("异步任务异常终止: {err}"),
    }
}

/// 异步客户端的连接状态镜像。
///
/// 客户端本体被 tokio 互斥锁保护，而 `host` / `is_connected` 是**同步** getter，
/// 不能阻塞等待锁（锁被占用说明有命令正在执行）。这里用原子变量镜像
/// 「是否已连接」和「当前主机」，让 getter 在锁被占用时也能给出真实状态。
#[derive(Debug, Default)]
pub struct ConnState {
    connected: AtomicBool,
    host: StdMutex<String>,
}

impl ConnState {
    pub fn new(host: &str) -> Self {
        Self {
            connected: AtomicBool::new(false),
            host: StdMutex::new(host.to_string()),
        }
    }

    /// 刷新镜像（命令执行完 / 连接建立或关闭后调用）。
    pub fn refresh(&self, host: &str, connected: bool) {
        self.connected.store(connected, Ordering::Relaxed);
        if let Ok(mut current) = self.host.lock() {
            *current = host.to_string();
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn host(&self) -> String {
        match self.host.lock() {
            Ok(current) => current.clone(),
            Err(_) => String::new(),
        }
    }
}

/// 把 `Bound<PyDict>` 转成拥有所有权的 `Py<PyDict>`。
///
/// 异步方法在 `await` 之后才构造 Python 对象，那时已经拿不到原来的
/// `Python<'py>` 令牌（它不是 `Send`，不能跨 `await` 持有），因此统一返回
/// 拥有所有权的对象。
pub fn own(d: Bound<'_, PyDict>) -> Py<PyDict> {
    d.unbind()
}

/// 在 tokio 运行时上执行一个不涉及命令的任务（例如关闭连接）。
pub async fn spawn_task<F, Fut>(f: F) -> PyResult<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    // 等待任务真正结束：调用方 `await close()` 之后，连接必须已经关闭。
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = runtime().spawn(async move {
        f().await;
        let _ = tx.send(());
    });
    // 任务 panic 时不能装作成功：否则 `await close()` 会返回成功，但连接可能
    // 根本没关掉，调用方毫不知情。
    if rx.await.is_err() {
        return Err(PyRuntimeError::new_err(task_end_error(handle).await));
    }
    Ok(())
}

/// 在 tokio 运行时上执行一个会返回结果的任务（连接失败等错误要抛给调用方）。
pub async fn spawn_result_task<F, Fut>(f: F) -> PyResult<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = CoreResult<()>> + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = runtime().spawn(async move {
        let result = f().await;
        let _ = tx.send(result);
    });
    match rx.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(crate::py_err(err)),
        Err(_) => Err(PyRuntimeError::new_err(task_end_error(handle).await)),
    }
}
