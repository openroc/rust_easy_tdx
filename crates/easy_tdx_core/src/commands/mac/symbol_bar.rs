//! MAC K 线数据命令（0x122E）。
//!
//! 获取单只股票的 K 线数据（支持复权）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacBar, MacDateTime};
use crate::models::mac_enums::{Adjust, Period};

use super::{encode_gbk, pad_nul, read_f32, read_u16, read_u32};

const MSG_ID: u16 = 0x122E;
const CODE_LEN: usize = 22;
/// 响应头长度：market(2) + code(22) + category(2) + flag(1) + count(2) + start(4) = 33。
const HEADER_SIZE: usize = 33;
/// 单条 K 线长度：ymd(4) + time(4) + 7×f(28) = 36。
const BAR_SIZE: usize = 36;

/// 获取单只股票的 K 线数据。
#[derive(Debug, Clone)]
pub struct SymbolBarCmd {
    pub market: u16,
    pub code: String,
    pub period: Period,
    pub times: u16,
    pub start: u32,
    pub count: u16,
    pub fq: Adjust,
}

impl SymbolBarCmd {
    pub fn new(
        market: u16,
        code: impl Into<String>,
        period: Period,
        times: u16,
        start: u32,
        count: u16,
        fq: Adjust,
    ) -> Self {
        Self {
            market,
            code: code.into(),
            period,
            times,
            start,
            count,
            fq,
        }
    }
}

/// 将日期和可选时间组合为日期时间。
///
/// 日线及以上周期 `time_num` 为 0；分时周期 `time_num` 含 HHMM 信息。
fn combine_datetime(ymd: u32, time_num: u32, is_intraday: bool) -> MacDateTime {
    let year = ymd / 10000;
    let month = (ymd % 10000) / 100;
    let day = ymd % 100;
    if is_intraday && time_num != 0 {
        let hour = time_num / 3600;
        let minute = (time_num % 3600) / 60;
        return MacDateTime::new(year, month, day, hour, minute, 0);
    }
    MacDateTime::new(year, month, day, 0, 0, 0)
}

impl Command for SymbolBarCmd {
    type Response = Vec<MacBar>;

