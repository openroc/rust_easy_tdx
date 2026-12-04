//! 异步 MAC 协议行情客户端（PyO3）。
//!
//! 与同步的 [`crate::mac::MacClient`] 方法一一对应，区别只有两点：
//!   * 所有数据方法都是协程（`await` 后返回同样的 Python 对象）；
//!   * 底层是 tokio 异步传输层（真正的非阻塞 IO），不再占用线程。
//!
//! 底层复用 [`easy_tdx_core::client::async_client::AsyncTdxClient`]，只是以
//! `mac_mode = true` 创建（候选节点取 MAC 节点列表，端口默认 7709）。

use std::sync::Arc;

use pyo3::prelude::*;
use pyo3::types::PyDict;

use easy_tdx_core::client::async_client::AsyncTdxClient;
use easy_tdx_core::commands::base::Command;
use easy_tdx_core::commands::mac::board_list::BoardListCmd;
use easy_tdx_core::commands::mac::board_members_quotes::BoardMembersQuotesCmd;
use easy_tdx_core::commands::mac::chart_sampling::ChartSamplingCmd;
use easy_tdx_core::commands::mac::file_query::{FileDownloadCmd, FileListCmd};
use easy_tdx_core::commands::mac::goods_list::GoodsListCmd;
use easy_tdx_core::commands::mac::kline_offset::KlineOffsetCmd;
use easy_tdx_core::commands::mac::server_info::ServerInfoCmd;
use easy_tdx_core::commands::mac::symbol_auction::SymbolAuctionCmd;
use easy_tdx_core::commands::mac::symbol_bar::SymbolBarCmd;
use easy_tdx_core::commands::mac::symbol_belong_board::SymbolBelongBoardCmd;
use easy_tdx_core::commands::mac::symbol_capital_flow::SymbolCapitalFlowCmd;
use easy_tdx_core::commands::mac::symbol_info::SymbolInfoCmd;
use easy_tdx_core::commands::mac::symbol_quotes::SymbolQuotesCmd;
use easy_tdx_core::commands::mac::symbol_tick_chart::SymbolTickChartCmd;
use easy_tdx_core::commands::mac::symbol_transaction::SymbolTransactionCmd;
use easy_tdx_core::commands::mac::tick_charts::TickChartsCmd;
use easy_tdx_core::commands::mac::unusual::UnusualCmd;

use crate::async_common::{exec_async, own, spawn_result_task, spawn_task};

/// MAC 协议默认端口。
const MAC_PORT: u16 = 7709;

/// 异步 MAC 行情客户端。
#[pyclass]
pub struct PyAsyncMacClient {
    inner: Arc<tokio::sync::Mutex<AsyncTdxClient>>,
    /// 连接状态镜像（`host` / `is_connected` 是同步 getter，不能等锁）。
    state: Arc<crate::async_common::ConnState>,
    /// 构造时使用的端口（兜底）。
    port: u16,
    /// 构造时使用的超时秒数（兜底）。
    timeout: f64,
}

impl PyAsyncMacClient {
    /// 在 tokio 运行时上执行一条命令。
    async fn exec<C>(&self, cmd: C) -> PyResult<C::Response>
    where
        C: Command + Send + Sync + 'static,
        C::Response: Send + 'static,
    {
        let inner = self.inner.clone();
        let state = Arc::clone(&self.state);
        exec_async(cmd, move |cmd| async move {
            let mut guard = inner.lock().await;
            let result = guard.execute(&cmd).await;
            state.refresh(guard.host(), guard.is_connected());
            result
        })
        .await
    }
}

