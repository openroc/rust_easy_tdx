//! 异步 A 股行情客户端（PyO3）。
//!
//! 与同步的 [`crate::PyTdxClient`] 方法一一对应，区别只有两点：
//!   * 所有数据方法都是协程（`await` 后返回同样的 Python 对象）；
//!   * 底层是 tokio 异步传输层（真正的非阻塞 IO），不再占用线程。

use std::sync::Arc;

use pyo3::prelude::*;
use pyo3::types::PyDict;

use easy_tdx_core::client::async_client::AsyncTdxClient;
use easy_tdx_core::commands::base::Command;
use easy_tdx_core::commands::block_info::{GetBlockInfoCmd, GetBlockInfoMetaCmd};
use easy_tdx_core::commands::company_info::{GetCompanyInfoCategoryCmd, GetCompanyInfoContentCmd};
use easy_tdx_core::commands::finance_info::GetFinanceInfoCmd;
use easy_tdx_core::commands::fund_flow::GetHistoryFundFlowCmd;
use easy_tdx_core::commands::minute_time::{GetHistoryMinuteTimeDataCmd, GetMinuteTimeDataCmd};
use easy_tdx_core::commands::report_file::GetReportFileCmd;
use easy_tdx_core::commands::security_bars::{GetIndexBarsCmd, GetSecurityBarsCmd};
use easy_tdx_core::commands::security_count::GetSecurityCountCmd;
use easy_tdx_core::commands::security_list::GetSecurityListCmd;
use easy_tdx_core::commands::security_quotes::GetSecurityQuotesCmd;
use easy_tdx_core::commands::transaction::{GetHistoryTransactionDataCmd, GetTransactionDataCmd};
use easy_tdx_core::commands::xdxr_info::GetXdxrInfoCmd;
use easy_tdx_core::models::enums::Market;

use crate::async_common::{exec_async, own, spawn_result_task, spawn_task};

/// 异步 A 股行情客户端。
#[pyclass]
pub struct PyAsyncTdxClient {
    inner: Arc<tokio::sync::Mutex<AsyncTdxClient>>,
    /// 连接状态镜像（`host` / `is_connected` 是同步 getter，不能等锁）。
    state: Arc<crate::async_common::ConnState>,
}

impl PyAsyncTdxClient {
    /// 在 tokio 运行时上执行一条命令。
    async fn exec<C>(&self, cmd: C) -> PyResult<C::Response>
    where
        C: Command + Send + Sync + 'static,
        C::Response: Send + 'static,
    {
        let inner = self.inner.clone();
        exec_async(cmd, move |cmd| async move {
            let mut guard = inner.lock().await;
            guard.execute(&cmd).await
        })
        .await
    }
}

#[pymethods]
impl PyAsyncTdxClient {
    #[new]
    #[pyo3(signature = (host=None, port=None, timeout=None, auto_reconnect=true, heartbeat_interval=15.0, strict_host=false))]
    fn new(
        host: Option<String>,
        port: Option<u16>,
        timeout: Option<f64>,
        auto_reconnect: bool,
        heartbeat_interval: f64,
        strict_host: bool,
    ) -> PyResult<Self> {
        let host = host.unwrap_or_else(easy_tdx_core::config::get_best_host);
        let port = port.unwrap_or_else(easy_tdx_core::config::get_port);
        let timeout = timeout.unwrap_or_else(easy_tdx_core::config::get_timeout);
        // 连接是异步的：构造阶段不连网，首次命令时才建立连接。
        let inner = AsyncTdxClient::unconnected(
            &host,
            port,
            timeout,
            auto_reconnect,
            heartbeat_interval,
            !strict_host,
            false,
        );
        Ok(Self {
            inner: Arc::new(tokio::sync::Mutex::new(inner)),
            state: Arc::new(crate::async_common::ConnState::new(&host)),
        })
    }

    /// 当前连接的主机地址。
    #[getter]
    fn host(&self) -> String {
        match self.inner.try_lock() {
            Ok(guard) => guard.host().to_string(),
            // 锁被占用（有命令在执行）：用镜像里的真实主机。
            Err(_) => self.state.host(),
        }
    }

