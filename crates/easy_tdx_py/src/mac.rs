//! MAC 协议 PyO3 绑定。
//!
//! 暴露：
//!
//! * `MacClient` —— 同步 MAC 协议客户端（对应 Python `easy_tdx.mac.client.MacClient`）；
//! * `parse_mac_*` —— 一批**离线**解析函数（无需网络，便于单元测试）；
//! * `mac_field_bits` / `mac_preset_bits` / `mac_build_bitmap` —— 字段位图辅助；
//! * `mac_enum_values` —— Rust 侧枚举取值（供 Python 端校验枚举一致性）。
//!
//! 所有返回值均为普通 Python 数据（`dict` / `list` / 基础类型），
//! DataFrame 的整形由 Python 层 `easy_tdx.mac` 负责（列名/列序与参考实现一致）。

use easy_tdx_core::codec::bitmap::{FieldSelection, PresetField};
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
use easy_tdx_core::models::mac::{
    AuctionItem, BelongBoardInfo, BoardInfo, CapitalFlowData, FileMeta, GoodsItem, KlineOffsetInfo,
    MacBar, MacDate, MacDateTime, MacFieldValue, MacMultiTickChart, MacMultiTickDay, MacQuoteField,
    MacSession, MacSymbolInfo, MacTick, MacTickChart, MacTime, MacTransaction, ServerSession,
    UnusualItem,
};
use easy_tdx_core::models::mac_enums::{
    Adjust, BoardType, Category, ExBoardType, ExMarket, FilterType, Period, SortOrder, SortType,
};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyModule};

use crate::py_err;

/// 字段选择里的“调试全字段”哨兵值（等价于 `PresetField.DEBUG`）。
const DEBUG_FIELDS_SENTINEL: u32 = u32::MAX;

/// MAC 协议默认端口。
const MAC_PORT: u16 = 7709;

// ===========================================================================
// 基础类型转换
// ===========================================================================

pub(crate) fn datetime_to_py<'py>(
    py: Python<'py>,
    dt: &MacDateTime,
) -> PyResult<Bound<'py, PyAny>> {
    let cls = py.import("datetime")?.getattr("datetime")?;
    cls.call1((dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second))
}

pub(crate) fn time_to_py<'py>(py: Python<'py>, t: &MacTime) -> PyResult<Bound<'py, PyAny>> {
    let cls = py.import("datetime")?.getattr("time")?;
    cls.call1((t.hour, t.minute, t.second))
}

pub(crate) fn date_to_py<'py>(py: Python<'py>, d: &MacDate) -> PyResult<Bound<'py, PyAny>> {
    let cls = py.import("datetime")?.getattr("date")?;
    cls.call1((d.year, d.month, d.day))
}

pub(crate) fn field_value_to_py<'py>(
    py: Python<'py>,
    value: &MacFieldValue,
) -> PyResult<Bound<'py, PyAny>> {
    Ok(match value {
        MacFieldValue::F32(v) => (*v as f64).into_pyobject(py)?.into_any(),
        MacFieldValue::U32(v) => v.into_pyobject(py)?.into_any(),
        MacFieldValue::I32(v) => v.into_pyobject(py)?.into_any(),
        MacFieldValue::Str(v) => v.as_str().into_pyobject(py)?.into_any(),
    })
}

/// `MacQuoteField` → 行字典（字段值**平铺**到顶层，与参考实现的
/// `_flatten_quote_fields` 一致）。
pub(crate) fn quote_to_dict<'py>(
    py: Python<'py>,
    q: &MacQuoteField,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", q.market)?;
    d.set_item("code", q.code.as_str())?;
    d.set_item("name", q.name.as_str())?;
    for (name, value) in &q.fields {
        d.set_item(name.as_str(), field_value_to_py(py, value)?)?;
    }
    Ok(d)
}

pub(crate) fn bar_to_dict<'py>(py: Python<'py>, b: &MacBar) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("datetime", datetime_to_py(py, &b.datetime)?)?;
    d.set_item("open", b.open as f64)?;
    d.set_item("high", b.high as f64)?;
    d.set_item("low", b.low as f64)?;
    d.set_item("close", b.close as f64)?;
    d.set_item("vol", b.vol as f64)?;
    d.set_item("amount", b.amount as f64)?;
    d.set_item("float_shares", b.float_shares as f64)?;
    Ok(d)
}

pub(crate) fn tick_to_dict<'py>(py: Python<'py>, t: &MacTick) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("time", time_to_py(py, &t.time)?)?;
    d.set_item("price", t.price as f64)?;
    d.set_item("avg", t.avg as f64)?;
    d.set_item("vol", t.vol)?;
    d.set_item("momentum", t.momentum as f64)?;
    Ok(d)
}

pub(crate) fn tick_chart_to_dict<'py>(
    py: Python<'py>,
    c: &MacTickChart,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", c.market)?;
    d.set_item("code", c.code.as_str())?;
    d.set_item("name", c.name.as_str())?;
    d.set_item("pre_close", c.pre_close as f64)?;
    d.set_item("open", c.open as f64)?;
    d.set_item("high", c.high as f64)?;
    d.set_item("low", c.low as f64)?;
    d.set_item("close", c.close as f64)?;
    d.set_item("vol", c.vol)?;
    d.set_item("amount", c.amount as f64)?;
    d.set_item("turnover", c.turnover as f64)?;
    d.set_item("avg", c.avg as f64)?;
    let charts: Vec<Bound<'py, PyDict>> = c
        .charts
        .iter()
        .map(|t| tick_to_dict(py, t))
        .collect::<PyResult<_>>()?;
    d.set_item("charts", charts)?;
    Ok(d)
}

pub(crate) fn multi_tick_day_to_dict<'py>(
    py: Python<'py>,
    day: &MacMultiTickDay,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("date", date_to_py(py, &day.date)?)?;
    d.set_item("pre_close", day.pre_close as f64)?;
    let ticks: Vec<Bound<'py, PyDict>> = day
        .ticks
        .iter()
        .map(|t| tick_to_dict(py, t))
        .collect::<PyResult<_>>()?;
    d.set_item("ticks", ticks)?;
    Ok(d)
}

