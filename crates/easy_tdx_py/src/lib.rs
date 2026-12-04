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
use easy_tdx_core::commands::setup::{SETUP_CMD3, SETUP_COMMANDS};
use easy_tdx_core::commands::transaction::{GetHistoryTransactionDataCmd, GetTransactionDataCmd};
use easy_tdx_core::commands::xdxr_info::GetXdxrInfoCmd;
use easy_tdx_core::error::TdxError as CoreError;
use easy_tdx_core::models::bar::SecurityBar;
use easy_tdx_core::models::enums::{KlineCategory, Market};
use easy_tdx_core::models::finance::{CompanyInfoCategory, FinanceInfo, XdxrRecord};
use easy_tdx_core::models::mac::MacDate;
use easy_tdx_core::models::quote::SecurityQuote;
use easy_tdx_core::models::security::SecurityInfo;
use easy_tdx_core::models::stats::HistoricalFundFlow;
use easy_tdx_core::models::timeseries::{MinuteBar, TransactionRecord};
use pyo3::create_exception;
use pyo3::exceptions::{PyOSError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::GILOnceCell;
use pyo3::types::{PyDict, PyType};

mod async_common;
mod async_ex;
mod async_mac;
mod async_tdx;
mod ex;
mod mac;

create_exception!(
    _core,
    TdxError,
    pyo3::exceptions::PyException,
    "所有 easy-tdx 异常的基类"
);
create_exception!(_core, TdxConnectionError, TdxError, "TCP 连接失败或超时");
create_exception!(_core, TdxDecodeError, TdxError, "响应报文解析失败");
create_exception!(
    _core,
    TdxCommandError,
    TdxError,
    "命令执行失败（服务器返回错误）"
);
create_exception!(_core, TdxFileNotFoundError, TdxError, "本地数据文件不存在");
create_exception!(
    _core,
    TdxOfflineError,
    TdxError,
    "离线数据读取失败（路径未配置、文件格式错误等）"
);

/// IO 错误的异常类（同时继承 `TdxError` 与 `OSError`）。
///
/// 参考实现里配置写入失败会直接抛 `OSError`，这里保留了 `OSError`
/// 的兼容性，同时又是 `TdxError` 的子类，以便 `except TdxError` 也能捕获。
pub(crate) fn io_error_class(py: Python<'_>) -> PyResult<Bound<'_, PyType>> {
    static CLASS: GILOnceCell<Py<PyType>> = GILOnceCell::new();
    let class = CLASS.get_or_try_init(py, || {
        let builtins = py.import("builtins")?;
        let os_error = builtins.getattr("OSError")?;
        let namespace = PyDict::new(py);
        namespace.set_item("__module__", "easy_tdx._core")?;
        namespace.set_item("__doc__", "IO 错误（配置文件读写失败等）")?;
        let cls = builtins.getattr("type")?.call1((
            "TdxIOError",
            (py.get_type::<TdxError>(), os_error),
            namespace,
        ))?;
        Ok::<Py<PyType>, PyErr>(cls.downcast_into::<PyType>()?.unbind())
    })?;
    Ok(class.bind(py).clone())
}

/// 把 Rust 侧错误映射为对应的 Python 异常类型。
pub(crate) fn py_err(e: CoreError) -> PyErr {
    match e {
        CoreError::Connection(msg) => TdxConnectionError::new_err(msg),
        CoreError::Decode(msg) => TdxDecodeError::new_err(msg),
        CoreError::Command(msg) => TdxCommandError::new_err(msg),
        CoreError::InvalidArgument(msg) => PyValueError::new_err(msg),
        CoreError::Io(e) => {
            let msg = e.to_string();
            Python::with_gil(|py| match io_error_class(py) {
                Ok(class) => PyErr::from_type(class, (msg,)),
                Err(_) => PyOSError::new_err(msg),
            })
        }
    }
}

pub(crate) fn parse_market(value: u8) -> PyResult<Market> {
    Market::from_u8(value).ok_or_else(|| PyValueError::new_err(format!("invalid market: {value}")))
}

/// `YYYYMMDD` 整数 → [`MacDate`]，并校验日历合法性。
///
/// 非法日期（如 `20230230`、`0`）抛 `ValueError`：参考实现用
/// `datetime.date(y, m, d)` 构造日期，同样会抛 `ValueError`；这里保持一致，
/// 避免把非法日期发给服务端后只得到空数据。
pub(crate) fn parse_ymd_date(ymd: u32) -> PyResult<MacDate> {
    MacDate::try_new(ymd / 10000, (ymd % 10000) / 100, ymd % 100).ok_or_else(|| {
        PyValueError::new_err(format!(
            "invalid date: {ymd} (expected a valid YYYYMMDD calendar date)"
        ))
    })
}

pub(crate) fn parse_category(value: u8) -> PyResult<KlineCategory> {
    KlineCategory::from_u8(value)
        .ok_or_else(|| PyValueError::new_err(format!("invalid kline category: {value}")))
}

pub(crate) fn quote_to_dict<'py>(
    py: Python<'py>,
    q: SecurityQuote,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", q.market as u8)?;
    d.set_item("code", q.code)?;
    d.set_item("price", q.price)?;
    d.set_item("pre_close", q.pre_close)?;
    d.set_item("open", q.open)?;
    d.set_item("high", q.high)?;
    d.set_item("low", q.low)?;
    d.set_item("vol", q.vol)?;
    d.set_item("cur_vol", q.cur_vol)?;
    d.set_item("amount", q.amount)?;
    d.set_item("s_vol", q.s_vol)?;
    d.set_item("b_vol", q.b_vol)?;
    d.set_item("active1", q.active1)?;
    d.set_item("active2", q.active2)?;
    d.set_item("bid1", q.bid1)?;
    d.set_item("bid_vol1", q.bid_vol1)?;
    d.set_item("bid2", q.bid2)?;
    d.set_item("bid_vol2", q.bid_vol2)?;
    d.set_item("bid3", q.bid3)?;
    d.set_item("bid_vol3", q.bid_vol3)?;
    d.set_item("bid4", q.bid4)?;
    d.set_item("bid_vol4", q.bid_vol4)?;
    d.set_item("bid5", q.bid5)?;
    d.set_item("bid_vol5", q.bid_vol5)?;
    d.set_item("ask1", q.ask1)?;
    d.set_item("ask_vol1", q.ask_vol1)?;
    d.set_item("ask2", q.ask2)?;
    d.set_item("ask_vol2", q.ask_vol2)?;
    d.set_item("ask3", q.ask3)?;
    d.set_item("ask_vol3", q.ask_vol3)?;
    d.set_item("ask4", q.ask4)?;
    d.set_item("ask_vol4", q.ask_vol4)?;
    d.set_item("ask5", q.ask5)?;
    d.set_item("ask_vol5", q.ask_vol5)?;
    d.set_item("rise_speed", q.rise_speed)?;
    d.set_item("limit_up", q.limit_up)?;
    d.set_item("limit_down", q.limit_down)?;
    d.set_item("decimal_point", q.decimal_point)?;
    d.set_item("unknown_2", q.unknown_2)?;
    d.set_item("unknown_3", q.unknown_3)?;
    d.set_item("unknown_5", q.unknown_5)?;
    d.set_item("unknown_6", q.unknown_6)?;
    d.set_item("unknown_7", q.unknown_7)?;
    d.set_item("unknown_8", q.unknown_8)?;
    d.set_item("server_time", q.server_time)?;
    d.set_item("trading_status", q.trading_status)?;
    d.set_item("open_amount", q.open_amount)?;
    Ok(d)
}

pub(crate) fn bar_to_dict<'py>(py: Python<'py>, b: SecurityBar) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("open", b.open)?;
    d.set_item("close", b.close)?;
    d.set_item("high", b.high)?;
    d.set_item("low", b.low)?;
    d.set_item("vol", b.vol)?;
    d.set_item("amount", b.amount)?;
    d.set_item("year", b.year)?;
    d.set_item("month", b.month)?;
    d.set_item("day", b.day)?;
    d.set_item("hour", b.hour)?;
    d.set_item("minute", b.minute)?;
    d.set_item("datetime_str", b.datetime_str())?;
    Ok(d)
}

