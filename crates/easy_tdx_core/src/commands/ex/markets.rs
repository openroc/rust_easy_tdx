//! 扩展行情市场列表（GetMarkets）。

use crate::error::Result;
use crate::models::ex::ExMarketInfo;

use super::super::base::Command;
use super::util::{decode_gbk_rstrip_nul, read_u16};

/// 获取扩展行情支持的市场列表。
#[derive(Debug, Clone, Copy, Default)]
pub struct GetExMarketsCmd;

impl Command for GetExMarketsCmd {
    type Response = Vec<ExMarketInfo>;

    fn build_request(&self) -> Vec<u8> {
        vec![
            0x01, 0x02, 0x48, 0x69, 0x00, 0x01, 0x02, 0x00, 0x02, 0x00, 0xf4, 0x23,
        ]
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 2 {
            return Ok(Vec::new());
        }
        let count = read_u16(body, 0, "ex markets count")?;
        let mut pos = 2usize;
        let mut results = Vec::new();
        for _ in 0..count {
            if pos + 64 > body.len() {
                break;
            }
            let raw = &body[pos..pos + 64];
            let category = raw[0] as i32;
            let raw_name = &raw[1..33];
            let market = raw[33] as i32;
            let raw_short_name = &raw[34..36];
            pos += 64;
            if category == 0 && market == 0 {
                continue;
            }
            results.push(ExMarketInfo {
                market,
                category,
                name: decode_gbk_rstrip_nul(raw_name),
                short_name: decode_gbk_rstrip_nul(raw_short_name),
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
        assert_eq!(
            GetExMarketsCmd.build_request(),
            hex_bytes("01024869000102000200f423")
        );
    }

    #[test]
    fn parse_markets_skips_empty_entry() {
        let mut body = 2u16.to_le_bytes().to_vec();
        // 条目 1：category=0, market=0 -> 跳过
        body.extend_from_slice(&[0u8; 64]);
        // 条目 2：category=1, market=30, name="深圳", short="深"
        let mut entry = vec![0u8; 64];
        entry[0] = 1;
        entry[1..5].copy_from_slice(&[0xC9, 0xEE, 0xDB, 0xDA]);
        entry[33] = 30;
        entry[34..36].copy_from_slice(&[0xC9, 0xEE]);
        body.extend_from_slice(&entry);
        body.extend_from_slice(&[0u8; 64]);

        let markets = GetExMarketsCmd.parse_response(&body).unwrap();
        assert_eq!(markets.len(), 1);
        assert_eq!(markets[0].market, 30);
        assert_eq!(markets[0].category, 1);
        assert_eq!(markets[0].name, "深圳");
        assert_eq!(markets[0].short_name, "深");
    }

    #[test]
    fn parse_short_body_is_empty() {
        assert!(GetExMarketsCmd
            .parse_response(&[0u8; 1])
            .unwrap()
            .is_empty());
    }
}
