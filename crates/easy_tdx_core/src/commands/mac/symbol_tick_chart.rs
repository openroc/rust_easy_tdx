//! MAC 单日分时图命令（0x122D）。
//!
//! 获取单只股票某日的分时数据。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacDate, MacTick, MacTickChart, MacTime};

use super::{decode_gbk_ignore_strip_nul, encode_gbk, pad_nul, read_f32, read_u16, read_u32};

const MSG_ID: u16 = 0x122D;
const CODE_LEN: usize = 22;
/// 响应头长度：market(2) + code(22) + query_date(4) + reserved(1) + ref_price(4) + count(2)。
const HEADER_SIZE: usize = 35;
/// 单个分时点长度：minutes(2) + price(4) + avg(4) + vol(4) + momentum(4) = 18。
const TICK_SIZE: usize = 18;

/// 获取单日分时图。
#[derive(Debug, Clone)]
pub struct SymbolTickChartCmd {
    pub market: u16,
    pub code: String,
    /// 查询日期（`None` 表示今天）。
    pub query_date: Option<MacDate>,
}

impl SymbolTickChartCmd {
    pub fn new(market: u16, code: impl Into<String>, query_date: Option<MacDate>) -> Self {
        Self {
            market,
            code: code.into(),
            query_date,
        }
    }
}

impl Command for SymbolTickChartCmd {
    type Response = MacTickChart;