pub(crate) fn security_to_dict<'py>(
    py: Python<'py>,
    s: SecurityInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", s.market as u8)?;
    d.set_item("code", s.code)?;
    d.set_item("name", s.name)?;
    d.set_item("volunit", s.volunit)?;
    d.set_item("decimal_point", s.decimal_point)?;
    d.set_item("pre_close", s.pre_close)?;
    // Python 模型通过 tdxhy.cfg 扩展，协议本身不含这两列。
    d.set_item("industry_tdx", "")?;
    d.set_item("industry_sw", "")?;
    Ok(d)
}

pub(crate) fn minute_bar_to_dict<'py>(
    py: Python<'py>,
    b: MinuteBar,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("price", b.price)?;
    d.set_item("vol", b.vol)?;
    d.set_item("unknown_1", b.unknown_1)?;
    Ok(d)
}

pub(crate) fn finance_to_dict<'py>(
    py: Python<'py>,
    f: FinanceInfo,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", f.market as u8)?;
    d.set_item("code", f.code)?;
    d.set_item("liutong_guben", f.liutong_guben)?;
    d.set_item("zong_guben", f.zong_guben)?;
    d.set_item("guojia_gu", f.guojia_gu)?;
    d.set_item("faqiren_faren_gu", f.faqiren_faren_gu)?;
    d.set_item("faren_gu", f.faren_gu)?;
    d.set_item("b_gu", f.b_gu)?;
    d.set_item("h_gu", f.h_gu)?;
    d.set_item("zhigong_gu", f.zhigong_gu)?;
    d.set_item("province", f.province)?;
    d.set_item("industry", f.industry)?;
    d.set_item("updated_date", f.updated_date)?;
    d.set_item("ipo_date", f.ipo_date)?;
    d.set_item("gudong_renshu", f.gudong_renshu)?;
    d.set_item("zong_zichan", f.zong_zichan)?;
    d.set_item("liudong_zichan", f.liudong_zichan)?;
    d.set_item("guding_zichan", f.guding_zichan)?;
    d.set_item("wuxing_zichan", f.wuxing_zichan)?;
    d.set_item("liudong_fuzhai", f.liudong_fuzhai)?;
    d.set_item("changqi_fuzhai", f.changqi_fuzhai)?;
    d.set_item("ziben_gongjijin", f.ziben_gongjijin)?;
    d.set_item("jing_zichan", f.jing_zichan)?;
    d.set_item("zhuying_shouru", f.zhuying_shouru)?;
    d.set_item("zhuying_lirun", f.zhuying_lirun)?;
    d.set_item("yingshou_zhangkuan", f.yingshou_zhangkuan)?;
    d.set_item("yingye_lirun", f.yingye_lirun)?;
    d.set_item("touzi_shouyu", f.touzi_shouyu)?;
    d.set_item("jingying_xianjinliu", f.jingying_xianjinliu)?;
    d.set_item("zong_xianjinliu", f.zong_xianjinliu)?;
    d.set_item("cunhuo", f.cunhuo)?;
    d.set_item("lirun_zonghe", f.lirun_zonghe)?;
    d.set_item("shuihou_lirun", f.shuihou_lirun)?;
    d.set_item("jing_lirun", f.jing_lirun)?;
    d.set_item("weifen_lirun", f.weifen_lirun)?;
    d.set_item("meigujing_zichan", f.meigujing_zichan)?;
    d.set_item("reserve2", f.reserve2)?;
    Ok(d)
}

