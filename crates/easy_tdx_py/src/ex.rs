//! 扩展行情（ex 协议）PyO3 绑定。
//!
//! 对应 Python 参考实现 `easy_tdx.ex`：端口 7727，不做 setup 握手。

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
use easy_tdx_core::models::ex::{
    ExInstrumentBar, ExInstrumentInfo, ExInstrumentQuote, ExMarketInfo, ExMinuteBar,
    ExQuoteListRow, ExQuoteValue, ExTransactionRecord,
};
use easy_tdx_core::models::mac::{
    MacBar, MacDateTime, MacFieldValue, MacQuoteField, MacTickChart, MacTime, MacTransaction,
};
use easy_tdx_core::transport::ex::{ping_ex_all, DEFAULT_EX_PORT};

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use crate::py_err;

/// 构造 Python `datetime.datetime`。
pub(crate) fn py_datetime<'py>(py: Python<'py>, dt: &MacDateTime) -> PyResult<Bound<'py, PyAny>> {
    let cls = py.import("datetime")?.getattr("datetime")?;
    cls.call1((dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second))
}

/// 构造 Python `datetime.time`。
pub(crate) fn py_time<'py>(py: Python<'py>, t: &MacTime) -> PyResult<Bound<'py, PyAny>> {
    let cls = py.import("datetime")?.getattr("time")?;
    cls.call1((t.hour, t.minute, t.second))
}

/// MAC 自定义字段报价行 → dict（字段平铺到顶层）。
pub(crate) fn mac_quote_field_to_dict<'py>(
    py: Python<'py>,
    q: MacQuoteField,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", q.market)?;
    d.set_item("code", q.code)?;
    d.set_item("name", q.name)?;
    for (key, value) in q.fields {
        match value {
            MacFieldValue::F32(v) => d.set_item(key, v)?,
            MacFieldValue::U32(v) => d.set_item(key, v)?,
            MacFieldValue::I32(v) => d.set_item(key, v)?,
            MacFieldValue::Str(v) => d.set_item(key, v)?,
        }
    }
    Ok(d)
}

/// MAC K 线 → dict。
pub(crate) fn mac_bar_to_dict<'py>(py: Python<'py>, b: MacBar) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("datetime", py_datetime(py, &b.datetime)?)?;
    d.set_item("open", b.open)?;
    d.set_item("high", b.high)?;
    d.set_item("low", b.low)?;
    d.set_item("close", b.close)?;
    d.set_item("vol", b.vol)?;
    d.set_item("amount", b.amount)?;
    d.set_item("float_shares", b.float_shares)?;
    Ok(d)
}

/// MAC 逐笔成交 → dict。
pub(crate) fn mac_transaction_to_dict<'py>(
    py: Python<'py>,
    t: MacTransaction,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("time", py_time(py, &t.time)?)?;
    d.set_item("price", t.price)?;
    d.set_item("vol", t.vol)?;
    d.set_item("trade_count", t.trade_count)?;
    d.set_item("bs_flag", t.bs_flag)?;
    Ok(d)
}

/// MAC 分时图 → dict（`charts` 为逐点列表）。
pub(crate) fn mac_tick_chart_to_dict<'py>(
    py: Python<'py>,
    c: MacTickChart,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", c.market)?;
    d.set_item("code", c.code)?;
    d.set_item("name", c.name)?;
    d.set_item("pre_close", c.pre_close)?;
    d.set_item("open", c.open)?;
    d.set_item("high", c.high)?;
    d.set_item("low", c.low)?;
    d.set_item("close", c.close)?;
    d.set_item("vol", c.vol)?;
    d.set_item("amount", c.amount)?;
    d.set_item("turnover", c.turnover)?;
    d.set_item("avg", c.avg)?;
    let charts = PyList::empty(py);
    for tick in c.charts {
        let t = PyDict::new(py);
        t.set_item("time", py_time(py, &tick.time)?)?;
        t.set_item("price", tick.price)?;
        t.set_item("avg", tick.avg)?;
        t.set_item("vol", tick.vol)?;
        t.set_item("momentum", tick.momentum)?;
        charts.append(t)?;
    }
    d.set_item("charts", charts)?;
    Ok(d)
}