pub(crate) fn multi_tick_chart_to_dict<'py>(
    py: Python<'py>,
    c: &MacMultiTickChart,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", c.market)?;
    d.set_item("code", c.code.as_str())?;
    d.set_item("name", c.name.as_str())?;
    d.set_item("pre_close", c.pre_close as f64)?;
    d.set_item("open", c.open as f64)?;
    d.set_item("high", c.high as f64)?;
    d.set_item("low", c.low as f64)?;
    d.set_item("close", c.close as f64)?;
    d.set_item("vol", c.vol)?;
    d.set_item("amount", c.amount as f64)?;
    d.set_item("turnover", c.turnover as f64)?;
    d.set_item("avg", c.avg as f64)?;
    let charts: Vec<Bound<'py, PyDict>> = c
        .charts
        .iter()
        .map(|day| multi_tick_day_to_dict(py, day))
        .collect::<PyResult<_>>()?;
    d.set_item("charts", charts)?;
    Ok(d)
}

pub(crate) fn transaction_to_dict<'py>(
    py: Python<'py>,
    t: &MacTransaction,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("time", time_to_py(py, &t.time)?)?;
    d.set_item("price", t.price as f64)?;
    d.set_item("vol", t.vol)?;
    d.set_item("trade_count", t.trade_count)?;
    d.set_item("bs_flag", t.bs_flag)?;
    Ok(d)
}

pub(crate) fn symbol_info_to_dict<'py>(
    py: Python<'py>,
    info: &MacSymbolInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", info.market)?;
    d.set_item("code", info.code.as_str())?;
    d.set_item("name", info.name.as_str())?;
    match &info.time {
        Some(dt) => d.set_item("time", datetime_to_py(py, dt)?)?,
        None => d.set_item("time", py.None())?,
    }
    d.set_item("activity", info.activity)?;
    d.set_item("pre_close", info.pre_close as f64)?;
    d.set_item("open", info.open as f64)?;
    d.set_item("high", info.high as f64)?;
    d.set_item("low", info.low as f64)?;
    d.set_item("close", info.close as f64)?;
    d.set_item("momentum", info.momentum as f64)?;
    d.set_item("vol", info.vol)?;
    d.set_item("amount", info.amount as f64)?;
    d.set_item("inside_volume", info.inside_volume)?;
    d.set_item("outside_volume", info.outside_volume)?;
    d.set_item("turnover", info.turnover as f64)?;
    d.set_item("avg", info.avg as f64)?;
    Ok(d)
}

pub(crate) fn board_info_to_dict<'py>(
    py: Python<'py>,
    b: &BoardInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", b.market)?;
    d.set_item("code", b.code.as_str())?;
    d.set_item("name", b.name.as_str())?;
    d.set_item("price", b.price as f64)?;
    d.set_item("rise_speed", b.rise_speed as f64)?;
    d.set_item("pre_close", b.pre_close as f64)?;
    d.set_item("symbol_market", b.symbol_market)?;
    d.set_item("symbol_code", b.symbol_code.as_str())?;
    d.set_item("symbol_name", b.symbol_name.as_str())?;
    d.set_item("symbol_price", b.symbol_price as f64)?;
    d.set_item("symbol_rise_speed", b.symbol_rise_speed as f64)?;
    d.set_item("symbol_pre_close", b.symbol_pre_close as f64)?;
    Ok(d)
}

pub(crate) fn auction_to_dict<'py>(
    py: Python<'py>,
    a: &AuctionItem,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("time", time_to_py(py, &a.time)?)?;
    d.set_item("price", a.price as f64)?;
    d.set_item("matched", a.matched)?;
    d.set_item("unmatched", a.unmatched)?;
    Ok(d)
}

pub(crate) fn unusual_to_dict<'py>(
    py: Python<'py>,
    u: &UnusualItem,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("index", u.index)?;
    d.set_item("market", u.market)?;
    d.set_item("code", u.code.as_str())?;
    d.set_item("name", u.name.as_str())?;
    d.set_item("time", time_to_py(py, &u.time)?)?;
    d.set_item("desc", u.desc.as_str())?;
    d.set_item("value", u.value.as_str())?;
    d.set_item("unusual_type", u.unusual_type)?;
    Ok(d)
}

pub(crate) fn capital_flow_to_dict<'py>(
    py: Python<'py>,
    c: &CapitalFlowData,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("date", c.date.as_str())?;
    d.set_item("main_in", c.main_in)?;
    d.set_item("main_out", c.main_out)?;
    d.set_item("main_net", c.main_net)?;
    d.set_item("small_in", c.small_in)?;
    d.set_item("small_out", c.small_out)?;
    d.set_item("small_net", c.small_net)?;
    d.set_item("mid_in", c.mid_in)?;
    d.set_item("mid_out", c.mid_out)?;
    d.set_item("mid_net", c.mid_net)?;
    d.set_item("large_in", c.large_in)?;
    d.set_item("large_out", c.large_out)?;
    d.set_item("large_net", c.large_net)?;
    Ok(d)
}

pub(crate) fn belong_board_to_dict<'py>(
    py: Python<'py>,
    b: &BelongBoardInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("board_type", b.board_type)?;
    d.set_item("market", b.market)?;
    d.set_item("board_code", b.board_code.as_str())?;
    d.set_item("board_name", b.board_name.as_str())?;
    d.set_item("close", b.close)?;
    d.set_item("pre_close", b.pre_close)?;
    Ok(d)
}

pub(crate) fn session_to_dict<'py>(
    py: Python<'py>,
    s: &MacSession,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("open", s.open.as_str())?;
    d.set_item("close", s.close.as_str())?;
    Ok(d)
}

pub(crate) fn server_session_to_dict<'py>(
    py: Python<'py>,
    s: &ServerSession,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("today", s.today.as_str())?;
    d.set_item("last_trading_day", s.last_trading_day.as_str())?;
    let s1: Vec<Bound<'py, PyDict>> = s
        .sessions_1
        .iter()
        .map(|x| session_to_dict(py, x))
        .collect::<PyResult<_>>()?;
    d.set_item("sessions_1", s1)?;
    let s2: Vec<Bound<'py, PyDict>> = s
        .sessions_2
        .iter()
        .map(|x| session_to_dict(py, x))
        .collect::<PyResult<_>>()?;
    d.set_item("sessions_2", s2)?;
    d.set_item("market_param_1", s.market_param_1)?;
    d.set_item("market_param_2", s.market_param_2)?;
    Ok(d)
}