pub(crate) fn fund_flow_to_dict<'py>(
    py: Python<'py>,
    f: HistoricalFundFlow,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("year", f.year)?;
    d.set_item("month", f.month)?;
    d.set_item("day", f.day)?;
    d.set_item("super_in", f.super_in)?;
    d.set_item("large_in", f.large_in)?;
    d.set_item("medium_in", f.medium_in)?;
    d.set_item("small_in", f.small_in)?;
    d.set_item("super_out", f.super_out)?;
    d.set_item("large_out", f.large_out)?;
    d.set_item("medium_out", f.medium_out)?;
    d.set_item("small_out", f.small_out)?;
    d.set_item("main_net_inflow", f.main_net_inflow())?;
    Ok(d)
}

pub(crate) fn xdxr_to_dict<'py>(py: Python<'py>, r: XdxrRecord) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("market", r.market as u8)?;
    d.set_item("code", r.code)?;
    d.set_item("year", r.year)?;
    d.set_item("month", r.month)?;
    d.set_item("day", r.day)?;
    d.set_item("category", r.category)?;
    d.set_item("name", r.name)?;
    d.set_item("fenhong", r.fenhong)?;
    d.set_item("peigujia", r.peigujia)?;
    d.set_item("songzhuangu", r.songzhuangu)?;
    d.set_item("peigu", r.peigu)?;
    d.set_item("suogu", r.suogu)?;
    d.set_item("xingquanjia", r.xingquanjia)?;
    d.set_item("fenshu", r.fenshu)?;
    d.set_item("panqian_liutong", r.panqian_liutong)?;
    d.set_item("panhou_liutong", r.panhou_liutong)?;
    d.set_item("qian_zongguben", r.qian_zongguben)?;
    d.set_item("hou_zongguben", r.hou_zongguben)?;
    Ok(d)
}

