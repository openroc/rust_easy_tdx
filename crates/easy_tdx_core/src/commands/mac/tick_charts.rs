//! MAC 多日分时图命令（0x123E）。
//!
//! 获取单只股票多日的分时数据。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacDate, MacMultiTickChart, MacMultiTickDay, MacTick, MacTime};

use super::{decode_gbk_ignore_strip_nul, encode_gbk, pad_nul, read_f32, read_u16, read_u32};

const MSG_ID: u16 = 0x123E;
const CODE_LEN: usize = 22;
/// 分时点起始偏移。
const TICK_OFFSET: usize = 71;
/// 单个分时点长度（`<HffHH`）。
const TICK_SIZE: usize = 14;
/// 尾部元数据长度（`<44sBHf5x2I5ffIf12s2fI`）。
const TAIL_SIZE: usize = 120;
/// 最多返回的天数。
const MAX_DAYS: usize = 5;

/// 获取多日分时图。
#[derive(Debug, Clone)]
pub struct TickChartsCmd {
    pub market: u16,
    pub code: String,
    /// 起始日期（`None` 表示从最新交易日开始）。
    pub start_date: Option<MacDate>,
    pub days: u16,
}

impl TickChartsCmd {
    pub fn new(
        market: u16,
        code: impl Into<String>,
        start_date: Option<MacDate>,
        days: u16,
    ) -> Self {
        Self {
            market,
            code: code.into(),
            start_date,
            days,
        }
    }
}

impl Command for TickChartsCmd {
    type Response = MacMultiTickChart;

    fn build_request(&self) -> Vec<u8> {
        let ymd = self.start_date.map(|d| d.ymd()).unwrap_or(0);
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(38);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&ymd.to_le_bytes());
        body.extend_from_slice(&self.days.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&[0u8; 6]);
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 头部
        let market = read_u16(body, 0, "tick_charts header")?;
        let code_raw = body
            .get(2..24)
            .ok_or_else(|| crate::error::TdxError::Decode("tick_charts header: 数据不足".into()))?;

        // 每日日期(5 x I) + 每日前收(5 x f) = 40 bytes
        let mut date_ints = [0u32; MAX_DAYS];
        for (i, slot) in date_ints.iter_mut().enumerate() {
            *slot = read_u32(body, 24 + i * 4, "tick_charts dates")?;
        }
        let mut pre_close_floats = [0f32; MAX_DAYS];
        for (i, slot) in pre_close_floats.iter_mut().enumerate() {
            *slot = read_f32(body, 44 + i * 4, "tick_charts pre_closes")?;
        }

        // count(2) + send_last(1) + page_size(2) + total(2)
        let count = read_u16(body, 64, "tick_charts header2")?;
        let _send_last = body.get(66).copied();
        let page_size = read_u16(body, 67, "tick_charts header2")?;
        let total = read_u16(body, 69, "tick_charts header2")?;

        if page_size == 0 {
            return Err(crate::error::TdxError::Decode(
                "tick_charts header2: page_size 为 0".into(),
            ));
        }
        let max_ticks = body.len().saturating_sub(TICK_OFFSET + TAIL_SIZE) / TICK_SIZE;
        let actual_total = (total as usize).min(max_ticks);

        let tick_counts: Vec<usize> = if count == 0 {
            Vec::new()
        } else if actual_total >= count as usize * page_size as usize {
            vec![page_size as usize; count as usize]
        } else {
            // start_date=None returns the latest partial trading day first,
            // followed by complete historical days.
            let complete_days = (count as usize - 1).min(actual_total / page_size as usize);
            let first_day_count = actual_total - complete_days * page_size as usize;
            let empty_days = count as usize - complete_days - 1;
            let mut counts = Vec::with_capacity(count as usize);
            counts.push(first_day_count);
            counts.extend(std::iter::repeat_n(page_size as usize, complete_days));
            counts.extend(std::iter::repeat_n(0, empty_days));
            counts
        };

        let mut days = Vec::with_capacity(tick_counts.len());
        let mut tick_index = 0usize;
        for (d, tick_count) in tick_counts.iter().enumerate() {
            let mut ticks = Vec::with_capacity(*tick_count);
            for _ in 0..*tick_count {
                let offset = TICK_OFFSET + tick_index * TICK_SIZE;
                if offset + TICK_SIZE > body.len() {
                    break;
                }
                let minutes = read_u16(body, offset, "tick_charts tick")?;
                let price = read_f32(body, offset + 2, "tick_charts tick")?;
                let avg = read_f32(body, offset + 6, "tick_charts tick")?;
                let vol = read_u16(body, offset + 10, "tick_charts tick")?;
                let _tick_reserved = read_u16(body, offset + 12, "tick_charts tick")?;
                tick_index += 1;
                ticks.push(MacTick {
                    // 多日分时里 minutes 在个别服务器/数据状态下可能 >= 1440，
                    // 对 24 取模折算成日内时刻。
                    time: MacTime::new((minutes / 60 % 24) as u32, (minutes % 60) as u32, 0),
                    price,
                    avg,
                    vol: vol as u32,
                    momentum: 0.0,
                });
            }

            let ymd = date_ints.get(d).copied().unwrap_or(0);
            days.push(MacMultiTickDay {
                date: MacDate::new(ymd / 10000, (ymd % 10000) / 100, ymd % 100),
                pre_close: pre_close_floats.get(d).copied().unwrap_or(0.0),
                ticks,
            });
        }