    fn build_request(&self) -> Vec<u8> {
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(46);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&(self.period as u16).to_le_bytes());
        body.extend_from_slice(&self.times.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&(self.fq as u16).to_le_bytes());
        body.push(1);
        body.push(1);
        body.push(0);
        body.push(1);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&[0u8; 4]);
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 头部: market(2) + code(22) + category(2) + flag(1) + count(2) + start(4) = 33
        let _category_flag = read_u16(body, 24, "symbol_bar header")?;
        let _flag = body.get(26).copied();
        let count = read_u16(body, 27, "symbol_bar header")?;
        let _start = read_u32(body, 29, "symbol_bar header")?;

        // 防止 count 异常导致越界读取
        let mut count = count as usize;
        if body.len() < HEADER_SIZE {
            count = 0;
        } else {
            count = count.min((body.len() - HEADER_SIZE) / BAR_SIZE);
        }

        let is_intraday = matches!(
            self.period,
            Period::Min5
                | Period::Min15
                | Period::Min30
                | Period::Min60
                | Period::Min1
                | Period::Mins
        );

        let mut results = Vec::with_capacity(count);
        for i in 0..count {
            let offset = HEADER_SIZE + i * BAR_SIZE;
            if offset + BAR_SIZE > body.len() {
                break;
            }
            let ymd = read_u32(body, offset, "symbol_bar bar")?;
            let time_num = read_u32(body, offset + 4, "symbol_bar bar")?;
            let open = read_f32(body, offset + 8, "symbol_bar bar")?;
            let high = read_f32(body, offset + 12, "symbol_bar bar")?;
            let low = read_f32(body, offset + 16, "symbol_bar bar")?;
            let close = read_f32(body, offset + 20, "symbol_bar bar")?;
            let amount = read_f32(body, offset + 24, "symbol_bar bar")?;
            let vol = read_f32(body, offset + 28, "symbol_bar bar")?;
            let float_shares = read_f32(body, offset + 32, "symbol_bar bar")?;

            if !(19900101..=20991231).contains(&ymd) {
                continue;
            }
            results.push(MacBar {
                datetime: combine_datetime(ymd, time_num, is_intraday),
                open,
                high,
                low,
                close,
                vol,
                amount,
                float_shares,
            });
        }

        Ok(results)
    }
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

    #[test]
    fn request_bytes_match_reference() {
        let cmd = SymbolBarCmd::new(1, "600000", Period::Daily, 1, 0, 700, Adjust::None);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001300030002e120100363030303030000000000000000000000000000000000400010000000000bc02000001010001000000000000"
            )
        );
    }

    #[test]
    fn request_bytes_intraday_qfq_match_reference() {
        let cmd = SymbolBarCmd::new(1, "600000", Period::Min5, 3, 10, 100, Adjust::Qfq);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001300030002e12010036303030303000000000000000000000000000000000000003000a0000006400010001010001000000000000"
            )
        );
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = vec![0u8; HEADER_SIZE];
        body[24..26].copy_from_slice(&4u16.to_le_bytes()); // category
        body[26] = 1; // flag
        body[27..29].copy_from_slice(&1u16.to_le_bytes()); // count
        body[29..33].copy_from_slice(&0u32.to_le_bytes()); // start
        body.extend_from_slice(&20260403u32.to_le_bytes()); // ymd
        body.extend_from_slice(&0u32.to_le_bytes()); // time
        body.extend_from_slice(&10.25f32.to_le_bytes()); // open
        body.extend_from_slice(&10.50f32.to_le_bytes()); // high
        body.extend_from_slice(&10.00f32.to_le_bytes()); // low
        body.extend_from_slice(&10.12f32.to_le_bytes()); // close
        body.extend_from_slice(&417211968.0f32.to_le_bytes()); // amount
        body.extend_from_slice(&41151820.0f32.to_le_bytes()); // vol
        body.extend_from_slice(&12345.0f32.to_le_bytes()); // float_shares
        body
    }

    #[test]
    fn parse_synthetic_bar() {
        let cmd = SymbolBarCmd::new(1, "600000", Period::Daily, 1, 0, 700, Adjust::None);
        let bars = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(bars.len(), 1);
        let b = &bars[0];
        assert_eq!(b.datetime, MacDateTime::new(2026, 4, 3, 0, 0, 0));
        assert!((b.open - 10.25).abs() < 1e-6);
        assert!((b.high - 10.50).abs() < 1e-6);
        assert!((b.low - 10.00).abs() < 1e-6);
        assert!((b.close - 10.12).abs() < 1e-6);
        assert!((b.amount - 417211968.0).abs() < 1.0);
        assert!((b.vol - 41151820.0).abs() < 1.0);
        assert!((b.float_shares - 12345.0).abs() < 1e-3);
    }

    #[test]
    fn intraday_period_keeps_time() {
        let cmd = SymbolBarCmd::new(1, "600000", Period::Min5, 1, 0, 700, Adjust::None);
        let mut body = synthetic_body();
        body[HEADER_SIZE + 4..HEADER_SIZE + 8]
            .copy_from_slice(&(9u32 * 3600 + 35 * 60).to_le_bytes());
        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars[0].datetime, MacDateTime::new(2026, 4, 3, 9, 35, 0));
    }

    #[test]
    fn invalid_date_is_skipped() {
        let cmd = SymbolBarCmd::new(1, "600000", Period::Daily, 1, 0, 700, Adjust::None);
        let mut body = synthetic_body();
        body[HEADER_SIZE..HEADER_SIZE + 4].copy_from_slice(&100u32.to_le_bytes());
        assert!(cmd.parse_response(&body).unwrap().is_empty());
    }
}
