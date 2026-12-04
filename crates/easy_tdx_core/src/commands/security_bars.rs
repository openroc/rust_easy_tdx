use crate::codec::datetime::get_datetime;
use crate::codec::price::get_price;
use crate::codec::volume::get_volume;
use crate::error::{Result, TdxError};
use crate::models::bar::SecurityBar;
use crate::models::enums::{KlineCategory, Market};

use super::base::Command;

#[derive(Debug, Clone)]
pub struct GetSecurityBarsCmd {
    pub market: Market,
    pub code: String,
    pub category: KlineCategory,
    pub start: u16,
    pub count: u16,
}

impl GetSecurityBarsCmd {
    pub fn new(
        market: Market,
        code: impl Into<String>,
        category: KlineCategory,
        start: u16,
        count: u16,
    ) -> Self {
        Self {
            market,
            code: code.into(),
            category,
            start,
            count,
        }
    }
}

fn read_u16(body: &[u8], pos: usize, ctx: &str) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

impl Command for GetSecurityBarsCmd {
    type Response = Vec<SecurityBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(40);
        body.extend_from_slice(&0x010Cu16.to_le_bytes());
        body.extend_from_slice(&0x01016408u32.to_le_bytes());
        body.extend_from_slice(&0x001Cu16.to_le_bytes());
        body.extend_from_slice(&0x001Cu16.to_le_bytes());
        body.extend_from_slice(&0x052Du16.to_le_bytes());
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&(self.category as u16).to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        parse_bars(self.category, body, 0)
    }
}

/// 指数 K 线：请求与个股 K 线相同，但每条记录末尾多 4 字节（上影/下影）。
#[derive(Debug, Clone)]
pub struct GetIndexBarsCmd {
    inner: GetSecurityBarsCmd,
}

impl GetIndexBarsCmd {
    pub fn new(
        market: Market,
        code: impl Into<String>,
        category: KlineCategory,
        start: u16,
        count: u16,
    ) -> Self {
        Self {
            inner: GetSecurityBarsCmd::new(market, code, category, start, count),
        }
    }
}

impl Command for GetIndexBarsCmd {
    type Response = Vec<SecurityBar>;

    fn build_request(&self) -> Vec<u8> {
        self.inner.build_request()
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        parse_bars(self.inner.category, body, 4)
    }
}

fn parse_bars(category: KlineCategory, body: &[u8], extra_len: usize) -> Result<Vec<SecurityBar>> {
    let ret_count = read_u16(body, 0, "security_bars header")?;
    let mut pos = 2;
    let mut bars = Vec::with_capacity(ret_count as usize);
    let mut pre_diff_base = 0i64;

    for _ in 0..ret_count {
        match parse_record(category, body, pos, pre_diff_base, extra_len) {
            Ok((bar, next, next_base)) => {
                bars.push(bar);
                pos = next;
                pre_diff_base = next_base;
            }
            Err(e) => {
                // TDX 偶尔多报一条计数；末条缺字段时保留已解析部分。
                if bars.is_empty() {
                    return Err(e);
                }
                return Ok(bars);
            }
        }
    }

    Ok(bars)
}