    /// 当前是否持有可用连接。
    fn is_connected(&self) -> bool {
        match self.inner.try_lock() {
            Ok(guard) => guard.is_connected(),
            // 锁被占用说明有命令正在执行：用镜像里的真实状态，
            // 不能假设「有命令在跑 = 连接一定活着」。
            Err(_) => self.state.is_connected(),
        }
    }

    /// 关闭连接。
    async fn close(&self) -> PyResult<()> {
        let inner = self.inner.clone();
        let state = Arc::clone(&self.state);
        spawn_task(move || async move {
            let mut guard = inner.lock().await;
            guard.close().await;
            state.refresh(guard.host(), guard.is_connected());
        })
        .await
    }

    /// 确保连接可用（断开时重建）。
    async fn ensure_connected(&self) -> PyResult<()> {
        let inner = self.inner.clone();
        let state = Arc::clone(&self.state);
        spawn_result_task(move || async move {
            let mut guard = inner.lock().await;
            let result = guard.ensure_connected().await;
            state.refresh(guard.host(), guard.is_connected());
            result
        })
        .await
    }

    /// 并发测速候选节点，按延迟升序返回 `(host, latency)`。
    #[staticmethod]
    #[pyo3(signature = (hosts=None, port=None, timeout=None))]
    fn ping_all(
        py: Python<'_>,
        hosts: Option<Vec<String>>,
        port: Option<u16>,
        timeout: Option<f64>,
    ) -> PyResult<Vec<(String, f64)>> {
        let hosts = hosts.unwrap_or_else(easy_tdx_core::config::get_known_hosts);
        let port = port.unwrap_or_else(easy_tdx_core::config::get_port);
        let timeout = timeout.unwrap_or_else(easy_tdx_core::config::get_timeout);
        // 测速是阻塞网络调用：释放 GIL。
        Ok(py.allow_threads(|| easy_tdx_core::transport::sync::ping_all(&hosts, port, timeout)))
    }

    // ------------------------------------------------------------------ //
    // 行情
    // ------------------------------------------------------------------ //

    async fn get_security_quotes(&self, stocks: Vec<(u8, String)>) -> PyResult<Vec<Py<PyDict>>> {
        let parsed = stocks
            .into_iter()
            .map(|(m, code)| crate::parse_market(m).map(|market| (market, code)))
            .collect::<PyResult<Vec<(Market, String)>>>()?;
        let cmd = GetSecurityQuotesCmd::new(parsed).map_err(crate::py_err)?;
        let quotes = self.exec(cmd).await?;
        Python::with_gil(|py| {
            quotes
                .into_iter()
                .map(|q| crate::quote_to_dict(py, q).map(own))
                .collect()
        })
    }

