//! MAC 逐笔成交命令（0x122F）。
//!
//! 获取单只股票的逐笔成交数据。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacDate, MacTime, MacTransaction};

use super::{encode_gbk, pad_nul, read_f32, read_u16, read_u32};

const MSG_ID: u16 = 0x122F;
const CODE_LEN: usize = 22;
/// 响应头长度：market(2) + code(22) + query_date(4) + flag(1) + count(2) + start(4) + total(4)。
const HEADER_SIZE: usize = 39;
/// 单条成交长度：time(4) + price(4) + volume(4) + trade_count(4) + bs_flag(2) = 18。
const ITEM_SIZE: usize = 18;

/// 获取逐笔成交数据。
#[derive(Debug, Clone)]
pub struct SymbolTransactionCmd {
    pub market: u16,
    pub code: String,
    /// 查询日期（`None` 表示今天）。
    pub query_date: Option<MacDate>,
    pub start: u32,
    pub count: u16,
}

impl SymbolTransactionCmd {
    pub fn new(
        market: u16,
        code: impl Into<String>,
        query_date: Option<MacDate>,
        start: u32,
        count: u16,
    ) -> Self {
        Self {
            market,
            code: code.into(),
            query_date,
            start,
            count,
        }
    }
}

impl Command for SymbolTransactionCmd {
    type Response = Vec<MacTransaction>;

    fn build_request(&self) -> Vec<u8> {
        let ymd = self.query_date.map(|d| d.ymd()).unwrap_or(0);
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(44);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&ymd.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&[0u8; 10]);
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 头部: market(2) + code(22) + query_date(4) + flag(1) + count(2) + start(4) + total(4) = 39
        let count = read_u16(body, 29, "transaction count")?;

        let mut results = Vec::with_capacity(count as usize);
        for i in 0..count {
            let offset = HEADER_SIZE + i as usize * ITEM_SIZE;
            if offset + ITEM_SIZE > body.len() {
                break;
            }
            let time_sec = read_u32(body, offset, "transaction item")?;
            let price = read_f32(body, offset + 4, "transaction item")?;
            let volume = read_u32(body, offset + 8, "transaction item")?;
            let trade_count = read_u32(body, offset + 12, "transaction item")?;
            let bs_flag = read_u16(body, offset + 16, "transaction item")?;
            results.push(MacTransaction {
                time: MacTime::new(time_sec / 3600, (time_sec % 3600) / 60, time_sec % 60),
                price,
                vol: volume,
                trade_count,
                bs_flag,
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
        let cmd = SymbolTransactionCmd::new(1, "600000", Some(MacDate::new(2026, 4, 3)), 0, 1000);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c00000000012e002e002f120100363030303030000000000000000000000000000000003326350100000000e80300000000000000000000"
            )
        );
    }

    #[test]
    fn parse_synthetic_item() {
        let cmd = SymbolTransactionCmd::new(1, "600000", None, 0, 1000);
        let mut body = vec![0u8; HEADER_SIZE + 18];
        body[29..31].copy_from_slice(&1u16.to_le_bytes()); // count
        body[39..43].copy_from_slice(&34200u32.to_le_bytes()); // 09:30:00
        body[43..47].copy_from_slice(&10.5f32.to_le_bytes());
        body[47..51].copy_from_slice(&500u32.to_le_bytes());
        body[51..55].copy_from_slice(&3u32.to_le_bytes());
        body[55..57].copy_from_slice(&1u16.to_le_bytes());

        let items = cmd.parse_response(&body).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.time, MacTime::new(9, 30, 0));
        assert!((it.price - 10.5).abs() < 1e-6);
        assert_eq!(it.vol, 500);
        assert_eq!(it.trade_count, 3);
        assert_eq!(it.bs_flag, 1);
    }
}