pub(crate) fn kline_offset_to_dict<'py>(
    py: Python<'py>,
    k: &KlineOffsetInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("total", k.total)?;
    d.set_item("returned", k.returned)?;
    Ok(d)
}

pub(crate) fn file_meta_to_dict<'py>(
    py: Python<'py>,
    f: &FileMeta,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("offset", f.offset)?;
    d.set_item("size", f.size)?;
    d.set_item("flag", f.flag)?;
    d.set_item("hash", f.hash.as_str())?;
    Ok(d)
}

pub(crate) fn goods_item_to_dict<'py>(
    py: Python<'py>,
    g: &GoodsItem,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("name", g.name.as_str())?;
    d.set_item("category", g.category)?;
    d.set_item("u", g.u)?;
    d.set_item("index", g.index)?;
    d.set_item("switch", g.switch)?;
    d.set_item("code", g.code.iter().map(|v| *v as f64).collect::<Vec<_>>())?;
    d.set_item("c1", g.c1)?;
    d.set_item("c2", g.c2)?;
    Ok(d)
}

// ===========================================================================
// 参数解析
// ===========================================================================

pub(crate) fn parse_period(value: u16) -> PyResult<Period> {
    Period::from_u16(value)
        .ok_or_else(|| PyValueError::new_err(format!("invalid mac period: {value}")))
}

pub(crate) fn parse_adjust(value: u8) -> PyResult<Adjust> {
    Adjust::from_u8(value)
        .ok_or_else(|| PyValueError::new_err(format!("invalid mac adjust: {value}")))
}

pub(crate) fn parse_board_type(value: u8) -> PyResult<BoardType> {
    BoardType::from_u8(value)
        .ok_or_else(|| PyValueError::new_err(format!("invalid mac board type: {value}")))
}

pub(crate) fn parse_sort_type(value: u16) -> PyResult<SortType> {
    SortType::from_u16(value)
        .ok_or_else(|| PyValueError::new_err(format!("invalid mac sort type: {value}")))
}

pub(crate) fn parse_sort_order(value: u8) -> PyResult<SortOrder> {
    SortOrder::from_u8(value)
        .ok_or_else(|| PyValueError::new_err(format!("invalid mac sort order: {value}")))
}

pub(crate) fn parse_filter_types(values: Option<Vec<u8>>) -> PyResult<Vec<FilterType>> {
    let mut out = Vec::new();
    if let Some(list) = values {
        for v in list {
            out.push(
                FilterType::from_u8(v).ok_or_else(|| {
                    PyValueError::new_err(format!("invalid mac filter type: {v}"))
                })?,
            );
        }
    }
    Ok(out)
}

/// `YYYYMMDD` 整数 → [`MacDate`]，并校验日历合法性。
///
/// 非法日期（如 `20230230`、`0`）抛 `ValueError`：参考实现用
/// `datetime.date(y, m, d)` 构造日期，同样会抛 `ValueError`；这里保持一致，
/// 避免把非法日期发给服务端后只得到空数据。
pub(crate) fn parse_date(value: Option<u32>) -> PyResult<Option<MacDate>> {
    value.map(crate::parse_ymd_date).transpose()
}

/// 字段选择：`None` 表示“使用命令自身的默认预设”，`Some(bits)` 表示显式选择。
///
/// `bits` 为字段位号；`0xFFFFFFFF` 表示 `PresetField.DEBUG`（全字段）。
pub(crate) fn parse_fields(bits: Option<Vec<u32>>) -> PyResult<Option<FieldSelection>> {
    let Some(list) = bits else {
        return Ok(None);
    };
    if list.contains(&DEBUG_FIELDS_SENTINEL) {
        return Ok(Some(FieldSelection::from_preset(PresetField::Debug)));
    }
    let mut selection = FieldSelection::none();
    for b in list {
        if b > 159 {
            return Err(PyValueError::new_err(format!(
                "invalid mac field bit: {b} (expected 0..=159)"
            )));
        }
        selection = selection.add_bit(b as u8);
    }
    // 字段位图只有 16 字节，位号 >= 128 的字段无法表达。
    selection
        .validate()
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(Some(selection))
}

pub(crate) fn preset_from_name(name: &str) -> Option<PresetField> {
    Some(match name {
        "NONE" => PresetField::None,
        "OHLC" => PresetField::Ohlc,
        "BASIC" => PresetField::Basic,
        "QUOTE" => PresetField::Quote,
        "VOLUME" => PresetField::Volume,
        "FUNDAMENTAL" => PresetField::Fundamental,
        "ENHANCED" => PresetField::Enhanced,
        "AH_CODE_FIELDS" => PresetField::AhCodeFields,
        "BOARD_STATS" => PresetField::BoardStats,
        "HANDICAP" => PresetField::Handicap,
        "COMMON" => PresetField::Common,
        "DEBUG" => PresetField::Debug,
        "ALL" => PresetField::All,
        _ => return None,
    })
}

/// 预定义字段集合的位号列表（供 Python 层校验枚举一致性）。
#[pyfunction]
pub(crate) fn mac_preset_field_bits(name: &str) -> PyResult<Vec<u16>> {
    let preset = preset_from_name(name)
        .ok_or_else(|| PyValueError::new_err(format!("unknown mac field preset: {name}")))?;
    Ok(preset.bits().into_iter().map(u16::from).collect())
}

// ===========================================================================
// 客户端
// ===========================================================================

/// MAC 协议同步客户端。
///
/// 与标准 `PyTdxClient` 的差别：候选节点来自 `config::get_mac_hosts()`，
/// 端口默认 7709，请求帧使用 MAC 的 10 字节头。
#[pyclass]
pub struct MacClient {
    host: String,
    port: u16,
    timeout: f64,
    auto_reconnect: bool,
    heartbeat_interval: f64,
    strict_host: bool,
    inner: Option<easy_tdx_core::client::mac::MacClient>,
}

