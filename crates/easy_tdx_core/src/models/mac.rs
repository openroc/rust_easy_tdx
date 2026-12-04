//! MAC 协议数据模型（对应 Python `easy_tdx.mac.models`）。
//!
//! 本 crate 没有 serde 派生依赖，因此这里用普通结构体承载数据；
//! 日期/时间用轻量结构体表示（`MacDate` / `MacTime` / `MacDateTime`）。

/// 日期。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MacDate {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

impl MacDate {
    pub fn new(year: u32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    /// 构造日期并校验日历合法性。
    ///
    /// 非法日期（如 ``20230230``、``20231301``）返回 `None`：MAC 协议把日期
    /// 编码成位图发给服务端，非法日期会被原样发出去，服务器只会返回空数据
    /// 而不会报错，属于静默的错误请求。
    pub fn try_new(year: u32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// `YYYYMMDD` 数值。
    pub fn ymd(&self) -> u32 {
        self.year * 10000 + self.month * 100 + self.day
    }
}

/// 某年某月的天数（闰年规则与公历一致）。
fn days_in_month(year: u32, month: u32) -> u32 {
    const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if month == 2 && is_leap_year(year) {
        29
    } else {
        DAYS[(month - 1) as usize]
    }
}

/// 闰年判定（能被 4 整除且不能被 100 整除，或能被 400 整除）。
fn is_leap_year(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// 时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MacTime {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl MacTime {
    pub fn new(hour: u32, minute: u32, second: u32) -> Self {
        Self {
            hour,
            minute,
            second,
        }
    }

    /// `HH:MM:SS`。
    pub fn to_string_hms(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// 日期时间。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MacDateTime {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl MacDateTime {
    pub fn new(year: u32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Self {
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
    }

    /// `YYYY-MM-DD HH:MM:SS`。
    pub fn to_string_full(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// 单个自定义字段的值。
#[derive(Debug, Clone, PartialEq)]
pub enum MacFieldValue {
    /// `<f` 浮点字段。
    F32(f32),
    /// `<I` 无符号整数字段。
    U32(u32),
    /// `<i` 有符号整数字段。
    I32(i32),
    /// 字符串（后处理后的 A/H 股代码）。
    Str(String),
}

impl MacFieldValue {
    /// 浮点值（若可转换）。
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            MacFieldValue::F32(v) => Some(*v as f64),
            MacFieldValue::U32(v) => Some(*v as f64),
            MacFieldValue::I32(v) => Some(*v as f64),
            MacFieldValue::Str(_) => None,
        }
    }
}

/// MAC 协议自定义字段报价中的一条记录。
///
/// `fields` 保持响应中的**字段顺序**（位序升序），便于上层构造同序的列。
#[derive(Debug, Clone, PartialEq)]
pub struct MacQuoteField {
    pub market: u16,
    pub code: String,
    pub name: String,
    pub fields: Vec<(String, MacFieldValue)>,
}

impl MacQuoteField {
    /// 按字段名取值。
    pub fn get(&self, key: &str) -> Option<&MacFieldValue> {
        self.fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }
}

/// 个股简要特征。
#[derive(Debug, Clone, PartialEq)]
pub struct MacSymbolInfo {
    pub market: u16,
    pub code: String,
    pub name: String,
    pub time: Option<MacDateTime>,
    pub activity: u32,
    pub pre_close: f32,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
    pub momentum: f32,
    pub vol: u32,
    pub amount: f32,
    pub inside_volume: u32,
    pub outside_volume: u32,
    pub turnover: f32,
    pub avg: f32,
}

/// MAC 协议 K 线数据。
#[derive(Debug, Clone, PartialEq)]
pub struct MacBar {
    pub datetime: MacDateTime,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
    pub vol: f32,
    pub amount: f32,
    pub float_shares: f32,
}

/// 分时数据点。
#[derive(Debug, Clone, PartialEq)]
pub struct MacTick {
    pub time: MacTime,
    pub price: f32,
    pub avg: f32,
    pub vol: u32,
    pub momentum: f32,
}

/// 单日分时图。
#[derive(Debug, Clone, PartialEq)]
pub struct MacTickChart {
    pub market: u16,
    pub code: String,
    pub name: String,
    pub pre_close: f32,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
    pub vol: u32,
    pub amount: f32,
    pub turnover: f32,
    pub avg: f32,
    pub charts: Vec<MacTick>,
}

/// 多日分时图中的一天。
#[derive(Debug, Clone, PartialEq)]
pub struct MacMultiTickDay {
    pub date: MacDate,
    pub pre_close: f32,
    pub ticks: Vec<MacTick>,
}

/// 多日分时图。
#[derive(Debug, Clone, PartialEq)]
pub struct MacMultiTickChart {
    pub market: u16,
    pub code: String,
    pub name: String,
    pub pre_close: f32,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub close: f32,
    pub vol: u32,
    pub amount: f32,
    pub turnover: f32,
    pub avg: f32,
    pub charts: Vec<MacMultiTickDay>,
}

/// 逐笔成交。
#[derive(Debug, Clone, PartialEq)]
pub struct MacTransaction {
    pub time: MacTime,
    pub price: f32,
    pub vol: u32,
    pub trade_count: u32,
    /// 0 = 买入 / 1 = 卖出 / 2 = 中性 / 5 = 盘后。
    pub bs_flag: u16,
}

/// 板块信息。
#[derive(Debug, Clone, PartialEq)]
pub struct BoardInfo {
    pub market: u16,
    pub code: String,
    pub name: String,
    pub price: f32,
    pub rise_speed: f32,
    pub pre_close: f32,
    pub symbol_market: u16,
    pub symbol_code: String,
    pub symbol_name: String,
    pub symbol_price: f32,
    pub symbol_rise_speed: f32,
    pub symbol_pre_close: f32,
}

/// 集合竞价数据。
#[derive(Debug, Clone, PartialEq)]
pub struct AuctionItem {
    pub time: MacTime,
    pub price: f32,
    pub matched: u32,
    pub unmatched: i32,
}

/// 异动数据。
#[derive(Debug, Clone, PartialEq)]
pub struct UnusualItem {
    pub index: u16,
    pub market: u16,
    pub code: String,
    pub name: String,
    pub time: MacTime,
    pub desc: String,
    pub value: String,
    pub unusual_type: u8,
}

/// 资金流向数据。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CapitalFlowData {
    pub date: String,
    pub main_in: f64,
    pub main_out: f64,
    pub main_net: f64,
    pub small_in: f64,
    pub small_out: f64,
    pub small_net: f64,
    pub mid_in: f64,
    pub mid_out: f64,
    pub mid_net: f64,
    pub large_in: f64,
    pub large_out: f64,
    pub large_net: f64,
}

/// 个股所属板块信息。
#[derive(Debug, Clone, PartialEq)]
pub struct BelongBoardInfo {
    pub board_type: i64,
    pub market: i64,
    pub board_code: String,
    pub board_name: String,
    pub close: f64,
    pub pre_close: f64,
}

/// 交易时段（起止时刻，字符串 `HH:MM`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacSession {
    pub open: String,
    pub close: String,
}

/// 服务器交易时段信息。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ServerSession {
    pub today: String,
    pub last_trading_day: String,
    pub sessions_1: Vec<MacSession>,
    pub sessions_2: Vec<MacSession>,
    pub market_param_1: u32,
    pub market_param_2: u32,
}

/// K 线偏移信息。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KlineOffsetInfo {
    pub total: u32,
    pub returned: u32,
}

