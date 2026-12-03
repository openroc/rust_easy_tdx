use super::enums::Market;

#[derive(Debug, Clone, PartialEq)]
pub struct SecurityInfo {
    pub market: Market,
    pub code: String,
    pub name: String,
    pub volunit: u16,
    pub decimal_point: u8,
    pub pre_close: f64,
}
