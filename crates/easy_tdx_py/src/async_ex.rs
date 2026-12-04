//! 异步扩展行情（ex 协议）客户端（PyO3）。
//!
//! 与同步的 [`crate::ex::PyExTdxClient`] 方法一一对应，区别只有两点：
//!   * 所有数据方法都是协程（`await` 后返回同样的 Python 对象）；
//!   * 底层是 tokio 异步传输层（真正的非阻塞 IO），不再占用线程。

use std::sync::Arc;

use pyo3::prelude::*;
use pyo3::types::PyDict;

use easy_tdx_core::client::async_client::AsyncExClient;
use easy_tdx_core::commands::base::Command;
use easy_tdx_core::commands::ex::{
    GetExHistoryInstrumentBarsRangeCmd, GetExHistoryMinuteTimeDataCmd,
    GetExHistoryTransactionDataCmd, GetExInstrumentBarsCmd, GetExInstrumentCountCmd,
    GetExInstrumentInfoCmd, GetExInstrumentQuoteCmd, GetExInstrumentQuoteListCmd, GetExMarketsCmd,
    GetExMinuteTimeDataCmd, GetExTransactionDataCmd, MacExLoginCmd,
};
use easy_tdx_core::commands::mac::chart_sampling::ChartSamplingCmd;
use easy_tdx_core::commands::mac::symbol_bar::SymbolBarCmd;
use easy_tdx_core::commands::mac::symbol_quotes::SymbolQuotesCmd;
use easy_tdx_core::commands::mac::symbol_tick_chart::SymbolTickChartCmd;
use easy_tdx_core::commands::mac::symbol_transaction::SymbolTransactionCmd;
use easy_tdx_core::transport::ex::{ping_ex_all, DEFAULT_EX_PORT};

use crate::async_common::{exec_async, own, spawn_result_task, spawn_task};

/// 异步扩展行情客户端（端口 7727）。
#[pyclass]
pub struct PyAsyncExTdxClient {
    inner: Arc<tokio::sync::Mutex<AsyncExClient>>,
    /// 连接状态镜像（`host` / `is_connected` 是同步 getter，不能等锁）。
    state: Arc<crate::async_common::ConnState>,
    /// 构造时的端口（连接建立后不会变化，这里作为兜底）。
    port: u16,
    /// 是否为 MAC EX 模式（连接建立后不会变化，这里作为兜底）。
    mac_ex_mode: bool,
}

