//! 扩展行情历史 K 线（按日期范围）。

use std::sync::atomic::{AtomicU16, Ordering};

use crate::error::Result;
use crate::models::ex::ExInstrumentBar;

use super::super::base::Command;
use super::util::{pack_code9, read_f32, read_u16, read_u32};

/// 全局序号计数器（对应 Python 的类属性 `_seqid`，所有实例共享）。
static SEQID: AtomicU16 = AtomicU16::new(1);

/// 取下一个请求序号，取值范围 `1..=255`。
///
/// 参考实现用 `struct.pack("<B", self._seqid)` 打包，超过 255 之后会抛
/// `struct.error`，整个进程再也无法发起该请求（计数器永不复位）。这里改成
/// 在 `1..=255` 内循环，且不会发出 `0`。
fn next_seqid() -> u8 {
    let n = SEQID.fetch_add(1, Ordering::Relaxed).wrapping_sub(1);
    ((n % 255) + 1) as u8
}

/// 按日期范围获取历史 K 线数据。
#[derive(Debug, Clone)]
pub struct GetExHistoryInstrumentBarsRangeCmd {
    pub market: u8,
    pub code: String,
    pub start_date: u32,
    pub end_date: u32,
}

impl GetExHistoryInstrumentBarsRangeCmd {
    pub fn new(market: u8, code: impl Into<String>, start_date: u32, end_date: u32) -> Self {
        Self {
            market,
            code: code.into(),
            start_date,
            end_date,
        }
    }
}

impl Command for GetExHistoryInstrumentBarsRangeCmd {
    type Response = Vec<ExInstrumentBar>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![0x01];
        // 序号在所有实例间共享，取值后自增（与 Python 类属性一致）。
        body.push(next_seqid());
        body.extend_from_slice(&[0x38, 0x92, 0x00, 0x01, 0x16, 0x00, 0x16, 0x00, 0x0d, 0x24]);
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body.extend_from_slice(&[0x07, 0x00]);
        body.extend_from_slice(&self.start_date.to_le_bytes());
        body.extend_from_slice(&self.end_date.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let mut pos = 12usize; // skip 12-byte header
        if pos + 2 > body.len() {
            return Ok(Vec::new());
        }
        let ret_count = read_u16(body, pos, "ex history bars count")?;
        pos += 2;
        let mut results = Vec::new();
        for _ in 0..ret_count {
            if pos + 32 > body.len() {
                break;
            }
            let ctx = "ex history bars record";
            let d1 = read_u16(body, pos, ctx)?;
            let d2 = read_u16(body, pos + 2, ctx)?;
            let open = read_f32(body, pos + 4, ctx)?;
            let high = read_f32(body, pos + 8, ctx)?;
            let low = read_f32(body, pos + 12, ctx)?;
            let close = read_f32(body, pos + 16, ctx)?;
            let position = read_u32(body, pos + 20, ctx)? as i64;
            let trade = read_u32(body, pos + 24, ctx)? as i64;
            let settlement = read_f32(body, pos + 28, ctx)?;
            pos += 32;

            let year = (d1 as i32) / 2048 + 2004;
            let month = ((d1 as i32) % 2048) / 100;
            let day = ((d1 as i32) % 2048) % 100;
            let hour = (d2 as i32) / 60;
            let minute = (d2 as i32) % 60;

            results.push(ExInstrumentBar {
                open,
                high,
                low,
                close,
                position,
                trade,
                amount: settlement,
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
    fn request_bytes_except_shared_seqid() {
        let cmd = GetExHistoryInstrumentBarsRangeCmd::new(30, "IFL0", 20240101, 20240131);
        let req = cmd.build_request();
        assert_eq!(req.len(), 32);
        // 第 2 字节是全局自增序号，其余部分固定。
        assert_eq!(&req[0..1], &[0x01]);
        assert_eq!(
            &req[2..],
            &hex_bytes("38920001160016000d241e49464c3000000000000700e5d6340103d73401")[..]
        );
    }

    #[test]
    fn seqid_increments_across_instances() {
        let a =
            GetExHistoryInstrumentBarsRangeCmd::new(30, "IFL0", 20240101, 20240131).build_request();
        let b =
            GetExHistoryInstrumentBarsRangeCmd::new(30, "IFL0", 20240101, 20240131).build_request();
        // 全局自增计数器可能被其它测试并发推进，只要求两次取值不同。
        assert_ne!(a[1], b[1]);
    }

    #[test]
    fn seqid_wraps_without_emitting_zero() {
        // 计数器在 1..=255 内循环，不会发出 0（参考实现超过 255 直接报错）。
        let start = SEQID.load(Ordering::Relaxed);
        SEQID.store(254, Ordering::Relaxed);
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(next_seqid());
        }
        SEQID.store(start, Ordering::Relaxed);
        assert_eq!(seen, vec![254, 255, 1, 2]);
        assert!(seen.iter().all(|s| *s != 0));
    }

    #[test]
    fn parse_history_bars() {
        let mut body = vec![0u8; 12];
        body.extend_from_slice(&1u16.to_le_bytes()); // ret_count = 1
                                                     // d1 -> 2024-01-02, d2 -> 09:30
        let d1: u16 = (2024 - 2004) * 2048 + 100 + 2;
        let d2: u16 = 9 * 60 + 30;
        body.extend_from_slice(&d1.to_le_bytes());
        body.extend_from_slice(&d2.to_le_bytes());
        body.extend_from_slice(&1.0f32.to_le_bytes()); // open
        body.extend_from_slice(&2.0f32.to_le_bytes()); // high
        body.extend_from_slice(&0.5f32.to_le_bytes()); // low
        body.extend_from_slice(&1.5f32.to_le_bytes()); // close
        body.extend_from_slice(&7u32.to_le_bytes()); // position
        body.extend_from_slice(&9u32.to_le_bytes()); // trade
        body.extend_from_slice(&1234.5f32.to_le_bytes()); // settlement

        let cmd = GetExHistoryInstrumentBarsRangeCmd::new(30, "IFL0", 20240101, 20240131);
        let bars = cmd.parse_response(&body).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!((bars[0].year, bars[0].month, bars[0].day), (2024, 1, 2));
        assert_eq!((bars[0].hour, bars[0].minute), (9, 30));
        assert_eq!(bars[0].open, 1.0);
        assert_eq!(bars[0].high, 2.0);
        assert_eq!(bars[0].low, 0.5);
        assert_eq!(bars[0].close, 1.5);
        assert_eq!(bars[0].position, 7);
        assert_eq!(bars[0].trade, 9);
        assert_eq!(bars[0].amount, 1234.5);
    }

    #[test]
    fn parse_short_body_is_empty() {
        let cmd = GetExHistoryInstrumentBarsRangeCmd::new(30, "IFL0", 20240101, 20240131);
        assert!(cmd.parse_response(&[0u8; 13]).unwrap().is_empty());
    }
}