/// 远程文件元信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMeta {
    pub offset: u32,
    pub size: u32,
    pub flag: i8,
    pub hash: String,
}

/// 扩展市场商品信息。
#[derive(Debug, Clone, PartialEq)]
pub struct GoodsItem {
    pub name: String,
    pub category: u16,
    /// 对应 Python `<H23sHIBfffHH` 中 `H` 字段（偏移 25）。
    pub u: u16,
    /// 对应 Python `<H23sHIBfffHH` 中 `I` 字段（偏移 27）。
    pub index: u32,
    pub switch: u8,
    pub code: Vec<f32>,
    pub c1: u16,
    pub c2: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_field_keeps_order() {
        let q = MacQuoteField {
            market: 1,
            code: "600000".into(),
            name: "浦发银行".into(),
            fields: vec![
                ("pre_close".into(), MacFieldValue::F32(10.5)),
                ("close".into(), MacFieldValue::F32(10.75)),
                ("vol".into(), MacFieldValue::U32(1234)),
            ],
        };
        assert_eq!(q.fields.len(), 3);
        assert_eq!(q.fields[0].0, "pre_close");
        assert_eq!(q.fields[2].0, "vol");
        assert_eq!(q.get("close"), Some(&MacFieldValue::F32(10.75)));
        assert_eq!(q.get("nope"), None);
    }

    #[test]
    fn date_helpers() {
        let d = MacDate::new(2026, 4, 3);
        assert_eq!(d.ymd(), 20260403);
        assert_eq!(MacTime::new(9, 30, 0).to_string_hms(), "09:30:00");
        assert_eq!(
            MacDateTime::new(2026, 4, 3, 15, 0, 0).to_string_full(),
            "2026-04-03 15:00:00"
        );
    }

    #[test]
    fn try_new_rejects_invalid_calendar_dates() {
        // 合法日期
        assert_eq!(
            MacDate::try_new(2024, 2, 29).map(|d| d.ymd()),
            Some(20240229)
        );
        assert_eq!(
            MacDate::try_new(2026, 12, 31).map(|d| d.ymd()),
            Some(20261231)
        );
        // 非法日期：2 月 30 日、平年 2 月 29 日、13 月、0 日
        assert!(MacDate::try_new(2024, 2, 30).is_none());
        assert!(MacDate::try_new(2023, 2, 29).is_none());
        assert!(MacDate::try_new(2024, 13, 1).is_none());
        assert!(MacDate::try_new(2024, 0, 1).is_none());
        assert!(MacDate::try_new(2024, 1, 0).is_none());
        assert!(MacDate::try_new(2024, 4, 31).is_none());
    }
}
