//! 扩展行情分时数据（当日 + 历史）。

use crate::error::Result;
use crate::models::ex::ExMinuteBar;

use super::super::base::Command;
use super::util::{pack_code9, read_f32, read_u16, read_u32};

/// 解析分时记录（当日与历史共用）。
fn parse_records(body: &[u8], mut pos: usize, num: u16) -> Result<Vec<ExMinuteBar>> {
    let mut results = Vec::new();
    for _ in 0..num {
        if pos + 18 > body.len() {
            break;
        }
        let ctx = "ex minute bar";
        let raw_time = read_u16(body, pos, ctx)?;
        let price = read_f32(body, pos + 2, ctx)?;
        let avg_price = read_f32(body, pos + 6, ctx)?;
        let volume = read_u32(body, pos + 10, ctx)? as i64;
        let amount = read_u32(body, pos + 14, ctx)? as i64;
        pos += 18;
        results.push(ExMinuteBar {
            hour: (raw_time / 60) as i32,
            minute: (raw_time % 60) as i32,
            price,
            avg_price,
            volume,
            open_interest: amount,
        });
    }
    Ok(results)
}

/// 获取当日分时行情数据。
#[derive(Debug, Clone)]
pub struct GetExMinuteTimeDataCmd {
    pub market: u8,
    pub code: String,
}

impl GetExMinuteTimeDataCmd {
    pub fn new(market: u8, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for GetExMinuteTimeDataCmd {
    type Response = Vec<ExMinuteBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x07, 0x08, 0x00, 0x01, 0x01, 0x0c, 0x00, 0x0c, 0x00, 0x0b, 0x24,
        ];
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 12 {
            return Ok(Vec::new());
        }
        let num = read_u16(body, 10, "ex minute bar count")?;
        parse_records(body, 12, num)
    }
}

/// 获取历史某日分时行情数据。
#[derive(Debug, Clone)]
pub struct GetExHistoryMinuteTimeDataCmd {
    pub market: u8,
    pub code: String,
    pub date: u32,
}

impl GetExHistoryMinuteTimeDataCmd {
    pub fn new(market: u8, code: impl Into<String>, date: u32) -> Self {
        Self {
            market,
            code: code.into(),
            date,
        }
    }
}

impl Command for GetExHistoryMinuteTimeDataCmd {
    type Response = Vec<ExMinuteBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x01, 0x30, 0x00, 0x01, 0x01, 0x10, 0x00, 0x10, 0x00, 0x0c, 0x24,
        ];
        body.extend_from_slice(&self.date.to_le_bytes());
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 20 {
            return Ok(Vec::new());
        }
        let num = read_u16(body, 18, "ex history minute bar count")?;
        parse_records(body, 20, num)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn request_bytes() {
        let cmd = GetExMinuteTimeDataCmd::new(30, "IFL0");
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0107080001010c000c000b241e49464c300000000000")
        );
    }

    #[test]
    fn history_request_bytes() {
        let cmd = GetExHistoryMinuteTimeDataCmd::new(30, "IFL0", 20240102);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("010130000101100010000c24e6d634011e49464c300000000000")
        );
    }

    #[test]
    fn parse_minute_bars() {
        let mut body = vec![0u8; 12];
        body[10..12].copy_from_slice(&1u16.to_le_bytes()); // num = 1
        body.extend_from_slice(&570u16.to_le_bytes()); // 09:30
        body.extend_from_slice(&1.25f32.to_le_bytes()); // price
        body.extend_from_slice(&1.30f32.to_le_bytes()); // avg_price
        body.extend_from_slice(&100u32.to_le_bytes()); // volume
        body.extend_from_slice(&200u32.to_le_bytes()); // amount

        let cmd = GetExMinuteTimeDataCmd::new(30, "IFL0");
        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!((bars[0].hour, bars[0].minute), (9, 30));
        assert_eq!(bars[0].price, 1.25);
        assert_eq!(bars[0].avg_price, 1.30f32 as f64);
        assert_eq!(bars[0].volume, 100);
        assert_eq!(bars[0].open_interest, 200);
    }

    #[test]
    fn parse_history_minute_bars() {
        let mut body = vec![0u8; 20];
        body[18..20].copy_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&571u16.to_le_bytes());
        body.extend_from_slice(&2.5f32.to_le_bytes());
        body.extend_from_slice(&2.6f32.to_le_bytes());
        body.extend_from_slice(&300u32.to_le_bytes());
        body.extend_from_slice(&400u32.to_le_bytes());

        let cmd = GetExHistoryMinuteTimeDataCmd::new(30, "IFL0", 20240102);
        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!((bars[0].hour, bars[0].minute), (9, 31));
        assert_eq!(bars[0].price, 2.5);
        assert_eq!(bars[0].open_interest, 400);
    }

    #[test]
    fn parse_short_body_is_empty() {
        assert!(GetExMinuteTimeDataCmd::new(30, "IFL0")
            .parse_response(&[0u8; 11])
            .unwrap()
            .is_empty());
        assert!(GetExHistoryMinuteTimeDataCmd::new(30, "IFL0", 20240102)
            .parse_response(&[0u8; 19])
            .unwrap()
            .is_empty());
    }
}