pub(crate) fn transaction_to_dict<'py>(
    py: Python<'py>,
    t: TransactionRecord,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("hour", t.hour)?;
    d.set_item("minute", t.minute)?;
    d.set_item("price", t.price)?;
    d.set_item("vol", t.vol)?;
    d.set_item("buyorsell", t.buyorsell)?;
    d.set_item("unknown_last", t.unknown_last)?;
    Ok(d)
}

pub(crate) fn company_category_to_dict<'py>(
    py: Python<'py>,
    c: CompanyInfoCategory,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("name", c.name)?;
    d.set_item("filename", c.filename)?;
    d.set_item("start", c.start)?;
    d.set_item("length", c.length)?;
    Ok(d)
}

#[pyclass]
pub struct PyTdxClient {
    inner: easy_tdx_core::client::TdxClient,
}

#[pymethods]
impl PyTdxClient {
    #[new]
    #[pyo3(signature = (host=None, port=None, timeout=None, auto_reconnect=true, heartbeat_interval=15.0, strict_host=false))]
    fn new(
        py: Python<'_>,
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
        // 连接是阻塞网络调用：释放 GIL，避免连接期间（最长一个超时）冻住
        // 解释器里的其它线程。命令执行路径同样使用 allow_threads。
        let inner = py
            .allow_threads(|| {
                easy_tdx_core::client::TdxClient::with_full_options(
                    &host,
                    port,
                    timeout,
                    auto_reconnect,
                    heartbeat_interval,
                    !strict_host,
                )
            })
            .map_err(py_err)?;
        Ok(Self { inner })
    }

    /// 当前连接的主机地址。
    #[getter]
    fn host(&self) -> String {
        self.inner.host().to_string()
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

    fn get_security_quotes<'py>(
        &mut self,
        py: Python<'py>,
        stocks: Vec<(u8, String)>,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let parsed = stocks
            .into_iter()
            .map(|(m, code)| parse_market(m).map(|market| (market, code)))
            .collect::<PyResult<Vec<_>>>()?;
        let cmd = GetSecurityQuotesCmd::new(parsed).map_err(py_err)?;
        let quotes = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        quotes.into_iter().map(|q| quote_to_dict(py, q)).collect()
    }