impl PyAsyncExTdxClient {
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
impl PyAsyncExTdxClient {
    #[new]
    #[pyo3(signature = (host=None, port=None, timeout=None, auto_reconnect=true, strict_host=false, mac_ex_mode=false))]
    fn new(
        host: Option<String>,
        port: Option<u16>,
        timeout: Option<f64>,
        auto_reconnect: bool,
        strict_host: bool,
        mac_ex_mode: bool,
    ) -> PyResult<Self> {
        let host = host.unwrap_or_else(|| {
            if mac_ex_mode {
                easy_tdx_core::config::get_best_mac_ex_host()
            } else {
                easy_tdx_core::config::get_best_ex_host()
            }
        });
        let port = port.unwrap_or(DEFAULT_EX_PORT);
        let timeout = timeout.unwrap_or_else(easy_tdx_core::config::get_timeout);
        // 连接是异步的：构造阶段不连网，首次命令时才建立连接。
        let inner = AsyncExClient::unconnected(
            &host,
            port,
            timeout,
            auto_reconnect,
            !strict_host,
            mac_ex_mode,
        );
        Ok(Self {
            inner: Arc::new(tokio::sync::Mutex::new(inner)),
            state: Arc::new(crate::async_common::ConnState::new(&host)),
            port,
            mac_ex_mode,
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

    /// 当前连接端口。
    #[getter]
    fn port(&self) -> u16 {
        match self.inner.try_lock() {
            Ok(guard) => guard.port(),
            Err(_) => self.port,
        }
    }

    /// 是否处于 MAC EX 模式（请求首字节 0x1C 改写为 0x01）。
    #[getter]
    fn mac_ex_mode(&self) -> bool {
        match self.inner.try_lock() {
            Ok(guard) => guard.is_mac_ex_mode(),
            Err(_) => self.mac_ex_mode,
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

    /// 并发测速候选扩展行情节点，按延迟升序返回 `(host, latency)`。
    #[staticmethod]
    #[pyo3(signature = (hosts=None, port=None, timeout=None))]
    fn ping_all(
        py: Python<'_>,
        hosts: Option<Vec<String>>,
        port: Option<u16>,
        timeout: Option<f64>,
    ) -> PyResult<Vec<(String, f64)>> {
        let hosts = hosts.unwrap_or_else(easy_tdx_core::config::get_ex_hosts);
        let port = port.unwrap_or(DEFAULT_EX_PORT);
        let timeout = timeout.unwrap_or(5.0);
        // 测速是阻塞网络调用：释放 GIL。
        Ok(py.allow_threads(|| ping_ex_all(Some(&hosts), port, timeout)))
    }

    // ------------------------------------------------------------------ //
    // 扩展行情
    // ------------------------------------------------------------------ //

    /// 获取扩展行情支持的市场列表。
    async fn get_markets(&self) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExMarketsCmd;
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|m| crate::ex::ex_market_to_dict(py, m).map(own))
                .collect()
        })
    }

    /// 获取扩展行情商品总数。
    async fn get_instrument_count(&self) -> PyResult<u32> {
        let cmd = GetExInstrumentCountCmd;
        self.exec(cmd).await
    }

    /// 获取商品信息列表（分页）。
    #[pyo3(signature = (start, count=100))]
    async fn get_instrument_info(&self, start: u32, count: u16) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExInstrumentInfoCmd::new(start, count);
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|s| crate::ex::ex_instrument_info_to_dict(py, s).map(own))
                .collect()
        })
    }

    /// 获取单个商品五档实时行情。
    async fn get_instrument_quote(&self, market: u8, code: String) -> PyResult<Option<Py<PyDict>>> {
        let cmd = GetExInstrumentQuoteCmd::new(market, code);
        let quote = self.exec(cmd).await?;
        Python::with_gil(|py| {
            quote
                .map(|q| crate::ex::ex_quote_to_dict(py, q).map(own))
                .transpose()
        })
    }

    /// 按类别获取商品行情列表（category=3 期货，category=2 港股）。
    #[pyo3(signature = (market, category, start=0, count=80))]
    async fn get_instrument_quote_list(
        &self,
        market: u8,
        category: i32,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExInstrumentQuoteListCmd::new(market, category, start, count);
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|r| crate::ex::ex_quote_row_to_dict(py, r).map(own))
                .collect()
        })
    }

    /// 获取 K 线数据。
    #[pyo3(signature = (category, market, code, start=0, count=700))]
    async fn get_instrument_bars(
        &self,
        category: i32,
        market: u8,
        code: String,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExInstrumentBarsCmd::new(category, market, code, start, count);
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::ex::ex_bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    /// 按日期范围获取历史 K 线（start_date/end_date 为 YYYYMMDD）。
    async fn get_history_instrument_bars_range(
        &self,
        market: u8,
        code: String,
        start_date: u32,
        end_date: u32,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExHistoryInstrumentBarsRangeCmd::new(market, code, start_date, end_date);
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::ex::ex_bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    /// 获取当日分时行情数据。
    async fn get_minute_time_data(&self, market: u8, code: String) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExMinuteTimeDataCmd::new(market, code);
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::ex::ex_minute_to_dict(py, b).map(own))
                .collect()
        })
    }

    /// 获取历史某日分时行情数据（date: YYYYMMDD）。
    async fn get_history_minute_time_data(
        &self,
        market: u8,
        code: String,
        date: u32,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExHistoryMinuteTimeDataCmd::new(market, code, date);
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::ex::ex_minute_to_dict(py, b).map(own))
                .collect()
        })
    }

    /// 获取当日分笔成交数据。
    #[pyo3(signature = (market, code, start=0, count=1800))]
    async fn get_transaction_data(
        &self,
        market: u8,
        code: String,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExTransactionDataCmd::new(market, code, start, count);
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|t| crate::ex::ex_transaction_to_dict(py, t).map(own))
                .collect()
        })
    }

    /// 获取历史某日分笔成交数据（date: YYYYMMDD）。
    #[pyo3(signature = (market, code, date, start=0, count=1800))]
    async fn get_history_transaction_data(
        &self,
        market: u8,
        code: String,
        date: u32,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = GetExHistoryTransactionDataCmd::new(market, code, date, start, count);
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|t| crate::ex::ex_transaction_to_dict(py, t).map(own))
                .collect()
        })
    }

    /// MAC EX 登录（仅 MAC EX 模式有效）。
    async fn login(&self) -> PyResult<bool> {
        let cmd = MacExLoginCmd;
        self.exec(cmd).await
    }

    // ------------------------------------------------------------------ //
    // MAC 协议命令（走 ex 传输层，端口 7727）
    // ------------------------------------------------------------------ //

    /// MAC 协议批量报价（0x122B）。`fields` 为字段位号列表，None 时用 COMMON 预设。
    ///
    /// 位号列表里的 `0xFFFFFFFF` 表示 `PresetField.DEBUG`（请求全部字段）。
    #[pyo3(signature = (stocks, fields=None))]
    async fn symbol_quotes(
        &self,
        stocks: Vec<(u16, String)>,
        fields: Option<Vec<u32>>,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let selection = crate::mac::parse_fields(fields)?;
        let cmd = SymbolQuotesCmd::new(stocks, selection).map_err(crate::py_err)?;
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|q| crate::ex::mac_quote_field_to_dict(py, q).map(own))
                .collect()
        })
    }

    /// MAC 协议 K 线（0x122E）。
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (market, code, period=4, times=1, start=0, count=800, fq=0))]
    async fn symbol_bar(
        &self,
        market: u16,
        code: String,
        period: u16,
        times: u16,
        start: u32,
        count: u16,
        fq: u8,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let cmd = SymbolBarCmd::new(
            market,
            code,
            crate::ex::period_enum(period),
            times,
            start,
            count,
            crate::ex::adjust_enum(fq),
        );
        let bars = self.exec(cmd).await?;
        Python::with_gil(|py| {
            bars.into_iter()
                .map(|b| crate::ex::mac_bar_to_dict(py, b).map(own))
                .collect()
        })
    }

    /// MAC 协议分时图（0x122D）。`query_date` 为 YYYYMMDD，None 表示今天。
    #[pyo3(signature = (market, code, query_date=None))]
    async fn symbol_tick_chart(
        &self,
        market: u16,
        code: String,
        query_date: Option<u32>,
    ) -> PyResult<Py<PyDict>> {
        let date = query_date.map(crate::parse_ymd_date).transpose()?;
        let cmd = SymbolTickChartCmd::new(market, code, date);
        let chart = self.exec(cmd).await?;
        Python::with_gil(|py| crate::ex::mac_tick_chart_to_dict(py, chart).map(own))
    }

    /// MAC 协议逐笔成交（0x122F）。`query_date` 为 YYYYMMDD，None 表示今天。
    #[pyo3(signature = (market, code, query_date=None, start=0, count=2000))]
    async fn symbol_transaction(
        &self,
        market: u16,
        code: String,
        query_date: Option<u32>,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Py<PyDict>>> {
        let date = query_date.map(crate::parse_ymd_date).transpose()?;
        let cmd = SymbolTransactionCmd::new(market, code, date, start, count);
        let rows = self.exec(cmd).await?;
        Python::with_gil(|py| {
            rows.into_iter()
                .map(|t| crate::ex::mac_transaction_to_dict(py, t).map(own))
                .collect()
        })
    }

    /// MAC 协议分时缩略采样（0x254D）。
    async fn chart_sampling(&self, market: u16, code: String) -> PyResult<Vec<f32>> {
        let cmd = ChartSamplingCmd::new(market, code);
        self.exec(cmd).await
    }
}

/// 注册异步扩展行情客户端。
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyAsyncExTdxClient>()?;
    Ok(())
}
