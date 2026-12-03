//! 扩展市场商品列表命令（0x2562）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::{Result, TdxError};
use crate::models::mac::GoodsItem;

use super::{decode_gbk_rstrip, read_f32, read_u16, read_u32, read_u8};

const MSG_ID: u16 = 0x2562;
const MAX_COUNT: u32 = 1000;
const RECORD_SIZE: usize = 48;
const NAME_LEN: usize = 23;

/// 获取扩展市场（期货/期权等）商品列表。
#[derive(Debug, Clone)]
pub struct GoodsListCmd {
    pub market: u16,
    pub start: u32,
    pub count: u32,
}

impl GoodsListCmd {
    /// 构造命令；`count` 不得超过 1000。
    pub fn new(market: u16, start: u32, count: u32) -> Result<Self> {
        if count > MAX_COUNT {
            return Err(TdxError::InvalidArgument(format!(
                "count 不能超过 {MAX_COUNT}，当前: {count}"
            )));
        }
        Ok(Self {
            market,
            start,
            count,
        })
    }
}

impl Command for GoodsListCmd {
    type Response = Vec<GoodsItem>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(10);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let total = read_u16(body, 0, "GoodsListCmd header")?;
        let mut items = Vec::with_capacity(total as usize);
        for i in 0..total {
            let offset = 2 + i as usize * RECORD_SIZE;
            if offset + RECORD_SIZE > body.len() {
                return Err(TdxError::Decode(format!(
                    "GoodsListCmd record[{i}]: 数据不足"
                )));
            }
            let category = read_u16(body, offset, "GoodsListCmd record")?;
            let name_raw = body
                .get(offset + 2..offset + 2 + NAME_LEN)
                .ok_or_else(|| TdxError::Decode(format!("GoodsListCmd record[{i}]: 数据不足")))?;
            let u = read_u16(body, offset + 25, "GoodsListCmd record")?;
            let index = read_u32(body, offset + 27, "GoodsListCmd record")?;
            let switch = read_u8(body, offset + 31, "GoodsListCmd record")?;
            let v1 = read_f32(body, offset + 32, "GoodsListCmd record")?;
            let v2 = read_f32(body, offset + 36, "GoodsListCmd record")?;
            let v3 = read_f32(body, offset + 40, "GoodsListCmd record")?;
            let c1 = read_u16(body, offset + 44, "GoodsListCmd record")?;
            let c2 = read_u16(body, offset + 46, "GoodsListCmd record")?;

            items.push(GoodsItem {
                name: decode_gbk_rstrip(name_raw),
                category,
                u,
                index,
                switch,
                code: vec![v1, v2, v3],
                c1,
                c2,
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
        let cmd = GoodsListCmd::new(4, 0, 600).unwrap();
        assert_eq!(
            cmd.build_request(),
            hex_bytes("1c00000000010c000c00622504000000000058020000")
        );
    }

    #[test]
    fn count_over_limit_is_error() {
        assert!(GoodsListCmd::new(4, 0, 1001).is_err());
        assert!(GoodsListCmd::new(4, 0, 1000).is_ok());
    }

    #[test]
    fn parse_synthetic_item() {
        let cmd = GoodsListCmd::new(4, 0, 600).unwrap();
        let mut body = Vec::new();
        body.extend_from_slice(&1u16.to_le_bytes());
        let mut record = vec![0u8; RECORD_SIZE];
        record[0..2].copy_from_slice(&5u16.to_le_bytes()); // category
        record[2..2 + 4].copy_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2]); // "浦发"
        record[25..27].copy_from_slice(&77u16.to_le_bytes()); // u
        record[27..31].copy_from_slice(&9u32.to_le_bytes()); // index
        record[31] = 1; // switch
        record[32..36].copy_from_slice(&1.5f32.to_le_bytes());
        record[36..40].copy_from_slice(&2.5f32.to_le_bytes());
        record[40..44].copy_from_slice(&3.5f32.to_le_bytes());
        record[44..46].copy_from_slice(&11u16.to_le_bytes());
        record[46..48].copy_from_slice(&12u16.to_le_bytes());
        body.extend_from_slice(&record);

        let items = cmd.parse_response(&body).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.category, 5);
        assert_eq!(it.name, "浦发");
        assert_eq!(it.u, 77);
        assert_eq!(it.index, 9);
        assert_eq!(it.switch, 1);
        assert_eq!(it.code, vec![1.5, 2.5, 3.5]);
        assert_eq!(it.c1, 11);
        assert_eq!(it.c2, 12);
    }
}
