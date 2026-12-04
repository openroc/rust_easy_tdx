//! 扩展行情成交数据（当日 + 历史）。

use crate::error::Result;
use crate::models::ex::ExTransactionRecord;

use super::super::base::Command;
use super::util::{pack_code9, read_i32, read_u16, read_u32};

/// 解析逐笔成交记录（当日与历史共用）。
fn parse_records(body: &[u8], mut pos: usize, num: u16) -> Result<Vec<ExTransactionRecord>> {
    let mut results = Vec::new();
    for _ in 0..num {
        if pos + 16 > body.len() {
            break;
        }
        let ctx = "ex transaction";
        let raw_time = read_u16(body, pos, ctx)?;
        let price = read_u32(body, pos + 2, ctx)? as i64;
        let volume = read_u32(body, pos + 6, ctx)? as i64;
        let zengcang = read_i32(body, pos + 10, ctx)? as i64;
        let direction = read_u16(body, pos + 14, ctx)?;
        pos += 16;

        let mut second = (direction % 10000) as i32;
        if second > 59 {
            second = 0;
        }
        // Python 使用 `//` 整除；此处 direction 为无符号，行为一致。
        let nature = (direction / 10000) as i32;

        results.push(ExTransactionRecord {
            hour: (raw_time / 60) as i32,
            minute: (raw_time % 60) as i32,
            second,
            price,
            volume,
            zengcang,
            nature,
        });
    }
    Ok(results)
}

/// 获取当日分笔成交数据。
#[derive(Debug, Clone)]
pub struct GetExTransactionDataCmd {
    pub market: u8,
    pub code: String,
    pub start: u32,
    pub count: u16,
}

impl GetExTransactionDataCmd {
    pub fn new(market: u8, code: impl Into<String>, start: u32, count: u16) -> Self {
        Self {
            market,
            code: code.into(),
            start,
            count,
        }
    }
}

impl Command for GetExTransactionDataCmd {
    type Response = Vec<ExTransactionRecord>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x01, 0x08, 0x00, 0x03, 0x01, 0x12, 0x00, 0x12, 0x00, 0xfc, 0x23,
        ];
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body.extend_from_slice(&(self.start as i32).to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body
    }

    fn validate(&self) -> Result<()> {
        // 起始位置在线上是 4 字节有符号（参考实现 `struct.pack("<i")`，
        // 越界会抛 struct.error）；直接 as 转换会把它变成负数。
        if self.start > i32::MAX as u32 {
            return Err(crate::error::TdxError::InvalidArgument(format!(
                "扩展行情起始位置 {} 超出 i32 可表示范围（0..={}）",
                self.start,
                i32::MAX
            )));
        }
        Ok(())
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 16 {
            return Ok(Vec::new());
        }
        let num = read_u16(body, 14, "ex transaction count")?;
        parse_records(body, 16, num)
    }
}

/// 获取历史某日分笔成交数据。
#[derive(Debug, Clone)]
pub struct GetExHistoryTransactionDataCmd {
    pub market: u8,
    pub code: String,
    pub date: u32,
    pub start: u32,
    pub count: u16,
}

impl GetExHistoryTransactionDataCmd {
    pub fn new(market: u8, code: impl Into<String>, date: u32, start: u32, count: u16) -> Self {
        Self {
            market,
            code: code.into(),
            date,
            start,
            count,
        }
    }
}

