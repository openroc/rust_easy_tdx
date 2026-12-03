/// 扩展行情市场定义（GetMarkets 返回）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExMarketInfo {
    pub market: i32,
    pub category: i32,
    pub name: String,
    pub short_name: String,
}

/// 扩展行情合约/证券信息（GetInstrumentInfo 返回）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExInstrumentInfo {
    pub category: i32,
    pub market: i32,
    pub code: String,
    pub name: String,
    pub desc: String,
}

/// 扩展行情五档报价（GetInstrumentQuote 返回）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExInstrumentQuote {
    pub market: i32,
    pub code: String,
    pub pre_close: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub price: f64,
    pub kaicang: i64,
    pub zongliang: i64,
    pub xianliang: i64,
    pub neipan: i64,
    pub waipan: i64,
    pub chicang: i64,
    pub bid1: f64,
    pub bid2: f64,
    pub bid3: f64,
    pub bid4: f64,
    pub bid5: f64,
    pub bid_vol1: i64,
    pub bid_vol2: i64,
    pub bid_vol3: i64,
    pub bid_vol4: i64,
    pub bid_vol5: i64,
    pub ask1: f64,
    pub ask2: f64,
    pub ask3: f64,
    pub ask4: f64,
    pub ask5: f64,
    pub ask_vol1: i64,
    pub ask_vol2: i64,
    pub ask_vol3: i64,
    pub ask_vol4: i64,
    pub ask_vol5: i64,
}

/// 扩展行情 K 线（GetInstrumentBars / GetHistoryInstrumentBarsRange 返回）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExInstrumentBar {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub position: i64,
    pub trade: i64,
    pub amount: f64,
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
}

/// 扩展行情分时数据（GetMinuteTimeData / GetHistoryMinuteTimeData 返回）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExMinuteBar {
    pub hour: i32,
    pub minute: i32,
    pub price: f64,
    pub avg_price: f64,
    pub volume: i64,
    pub open_interest: i64,
}

/// 扩展行情逐笔成交（GetTransactionData / GetHistoryTransactionData 返回）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExTransactionRecord {
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub price: i64,
    pub volume: i64,
    pub zengcang: i64,
    pub nature: i32,
}

/// 扩展行情列表行中的字段值（保留整型/浮点类型差异）。
#[derive(Debug, Clone, PartialEq)]
pub enum ExQuoteValue {
    Int(i64),
    Float(f64),
    Str(String),
}

/// 扩展行情列表行：按插入顺序保存字段，等价于 Python 的 `OrderedDict`。
#[derive(Debug, Clone, PartialEq)]
pub struct ExQuoteListRow {
    pub fields: Vec<(String, ExQuoteValue)>,
}
