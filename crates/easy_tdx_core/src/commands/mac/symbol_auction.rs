//! 集合竞价数据查询（0x123D）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{AuctionItem, MacTime};

use super::{encode_gbk, pad_nul, read_f32, read_u16, read_u32};

const CODE_LEN: usize = 22;

/// 查询集合竞价数据。
#[derive(Debug, Clone)]
pub struct SymbolAuctionCmd {
    pub market: u16,
    pub code: String,
    pub start: u32,
    pub count: u32,
}

impl SymbolAuctionCmd {
    pub fn new(market: u16, code: impl Into<String>, start: u32, count: u32) -> Self {
        Self {
            market,
            code: code.into(),
            start,
            count,
        }
    }
}

impl Command for SymbolAuctionCmd {
    type Response = Vec<AuctionItem>;

    fn build_request(&self) -> Vec<u8> {
        // H: market, 22s: code in GBK, I: start, I: count, 10 bytes padding
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(42);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&[0u8; 10]);
        build_mac_request_default(0x123D, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 响应头: H:market, 22s:code, I:count, 8 bytes padding (zeros)
        let _market = read_u16(body, 0, "auction header")?;
        let count = read_u32(body, 24, "auction header")?;

        let mut items = Vec::with_capacity(count.min(4096) as usize);
        for i in 0..count {
            let offset = 36 + i as usize * 16;
            if offset + 16 > body.len() {
                break;
            }
            let time_sec = read_u32(body, offset, "auction item")?;
            let price = read_f32(body, offset + 4, "auction item")?;
            let matched = read_u32(body, offset + 8, "auction item")?;
            let unmatched = super::read_i32(body, offset + 12, "auction item")?;

            items.push(AuctionItem {
                time: MacTime::new(time_sec / 3600, (time_sec % 3600) / 60, time_sec % 60),
                price,
                matched,
                unmatched,
            });
        }

        Ok(items)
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
        let cmd = SymbolAuctionCmd::new(1, "600000", 0, 500);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c00000000012c002c003d1201003630303030300000000000000000000000000000000000000000f401000000000000000000000000"
            )
        );
    }

    #[test]
    fn parse_synthetic_item() {
        let cmd = SymbolAuctionCmd::new(1, "600000", 0, 500);
        let mut body = vec![0u8; 52];
        body[24..28].copy_from_slice(&1u32.to_le_bytes()); // count
        body[36..40].copy_from_slice(&34200u32.to_le_bytes()); // 09:30:00
        body[40..44].copy_from_slice(&10.5f32.to_le_bytes());
        body[44..48].copy_from_slice(&1000u32.to_le_bytes());
        body[48..52].copy_from_slice(&(-5i32).to_le_bytes());

        let items = cmd.parse_response(&body).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.time, MacTime::new(9, 30, 0));
        assert!((it.price - 10.5).abs() < 1e-6);
        assert_eq!(it.matched, 1000);
        assert_eq!(it.unmatched, -5);
    }
}
