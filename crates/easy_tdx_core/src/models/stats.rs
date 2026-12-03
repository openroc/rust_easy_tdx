/// 历史日线资金流向条目（Category 22）。
///
/// 金额单位：元。
#[derive(Debug, Clone, PartialEq)]
pub struct HistoricalFundFlow {
    pub year: i32,
    pub month: u32,
    pub day: u32,

    // 流入
    pub super_in: f64,
    pub large_in: f64,
    pub medium_in: f64,
    pub small_in: f64,

    // 流出
    pub super_out: f64,
    pub large_out: f64,
    pub medium_out: f64,
    pub small_out: f64,
}

impl HistoricalFundFlow {
    /// 主力净流入（超大单 + 大单）。
    pub fn main_net_inflow(&self) -> f64 {
        (self.super_in + self.large_in) - (self.super_out + self.large_out)
    }
}