pub(crate) fn ex_market_to_dict<'py>(
    py: Python<'py>,
    m: ExMarketInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", m.market)?;
    d.set_item("category", m.category)?;
    d.set_item("name", m.name)?;
    d.set_item("short_name", m.short_name)?;
    Ok(d)
}

pub(crate) fn ex_instrument_info_to_dict<'py>(
    py: Python<'py>,
    s: ExInstrumentInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("category", s.category)?;
    d.set_item("market", s.market)?;
    d.set_item("code", s.code)?;
    d.set_item("name", s.name)?;
    d.set_item("desc", s.desc)?;
    Ok(d)
}

pub(crate) fn ex_quote_to_dict<'py>(
    py: Python<'py>,
    q: ExInstrumentQuote,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", q.market)?;
    d.set_item("code", q.code)?;
    d.set_item("pre_close", q.pre_close)?;
    d.set_item("open", q.open)?;
    d.set_item("high", q.high)?;
    d.set_item("low", q.low)?;
    d.set_item("price", q.price)?;
    d.set_item("kaicang", q.kaicang)?;
    d.set_item("zongliang", q.zongliang)?;
    d.set_item("xianliang", q.xianliang)?;
    d.set_item("neipan", q.neipan)?;
    d.set_item("waipan", q.waipan)?;
    d.set_item("chicang", q.chicang)?;
    d.set_item("bid1", q.bid1)?;
    d.set_item("bid2", q.bid2)?;
    d.set_item("bid3", q.bid3)?;
    d.set_item("bid4", q.bid4)?;
    d.set_item("bid5", q.bid5)?;
    d.set_item("bid_vol1", q.bid_vol1)?;
    d.set_item("bid_vol2", q.bid_vol2)?;
    d.set_item("bid_vol3", q.bid_vol3)?;
    d.set_item("bid_vol4", q.bid_vol4)?;
    d.set_item("bid_vol5", q.bid_vol5)?;
    d.set_item("ask1", q.ask1)?;
    d.set_item("ask2", q.ask2)?;
    d.set_item("ask3", q.ask3)?;
    d.set_item("ask4", q.ask4)?;
    d.set_item("ask5", q.ask5)?;
    d.set_item("ask_vol1", q.ask_vol1)?;
    d.set_item("ask_vol2", q.ask_vol2)?;
    d.set_item("ask_vol3", q.ask_vol3)?;
    d.set_item("ask_vol4", q.ask_vol4)?;
    d.set_item("ask_vol5", q.ask_vol5)?;
    Ok(d)
}

pub(crate) fn ex_bar_to_dict<'py>(
    py: Python<'py>,
    b: ExInstrumentBar,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("open", b.open)?;
    d.set_item("high", b.high)?;
    d.set_item("low", b.low)?;
    d.set_item("close", b.close)?;
    d.set_item("position", b.position)?;
    d.set_item("trade", b.trade)?;
    d.set_item("amount", b.amount)?;
    d.set_item("year", b.year)?;
    d.set_item("month", b.month)?;
    d.set_item("day", b.day)?;
    d.set_item("hour", b.hour)?;
    d.set_item("minute", b.minute)?;
    Ok(d)
}

pub(crate) fn ex_minute_to_dict<'py>(
    py: Python<'py>,
    b: ExMinuteBar,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("hour", b.hour)?;
    d.set_item("minute", b.minute)?;
    d.set_item("price", b.price)?;
    d.set_item("avg_price", b.avg_price)?;
    d.set_item("volume", b.volume)?;
    d.set_item("open_interest", b.open_interest)?;
    Ok(d)
}

pub(crate) fn ex_transaction_to_dict<'py>(
    py: Python<'py>,
    t: ExTransactionRecord,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("hour", t.hour)?;
    d.set_item("minute", t.minute)?;
    d.set_item("second", t.second)?;
    d.set_item("price", t.price)?;
    d.set_item("volume", t.volume)?;
    d.set_item("zengcang", t.zengcang)?;
    d.set_item("nature", t.nature)?;
    Ok(d)
}

/// 行情列表行：按键的插入顺序还原为 Python dict（等价参考实现的 OrderedDict）。
pub(crate) fn ex_quote_row_to_dict<'py>(
    py: Python<'py>,
    row: ExQuoteListRow,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    for (key, value) in row.fields {
        match value {
            ExQuoteValue::Int(i) => d.set_item(key, i)?,
            ExQuoteValue::Float(f) => d.set_item(key, f)?,
            ExQuoteValue::Str(s) => d.set_item(key, s)?,
        }
    }
    Ok(d)
}

