//! 扩展行情 K 线（GetInstrumentBars）。

use crate::error::Result;
use crate::models::ex::ExInstrumentBar;

use super::super::base::Command;
use super::util::{get_datetime_int, pack_code9, read_f32, read_u16, read_u32};

/// 获取 K 线数据（扩展行情版本，支持期货/港股等）。
#[derive(Debug, Clone)]
pub struct GetExInstrumentBarsCmd {
    pub category: i32,
    pub market: u8,
    pub code: String,
    pub start: u32,
    pub count: u16,
}

impl GetExInstrumentBarsCmd {
    pub fn new(category: i32, market: u8, code: impl Into<String>, start: u32, count: u16) -> Self {
        Self {
            category,
            market,
            code: code.into(),
            start,
            count,
        }
    }
}

impl Command for GetExInstrumentBarsCmd {
    type Response = Vec<ExInstrumentBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x01, 0x08, 0x6a, 0x01, 0x01, 0x16, 0x00, 0x16, 0x00, 0xff, 0x23,
        ];
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body.extend_from_slice(&(self.category as u16).to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body
    }

    fn validate(&self) -> Result<()> {
        // 类别字段在线上是 2 字节无符号（参考实现 `struct.pack("<H")`，
        // 越界会抛 struct.error）；直接 as 转换会把负数变成 65535，
        // 让服务端返回另一种查询的结果。
        if !(0..=u16::MAX as i32).contains(&self.category) {
            return Err(crate::error::TdxError::InvalidArgument(format!(
                "扩展行情 K 线类别 {} 超出 u16 可表示范围（0..=65535）",
                self.category
            )));
        }
        Ok(())
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let mut pos = 18usize; // skip 18-byte header
        if pos + 2 > body.len() {
            return Ok(Vec::new());
        }
        let ret_count = read_u16(body, pos, "ex bars count")?;
        pos += 2;
        let mut results = Vec::new();
        for _ in 0..ret_count {
            let (year, month, day, hour, minute, next) =
                get_datetime_int(self.category, body, pos, "ex bars datetime")?;
            pos = next;
            if pos + 28 > body.len() {
                break;
            }
            let ctx = "ex bars record";
            let open = read_f32(body, pos, ctx)?;
            let high = read_f32(body, pos + 4, ctx)?;
            let low = read_f32(body, pos + 8, ctx)?;
            let close = read_f32(body, pos + 12, ctx)?;
            let position = read_u32(body, pos + 16, ctx)? as i64;
            let trade = read_u32(body, pos + 20, ctx)? as i64;
            // 参考实现单独用 "<f" 读取 body[pos+16:pos+20] 作为 amount，
            // 即把 position 所在的整数字节重新解释为单精度浮点。此处保持一致。
            let amount = read_f32(body, pos + 16, ctx)?;
            pos += 28;
            results.push(ExInstrumentBar {
                open,
                high,
                low,
                close,
                position,
                trade,
                amount,
                year,
                month,
                day,
                hour,
                minute,
            });
        }
        Ok(results)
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
        let cmd = GetExInstrumentBarsCmd::new(3, 30, "IFL0", 0, 700);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0101086a010116001600ff231e49464c3000000000000300010000000000bc02")
        );
    }

    #[test]
    fn validate_rejects_out_of_range_category() {
        // 类别字段在线上是 2 字节无符号；直接 as 转换会把负数变成 65535，
        // 让服务端返回另一种查询的结果（参考实现会抛 struct.error）。
        let cmd = GetExInstrumentBarsCmd::new(-1, 30, "IFL0", 0, 700);
        let err = cmd.validate().unwrap_err();
        assert!(err.to_string().contains("-1"), "unexpected error: {err}");

        assert!(GetExInstrumentBarsCmd::new(3, 30, "IFL0", 0, 700)
            .validate()
            .is_ok());
    }

    #[test]
    fn parse_minute_bars() {
        // category=3 使用分钟级时间格式（4 字节）
        let mut body = vec![0u8; 18];
        body.extend_from_slice(&1u16.to_le_bytes()); // ret_count = 1
                                                     // zipday -> 2011-12-30, tminutes -> 20:00
        body.extend_from_slice(&[0xCE, 0x3C, 0xB0, 0x04]);
        body.extend_from_slice(&1.5f32.to_le_bytes()); // open
        body.extend_from_slice(&2.5f32.to_le_bytes()); // high
        body.extend_from_slice(&0.5f32.to_le_bytes()); // low
        body.extend_from_slice(&2.0f32.to_le_bytes()); // close
        body.extend_from_slice(&7u32.to_le_bytes()); // position
        body.extend_from_slice(&9u32.to_le_bytes()); // trade
        body.extend_from_slice(&3.5f32.to_le_bytes()); // _price

        let cmd = GetExInstrumentBarsCmd::new(3, 30, "IFL0", 0, 700);
        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!((bars[0].year, bars[0].month, bars[0].day), (2011, 12, 30));
        assert_eq!((bars[0].hour, bars[0].minute), (20, 0));
        assert_eq!(bars[0].open, 1.5);
        assert_eq!(bars[0].high, 2.5);
        assert_eq!(bars[0].low, 0.5);
        assert_eq!(bars[0].close, 2.0);
        assert_eq!(bars[0].position, 7);
        assert_eq!(bars[0].trade, 9);
        // amount 复用 position 的 4 字节，按单精度浮点解释
        assert_eq!(bars[0].amount, f32::from_bits(7) as f64);
    }

    #[test]
    fn parse_day_bars() {
        let mut body = vec![0u8; 18];
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&20260403u32.to_le_bytes());
        body.extend_from_slice(&1.0f32.to_le_bytes());
        body.extend_from_slice(&2.0f32.to_le_bytes());
        body.extend_from_slice(&0.5f32.to_le_bytes());
        body.extend_from_slice(&1.5f32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0f32.to_le_bytes());

        let cmd = GetExInstrumentBarsCmd::new(4, 30, "IFL0", 0, 700);
        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!((bars[0].year, bars[0].month, bars[0].day), (2026, 4, 3));
        assert_eq!((bars[0].hour, bars[0].minute), (15, 0));
    }

    #[test]
    fn parse_short_body_is_empty() {
        let cmd = GetExInstrumentBarsCmd::new(3, 30, "IFL0", 0, 700);
        assert!(cmd.parse_response(&[0u8; 19]).unwrap().is_empty());
    }
}
