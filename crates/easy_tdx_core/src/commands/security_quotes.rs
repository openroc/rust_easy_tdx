use crate::codec::price::get_price;
use crate::codec::volume::get_volume;
use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::quote::SecurityQuote;

use super::base::Command;

#[derive(Debug, Clone)]
pub struct GetSecurityQuotesCmd {
    pub stocks: Vec<(Market, String)>,
}

impl GetSecurityQuotesCmd {
    pub fn new(stocks: Vec<(Market, String)>) -> Result<Self> {
        if stocks.is_empty() {
            return Err(TdxError::InvalidArgument("stocks 不能为空".into()));
        }
        if stocks.len() > 80 {
            return Err(TdxError::InvalidArgument("单次最多查询 80 只股票".into()));
        }
        Ok(Self { stocks })
    }
}

fn price_decimal_digits(market: Market, code: &str) -> u8 {
    let code = code.trim().trim_end_matches('\0');
    match market {
        Market::Sh => {
            if code.starts_with('5') || code.starts_with("000") || code.starts_with('8') {
                3
            } else {
                2
            }
        }
        Market::Sz => {
            if code.starts_with('1') {
                3
            } else {
                2
            }
        }
        Market::Bj => 2,
    }
}

fn format_server_time(raw: i64) -> String {
    let hours = raw.div_euclid(1_000_000);
    let fractional_hour = raw.rem_euclid(1_000_000);
    let total_millis = fractional_hour * 3600 / 1000;
    let minutes = total_millis / 60_000;
    let seconds = (total_millis % 60_000) / 1000;
    let millis = total_millis % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn read_u16(body: &[u8], pos: usize, ctx: &str) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_i16(body: &[u8], pos: usize, ctx: &str) -> Result<i16> {
    Ok(read_u16(body, pos, ctx)? as i16)
}

/// 解码 6 字节代码字段。
///
/// 严格 UTF-8 解码（与参考实现 `code_b.decode("utf-8")` 一致）：
/// 有损解码会把非法字节换成 U+FFFD，而代码前缀决定价格小数位
/// （见 [`price_decimal_digits`]），一个替换字符就会让整条记录的价格
/// 差 10 倍且不报错。
fn decode_code(bytes: &[u8]) -> Result<String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| TdxError::Decode(format!("security_quotes 代码字段不是合法 UTF-8: {e}")))?;
    Ok(text.trim_end_matches('\0').to_string())
}

impl Command for GetSecurityQuotesCmd {
    type Response = Vec<SecurityQuote>;