/// 扩展行情客户端（端口 7727）。
#[pyclass(name = "ExTdxClient")]
pub struct PyExTdxClient {
    inner: easy_tdx_core::client::ex::ExTdxClient,
}

#[pymethods]
impl PyExTdxClient {
    #[new]
    #[pyo3(signature = (host=None, port=None, timeout=None, auto_reconnect=true, strict_host=false, mac_ex_mode=false))]
    fn new(
        py: Python<'_>,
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
        // 连接是阻塞网络调用：释放 GIL，避免连接期间（最长一个超时）冻住
        // 解释器里的其它线程。
        let inner = py
            .allow_threads(|| {
                if mac_ex_mode {
                    easy_tdx_core::client::ex::ExTdxClient::with_full_options_mac(
                        &host,
                        port,
                        timeout,
                        auto_reconnect,
                        !strict_host,
                    )
                } else {
                    easy_tdx_core::client::ex::ExTdxClient::with_full_options(
                        &host,
                        port,
                        timeout,
                        auto_reconnect,
                        !strict_host,
                    )
                }
            })
            .map_err(py_err)?;
        Ok(Self { inner })
    }

    /// 当前连接的主机地址。
    #[getter]
    fn host(&self) -> String {
        self.inner.host().to_string()
    }

    /// 当前连接端口。
    #[getter]
    fn port(&self) -> u16 {
        self.inner.port()
    }

    /// 是否处于 MAC EX 模式（请求首字节 0x1C 改写为 0x01）。
    #[getter]
    fn mac_ex_mode(&self) -> bool {
        self.inner.is_mac_ex_mode()
    }

    /// 当前是否持有可用连接。
    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    /// 关闭连接。
    fn close(&mut self) {
        self.inner.close();
    }

    /// 确保连接可用（断开时重建）。
    fn ensure_connected(&mut self, py: Python<'_>) -> PyResult<()> {
        // 重连是阻塞网络调用：释放 GIL。
        let inner = &mut self.inner;
        py.allow_threads(|| inner.ensure_connected())
            .map_err(py_err)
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

    /// 获取扩展行情支持的市场列表。
    fn get_markets<'py>(&mut self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExMarketsCmd;
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter().map(|m| ex_market_to_dict(py, m)).collect()
    }

    /// 获取扩展行情商品总数。
    fn get_instrument_count(&mut self, py: Python<'_>) -> PyResult<u32> {
        let cmd = GetExInstrumentCountCmd;
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }

