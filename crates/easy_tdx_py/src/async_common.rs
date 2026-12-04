//! 异步客户端（PyO3）的公共设施。
//!
//! 架构：
//!   * Python 侧的协程由 PyO3 的 `experimental-async` 支持直接驱动（`async fn`
//!     会被包装成 Python 协程，由 asyncio 事件循环 poll）；
//!   * 真正的 socket IO 跑在扩展模块自带的 tokio 运行时上（tokio 的反应器负责
//!     IO 就绪通知），因此调用方写 `await` 时不会占用任何线程；
//!   * 命令执行结果通过 `oneshot` 通道送回 Python 侧。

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
    runtime().spawn(async move {
        let result = f(cmd).await;
        let _ = tx.send(result);
    });
    match rx.await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(err)) => Err(crate::py_err(err)),
        Err(_) => Err(PyRuntimeError::new_err("异步任务已取消")),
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
    runtime().spawn(async move {
        f().await;
        let _ = tx.send(());
    });
    let _ = rx.await;
    Ok(())
}

/// 在 tokio 运行时上执行一个会返回结果的任务（连接失败等错误要抛给调用方）。
pub async fn spawn_result_task<F, Fut>(f: F) -> PyResult<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = CoreResult<()>> + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    runtime().spawn(async move {
        let result = f().await;
        let _ = tx.send(result);
    });
    match rx.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(crate::py_err(err)),
        Err(_) => Err(PyRuntimeError::new_err("异步任务已取消")),
    }
}