    fn build_request(&self) -> Vec<u8> {
        let n = self.stocks.len();
        let payload_len = n * 7 + 12;
        let mut body = Vec::with_capacity(payload_len);
        body.extend_from_slice(&0x010Cu16.to_le_bytes());
        body.extend_from_slice(&0x02006320u32.to_le_bytes());
        body.extend_from_slice(&(payload_len as u16).to_le_bytes());
        body.extend_from_slice(&(payload_len as u16).to_le_bytes());
        body.extend_from_slice(&0x0005053Eu32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&(n as u16).to_le_bytes());
        for (market, code) in &self.stocks {
            body.push(*market as u8);
            let mut code_bytes = [0u8; 6];
            let src = code.as_bytes();
            let len = src.len().min(6);
            code_bytes[..len].copy_from_slice(&src[..len]);
            body.extend_from_slice(&code_bytes);
        }
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let mut pos = 2; // b1 + cb 魔数
        let num = read_u16(body, pos, "security_quotes header")?;
        pos += 2;

        let mut results = Vec::with_capacity(num as usize);
        for _ in 0..num {
            let market_b = *body.get(pos).ok_or_else(|| {
                TdxError::Decode("security_quotes record header: 数据不足".into())
            })?;
            let code_b = body.get(pos + 1..pos + 7).ok_or_else(|| {
                TdxError::Decode("security_quotes record header: 数据不足".into())
            })?;
            let active1 = read_u16(body, pos + 7, "security_quotes active1")?;
            pos += 9;

            let (price_raw, next) = get_price(body, pos)?;
            pos = next;
            let (last_close_diff, next) = get_price(body, pos)?;
            pos = next;
            let (open_diff, next) = get_price(body, pos)?;
            pos = next;
            let (high_diff, next) = get_price(body, pos)?;
            pos = next;
            let (low_diff, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_0, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_1, next) = get_price(body, pos)?;
            pos = next;
            let (vol, next) = get_price(body, pos)?;
            pos = next;
            let (cur_vol, next) = get_price(body, pos)?;
            pos = next;
            let (amount, next) = get_volume(body, pos)?;
            pos = next;
            let (s_vol, next) = get_price(body, pos)?;
            pos = next;
            let (b_vol, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_2, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_3, next) = get_price(body, pos)?;
            pos = next;

            let mut levels = [(0i64, 0i64, 0i64, 0i64); 5]; // (bid_diff, ask_diff, bid_vol, ask_vol)
            for level in &mut levels {
                let (bid_diff, next) = get_price(body, pos)?;
                pos = next;
                let (ask_diff, next) = get_price(body, pos)?;
                pos = next;
                let (bid_vol, next) = get_price(body, pos)?;
                pos = next;
                let (ask_vol, next) = get_price(body, pos)?;
                pos = next;
                *level = (bid_diff, ask_diff, bid_vol, ask_vol);
            }

            let trading_status = read_u16(body, pos, "security_quotes tail flag")?;
            pos += 2;
            let (unknown_5, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_6, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_7, next) = get_price(body, pos)?;
            pos = next;
            let (unknown_8, next) = get_price(body, pos)?;
            pos = next;
            let rise_speed_raw = read_i16(body, pos, "security_quotes rise_speed")?;
            pos += 2;
            let active2 = read_u16(body, pos, "security_quotes active2")?;
            pos += 2;

            let market = Market::from_u8(market_b).ok_or_else(|| {
                TdxError::Decode(format!("security_quotes 非法 market 值: {market_b}"))
            })?;
            let code = decode_code(code_b)?;
            let digits = price_decimal_digits(market, &code);
            let divisor = 10f64.powi(digits as i32);

            results.push(SecurityQuote {
                market,
                code,
                price: price_raw as f64 / divisor,
                pre_close: (price_raw + last_close_diff) as f64 / divisor,
                open: (price_raw + open_diff) as f64 / divisor,
                high: (price_raw + high_diff) as f64 / divisor,
                low: (price_raw + low_diff) as f64 / divisor,
                vol: vol as f64,
                cur_vol: cur_vol as f64,
                amount,
                s_vol: s_vol as f64,
                b_vol: b_vol as f64,
                active1,
                active2,
                bid1: (price_raw + levels[0].0) as f64 / divisor,
                bid_vol1: levels[0].2 as f64,
                bid2: (price_raw + levels[1].0) as f64 / divisor,
                bid_vol2: levels[1].2 as f64,
                bid3: (price_raw + levels[2].0) as f64 / divisor,
                bid_vol3: levels[2].2 as f64,
                bid4: (price_raw + levels[3].0) as f64 / divisor,
                bid_vol4: levels[3].2 as f64,
                bid5: (price_raw + levels[4].0) as f64 / divisor,
                bid_vol5: levels[4].2 as f64,
                ask1: (price_raw + levels[0].1) as f64 / divisor,
                ask_vol1: levels[0].3 as f64,
                ask2: (price_raw + levels[1].1) as f64 / divisor,
                ask_vol2: levels[1].3 as f64,
                ask3: (price_raw + levels[2].1) as f64 / divisor,
                ask_vol3: levels[2].3 as f64,
                ask4: (price_raw + levels[3].1) as f64 / divisor,
                ask_vol4: levels[3].3 as f64,
                ask5: (price_raw + levels[4].1) as f64 / divisor,
                ask_vol5: levels[4].3 as f64,
                rise_speed: rise_speed_raw as f64 / 100.0,
                limit_up: None,
                limit_down: None,
                decimal_point: digits,
                unknown_2,
                unknown_3,
                unknown_5,
                unknown_6,
                unknown_7,
                unknown_8,
                server_time: format_server_time(unknown_0),
                trading_status,
                open_amount: unknown_3 as f64 * 100.0,
            });
            let _ = unknown_1; // pytdx 注明此字段疑似异常，保留读取但不参与结果
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/security_quotes.hex");

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex = hex.trim();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    fn fixture_bytes() -> Vec<u8> {
        hex_bytes(FIXTURE_HEX)
    }

    #[test]
    fn parse_fixture() {
        let cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
        let quotes = cmd.parse_response(&fixture_bytes()).unwrap();
        assert_eq!(quotes.len(), 1);
        let q = &quotes[0];
        assert_eq!(q.market, Market::Sh);
        assert_eq!(q.code, "600000");
        assert_eq!(q.price, 9.89);
        assert_eq!(q.pre_close, 9.93);
        assert_eq!(q.bid1, 9.89);
        assert_eq!(q.bid_vol1, 509.0);
        assert_eq!(q.ask1, 9.90);
        assert_eq!(q.ask_vol1, 1160.0);
        assert_eq!(q.server_time, "14:59:57.163");
        assert_eq!(q.trading_status, 3926);
        assert_eq!(q.decimal_point, 2);
        assert_eq!(q.unknown_2, -1);
        assert_eq!(q.unknown_3, 22694);
        assert_eq!(q.open_amount, 2_269_400.0);
    }

    #[test]
    fn request_bytes() {
        let cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
        let req = cmd.build_request();
        let expected = hex_bytes("0c0120630002130013003e050500000000000000010001363030303030");
        assert_eq!(req, expected);
    }

    #[test]
    fn invalid_utf8_code_is_rejected() {
        // 代码字段是严格 UTF-8：有损解码会把它变成 U+FFFD，而代码前缀
        // 决定价格小数位，一个替换字符就会让整条记录的价格差 10 倍且不报错。
        // 参考实现 `code_b.decode("utf-8")` 同样会抛错。
        let mut body = fixture_bytes();
        body[5..11].copy_from_slice(&[0xFF, 0xFE, b'0', b'0', b'0', b'0']);
        let cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
        let err = cmd.parse_response(&body).unwrap_err();
        assert!(err.to_string().contains("UTF-8"), "unexpected error: {err}");
    }
}