    /// 获取商品信息列表（分页）。
    #[pyo3(signature = (start, count=100))]
    fn get_instrument_info<'py>(
        &mut self,
        py: Python<'py>,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExInstrumentInfoCmd::new(start, count);
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter()
            .map(|s| ex_instrument_info_to_dict(py, s))
            .collect()
    }

    /// 获取单个商品五档实时行情。
    fn get_instrument_quote<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let cmd = GetExInstrumentQuoteCmd::new(market, code);
        let quote = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        match quote {
            Some(q) => Ok(Some(ex_quote_to_dict(py, q)?)),
            None => Ok(None),
        }
    }

    /// 按类别获取商品行情列表（category=3 期货，category=2 港股）。
    #[pyo3(signature = (market, category, start=0, count=80))]
    fn get_instrument_quote_list<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        category: i32,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExInstrumentQuoteListCmd::new(market, category, start, count);
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter()
            .map(|r| ex_quote_row_to_dict(py, r))
            .collect()
    }

    /// 获取 K 线数据。
    #[pyo3(signature = (category, market, code, start=0, count=700))]
    fn get_instrument_bars<'py>(
        &mut self,
        py: Python<'py>,
        category: i32,
        market: u8,
        code: String,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExInstrumentBarsCmd::new(category, market, code, start, count);
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| ex_bar_to_dict(py, b)).collect()
    }

    /// 按日期范围获取历史 K 线（start_date/end_date 为 YYYYMMDD）。
    fn get_history_instrument_bars_range<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        start_date: u32,
        end_date: u32,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExHistoryInstrumentBarsRangeCmd::new(market, code, start_date, end_date);
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| ex_bar_to_dict(py, b)).collect()
    }

    /// 获取当日分时行情数据。
    fn get_minute_time_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExMinuteTimeDataCmd::new(market, code);
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| ex_minute_to_dict(py, b)).collect()
    }

    /// 获取历史某日分时行情数据（date: YYYYMMDD）。
    fn get_history_minute_time_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        date: u32,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExHistoryMinuteTimeDataCmd::new(market, code, date);
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| ex_minute_to_dict(py, b)).collect()
    }

    /// 获取当日分笔成交数据。
    #[pyo3(signature = (market, code, start=0, count=1800))]
    fn get_transaction_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExTransactionDataCmd::new(market, code, start, count);
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter()
            .map(|t| ex_transaction_to_dict(py, t))
            .collect()
    }

    /// 获取历史某日分笔成交数据（date: YYYYMMDD）。
    #[pyo3(signature = (market, code, date, start=0, count=1800))]
    fn get_history_transaction_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        date: u32,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetExHistoryTransactionDataCmd::new(market, code, date, start, count);
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter()
            .map(|t| ex_transaction_to_dict(py, t))
            .collect()
    }

    /// MAC EX 登录（仅 MAC EX 模式有效）。
    fn login(&mut self, py: Python<'_>) -> PyResult<bool> {
        let cmd = MacExLoginCmd;
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }

    // ------------------------------------------------------------------ //
    // MAC 协议命令（走 ex 传输层，端口 7727）
    // ------------------------------------------------------------------ //

    /// MAC 协议批量报价（0x122B）。`fields` 为字段位号列表，None 时用 COMMON 预设。
    ///
    /// 位号列表里的 `0xFFFFFFFF` 表示 `PresetField.DEBUG`（请求全部字段）。
    #[pyo3(signature = (stocks, fields=None))]
    fn symbol_quotes<'py>(
        &mut self,
        py: Python<'py>,
        stocks: Vec<(u16, String)>,
        fields: Option<Vec<u32>>,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let selection = crate::mac::parse_fields(fields)?;
        let cmd = SymbolQuotesCmd::new(stocks, selection).map_err(py_err)?;
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter()
            .map(|q| mac_quote_field_to_dict(py, q))
            .collect()
    }

    /// MAC 协议 K 线（0x122E）。
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (market, code, period=4, times=1, start=0, count=800, fq=0))]
    fn symbol_bar<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        period: u16,
        times: u16,
        start: u32,
        count: u16,
        fq: u8,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = SymbolBarCmd::new(
            market,
            code,
            period_enum(period),
            times,
            start,
            count,
            adjust_enum(fq),
        );
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| mac_bar_to_dict(py, b)).collect()
    }

    /// MAC 协议分时图（0x122D）。`query_date` 为 YYYYMMDD，None 表示今天。
    #[pyo3(signature = (market, code, query_date=None))]
    fn symbol_tick_chart<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        query_date: Option<u32>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let date = query_date.map(crate::parse_ymd_date).transpose()?;
        let cmd = SymbolTickChartCmd::new(market, code, date);
        let chart = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        mac_tick_chart_to_dict(py, chart)
    }

    /// MAC 协议逐笔成交（0x122F）。`query_date` 为 YYYYMMDD，None 表示今天。
    #[pyo3(signature = (market, code, query_date=None, start=0, count=2000))]
    fn symbol_transaction<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        query_date: Option<u32>,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let date = query_date.map(crate::parse_ymd_date).transpose()?;
        let cmd = SymbolTransactionCmd::new(market, code, date, start, count);
        let rows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        rows.into_iter()
            .map(|t| mac_transaction_to_dict(py, t))
            .collect()
    }

    /// MAC 协议分时缩略采样（0x254D）。
    fn chart_sampling(&mut self, py: Python<'_>, market: u16, code: String) -> PyResult<Vec<f32>> {
        let cmd = ChartSamplingCmd::new(market, code);
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }
}

/// MAC `Period` 枚举值 → Rust 枚举。
pub(crate) fn period_enum(value: u16) -> easy_tdx_core::models::mac_enums::Period {
    easy_tdx_core::models::mac_enums::Period::from_u16(value)
        .unwrap_or(easy_tdx_core::models::mac_enums::Period::Daily)
}