    #[pyo3(signature = (market, code, category, start, count=800))]
    fn get_security_bars<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        category: u8,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetSecurityBarsCmd::new(
            parse_market(market)?,
            code,
            parse_category(category)?,
            start,
            count,
        );
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| bar_to_dict(py, b)).collect()
    }

    #[pyo3(signature = (market, code, category, start, count=800))]
    fn get_index_bars<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        category: u8,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetIndexBarsCmd::new(
            parse_market(market)?,
            code,
            parse_category(category)?,
            start,
            count,
        );
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter().map(|b| bar_to_dict(py, b)).collect()
    }

    fn get_security_count(&mut self, py: Python<'_>, market: u8) -> PyResult<u16> {
        let cmd = GetSecurityCountCmd::new(parse_market(market)?);
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }

    fn get_minute_time_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetMinuteTimeDataCmd::new(parse_market(market)?, code);
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter()
            .map(|b| minute_bar_to_dict(py, b))
            .collect()
    }

    fn get_history_minute_time_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        date: u32,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetHistoryMinuteTimeDataCmd::new(parse_market(market)?, code, date);
        let bars = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        bars.into_iter()
            .map(|b| minute_bar_to_dict(py, b))
            .collect()
    }

    fn get_finance_info<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
    ) -> PyResult<Bound<'py, PyDict>> {
        let cmd = GetFinanceInfoCmd::new(parse_market(market)?, code);
        let info = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        finance_to_dict(py, info)
    }

    fn get_xdxr_info<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetXdxrInfoCmd::new(parse_market(market)?, code);
        let records = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        records.into_iter().map(|r| xdxr_to_dict(py, r)).collect()
    }

    #[pyo3(signature = (market, code, start=0, count=800))]
    fn get_transaction_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetTransactionDataCmd::new(parse_market(market)?, code, start, count);
        let records = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        records
            .into_iter()
            .map(|t| transaction_to_dict(py, t))
            .collect()
    }

    #[pyo3(signature = (market, code, date, start=0, count=800))]
    fn get_history_transaction_data<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        date: u32,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd =
            GetHistoryTransactionDataCmd::new(parse_market(market)?, code, date, start, count);
        let records = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        records
            .into_iter()
            .map(|t| transaction_to_dict(py, t))
            .collect()
    }

    fn get_company_info_category<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetCompanyInfoCategoryCmd::new(parse_market(market)?, code);
        let records = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        records
            .into_iter()
            .map(|c| company_category_to_dict(py, c))
            .collect()
    }

    fn get_company_info_content(
        &mut self,
        py: Python<'_>,
        market: u8,
        code: String,
        filename: String,
        offset: u32,
        length: u32,
    ) -> PyResult<String> {
        let cmd =
            GetCompanyInfoContentCmd::new(parse_market(market)?, code, filename, offset, length);
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }

    #[pyo3(signature = (market, code, start=0, count=800))]
    fn get_history_fund_flow<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        code: String,
        start: u16,
        count: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetHistoryFundFlowCmd::new(parse_market(market)?, code, start, count);
        let flows = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        flows
            .into_iter()
            .map(|f| fund_flow_to_dict(py, f))
            .collect()
    }

    fn get_block_info_meta(&mut self, py: Python<'_>, filename: String) -> PyResult<(u32, String)> {
        let cmd = GetBlockInfoMetaCmd::new(filename);
        let meta = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        Ok((meta.size, meta.hash))
    }

    fn get_block_info(
        &mut self,
        py: Python<'_>,
        filename: String,
        start: u32,
        length: u32,
    ) -> PyResult<Vec<u8>> {
        let cmd = GetBlockInfoCmd::new(filename, start, length);
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }

    fn get_report_file(
        &mut self,
        py: Python<'_>,
        filename: String,
        start: u32,
        length: u32,
    ) -> PyResult<Vec<u8>> {
        let cmd = GetReportFileCmd::new(filename, start, length);
        py.allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)
    }

    fn get_security_list<'py>(
        &mut self,
        py: Python<'py>,
        market: u8,
        start: u16,
    ) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let cmd = GetSecurityListCmd::new(parse_market(market)?, start);
        let records = py
            .allow_threads(|| self.inner.execute(&cmd))
            .map_err(py_err)?;
        records
            .into_iter()
            .map(|s| security_to_dict(py, s))
            .collect()
    }
}

#[pyfunction]
pub(crate) fn parse_security_quotes<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, String::new())]).map_err(py_err)?;
    let quotes = cmd.parse_response(body).map_err(py_err)?;
    quotes.into_iter().map(|q| quote_to_dict(py, q)).collect()
}