        // 尾部元数据
        let tail_offset = TICK_OFFSET + actual_total * TICK_SIZE;
        let name_raw = body
            .get(tail_offset..tail_offset + 44)
            .ok_or_else(|| crate::error::TdxError::Decode("tick_charts tail: 数据不足".into()))?;
        let pre_close = read_f32(body, tail_offset + 64, "tick_charts tail")?;
        let open = read_f32(body, tail_offset + 68, "tick_charts tail")?;
        let high = read_f32(body, tail_offset + 72, "tick_charts tail")?;
        let low = read_f32(body, tail_offset + 76, "tick_charts tail")?;
        let close = read_f32(body, tail_offset + 80, "tick_charts tail")?;
        let vol = read_u32(body, tail_offset + 88, "tick_charts tail")?;
        let amount = read_f32(body, tail_offset + 92, "tick_charts tail")?;
        let turnover = read_f32(body, tail_offset + 108, "tick_charts tail")?;
        let avg = read_f32(body, tail_offset + 112, "tick_charts tail")?;

        Ok(MacMultiTickChart {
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
            avg,
            charts: days,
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
        let cmd = TickChartsCmd::new(1, "600000", Some(MacDate::new(2026, 4, 3)), 5);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001280028003e120100363030303030000000000000000000000000000000003326350105000100000000000000"
            )
        );
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = vec![0u8; TICK_OFFSET + 2 * 14 + 120];
        body[0..2].copy_from_slice(&1u16.to_le_bytes()); // market
        body[2..8].copy_from_slice(b"600000");
        body[24..28].copy_from_slice(&20260403u32.to_le_bytes());
        body[28..32].copy_from_slice(&20260402u32.to_le_bytes());
        body[44..48].copy_from_slice(&10.0f32.to_le_bytes());
        body[48..52].copy_from_slice(&9.8f32.to_le_bytes());
        body[64..66].copy_from_slice(&2u16.to_le_bytes()); // count
        body[66] = 1; // send_last
        body[67..69].copy_from_slice(&1u16.to_le_bytes()); // page_size
        body[69..71].copy_from_slice(&2u16.to_le_bytes()); // total
                                                           // 两个分时点
        body[71..73].copy_from_slice(&570u16.to_le_bytes());
        body[73..77].copy_from_slice(&10.1f32.to_le_bytes());
        body[77..81].copy_from_slice(&10.05f32.to_le_bytes());
        body[81..83].copy_from_slice(&1000u16.to_le_bytes());
        body[85..87].copy_from_slice(&571u16.to_le_bytes());
        body[87..91].copy_from_slice(&10.2f32.to_le_bytes());
        body[91..95].copy_from_slice(&10.1f32.to_le_bytes());
        body[95..97].copy_from_slice(&2000u16.to_le_bytes());

        let tail_offset = TICK_OFFSET + 2 * TICK_SIZE;
        body.resize(tail_offset + TAIL_SIZE, 0);
        body[tail_offset..tail_offset + 8]
            .copy_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]);
        body[tail_offset + 64..tail_offset + 68].copy_from_slice(&10.0f32.to_le_bytes());
        body[tail_offset + 68..tail_offset + 72].copy_from_slice(&10.1f32.to_le_bytes());
        body[tail_offset + 72..tail_offset + 76].copy_from_slice(&10.5f32.to_le_bytes());
        body[tail_offset + 76..tail_offset + 80].copy_from_slice(&9.9f32.to_le_bytes());
        body[tail_offset + 80..tail_offset + 84].copy_from_slice(&10.12f32.to_le_bytes());
        body[tail_offset + 88..tail_offset + 92].copy_from_slice(&41151820u32.to_le_bytes());
        body[tail_offset + 92..tail_offset + 96].copy_from_slice(&417211968.0f32.to_le_bytes());
        body[tail_offset + 108..tail_offset + 112].copy_from_slice(&0.75f32.to_le_bytes());
        body[tail_offset + 112..tail_offset + 116].copy_from_slice(&10.1f32.to_le_bytes());
        body
    }

    #[test]
    fn parse_synthetic_chart() {
        let cmd = TickChartsCmd::new(1, "600000", None, 5);
        let chart = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(chart.market, 1);
        assert_eq!(chart.code, "600000");
        assert_eq!(chart.name, "浦发银行");
        assert_eq!(chart.charts.len(), 2);
        assert_eq!(chart.charts[0].date, MacDate::new(2026, 4, 3));
        assert!((chart.charts[0].pre_close - 10.0).abs() < 1e-6);
        assert_eq!(chart.charts[0].ticks.len(), 1);
        assert_eq!(chart.charts[0].ticks[0].time, MacTime::new(9, 30, 0));
        assert!((chart.charts[0].ticks[0].price - 10.1).abs() < 1e-6);
        assert_eq!(chart.charts[0].ticks[0].vol, 1000);
        assert_eq!(chart.charts[1].date, MacDate::new(2026, 4, 2));
        assert!((chart.pre_close - 10.0).abs() < 1e-6);
        assert!((chart.close - 10.12).abs() < 1e-6);
        assert_eq!(chart.vol, 41151820);
    }
}