    #[pyo3(signature = (market, code, category, start, count=800))]
    async fn get_security_bars(
        &self,
        market: u8,
        code: String,
        category: u8,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetSecurityBarsCmd::new(
            crate::parse_market(market)?,
            code,
            crate::parse_category(category)?,
            start,
            count,
        );
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    #[pyo3(signature = (market, code, category, start, count=800))]
    async fn get_index_bars(
        &self,
        market: u8,
        code: String,
        category: u8,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetIndexBarsCmd::new(
            crate::parse_market(market)?,
            code,
            crate::parse_category(category)?,
            start,
            count,
        );
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    async fn get_security_count(&self, market: u8) -> PyResult<u16> {
        let cmd = GetSecurityCountCmd::new(crate::parse_market(market)?);
        self.exec(cmd).await
    }

    // ------------------------------------------------------------------ //
    // 分时 / 逐笔
    // ------------------------------------------------------------------ //

    async fn get_minute_time_data(&self, market: u8, code: String) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetMinuteTimeDataCmd::new(crate::parse_market(market)?, code);
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::minute_bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    async fn get_history_minute_time_data(
        &self,
        market: u8,
        code: String,
        date: u32,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetHistoryMinuteTimeDataCmd::new(crate::parse_market(market)?, code, date);
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::minute_bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    #[pyo3(signature = (market, code, start=0, count=800))]
    async fn get_transaction_data(
        &self,
        market: u8,
        code: String,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetTransactionDataCmd::new(crate::parse_market(market)?, code, start, count);
        let records = self.exec(cmd).await?;
        Python::with_gil(|py| {
            records
                .into_iter()
                .map(|t| crate::transaction_to_dict(py, t).map(own))
                .collect()
        })
    }

    #[pyo3(signature = (market, code, date, start=0, count=800))]
    async fn get_history_transaction_data(
        &self,
        market: u8,
        code: String,
        date: u32,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetHistoryTransactionDataCmd::new(
            crate::parse_market(market)?,
            code,
            date,
            start,
            count,
        );
        let records = self.exec(cmd).await?;
        Python::with_gil(|py| {
            records
                .into_iter()
                .map(|t| crate::transaction_to_dict(py, t).map(own))
                .collect()
        })
    }

    // ------------------------------------------------------------------ //
    // 财务 / 公司
    // ------------------------------------------------------------------ //

    async fn get_finance_info(&self, market: u8, code: String) -> PyResult<Py<PyDict>> {
        let cmd = GetFinanceInfoCmd::new(crate::parse_market(market)?, code);
        let info = self.exec(cmd).await?;
        Python::with_gil(|py| crate::finance_to_dict(py, info).map(own))
    }

    async fn get_xdxr_info(&self, market: u8, code: String) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetXdxrInfoCmd::new(crate::parse_market(market)?, code);
        let records = self.exec(cmd).await?;
        Python::with_gil(|py| {
            records
                .into_iter()
                .map(|r| crate::xdxr_to_dict(py, r).map(own))
                .collect()
        })
    }

    async fn get_company_info_category(
        &self,
        market: u8,
        code: String,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetCompanyInfoCategoryCmd::new(crate::parse_market(market)?, code);
        let records = self.exec(cmd).await?;
        Python::with_gil(|py| {
            records
                .into_iter()
                .map(|c| crate::company_category_to_dict(py, c).map(own))
                .collect()
        })
    }

    async fn get_company_info_content(
        &self,
        market: u8,
        code: String,
        filename: String,
        offset: u32,
        length: u32,
    ) -> PyResult<String> {
        let cmd = GetCompanyInfoContentCmd::new(
            crate::parse_market(market)?,
            code,
            filename,
            offset,
            length,
        );
        self.exec(cmd).await
    }

    // ------------------------------------------------------------------ //
    // 资金流 / 文件
    // ------------------------------------------------------------------ //

    #[pyo3(signature = (market, code, start=0, count=800))]
    async fn get_history_fund_flow(
        &self,
        market: u8,
        code: String,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetHistoryFundFlowCmd::new(crate::parse_market(market)?, code, start, count);
        let flows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            flows
                .into_iter()
                .map(|f| crate::fund_flow_to_dict(py, f).map(own))
                .collect()
        })
    }

    async fn get_block_info_meta(&self, filename: String) -> PyResult<(u32, String)> {
        let cmd = GetBlockInfoMetaCmd::new(filename);
        let meta = self.exec(cmd).await?;
        Ok((meta.size, meta.hash))
    }

    async fn get_block_info(&self, filename: String, start: u32, length: u32) -> PyResult<Vec<u8>> {
        let cmd = GetBlockInfoCmd::new(filename, start, length);
        self.exec(cmd).await
    }

    async fn get_report_file(
        &self,
        filename: String,
        start: u32,
        length: u32,
    ) -> PyResult<Vec<u8>> {
        let cmd = GetReportFileCmd::new(filename, start, length);
        self.exec(cmd).await
    }

    async fn get_security_list(&self, market: u8, start: u16) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetSecurityListCmd::new(crate::parse_market(market)?, start);
        let records = self.exec(cmd).await?;
        Python::with_gil(|py| {
            records
                .into_iter()
                .map(|s| crate::security_to_dict(py, s).map(own))
                .collect()
        })
    }
}

/// 注册异步客户端。
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyAsyncTdxClient>()?;
    Ok(())
}