#[pymethods]
impl PyAsyncMacClient {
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
            true,
        );
        Ok(Self {
            inner: Arc::new(tokio::sync::Mutex::new(inner)),
            state: Arc::new(crate::async_common::ConnState::new(&host)),
            port,
            timeout,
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

    /// 当前使用的端口。
    #[getter]
    fn port(&self) -> u16 {
        match self.inner.try_lock() {
            Ok(guard) => guard.port(),
            Err(_) => self.port,
        }
    }

    /// 超时秒数。
    #[getter]
    fn timeout(&self) -> f64 {
        match self.inner.try_lock() {
            Ok(guard) => guard.timeout(),
            Err(_) => self.timeout,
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

    /// 建立连接（已连接时先关闭旧连接）。
    async fn connect(&self) -> PyResult<()> {
        let inner = self.inner.clone();
        spawn_result_task(move || async move {
            let mut guard = inner.lock().await;
            guard.connect().await
        })
        .await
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

    /// 并发测速候选 MAC 节点，按延迟升序返回 `(host, latency)`。
    #[staticmethod]
    #[pyo3(signature = (hosts=None, port=None, timeout=None))]
    fn ping_all(
        py: Python<'_>,
        hosts: Option<Vec<String>>,
        port: Option<u16>,
        timeout: Option<f64>,
    ) -> PyResult<Vec<(String, f64)>> {
        let hosts = hosts.unwrap_or_else(easy_tdx_core::config::get_mac_hosts);
        let port = port.unwrap_or(MAC_PORT);
        let timeout = timeout.unwrap_or_else(easy_tdx_core::config::get_timeout);
        // 测速是阻塞网络调用：释放 GIL。
        Ok(py.allow_threads(|| easy_tdx_core::transport::sync::ping_all(&hosts, port, timeout)))
    }

    // ------------------------------------------------------------------ //
    // 报价
    // ------------------------------------------------------------------ //

    /// 批量自定义字段报价（行字典，字段值平铺到顶层）。
    #[pyo3(signature = (stocks, fields=None))]
    async fn symbol_quotes(
        &self,
        stocks: Vec<(u16, String)>,
        fields: Option<Vec<u32>>,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = SymbolQuotesCmd::new(stocks, crate::mac::parse_fields(fields)?)
            .map_err(crate::py_err)?;
        let quotes = self.exec(cmd).await?;
        Python::with_gil(|py| {
            quotes
                .iter()
                .map(|q| crate::mac::quote_to_dict(py, q).map(own))
                .collect()
        })
    }

    /// 板块成分股报价（行字典，字段值平铺到顶层）。
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (board_code, sort_type, sort_order, start, page_size, fields=None, exclude_flags=None))]
    async fn board_members_quotes(
        &self,
        board_code: u32,
        sort_type: u16,
        sort_order: u8,
        start: u32,
        page_size: u16,
        fields: Option<Vec<u32>>,
        exclude_flags: Option<Vec<u8>>,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let mut cmd = BoardMembersQuotesCmd::new(
            board_code,
            crate::mac::parse_sort_type(sort_type)?,
            start,
            page_size,
        );
        cmd.sort_order = crate::mac::parse_sort_order(sort_order)?;
        if let Some(selection) = crate::mac::parse_fields(fields)? {
            cmd = cmd.with_fields(selection);
        }
        cmd = cmd.with_exclude_flags(crate::mac::parse_filter_types(exclude_flags)?);
        let quotes = self.exec(cmd).await?;
        Python::with_gil(|py| {
            quotes
                .iter()
                .map(|q| crate::mac::quote_to_dict(py, q).map(own))
                .collect()
        })
    }

    // ------------------------------------------------------------------ //
    // K 线
    // ------------------------------------------------------------------ //

    /// K 线数据。
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (market, code, period, times, start, count, adjust))]
    async fn symbol_bar(
        &self,
        market: u16,
        code: String,
        period: u16,
        times: u16,
        start: u32,
        count: u16,
        adjust: u8,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = SymbolBarCmd::new(
            market,
            code,
            crate::mac::parse_period(period)?,
            times,
            start,
            count,
            crate::mac::parse_adjust(adjust)?,
        );
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.iter()
                .map(|b| crate::mac::bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    /// K 线偏移信息。
    #[pyo3(signature = (offset=0, count=128000))]
    async fn kline_offset(&self, offset: u32, count: u32) -> PyResult<Py<PyDict>> {
        let cmd = KlineOffsetCmd::new(offset, count);
        let info = self.exec(cmd).await?;
        Python::with_gil(|py| crate::mac::kline_offset_to_dict(py, &info).map(own))
    }

    // ------------------------------------------------------------------ //
    // 分时 / 逐笔
    // ------------------------------------------------------------------ //

    /// 单日分时图。
    #[pyo3(signature = (market, code, date=None))]
    async fn symbol_tick_chart(
        &self,
        market: u16,
        code: String,
        date: Option<u32>,
    ) -> PyResult<Py<PyDict>> {
        let cmd = SymbolTickChartCmd::new(market, code, crate::mac::parse_date(date)?);
        let chart = self.exec(cmd).await?;
        Python::with_gil(|py| crate::mac::tick_chart_to_dict(py, &chart).map(own))
    }

    /// 多日分时图。
    #[pyo3(signature = (market, code, date=None, days=5))]
    async fn tick_charts(
        &self,
        market: u16,
        code: String,
        date: Option<u32>,
        days: u16,
    ) -> PyResult<Py<PyDict>> {
        let cmd = TickChartsCmd::new(market, code, crate::mac::parse_date(date)?, days);
        let chart = self.exec(cmd).await?;
        Python::with_gil(|py| crate::mac::multi_tick_chart_to_dict(py, &chart).map(own))
    }

    /// 分时缩略采样价格点。
    async fn chart_sampling(&self, market: u16, code: String) -> PyResult<Vec<f64>> {
        let cmd = ChartSamplingCmd::new(market, code);
        let prices = self.exec(cmd).await?;
        Ok(prices.iter().map(|v| *v as f64).collect())
    }

    /// 逐笔成交。
    #[pyo3(signature = (market, code, date=None, start=0, count=1000))]
    async fn symbol_transaction(
        &self,
        market: u16,
        code: String,
        date: Option<u32>,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd =
            SymbolTransactionCmd::new(market, code, crate::mac::parse_date(date)?, start, count);
        let items = self.exec(cmd).await?;
        Python::with_gil(|py| {
            items
                .iter()
                .map(|t| crate::mac::transaction_to_dict(py, t).map(own))
                .collect()
        })
    }

    // ------------------------------------------------------------------ //
    // 个股信息
    // ------------------------------------------------------------------ //

    /// 个股简要特征。
    async fn symbol_info(&self, market: u16, code: String) -> PyResult<Py<PyDict>> {
        let cmd = SymbolInfoCmd::new(market, code);
        let info = self.exec(cmd).await?;
        Python::with_gil(|py| crate::mac::symbol_info_to_dict(py, &info).map(own))
    }

    /// 集合竞价数据。
    #[pyo3(signature = (market, code, start=0, count=500))]
    async fn symbol_auction(
        &self,
        market: u16,
        code: String,
        start: u32,
        count: u32,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = SymbolAuctionCmd::new(market, code, start, count);
        let items = self.exec(cmd).await?;
        Python::with_gil(|py| {
            items
                .iter()
                .map(|a| crate::mac::auction_to_dict(py, a).map(own))
                .collect()
        })
    }

    /// 资金流向（无数据时返回 `None`）。
    async fn symbol_capital_flow(&self, market: u16, code: String) -> PyResult<Option<Py<PyDict>>> {
        let cmd = SymbolCapitalFlowCmd::new(market, code);
        let data = self.exec(cmd).await?;
        Python::with_gil(|py| match data {
            Some(d) => Ok(Some(crate::mac::capital_flow_to_dict(py, &d)?.unbind())),
            None => Ok(None),
        })
    }

    /// 个股所属板块。
    async fn symbol_belong_board(&self, market: u16, code: String) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = SymbolBelongBoardCmd::new(market, code);
        let items = self.exec(cmd).await?;
        Python::with_gil(|py| {
            items
                .iter()
                .map(|b| crate::mac::belong_board_to_dict(py, b).map(own))
                .collect()
        })
    }

    // ------------------------------------------------------------------ //
    // 板块
    // ------------------------------------------------------------------ //

    /// 板块列表。
    #[pyo3(signature = (board_type, start=0, page_size=150))]
    async fn board_list(
        &self,
        board_type: u8,
        start: u16,
        page_size: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = BoardListCmd::new(crate::mac::parse_board_type(board_type)?, start, page_size);
        let items = self.exec(cmd).await?;
        Python::with_gil(|py| {
            items
                .iter()
                .map(|b| crate::mac::board_info_to_dict(py, b).map(own))
                .collect()
        })
    }

    // ------------------------------------------------------------------ //
    // 异动 / 服务器 / 扩展市场 / 文件
    // ------------------------------------------------------------------ //

    /// 异动数据。
    #[pyo3(signature = (market, start=0, count=600))]
    async fn unusual(&self, market: u16, start: u16, count: u16) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = UnusualCmd::new(market, start, count);
        let items = self.exec(cmd).await?;
        Python::with_gil(|py| {
            items
                .iter()
                .map(|u| crate::mac::unusual_to_dict(py, u).map(own))
                .collect()
        })
    }

    /// 服务器交易时段信息。
    async fn server_info(&self) -> PyResult<Py<PyDict>> {
        let cmd = ServerInfoCmd::new();
        let info = self.exec(cmd).await?;
        Python::with_gil(|py| crate::mac::server_session_to_dict(py, &info).map(own))
    }

    /// 扩展市场商品列表。
    #[pyo3(signature = (market, start=0, count=600))]
    async fn goods_list(&self, market: u16, start: u32, count: u32) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GoodsListCmd::new(market, start, count).map_err(crate::py_err)?;
        let items = self.exec(cmd).await?;
        Python::with_gil(|py| {
            items
                .iter()
                .map(|g| crate::mac::goods_item_to_dict(py, g).map(own))
                .collect()
        })
    }

    /// 远程文件元信息。
    #[pyo3(signature = (filename, offset=0))]
    async fn file_list(&self, filename: String, offset: u32) -> PyResult<Py<PyDict>> {
        let cmd = FileListCmd::new(filename, offset);
        let meta = self.exec(cmd).await?;
        Python::with_gil(|py| crate::mac::file_meta_to_dict(py, &meta).map(own))
    }

    /// 下载远程文件的一个分片。
    #[pyo3(signature = (filename, index=1, offset=0, size=30000))]
    async fn file_download(
        &self,
        filename: String,
        index: u32,
        offset: u32,
        size: u32,
    ) -> PyResult<Vec<u8>> {
        let cmd = FileDownloadCmd::new(filename, index, offset, size);
        self.exec(cmd).await
    }
}

/// 注册异步 MAC 客户端。
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyAsyncMacClient>()?;
    Ok(())
}