impl MacClient {
    /// 惰性建立底层连接（首次使用时才真正连网）。
    fn client(&mut self, py: Python<'_>) -> PyResult<&mut easy_tdx_core::client::mac::MacClient> {
        if self.inner.is_none() {
            let host = self.host.clone();
            let port = self.port;
            let timeout = self.timeout;
            let auto_reconnect = self.auto_reconnect;
            let heartbeat_interval = self.heartbeat_interval;
            let strict_host = !self.strict_host;
            // 首次连接是阻塞网络调用：释放 GIL，避免连接期间冻住其它线程。
            let inner = py
                .allow_threads(|| {
                    easy_tdx_core::client::mac::MacClient::with_full_options(
                        &host,
                        port,
                        timeout,
                        auto_reconnect,
                        heartbeat_interval,
                        strict_host,
                    )
                })
                .map_err(py_err)?;
            self.inner = Some(inner);
        }
        self.inner
            .as_mut()
            .ok_or_else(|| PyRuntimeError::new_err("MAC 客户端尚未初始化，请先调用 connect()"))
    }

    /// 执行命令（释放 GIL）。
    fn exec<C>(&mut self, py: Python<'_>, cmd: &C) -> PyResult<C::Response>
    where
        C: Command + Sync,
        C::Response: Send,
    {
        let client = self.client(py)?;
        py.allow_threads(|| client.execute(cmd)).map_err(py_err)
    }
}

#[pymethods]
impl MacClient {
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
        Ok(Self {
            host,
            port,
            timeout,
            auto_reconnect,
            heartbeat_interval,
            strict_host,
            inner: None,
        })
    }

    /// 当前连接的主机地址。
    #[getter]
    fn host(&self) -> String {
        self.inner
            .as_ref()
            .map(|c| c.host().to_string())
            .unwrap_or_else(|| self.host.clone())
    }

    /// 当前使用的端口。
    #[getter]
    fn port(&self) -> u16 {
        self.inner.as_ref().map(|c| c.port()).unwrap_or(self.port)
    }

    /// 超时秒数。
    #[getter]
    fn timeout(&self) -> f64 {
        self.inner
            .as_ref()
            .map(|c| c.timeout())
            .unwrap_or(self.timeout)
    }

    /// 当前是否持有可用连接。
    fn is_connected(&self) -> bool {
        self.inner
            .as_ref()
            .map(|c| c.is_connected())
            .unwrap_or(false)
    }

    /// 建立连接（已连接时先关闭旧连接）。
    fn connect(&mut self, py: Python<'_>) -> PyResult<()> {
        let client = self.client(py)?;
        py.allow_threads(|| client.connect()).map_err(py_err)
    }

    /// 关闭连接。
    fn close(&mut self) {
        if let Some(inner) = self.inner.as_mut() {
            inner.close();
        }
    }

    /// 确保连接可用（断开时重建）。
    fn ensure_connected(&mut self, py: Python<'_>) -> PyResult<()> {
        let client = self.client(py)?;
        py.allow_threads(|| client.ensure_connected())
            .map_err(py_err)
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
    fn symbol_quotes<'py>(
        &mut self,
        py: Python<'py>,
        stocks: Vec<(u16, String)>,
        fields: Option<Vec<u32>>,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = SymbolQuotesCmd::new(stocks, parse_fields(fields)?).map_err(py_err)?;
        let quotes = self.exec(py, &cmd)?;
        quotes.iter().map(|q| quote_to_dict(py, q)).collect()
    }