#[pyfunction]
pub(crate) fn parse_security_bars<'py>(
    py: Python<'py>,
    body: &[u8],
    category: u8,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetSecurityBarsCmd::new(Market::Sh, String::new(), parse_category(category)?, 0, 0);
    let bars = cmd.parse_response(body).map_err(py_err)?;
    bars.into_iter().map(|b| bar_to_dict(py, b)).collect()
}

#[pyfunction]
pub(crate) fn parse_index_bars<'py>(
    py: Python<'py>,
    body: &[u8],
    category: u8,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetIndexBarsCmd::new(Market::Sh, String::new(), parse_category(category)?, 0, 0);
    let bars = cmd.parse_response(body).map_err(py_err)?;
    bars.into_iter().map(|b| bar_to_dict(py, b)).collect()
}

#[pyfunction]
pub(crate) fn parse_xdxr_info<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetXdxrInfoCmd::new(Market::Sh, String::new());
    let records = cmd.parse_response(body).map_err(py_err)?;
    records.into_iter().map(|r| xdxr_to_dict(py, r)).collect()
}

#[pyfunction]
pub(crate) fn parse_transaction_data<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetTransactionDataCmd::new(Market::Sh, String::new(), 0, 0);
    let records = cmd.parse_response(body).map_err(py_err)?;
    records
        .into_iter()
        .map(|t| transaction_to_dict(py, t))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_history_transaction_data<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetHistoryTransactionDataCmd::new(Market::Sh, String::new(), 0, 0, 0);
    let records = cmd.parse_response(body).map_err(py_err)?;
    records
        .into_iter()
        .map(|t| transaction_to_dict(py, t))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_company_info_category<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetCompanyInfoCategoryCmd::new(Market::Sh, String::new());
    let records = cmd.parse_response(body).map_err(py_err)?;
    records
        .into_iter()
        .map(|c| company_category_to_dict(py, c))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_company_info_content(body: &[u8]) -> PyResult<String> {
    let cmd = GetCompanyInfoContentCmd::new(Market::Sh, String::new(), String::new(), 0, 0);
    cmd.parse_response(body).map_err(py_err)
}

#[pyfunction]
pub(crate) fn parse_minute_time<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetMinuteTimeDataCmd::new(Market::Sh, String::new());
    let bars = cmd.parse_response(body).map_err(py_err)?;
    bars.into_iter()
        .map(|b| minute_bar_to_dict(py, b))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_history_fund_flow<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetHistoryFundFlowCmd::new(Market::Sh, String::new(), 0, 0);
    let flows = cmd.parse_response(body).map_err(py_err)?;
    flows
        .into_iter()
        .map(|f| fund_flow_to_dict(py, f))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_block_info_meta(body: &[u8]) -> PyResult<(u32, String)> {
    let cmd = GetBlockInfoMetaCmd::new(String::new());
    let meta = cmd.parse_response(body).map_err(py_err)?;
    Ok((meta.size, meta.hash))
}

#[pyfunction]
pub(crate) fn parse_block_info(body: &[u8]) -> PyResult<Vec<u8>> {
    let cmd = GetBlockInfoCmd::new(String::new(), 0, 0);
    cmd.parse_response(body).map_err(py_err)
}

#[pyfunction]
pub(crate) fn parse_report_file(body: &[u8]) -> PyResult<Vec<u8>> {
    let cmd = GetReportFileCmd::new(String::new(), 0, 0);
    cmd.parse_response(body).map_err(py_err)
}

#[pyfunction]
pub(crate) fn parse_security_count(body: &[u8]) -> PyResult<u16> {
    GetSecurityCountCmd::new(Market::Sh)
        .parse_response(body)
        .map_err(py_err)
}

#[pyfunction]
pub(crate) fn parse_security_list<'py>(
    py: Python<'py>,
    body: &[u8],
    market: u8,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetSecurityListCmd::new(parse_market(market)?, 0);
    let records = cmd.parse_response(body).map_err(py_err)?;
    records
        .into_iter()
        .map(|s| security_to_dict(py, s))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_history_minute_time<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let cmd = GetHistoryMinuteTimeDataCmd::new(Market::Sh, String::new(), 0);
    let bars = cmd.parse_response(body).map_err(py_err)?;
    bars.into_iter()
        .map(|b| minute_bar_to_dict(py, b))
        .collect()
}