    fn build_request(&self) -> Vec<u8> {
        let ymd = self.query_date.map(|d| d.ymd()).unwrap_or(0);
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(38);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&ymd.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 头部: market(2) + code(22) + query_date(4) + reserved(1) + ref_price(4) + count(2)
        let market = read_u16(body, 0, "tick_chart header")?;
        let code_raw = body
            .get(2..24)
            .ok_or_else(|| crate::error::TdxError::Decode("tick_chart header: 数据不足".into()))?;
        let _query_date = read_u32(body, 24, "tick_chart header")?;
        let _reserved = body.get(28).copied();
        let _ref_price = read_f32(body, 29, "tick_chart header")?;
        let count = read_u16(body, 33, "tick_chart header")?;

        let mut ticks = Vec::with_capacity(count as usize);
        for i in 0..count {
            let offset = HEADER_SIZE + i as usize * TICK_SIZE;
            if offset + TICK_SIZE > body.len() {
                return Err(crate::error::TdxError::Decode(
                    "tick_chart tick: 数据不足".into(),
                ));
            }
            let minutes = read_u16(body, offset, "tick_chart tick")?;
            let price = read_f32(body, offset + 2, "tick_chart tick")?;
            let avg = read_f32(body, offset + 6, "tick_chart tick")?;
            let vol = read_u32(body, offset + 10, "tick_chart tick")?;
            let momentum = read_f32(body, offset + 14, "tick_chart tick")?;
            ticks.push(MacTick {
                time: MacTime::new((minutes / 60 % 24) as u32, (minutes % 60) as u32, 0),
                price,
                avg,
                vol,
                momentum,
            });
        }

        // 尾部元数据（位置由声明的 tick 数量决定，
        // 上面已保证数据充足，所以 count 与实际解析数一致）
        let tail_offset = HEADER_SIZE + count as usize * TICK_SIZE;
        let name_raw = body
            .get(tail_offset..tail_offset + 44)
            .ok_or_else(|| crate::error::TdxError::Decode("tick_chart tail: 数据不足".into()))?;
        let pre_close = read_f32(body, tail_offset + 64, "tick_chart tail")?;
        let open = read_f32(body, tail_offset + 68, "tick_chart tail")?;
        let high = read_f32(body, tail_offset + 72, "tick_chart tail")?;
        let low = read_f32(body, tail_offset + 76, "tick_chart tail")?;
        let close = read_f32(body, tail_offset + 80, "tick_chart tail")?;
        let vol = read_u32(body, tail_offset + 88, "tick_chart tail")?;
        let amount = read_f32(body, tail_offset + 92, "tick_chart tail")?;
        let turnover = read_f32(body, tail_offset + 108, "tick_chart tail")?;
        let avg_tail = read_f32(body, tail_offset + 112, "tick_chart tail")?;

        Ok(MacTickChart {
            market,
            code: decode_gbk_ignore_strip_nul(code_raw),
            name: decode_gbk_ignore_strip_nul(name_raw),
            pre_close,
            open,
            high,
            low,
            close,
            vol,
            amount,
            turnover,
            avg: avg_tail,
            charts: ticks,
        })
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
        let cmd = SymbolTickChartCmd::new(1, "600000", Some(MacDate::new(2026, 4, 3)));
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001280028002d120100363030303030000000000000000000000000000000003326350101000000000000000000"
            )
        );
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = vec![0u8; HEADER_SIZE + 2 * 18 + 120];
        body[0..2].copy_from_slice(&1u16.to_le_bytes()); // market
        body[2..8].copy_from_slice(b"600000");
        body[29..33].copy_from_slice(&10.0f32.to_le_bytes()); // ref_price
        body[33..35].copy_from_slice(&2u16.to_le_bytes()); // count
                                                           // tick 0: 09:30
        body[35..37].copy_from_slice(&570u16.to_le_bytes());
        body[37..41].copy_from_slice(&10.1f32.to_le_bytes());
        body[41..45].copy_from_slice(&10.05f32.to_le_bytes());
        body[45..49].copy_from_slice(&1000u32.to_le_bytes());
        body[49..53].copy_from_slice(&0.1f32.to_le_bytes());
        // tick 1: 09:31
        body[53..55].copy_from_slice(&571u16.to_le_bytes());
        body[55..59].copy_from_slice(&10.2f32.to_le_bytes());
        body[59..63].copy_from_slice(&10.1f32.to_le_bytes());
        body[63..67].copy_from_slice(&2000u32.to_le_bytes());
        body[67..71].copy_from_slice(&0.2f32.to_le_bytes());

        let tail_offset = HEADER_SIZE + 2 * TICK_SIZE;
        let mut body2 = body;
        body2[tail_offset..tail_offset + 8]
            .copy_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]);
        body2[tail_offset + 64..tail_offset + 68].copy_from_slice(&10.0f32.to_le_bytes());
        body2[tail_offset + 68..tail_offset + 72].copy_from_slice(&10.1f32.to_le_bytes());
        body2[tail_offset + 72..tail_offset + 76].copy_from_slice(&10.5f32.to_le_bytes());
        body2[tail_offset + 76..tail_offset + 80].copy_from_slice(&9.9f32.to_le_bytes());
        body2[tail_offset + 80..tail_offset + 84].copy_from_slice(&10.12f32.to_le_bytes());
        body2[tail_offset + 88..tail_offset + 92].copy_from_slice(&41151820u32.to_le_bytes());
        body2[tail_offset + 92..tail_offset + 96].copy_from_slice(&417211968.0f32.to_le_bytes());
        body2[tail_offset + 108..tail_offset + 112].copy_from_slice(&0.75f32.to_le_bytes());
        body2[tail_offset + 112..tail_offset + 116].copy_from_slice(&10.1f32.to_le_bytes());
        body2
    }

    #[test]
    fn parse_synthetic_chart() {
        let cmd = SymbolTickChartCmd::new(1, "600000", None);
        let chart = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(chart.market, 1);
        assert_eq!(chart.code, "600000");
        assert_eq!(chart.name, "浦发银行");
        assert_eq!(chart.charts.len(), 2);
        assert_eq!(chart.charts[0].time, MacTime::new(9, 30, 0));
        assert_eq!(chart.charts[1].time, MacTime::new(9, 31, 0));
        assert!((chart.charts[0].price - 10.1).abs() < 1e-6);
        assert_eq!(chart.charts[0].vol, 1000);
        assert!((chart.charts[1].momentum - 0.2).abs() < 1e-6);
        assert!((chart.pre_close - 10.0).abs() < 1e-6);
        assert!((chart.open - 10.1).abs() < 1e-6);
        assert!((chart.high - 10.5).abs() < 1e-6);
        assert!((chart.low - 9.9).abs() < 1e-6);
        assert!((chart.close - 10.12).abs() < 1e-6);
        assert_eq!(chart.vol, 41151820);
        assert!((chart.amount - 417211968.0).abs() < 1.0);
        assert!((chart.turnover - 0.75).abs() < 1e-6);
        assert!((chart.avg - 10.1).abs() < 1e-6);
    }
}
