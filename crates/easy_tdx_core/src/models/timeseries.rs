/// 分时数据模型（今日 / 历史分时，每分钟一条）。
///
/// `unknown_1` 对应协议中第二个变长整数，pytdx 直接丢弃，此处保留以供分析。
#[derive(Debug, Clone, PartialEq)]
pub struct MinuteBar {
    /// 价格
    pub price: f64,
    /// 成交量
    pub vol: i64,
    /// 协议保留字段（含义未明）
    pub unknown_1: i64,
}

/// 逐笔成交记录。
///
/// 协议时间精度只到分钟；`unknown_last` 为 pytdx 丢弃的最后一个变长整数。
#[derive(Debug, Clone, PartialEq)]
pub struct TransactionRecord {
    pub hour: u32,
    pub minute: u32,
    pub price: f64,
    pub vol: i64,
    /// 0=买, 1=卖, 2=中性/撮合, 8=集合竞价
    pub buyorsell: i64,
    /// 协议保留字段（含义未完全确认）
    pub unknown_last: i64,
}