    /// 板块成分股报价（行字典，字段值平铺到顶层）。
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (board_code, sort_type, sort_order, start, page_size, fields=None, exclude_flags=None))]
    fn board_members_quotes<'py>(
        &mut self,
        py: Python<'py>,
        board_code: u32,
        sort_type: u16,
        sort_order: u8,
        start: u32,
        page_size: u16,
        fields: Option<Vec<u32>>,
        exclude_flags: Option<Vec<u8>>,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let mut cmd =
            BoardMembersQuotesCmd::new(board_code, parse_sort_type(sort_type)?, start, page_size);
        cmd.sort_order = parse_sort_order(sort_order)?;
        if let Some(selection) = parse_fields(fields)? {
            cmd = cmd.with_fields(selection);
        }
        cmd = cmd.with_exclude_flags(parse_filter_types(exclude_flags)?);
        let quotes = self.exec(py, &cmd)?;
        quotes.iter().map(|q| quote_to_dict(py, q)).collect()
    }

    // ------------------------------------------------------------------ //
    // K 线
    // ------------------------------------------------------------------ //

    /// K 线数据。
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (market, code, period, times, start, count, adjust))]
    fn symbol_bar<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        period: u16,
        times: u16,
        start: u32,
        count: u16,
        adjust: u8,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = SymbolBarCmd::new(
            market,
            code,
            parse_period(period)?,
            times,
            start,
            count,
            parse_adjust(adjust)?,
        );
        let bars = self.exec(py, &cmd)?;
        bars.iter().map(|b| bar_to_dict(py, b)).collect()
    }

    /// K 线偏移信息。
    #[pyo3(signature = (offset=0, count=128000))]
    fn kline_offset<'py>(
        &mut self,
        py: Python<'py>,
        offset: u32,
        count: u32,
    ) -> PyResult<Bound<'py, PyDict>> {
        let cmd = KlineOffsetCmd::new(offset, count);
        let info = self.exec(py, &cmd)?;
        kline_offset_to_dict(py, &info)
    }

    // ------------------------------------------------------------------ //
    // 分时 / 逐笔
    // ------------------------------------------------------------------ //

    /// 单日分时图。
    #[pyo3(signature = (market, code, date=None))]
    fn symbol_tick_chart<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        date: Option<u32>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let cmd = SymbolTickChartCmd::new(market, code, parse_date(date)?);
        let chart = self.exec(py, &cmd)?;
        tick_chart_to_dict(py, &chart)
    }

    /// 多日分时图。
    #[pyo3(signature = (market, code, date=None, days=5))]
    fn tick_charts<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        date: Option<u32>,
        days: u16,
    ) -> PyResult<Bound<'py, PyDict>> {
        let cmd = TickChartsCmd::new(market, code, parse_date(date)?, days);
        let chart = self.exec(py, &cmd)?;
        multi_tick_chart_to_dict(py, &chart)
    }

    /// 分时缩略采样价格点。
    fn chart_sampling(&mut self, py: Python<'_>, market: u16, code: String) -> PyResult<Vec<f64>> {
        let cmd = ChartSamplingCmd::new(market, code);
        let prices = self.exec(py, &cmd)?;
        Ok(prices.iter().map(|v| *v as f64).collect())
    }

    /// 逐笔成交。
    #[pyo3(signature = (market, code, date=None, start=0, count=1000))]
    fn symbol_transaction<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        date: Option<u32>,
        start: u32,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = SymbolTransactionCmd::new(market, code, parse_date(date)?, start, count);
        let items = self.exec(py, &cmd)?;
        items.iter().map(|t| transaction_to_dict(py, t)).collect()
    }

    // ------------------------------------------------------------------ //
    // 个股信息
    // ------------------------------------------------------------------ //

    /// 个股简要特征。
    fn symbol_info<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
    ) -> PyResult<Bound<'py, PyDict>> {
        let cmd = SymbolInfoCmd::new(market, code);
        let info = self.exec(py, &cmd)?;
        symbol_info_to_dict(py, &info)
    }

    /// 集合竞价数据。
    #[pyo3(signature = (market, code, start=0, count=500))]
    fn symbol_auction<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
        start: u32,
        count: u32,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = SymbolAuctionCmd::new(market, code, start, count);
        let items = self.exec(py, &cmd)?;
        items.iter().map(|a| auction_to_dict(py, a)).collect()
    }

    /// 资金流向（无数据时返回 `None`）。
    fn symbol_capital_flow<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let cmd = SymbolCapitalFlowCmd::new(market, code);
        let data = self.exec(py, &cmd)?;
        match data {
            Some(d) => Ok(Some(capital_flow_to_dict(py, &d)?)),
            None => Ok(None),
        }
    }

    /// 个股所属板块。
    fn symbol_belong_board<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        code: String,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = SymbolBelongBoardCmd::new(market, code);
        let items = self.exec(py, &cmd)?;
        items.iter().map(|b| belong_board_to_dict(py, b)).collect()
    }

    // ------------------------------------------------------------------ //
    // 板块
    // ------------------------------------------------------------------ //

    /// 板块列表。
    #[pyo3(signature = (board_type, start=0, page_size=150))]
    fn board_list<'py>(
        &mut self,
        py: Python<'py>,
        board_type: u8,
        start: u16,
        page_size: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = BoardListCmd::new(parse_board_type(board_type)?, start, page_size);
        let items = self.exec(py, &cmd)?;
        items.iter().map(|b| board_info_to_dict(py, b)).collect()
    }

    // ------------------------------------------------------------------ //
    // 异动 / 服务器 / 扩展市场 / 文件
    // ------------------------------------------------------------------ //

    /// 异动数据。
    #[pyo3(signature = (market, start=0, count=600))]
    fn unusual<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = UnusualCmd::new(market, start, count);
        let items = self.exec(py, &cmd)?;
        items.iter().map(|u| unusual_to_dict(py, u)).collect()
    }

    /// 服务器交易时段信息。
    fn server_info<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let cmd = ServerInfoCmd::new();
        let info = self.exec(py, &cmd)?;
        server_session_to_dict(py, &info)
    }

    /// 扩展市场商品列表。
    #[pyo3(signature = (market, start=0, count=600))]
    fn goods_list<'py>(
        &mut self,
        py: Python<'py>,
        market: u16,
        start: u32,
        count: u32,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GoodsListCmd::new(market, start, count).map_err(py_err)?;
        let items = self.exec(py, &cmd)?;
        items.iter().map(|g| goods_item_to_dict(py, g)).collect()
    }

    /// 远程文件元信息。
    #[pyo3(signature = (filename, offset=0))]
    fn file_list<'py>(
        &mut self,
        py: Python<'py>,
        filename: String,
        offset: u32,
    ) -> PyResult<Bound<'py, PyDict>> {
        let cmd = FileListCmd::new(filename, offset);
        let meta = self.exec(py, &cmd)?;
        file_meta_to_dict(py, &meta)
    }

    /// 下载远程文件的一个分片。
    #[pyo3(signature = (filename, index=1, offset=0, size=30000))]
    fn file_download(
        &mut self,
        py: Python<'_>,
        filename: String,
        index: u32,
        offset: u32,
        size: u32,
    ) -> PyResult<Vec<u8>> {
        let cmd = FileDownloadCmd::new(filename, index, offset, size);
        self.exec(py, &cmd)
    }
}

// ===========================================================================
// 离线解析函数
// ===========================================================================

