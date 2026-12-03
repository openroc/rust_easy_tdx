use crate::codec::price::get_price;
use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::timeseries::MinuteBar;

use super::base::Command;

/// 历史分时请求头（12 字节）。
const HISTORY_HEADER: [u8; 12] = [
    0x0C, 0x01, 0x30, 0x00, 0x01, 0x01, 0x0D, 0x00, 0x0D, 0x00, 0xB4, 0x0F,
];

/// 今日分时请求头（12 字节）。
const TODAY_HEADER: [u8; 12] = [
    0x0C, 0x1B, 0x08, 0x00, 0x01, 0x01, 0x0E, 0x00, 0x0E, 0x00, 0x1D, 0x05,
];

/// 获取今日分时数据（全天 240 条）。
#[derive(Debug, Clone)]
pub struct GetMinuteTimeDataCmd {
    pub market: Market,
    pub code: String,
}

impl GetMinuteTimeDataCmd {
    pub fn new(market: Market, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for GetMinuteTimeDataCmd {
    type Response = Vec<MinuteBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(23);
        body.extend_from_slice(&TODAY_HEADER);
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&0u32.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 今日分时：前 2 字节为条数，其后 2 字节为未知字段。
        parse_minute_body(body, 4)
    }
}

/// 获取历史某日分时数据（date 格式 YYYYMMDD）。
#[derive(Debug, Clone)]
pub struct GetHistoryMinuteTimeDataCmd {
    pub market: Market,
    pub code: String,
    pub date: u32,
}

impl GetHistoryMinuteTimeDataCmd {
    pub fn new(market: Market, code: impl Into<String>, date: u32) -> Self {
        Self {
            market,
            code: code.into(),
            date,
        }
    }
}

impl Command for GetHistoryMinuteTimeDataCmd {
    type Response = Vec<MinuteBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(23);
        body.extend_from_slice(&HISTORY_HEADER);
        body.extend_from_slice(&self.date.to_le_bytes());
        body.push(self.market as u8);

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 历史分时：前 2 字节为条数，其后 4 字节为未知字段。
        parse_minute_body(body, 6)
    }
}

/// 解析分时数据体。
///
/// `skip` 为条数字段之后的跳过字节数（今日分时 4，历史分时 6）。
fn parse_minute_body(body: &[u8], skip: usize) -> Result<Vec<MinuteBar>> {
    let num = read_u16(body, 0)?;
    let mut pos = skip;
    let mut last_price = 0i64;
    let mut bars = Vec::with_capacity(num as usize);

    for _ in 0..num {
        let (price_diff, next) = get_price(body, pos)?;
        let (unknown_1, next) = get_price(body, next)?;
        let (vol, next) = get_price(body, next)?;
        pos = next;

        last_price += price_diff;
        bars.push(MinuteBar {
            price: last_price as f64 / 100.0,
            vol,
            unknown_1,
        });
    }

    Ok(bars)
}

fn read_u16(body: &[u8], pos: usize) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode("minute_time: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("minute_time: 数据不足".into()))?;
    Ok(u16::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex = hex.trim();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/history_minute_time.hex");
    const TODAY_FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/minute_time.hex");

    #[test]
    fn parse_today_fixture() {
        let cmd = GetMinuteTimeDataCmd::new(Market::Sh, "600000");
        let bars = cmd.parse_response(&hex_bytes(TODAY_FIXTURE_HEX)).unwrap();
        assert_eq!(bars.len(), 240);

        let b0 = &bars[0];
        assert!((b0.price - 0.01).abs() < 0.001);
        assert_eq!(b0.vol, 48);
        assert_eq!(b0.unknown_1, 54);
    }

    #[test]
    fn today_request_bytes() {
        let cmd = GetMinuteTimeDataCmd::new(Market::Sh, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0c1b080001010e000e001d05010036303030303000000000")
        );
    }

    #[test]
    fn parse_fixture() {
        let cmd = GetHistoryMinuteTimeDataCmd::new(Market::Sh, "600000", 20250108);
        let bars = cmd.parse_response(&hex_bytes(FIXTURE_HEX)).unwrap();
        assert_eq!(bars.len(), 240);

        let b0 = &bars[0];
        assert!((b0.price - 10.29).abs() < 0.01);
        assert_eq!(b0.vol, 10044);
    }

    #[test]
    fn request_bytes() {
        let cmd = GetHistoryMinuteTimeDataCmd::new(Market::Sh, "600000", 20250108);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0c01300001010d000d00b40ffcfd340101363030303030")
        );
    }

    #[test]
    fn truncated_is_error() {
        let cmd = GetHistoryMinuteTimeDataCmd::new(Market::Sh, "600000", 20250108);
        assert!(cmd.parse_response(&[0x01]).is_err());
    }
}