impl Command for GetExHistoryTransactionDataCmd {
    type Response = Vec<ExTransactionRecord>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x01, 0x30, 0x00, 0x02, 0x01, 0x16, 0x00, 0x16, 0x00, 0x06, 0x24,
        ];
        body.extend_from_slice(&self.date.to_le_bytes());
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body.extend_from_slice(&(self.start as i32).to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body
    }

    fn validate(&self) -> Result<()> {
        // 起始位置在线上是 4 字节有符号（参考实现 `struct.pack("<i")`，
        // 越界会抛 struct.error）；直接 as 转换会把它变成负数。
        if self.start > i32::MAX as u32 {
            return Err(crate::error::TdxError::InvalidArgument(format!(
                "扩展行情起始位置 {} 超出 i32 可表示范围（0..={}）",
                self.start,
                i32::MAX
            )));
        }
        Ok(())
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 16 {
            return Ok(Vec::new());
        }
        let num = read_u16(body, 14, "ex transaction count")?;
        parse_records(body, 16, num)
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
        let cmd = GetExTransactionDataCmd::new(30, "IFL0", 0, 1800);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("01010800030112001200fc231e49464c300000000000000000000807")
        );
    }

    #[test]
    fn validate_rejects_out_of_range_start() {
        // 起始位置在线上是 4 字节有符号；直接 as 转换会把它变成负数
        // （参考实现会抛 struct.error）。
        let cmd = GetExTransactionDataCmd::new(30, "IFL0", u32::MAX, 1800);
        let err = cmd.validate().unwrap_err();
        assert!(err.to_string().contains("i32"), "unexpected error: {err}");

        let cmd = GetExHistoryTransactionDataCmd::new(30, "IFL0", 20240102, u32::MAX, 1800);
        assert!(cmd.validate().is_err());

        assert!(GetExTransactionDataCmd::new(30, "IFL0", 0, 1800)
            .validate()
            .is_ok());
    }

    #[test]
    fn history_request_bytes() {
        let cmd = GetExHistoryTransactionDataCmd::new(30, "IFL0", 20240102, 0, 1800);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("010130000201160016000624e6d634011e49464c300000000000000000000807")
        );
    }

    #[test]
    fn parse_transactions() {
        let mut body = vec![0u8; 16];
        body[14..16].copy_from_slice(&2u16.to_le_bytes()); // num = 2
                                                           // 记录 1: 09:30, price=100, volume=3, zengcang=-1, direction=2*10000+35
        body.extend_from_slice(&570u16.to_le_bytes());
        body.extend_from_slice(&100u32.to_le_bytes());
        body.extend_from_slice(&3u32.to_le_bytes());
        body.extend_from_slice(&(-1i32).to_le_bytes());
        body.extend_from_slice(&20035u16.to_le_bytes());
        // 记录 2: 09:31, price=101, volume=4, zengcang=5, direction=1*10000+59
        body.extend_from_slice(&571u16.to_le_bytes());
        body.extend_from_slice(&101u32.to_le_bytes());
        body.extend_from_slice(&4u32.to_le_bytes());
        body.extend_from_slice(&5i32.to_le_bytes());
        body.extend_from_slice(&10059u16.to_le_bytes());

        let cmd = GetExTransactionDataCmd::new(30, "IFL0", 0, 1800);
        let recs = cmd.parse_response(&body).unwrap();
        assert_eq!(recs.len(), 2);
        assert_eq!((recs[0].hour, recs[0].minute), (9, 30));
        assert_eq!(recs[0].second, 35);
        assert_eq!(recs[0].price, 100);
        assert_eq!(recs[0].volume, 3);
        assert_eq!(recs[0].zengcang, -1);
        assert_eq!(recs[0].nature, 2);
        assert_eq!((recs[1].hour, recs[1].minute), (9, 31));
        assert_eq!(recs[1].second, 59);
        assert_eq!(recs[1].nature, 1);
    }

    #[test]
    fn second_above_59_is_zeroed() {
        let mut body = vec![0u8; 16];
        body[14..16].copy_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&570u16.to_le_bytes());
        body.extend_from_slice(&100u32.to_le_bytes());
        body.extend_from_slice(&3u32.to_le_bytes());
        body.extend_from_slice(&0i32.to_le_bytes());
        body.extend_from_slice(&20099u16.to_le_bytes());

        let cmd = GetExTransactionDataCmd::new(30, "IFL0", 0, 1800);
        let recs = cmd.parse_response(&body).unwrap();
        assert_eq!(recs[0].second, 0);
        assert_eq!(recs[0].nature, 2);
    }

    #[test]
    fn parse_short_body_is_empty() {
        assert!(GetExTransactionDataCmd::new(30, "IFL0", 0, 1800)
            .parse_response(&[0u8; 15])
            .unwrap()
            .is_empty());
        assert!(
            GetExHistoryTransactionDataCmd::new(30, "IFL0", 20240102, 0, 1800)
                .parse_response(&[0u8; 15])
                .unwrap()
                .is_empty()
        );
    }
}