#[pyfunction]
pub(crate) fn parse_finance_info<'py>(
    py: Python<'py>,
    body: &[u8],
) -> PyResult<Bound<'py, PyDict>> {
    let cmd = GetFinanceInfoCmd::new(Market::Sh, String::new());
    let info = cmd.parse_response(body).map_err(py_err)?;
    finance_to_dict(py, info)
}

/// 握手命令原始字节（连接建立后按序发送并丢弃响应）。
///
/// 默认只发送 cmd1 + cmd2；`EASY_TDX_SETUP_CMD3=1` 时追加 cmd3。
#[pyfunction]
pub(crate) fn setup_commands() -> Vec<Vec<u8>> {
    let mut cmds: Vec<Vec<u8>> = SETUP_COMMANDS.iter().map(|c| c.to_vec()).collect();
    if easy_tdx_core::config::use_setup_cmd3() {
        cmds.push(SETUP_CMD3.to_vec());
    }
    cmds
}

/// 保存最佳主机到配置文件（`~/.easy_tdx/config.json`）。
#[pyfunction]
pub(crate) fn save_best_host(host: String) -> PyResult<()> {
    easy_tdx_core::config::save_best_host(&host).map_err(|e| py_err(CoreError::Io(e)))
}

/// 当前最佳主机（环境变量 > 配置文件 > 内嵌默认值）。
#[pyfunction]
pub(crate) fn get_best_host() -> String {
    easy_tdx_core::config::get_best_host()
}

/// 候选行情节点列表。
#[pyfunction]
pub(crate) fn get_known_hosts() -> Vec<String> {
    easy_tdx_core::config::get_known_hosts()
}

/// 计算节点列表（财报等）。
#[pyfunction]
pub(crate) fn get_calc_hosts() -> Vec<String> {
    easy_tdx_core::config::get_calc_hosts()
}

/// 默认端口。
#[pyfunction]
pub(crate) fn get_port() -> u16 {
    easy_tdx_core::config::get_port()
}

/// 默认超时秒数。
#[pyfunction]
pub(crate) fn get_timeout() -> f64 {
    easy_tdx_core::config::get_timeout()
}

/// 扩展行情候选节点列表（端口 7727）。
#[pyfunction]
pub(crate) fn get_ex_hosts() -> Vec<String> {
    easy_tdx_core::config::get_ex_hosts()
}

/// MAC EX 候选节点列表（端口 7727）。
#[pyfunction]
pub(crate) fn get_mac_ex_hosts() -> Vec<String> {
    easy_tdx_core::config::get_mac_ex_hosts()
}

/// MAC 协议候选节点列表（端口 7709）。
#[pyfunction]
pub(crate) fn get_mac_hosts() -> Vec<String> {
    easy_tdx_core::config::get_mac_hosts()
}

/// 当前最佳扩展行情节点。
#[pyfunction]
pub(crate) fn get_best_ex_host() -> String {
    easy_tdx_core::config::get_best_ex_host()
}

/// 当前最佳 MAC EX 节点。
#[pyfunction]
pub(crate) fn get_best_mac_ex_host() -> String {
    easy_tdx_core::config::get_best_mac_ex_host()
}

/// 保存最佳扩展行情节点。
#[pyfunction]
pub(crate) fn save_best_ex_host(host: String) -> PyResult<()> {
    easy_tdx_core::config::save_best_ex_host(&host).map_err(|e| py_err(CoreError::Io(e)))
}

/// 保存最佳 MAC EX 节点。
#[pyfunction]
pub(crate) fn save_best_mac_ex_host(host: String) -> PyResult<()> {
    easy_tdx_core::config::save_best_mac_ex_host(&host).map_err(|e| py_err(CoreError::Io(e)))
}