fn parse_record(
    category: KlineCategory,
    body: &[u8],
    pos: usize,
    pre_diff_base: i64,
    extra_len: usize,
) -> Result<(SecurityBar, usize, i64)> {
    let (year, month, day, hour, minute, pos) = get_datetime(category, body, pos)?;
    let (open_diff, pos) = get_price(body, pos)?;
    let (close_diff, pos) = get_price(body, pos)?;
    let (high_diff, pos) = get_price(body, pos)?;
    let (low_diff, pos) = get_price(body, pos)?;
    let (vol, pos) = get_volume(body, pos)?;
    let (amount, pos) = get_volume(body, pos)?;

    // 指数记录末尾有 4 字节附加字段；与 Python 一致，不校验其是否存在。
    let pos = pos + extra_len;

    let open_abs = open_diff + pre_diff_base;
    let close_abs = open_abs + close_diff;
    let high_abs = open_abs + high_diff;
    let low_abs = open_abs + low_diff;

    let bar = SecurityBar {
        open: open_abs as f64 / 1000.0,
        close: close_abs as f64 / 1000.0,
        high: high_abs as f64 / 1000.0,
        low: low_abs as f64 / 1000.0,
        vol,
        amount,
        year,
        month,
        day,
        hour,
        minute,
    };
    Ok((bar, pos, open_abs + close_diff))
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

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/security_bars.hex");

    fn fixture_bytes() -> Vec<u8> {
        hex_bytes(FIXTURE_HEX)
    }

    #[test]
    fn parse_fixture() {
        let cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 5);
        let bars = cmd.parse_response(&fixture_bytes()).unwrap();
        assert_eq!(bars.len(), 5);

        let b0 = &bars[0];
        assert_eq!((b0.year, b0.month, b0.day), (2026, 4, 3));
        assert_eq!((b0.hour, b0.minute), (15, 0));
        assert_eq!(b0.open, 10.25);
        assert_eq!(b0.close, 10.12);
        assert_eq!(b0.high, 10.25);
        assert_eq!(b0.low, 10.08);
        assert_eq!(b0.vol, 41_151_820.0);
        assert_eq!(b0.amount, 417_211_968.0);
        assert_eq!(b0.datetime_str(), "2026-04-03 15:00");
    }

    #[test]
    fn request_bytes() {
        let cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 5);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "0c01086401011c001c002d050100363030303030040001000000050000000000000000000000"
            )
        );
    }

    #[test]
    fn truncated_tail_keeps_parsed_bars() {
        let cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 5);
        let body = fixture_bytes();
        let bars = cmd.parse_response(&body[..body.len() - 3]).unwrap();
        assert_eq!(bars.len(), 4);
    }

    /// 构造一条日线记录：日期(4) + 4 个单字节价格 + 成交量(4) + 成交额(4)。
    fn day_record(date: u32) -> Vec<u8> {
        let mut rec = date.to_le_bytes().to_vec();
        rec.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        rec.extend_from_slice(&0u32.to_le_bytes());
        rec.extend_from_slice(&0u32.to_le_bytes());
        rec
    }

    #[test]
    fn invalid_date_does_not_truncate_the_page() {
        // 服务器返回不存在的日期（如 2026-02-30）时，应原样解析并保留后续记录，
        // 不能当成「响应被截断」而静默丢掉剩余 K 线。
        let cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 2);
        let mut body = 2u16.to_le_bytes().to_vec();
        body.extend(day_record(20260403));
        body.extend(day_record(20260230));

        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars.len(), 2);
        assert_eq!((bars[1].year, bars[1].month, bars[1].day), (2026, 2, 30));
    }

    #[test]
    fn truncated_first_record_is_error() {
        let cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 5);
        let mut body = 5u16.to_le_bytes().to_vec();
        body.push(0x04);
        assert!(cmd.parse_response(&body).is_err());
    }

    const INDEX_BODY_HEX: &str =
        "020033263501a80f0a145e53fb1c4c32f1c64d010203043726350145050a4a53fb1c4c32f1c64d01020304";

    #[test]
    fn parse_index_bars_skips_extra_tail() {
        let cmd = GetIndexBarsCmd::new(Market::Sh, "000001", KlineCategory::Day, 0, 2);
        let bars = cmd.parse_response(&hex_bytes(INDEX_BODY_HEX)).unwrap();
        assert_eq!(bars.len(), 2);

        let b0 = &bars[0];
        assert_eq!((b0.year, b0.month, b0.day), (2026, 4, 3));
        assert_eq!((b0.hour, b0.minute), (15, 0));
        assert_eq!(b0.open, 1.0);
        assert_eq!(b0.close, 1.01);
        assert_eq!(b0.high, 1.02);
        assert_eq!(b0.low, 0.97);
        assert_eq!(b0.vol, 41_151_820.0);
        assert_eq!(b0.amount, 417_211_968.0);

        let b1 = &bars[1];
        assert_eq!((b1.year, b1.month, b1.day), (2026, 4, 7));
        assert_eq!(b1.open, 1.005);
        assert_eq!(b1.close, 1.01);
        assert_eq!(b1.high, 1.015);
        assert_eq!(b1.low, 0.995);
    }

    #[test]
    fn index_request_bytes_match_stock_bars() {
        let stock = GetSecurityBarsCmd::new(Market::Sh, "000001", KlineCategory::Day, 0, 2);
        let index = GetIndexBarsCmd::new(Market::Sh, "000001", KlineCategory::Day, 0, 2);
        assert_eq!(index.build_request(), stock.build_request());
        assert_eq!(
            index.build_request(),
            hex_bytes(
                "0c01086401011c001c002d050100303030303031040001000000020000000000000000000000"
            )
        );
    }
}