/// MAC `Adjust` 枚举值 → Rust 枚举。
pub(crate) fn adjust_enum(value: u8) -> easy_tdx_core::models::mac_enums::Adjust {
    easy_tdx_core::models::mac_enums::Adjust::from_u8(value)
        .unwrap_or(easy_tdx_core::models::mac_enums::Adjust::None)
}

/// 解析扩展行情市场列表响应体。
#[pyfunction]
pub(crate) fn parse_ex_markets(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExMarketsCmd.parse_response(body).map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|m| ex_market_to_dict(py, m).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情商品总数响应体。
#[pyfunction]
pub(crate) fn parse_ex_instrument_count(body: &[u8]) -> PyResult<u32> {
    GetExInstrumentCountCmd.parse_response(body).map_err(py_err)
}

/// 解析扩展行情商品信息响应体。
#[pyfunction]
pub(crate) fn parse_ex_instrument_info(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExInstrumentInfoCmd::new(0, 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|s| ex_instrument_info_to_dict(py, s).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情五档报价响应体。
#[pyfunction]
pub(crate) fn parse_ex_instrument_quote(body: &[u8]) -> PyResult<Option<Py<PyDict>>> {
    let quote = GetExInstrumentQuoteCmd::new(0, String::new())
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        quote
            .map(|q| ex_quote_to_dict(py, q).map(|d| d.unbind()))
            .transpose()
    })
}

/// 解析扩展行情行情列表响应体（需指定类别：3=期货，2=港股）。
#[pyfunction]
#[pyo3(signature = (body, category))]
pub(crate) fn parse_ex_instrument_quote_list(
    body: &[u8],
    category: i32,
) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExInstrumentQuoteListCmd::new(0, category, 0, 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|r| ex_quote_row_to_dict(py, r).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情 K 线响应体（需指定 category 以确定时间戳格式）。
#[pyfunction]
#[pyo3(signature = (body, category))]
pub(crate) fn parse_ex_instrument_bars(body: &[u8], category: i32) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExInstrumentBarsCmd::new(category, 0, String::new(), 0, 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|b| ex_bar_to_dict(py, b).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情历史 K 线响应体。
#[pyfunction]
pub(crate) fn parse_ex_history_bars_range(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExHistoryInstrumentBarsRangeCmd::new(0, String::new(), 0, 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|b| ex_bar_to_dict(py, b).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情当日分时响应体。
#[pyfunction]
pub(crate) fn parse_ex_minute_time(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExMinuteTimeDataCmd::new(0, String::new())
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|b| ex_minute_to_dict(py, b).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情历史分时响应体。
#[pyfunction]
pub(crate) fn parse_ex_history_minute_time(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExHistoryMinuteTimeDataCmd::new(0, String::new(), 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|b| ex_minute_to_dict(py, b).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情当日逐笔成交响应体。
#[pyfunction]
pub(crate) fn parse_ex_transaction_data(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExTransactionDataCmd::new(0, String::new(), 0, 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|t| ex_transaction_to_dict(py, t).map(|d| d.unbind()))
            .collect()
    })
}

/// 解析扩展行情历史逐笔成交响应体。
#[pyfunction]
pub(crate) fn parse_ex_history_transaction_data(body: &[u8]) -> PyResult<Vec<Py<PyDict>>> {
    let rows = GetExHistoryTransactionDataCmd::new(0, String::new(), 0, 0, 0)
        .parse_response(body)
        .map_err(py_err)?;
    Python::with_gil(|py| {
        rows.into_iter()
            .map(|t| ex_transaction_to_dict(py, t).map(|d| d.unbind()))
            .collect()
    })
}

/// 注册 ex 协议相关的类与函数。
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyExTdxClient>()?;
    m.add_function(wrap_pyfunction!(parse_ex_markets, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_instrument_count, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_instrument_info, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_instrument_quote, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_instrument_quote_list, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_instrument_bars, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_history_bars_range, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_minute_time, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_history_minute_time, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_transaction_data, m)?)?;
    m.add_function(wrap_pyfunction!(parse_ex_history_transaction_data, m)?)?;
    Ok(())
}