#[pyfunction]
pub(crate) fn parse_mac_symbol_quotes<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = SymbolQuotesCmd::new(vec![(1u16, String::new())], None).map_err(py_err)?;
    let quotes = cmd.parse_response(body).map_err(py_err)?;
    quotes.iter().map(|q| quote_to_dict(py, q)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_board_members_quotes<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = BoardMembersQuotesCmd::new(0, SortType::ChangePct, 0, 0);
    let quotes = cmd.parse_response(body).map_err(py_err)?;
    quotes.iter().map(|q| quote_to_dict(py, q)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_bar<'py>(
    py: Python<'py>,
    body: &[u8],
    period: u16,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = SymbolBarCmd::new(
        1,
        String::new(),
        parse_period(period)?,
        1,
        0,
        0,
        Adjust::None,
    );
    let bars = cmd.parse_response(body).map_err(py_err)?;
    bars.iter().map(|b| bar_to_dict(py, b)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_board_list<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = BoardListCmd::new(BoardType::All, 0, 0);
    let items = cmd.parse_response(body).map_err(py_err)?;
    items.iter().map(|b| board_info_to_dict(py, b)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_kline_offset<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = KlineOffsetCmd::new(0, 0);
    let info = cmd.parse_response(body).map_err(py_err)?;
    kline_offset_to_dict(py, &info)
}

#[pyfunction]
pub(crate) fn parse_mac_server_info<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = ServerInfoCmd::new();
    let info = cmd.parse_response(body).map_err(py_err)?;
    server_session_to_dict(py, &info)
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_auction<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = SymbolAuctionCmd::new(1, String::new(), 0, 0);
    let items = cmd.parse_response(body).map_err(py_err)?;
    items.iter().map(|a| auction_to_dict(py, a)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_belong_board<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = SymbolBelongBoardCmd::new(1, String::new());
    let items = cmd.parse_response(body).map_err(py_err)?;
    items.iter().map(|b| belong_board_to_dict(py, b)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_capital_flow<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let cmd = SymbolCapitalFlowCmd::new(1, String::new());
    let data = cmd.parse_response(body).map_err(py_err)?;
    match data {
        Some(d) => Ok(Some(capital_flow_to_dict(py, &d)?)),
        None => Ok(None),
    }
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_info<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = SymbolInfoCmd::new(1, String::new());
    let info = cmd.parse_response(body).map_err(py_err)?;
    symbol_info_to_dict(py, &info)
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_tick_chart<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = SymbolTickChartCmd::new(1, String::new(), None);
    let chart = cmd.parse_response(body).map_err(py_err)?;
    tick_chart_to_dict(py, &chart)
}

#[pyfunction]
pub(crate) fn parse_mac_symbol_transaction<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = SymbolTransactionCmd::new(1, String::new(), None, 0, 0);
    let items = cmd.parse_response(body).map_err(py_err)?;
    items.iter().map(|t| transaction_to_dict(py, t)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_tick_charts<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = TickChartsCmd::new(1, String::new(), None, 5);
    let chart = cmd.parse_response(body).map_err(py_err)?;
    multi_tick_chart_to_dict(py, &chart)
}

#[pyfunction]
pub(crate) fn parse_mac_unusual<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = UnusualCmd::new(1, 0, 600);
    let items = cmd.parse_response(body).map_err(py_err)?;
    items.iter().map(|u| unusual_to_dict(py, u)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_chart_sampling(body: &[u8]) -> PyResult<Vec<f64>> {
    let cmd = ChartSamplingCmd::new(1, String::new());
    let prices = cmd.parse_response(body).map_err(py_err)?;
    Ok(prices.iter().map(|v| *v as f64).collect())
}

#[pyfunction]
pub(crate) fn parse_mac_goods_list<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GoodsListCmd::new(1, 0, 600).map_err(py_err)?;
    let items = cmd.parse_response(body).map_err(py_err)?;
    items.iter().map(|g| goods_item_to_dict(py, g)).collect()
}

#[pyfunction]
pub(crate) fn parse_mac_file_list<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = FileListCmd::new(String::new(), 0);
    let meta = cmd.parse_response(body).map_err(py_err)?;
    file_meta_to_dict(py, &meta)
}

#[pyfunction]
pub(crate) fn parse_mac_file_download(body: &[u8]) -> PyResult<Vec<u8>> {
    let cmd = FileDownloadCmd::new(String::new(), 1, 0, 0);
    cmd.parse_response(body).map_err(py_err)
}

// ===========================================================================
// 字段位图 / 枚举辅助
// ===========================================================================

/// 全部字段位定义（`bit` / `name` / `field_name` / `fmt` / `desc`）。
#[pyfunction]
pub(crate) fn mac_field_bits<'py>(py: Python<'py>) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let mut out = Vec::new();
    for def in easy_tdx_core::codec::bitmap::all_field_bits() {
        let d = PyDict::new(py);
        d.set_item("bit", def.bit)?;
        d.set_item("name", def.name)?;
        d.set_item("field_name", def.field_name)?;
        d.set_item("fmt", def.fmt)?;
        d.set_item("desc", def.desc)?;
        out.push(d);
    }
    Ok(out)
}

// 注：预定义字段集合的位号列表由 `_core.mac_preset_bits`（`lib.rs`）提供，
// 此处另提供 `mac_preset_field_bits`（返回位号列表），两者互不覆盖。

/// 构造 20 字节请求位图。
#[pyfunction]
#[pyo3(signature = (bits, exclude_flags=0))]
pub(crate) fn mac_build_bitmap(bits: Vec<u8>, exclude_flags: u32) -> PyResult<Vec<u8>> {
    if bits.iter().any(|&b| b > 159) {
        return Err(PyValueError::new_err(
            "invalid mac field bit (expected 0..=159)",
        ));
    }
    Ok(easy_tdx_core::codec::bitmap::build_bitmap(
        &bits,
        exclude_flags,
    ))
}

/// Rust 侧枚举取值（`{枚举名: {成员名: 值}}`），供 Python 端做一致性校验。
#[pyfunction]
pub(crate) fn mac_enum_values<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);

    let put = |name: &str, items: Vec<(&str, i64)>| -> PyResult<()> {
        let d = PyDict::new(py);
        for (member, value) in items {
            d.set_item(member, value)?;
        }
        out.set_item(name, d)?;
        Ok(())
    };

    put(
        "Period",
        vec![
            ("MIN_5", Period::Min5.value() as i64),
            ("MIN_15", Period::Min15.value() as i64),
            ("MIN_30", Period::Min30.value() as i64),
            ("MIN_60", Period::Min60.value() as i64),
            ("DAILY", Period::Daily.value() as i64),
            ("WEEKLY", Period::Weekly.value() as i64),
            ("MONTHLY", Period::Monthly.value() as i64),
            ("MIN_1", Period::Min1.value() as i64),
            ("MINS", Period::Mins.value() as i64),
            ("DAYS", Period::Days.value() as i64),
            ("QUARTERLY", Period::Quarterly.value() as i64),
            ("YEARLY", Period::Yearly.value() as i64),
            ("SECONDS", Period::Seconds.value() as i64),
        ],
    )?;
    put(
        "Adjust",
        vec![
            ("NONE", Adjust::None.value() as i64),
            ("QFQ", Adjust::Qfq.value() as i64),
            ("HFQ", Adjust::Hfq.value() as i64),
        ],
    )?;
    put(
        "BoardType",
        vec![
            ("HY", BoardType::Hy.value() as i64),
            ("HY2", BoardType::Hy2.value() as i64),
            ("GN", BoardType::Gn.value() as i64),
            ("FG", BoardType::Fg.value() as i64),
            ("DQ", BoardType::Dq.value() as i64),
            ("OTHER", BoardType::Other.value() as i64),
            ("YJ_LEVEL1", BoardType::YjLevel1.value() as i64),
            ("YJ_LEVEL2", BoardType::YjLevel2.value() as i64),
            ("YJ_LEVEL3", BoardType::YjLevel3.value() as i64),
            ("ALL", BoardType::All.value() as i64),
        ],
    )?;
    put(
        "ExBoardType",
        vec![
            ("HK_ALL", ExBoardType::HkAll.value() as i64),
            ("HK_GN", ExBoardType::HkGn.value() as i64),
            ("HK_HY", ExBoardType::HkHy.value() as i64),
            ("US_ALL", ExBoardType::UsAll.value() as i64),
            ("US_GN", ExBoardType::UsGn.value() as i64),
            ("US_HY", ExBoardType::UsHy.value() as i64),
        ],
    )?;
    put(
        "Category",
        vec![
            ("SH", Category::Sh.value() as i64),
            ("SZ", Category::Sz.value() as i64),
            ("A", Category::A.value() as i64),
            ("B", Category::B.value() as i64),
            ("KCB", Category::Kcb.value() as i64),
            ("BJ", Category::Bj.value() as i64),
            ("CYB", Category::Cyb.value() as i64),
            ("BOARD_ALL", Category::BoardAll.value() as i64),
            ("BOARD_HY", Category::BoardHy.value() as i64),
            ("BOARD_HY2", Category::BoardHy2.value() as i64),
            ("BOARD_GN", Category::BoardGn.value() as i64),
            ("BOARD_FG", Category::BoardFg.value() as i64),
            ("BOARD_DQ", Category::BoardDq.value() as i64),
            ("BOARD_OTHER", Category::BoardOther.value() as i64),
            ("BOARD_YJ_LEVEL1", Category::BoardYjLevel1.value() as i64),
            ("BOARD_YJ_LEVEL2", Category::BoardYjLevel2.value() as i64),
            ("BOARD_YJ_LEVEL3", Category::BoardYjLevel3.value() as i64),
            ("HGT", Category::Hgt.value() as i64),
            ("SGT", Category::Sgt.value() as i64),
            ("FXJS", Category::Fxjs.value() as i64),
            ("ETF", Category::Etf.value() as i64),
            ("LOF", Category::Lof.value() as i64),
            ("ZS", Category::Zs.value() as i64),
        ],
    )?;
    put(
        "SortType",
        vec![
            ("CODE", SortType::Code.value() as i64),
            ("NAME", SortType::Name.value() as i64),
            ("PRE_CLOSE", SortType::PreClose.value() as i64),
            ("OPEN", SortType::Open.value() as i64),
            ("HIGH", SortType::High.value() as i64),
            ("LOW", SortType::Low.value() as i64),
            ("PRICE", SortType::Price.value() as i64),
            ("BID", SortType::Bid.value() as i64),
            ("ASK", SortType::Ask.value() as i64),
            ("VOLUME", SortType::Volume.value() as i64),
            ("TOTAL_AMOUNT", SortType::TotalAmount.value() as i64),
            ("LAST_VOLUME", SortType::LastVolume.value() as i64),
            ("CHANGE", SortType::Change.value() as i64),
            ("CHANGE_PCT", SortType::ChangePct.value() as i64),
            ("AMPLITUDE_PCT", SortType::AmplitudePct.value() as i64),
            ("AVG", SortType::Avg.value() as i64),
            ("PE_DYNAMIC", SortType::PeDynamic.value() as i64),
            ("ENTRUST_RATIO", SortType::EntrustRatio.value() as i64),
            ("INSIDE_VOLUME", SortType::InsideVolume.value() as i64),
            ("OUTSIDE_VOLUME", SortType::OutsideVolume.value() as i64),
            ("IN_OUT_RATIO", SortType::InOutRatio.value() as i64),
            ("BID_VOLUME", SortType::BidVolume.value() as i64),
            ("ASK_VOLUME", SortType::AskVolume.value() as i64),
            ("LOCKED_RATIO", SortType::LockedRatio.value() as i64),
            ("LOCKED_AMOUNT", SortType::LockedAmount.value() as i64),
            ("OPEN_AMOUNT", SortType::OpenAmount.value() as i64),
            (
                "OPEN_TURNOVER_PCT",
                SortType::OpenTurnoverPct.value() as i64,
            ),
            ("VOL_RATIO", SortType::VolRatio.value() as i64),
            ("TURNOVER_RATE", SortType::TurnoverRate.value() as i64),
            ("FLOAT_SHARES", SortType::FloatShares.value() as i64),
            ("FLOAT_MARKET_CAP", SortType::FloatMarketCap.value() as i64),
            (
                "TOTAL_MARKET_CAP_AB",
                SortType::TotalMarketCapAb.value() as i64,
            ),
            ("UNMATCHED_VOLUME", SortType::UnmatchedVolume.value() as i64),
            ("STRENGTH_PCT", SortType::StrengthPct.value() as i64),
            ("SPEED_PCT", SortType::SpeedPct.value() as i64),
            ("ACTIVITY", SortType::Activity.value() as i64),
            (
                "SHORT_TURNOVER_PCT",
                SortType::ShortTurnoverPct.value() as i64,
            ),
            ("VOL_SPEED_PCT", SortType::VolSpeedPct.value() as i64),
            ("MAIN_NET_AMOUNT", SortType::MainNetAmount.value() as i64),
            ("MAIN_NET_RATIO", SortType::MainNetRatio.value() as i64),
            (
                "AUCTION_LIMIT_BUY",
                SortType::AuctionLimitBuy.value() as i64,
            ),
            ("AMOUNT_2M", SortType::Amount2M.value() as i64),
            ("OPEN_SNATCH_PCT", SortType::OpenSnatchPct.value() as i64),
            ("OPEN_PCT", SortType::OpenPct.value() as i64),
            ("HIGH_PCT", SortType::HighPct.value() as i64),
            ("LOW_PCT", SortType::LowPct.value() as i64),
            ("AVG_CHANGE_PCT", SortType::AvgChangePct.value() as i64),
            ("DRAWDOWN_PCT", SortType::DrawdownPct.value() as i64),
            ("ATTACK_PCT", SortType::AttackPct.value() as i64),
        ],
    )?;
    put(
        "SortOrder",
        vec![
            ("NONE", SortOrder::None.value() as i64),
            ("DESC", SortOrder::Desc.value() as i64),
            ("ASC", SortOrder::Asc.value() as i64),
        ],
    )?;
    put(
        "FilterType",
        vec![
            ("NEW", FilterType::New.value() as i64),
            ("KC", FilterType::Kc.value() as i64),
            ("ST", FilterType::St.value() as i64),
            ("CY", FilterType::Cy.value() as i64),
            ("HK_CONNECT", FilterType::HkConnect.value() as i64),
            ("BJ", FilterType::Bj.value() as i64),
            ("APPROVAL", FilterType::Approval.value() as i64),
            ("REGISTRATION", FilterType::Registration.value() as i64),
        ],
    )?;
    put(
        "ExMarket",
        vec![
            ("TEMP_STOCK", ExMarket::TempStock.value() as i64),
            (
                "ZZ_FUTURES_OPTION",
                ExMarket::ZzFuturesOption.value() as i64,
            ),
            (
                "DL_FUTURES_OPTION",
                ExMarket::DlFuturesOption.value() as i64,
            ),
            (
                "SH_FUTURES_OPTION",
                ExMarket::ShFuturesOption.value() as i64,
            ),
            ("CFFEX_OPTION", ExMarket::CffexOption.value() as i64),
            ("SH_STOCK_OPTION", ExMarket::ShStockOption.value() as i64),
            ("SZ_STOCK_OPTION", ExMarket::SzStockOption.value() as i64),
            ("BASIC_FX", ExMarket::BasicFx.value() as i64),
            ("CROSS_FX", ExMarket::CrossFx.value() as i64),
            ("INTL_INDEX", ExMarket::IntlIndex.value() as i64),
            ("COMEX_FUTURES", ExMarket::ComexFutures.value() as i64),
            ("NYMEX_FUTURES", ExMarket::NymexFutures.value() as i64),
            ("CBOT_FUTURES", ExMarket::CbotFutures.value() as i64),
            (
                "HK_FINANCIAL_FUTURES",
                ExMarket::HkFinancialFutures.value() as i64,
            ),
            (
                "HK_FINANCIAL_OPTIONS",
                ExMarket::HkFinancialOptions.value() as i64,
            ),
            ("HK_STOCK_FUTURES", ExMarket::HkStockFutures.value() as i64),
            ("HK_STOCK_OPTIONS", ExMarket::HkStockOptions.value() as i64),
            ("HK_INDEX", ExMarket::HkIndex.value() as i64),
            ("ZZ_FUTURES", ExMarket::ZzFutures.value() as i64),
            ("DL_FUTURES", ExMarket::DlFutures.value() as i64),
            ("SH_FUTURES", ExMarket::ShFutures.value() as i64),
            ("HK_MAIN_BOARD", ExMarket::HkMainBoard.value() as i64),
            ("OPEN_END_FUND", ExMarket::OpenEndFund.value() as i64),
            ("MONETARY_FUND", ExMarket::MonetaryFund.value() as i64),
            ("MACRO_INDICATOR", ExMarket::MacroIndicator.value() as i64),
            ("FUTURES_INDEX", ExMarket::FuturesIndex.value() as i64),
            ("B_TO_H", ExMarket::BToH.value() as i64),
            ("NEEQ", ExMarket::Neeq.value() as i64),
            ("SH_GOLD", ExMarket::ShGold.value() as i64),
            ("CFFEX_FUTURES", ExMarket::CffexFutures.value() as i64),
            ("HK_GEM", ExMarket::HkGem.value() as i64),
            ("HK_FUND", ExMarket::HkFund.value() as i64),
            (
                "TREASURY_VALUATION",
                ExMarket::TreasuryValuation.value() as i64,
            ),
            (
                "SUNSHINE_PRIVATE_FUND",
                ExMarket::SunshinePrivateFund.value() as i64,
            ),
            (
                "BROKER_COLLECTIVE_FINANCE",
                ExMarket::BrokerCollectiveFinance.value() as i64,
            ),
            (
                "BROKER_MONETARY_FINANCE",
                ExMarket::BrokerMonetaryFinance.value() as i64,
            ),
            (
                "MAIN_FUTURES_CONTRACT",
                ExMarket::MainFuturesContract.value() as i64,
            ),
            ("CSI_INDEX", ExMarket::CsiIndex.value() as i64),
            (
                "GZ_ARBITRAGE_FUTURES",
                ExMarket::GzArbitrageFutures.value() as i64,
            ),
            ("GZ_FUTURES", ExMarket::GzFutures.value() as i64),
            ("GZ_OPTIONS", ExMarket::GzOptions.value() as i64),
            (
                "RISK_CONTROL_INDEX",
                ExMarket::RiskControlIndex.value() as i64,
            ),
            ("HUAZHENG_INDEX", ExMarket::HuazhengIndex.value() as i64),
            (
                "EXTENDED_SECTOR_INDEX",
                ExMarket::ExtendedSectorIndex.value() as i64,
            ),
            ("HK_STOCK_GGT", ExMarket::HkStockGgt.value() as i64),
            ("GE_STOCK", ExMarket::GeStock.value() as i64),
            ("US_STOCK", ExMarket::UsStock.value() as i64),
            ("SG_STOCK", ExMarket::SgStock.value() as i64),
            ("MONEY_MARKET", ExMarket::MoneyMarket.value() as i64),
            ("FUND_VALUATION", ExMarket::FundValuation.value() as i64),
            ("HK_DARK_POOL", ExMarket::HkDarkPool.value() as i64),
            ("CODE_MIRROR", ExMarket::CodeMirror.value() as i64),
            ("SZSE_INDEX", ExMarket::SzseIndex.value() as i64),
        ],
    )?;

    Ok(out)
}

/// 注册 MAC 协议相关的类与函数。
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<MacClient>()?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_quotes, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_board_members_quotes, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_bar, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_board_list, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_kline_offset, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_server_info, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_auction, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_belong_board, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_capital_flow, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_info, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_tick_chart, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_symbol_transaction, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_tick_charts, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_unusual, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_chart_sampling, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_goods_list, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_file_list, m)?)?;
    m.add_function(wrap_pyfunction!(parse_mac_file_download, m)?)?;
    m.add_function(wrap_pyfunction!(mac_field_bits, m)?)?;
    m.add_function(wrap_pyfunction!(mac_preset_field_bits, m)?)?;
    m.add_function(wrap_pyfunction!(mac_build_bitmap, m)?)?;
    m.add_function(wrap_pyfunction!(mac_enum_values, m)?)?;
    Ok(())
}