/// 并发测速候选节点，按延迟升序返回 `(host, latency)`。
#[pyfunction]
#[pyo3(signature = (hosts=None, port=None, timeout=None))]
pub(crate) fn ping_all(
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

/// MAC 字段预设的位号列表（供 Python 层构造字段选择）。
///
/// 名称与 Python 参考实现的 `PresetField` 一致（大小写不敏感）。
#[pyfunction]
pub(crate) fn mac_preset_bits(name: &str) -> PyResult<Vec<u16>> {
    use easy_tdx_core::codec::bitmap::PresetField;
    let preset = match name.trim().to_ascii_uppercase().as_str() {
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
        _ => return Err(PyValueError::new_err(format!("未知的字段预设: {name}"))),
    };
    Ok(preset.bits().into_iter().map(u16::from).collect())
}

#[pymodule]
pub(crate) fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("TdxError", m.py().get_type::<TdxError>())?;
    m.add(
        "TdxConnectionError",
        m.py().get_type::<TdxConnectionError>(),
    )?;
    m.add("TdxDecodeError", m.py().get_type::<TdxDecodeError>())?;
    m.add("TdxCommandError", m.py().get_type::<TdxCommandError>())?;
    m.add(
        "TdxFileNotFoundError",
        m.py().get_type::<TdxFileNotFoundError>(),
    )?;
    m.add("TdxOfflineError", m.py().get_type::<TdxOfflineError>())?;
    m.add("TdxIOError", io_error_class(m.py())?)?;
    m.add_class::<PyTdxClient>()?;
    m.add_function(wrap_pyfunction!(parse_security_quotes, m)?)?;
    m.add_function(wrap_pyfunction!(parse_security_bars, m)?)?;
    m.add_function(wrap_pyfunction!(parse_index_bars, m)?)?;
    m.add_function(wrap_pyfunction!(parse_security_count, m)?)?;
    m.add_function(wrap_pyfunction!(parse_security_list, m)?)?;
    m.add_function(wrap_pyfunction!(parse_history_minute_time, m)?)?;
    m.add_function(wrap_pyfunction!(parse_finance_info, m)?)?;
    m.add_function(wrap_pyfunction!(parse_xdxr_info, m)?)?;
    m.add_function(wrap_pyfunction!(parse_transaction_data, m)?)?;
    m.add_function(wrap_pyfunction!(parse_history_transaction_data, m)?)?;
    m.add_function(wrap_pyfunction!(parse_company_info_category, m)?)?;
    m.add_function(wrap_pyfunction!(parse_company_info_content, m)?)?;
    m.add_function(wrap_pyfunction!(parse_minute_time, m)?)?;
    m.add_function(wrap_pyfunction!(parse_history_fund_flow, m)?)?;
    m.add_function(wrap_pyfunction!(parse_block_info_meta, m)?)?;
    m.add_function(wrap_pyfunction!(parse_block_info, m)?)?;
    m.add_function(wrap_pyfunction!(parse_report_file, m)?)?;
    m.add_function(wrap_pyfunction!(setup_commands, m)?)?;
    m.add_function(wrap_pyfunction!(save_best_host, m)?)?;
    m.add_function(wrap_pyfunction!(get_best_host, m)?)?;
    m.add_function(wrap_pyfunction!(get_known_hosts, m)?)?;
    m.add_function(wrap_pyfunction!(get_calc_hosts, m)?)?;
    m.add_function(wrap_pyfunction!(get_port, m)?)?;
    m.add_function(wrap_pyfunction!(get_timeout, m)?)?;
    m.add_function(wrap_pyfunction!(get_ex_hosts, m)?)?;
    m.add_function(wrap_pyfunction!(get_mac_ex_hosts, m)?)?;
    m.add_function(wrap_pyfunction!(get_mac_hosts, m)?)?;
    m.add_function(wrap_pyfunction!(get_best_ex_host, m)?)?;
    m.add_function(wrap_pyfunction!(get_best_mac_ex_host, m)?)?;
    m.add_function(wrap_pyfunction!(save_best_ex_host, m)?)?;
    m.add_function(wrap_pyfunction!(save_best_mac_ex_host, m)?)?;
    m.add_function(wrap_pyfunction!(ping_all, m)?)?;
    m.add_function(wrap_pyfunction!(mac_preset_bits, m)?)?;
    ex::register(m)?;
    mac::register(m)?;
    async_tdx::register(m)?;
    async_ex::register(m)?;
    async_mac::register(m)?;
    Ok(())
}
