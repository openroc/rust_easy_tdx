//! 扩展行情实时五档报价（GetInstrumentQuote）。

use crate::error::Result;
use crate::models::ex::ExInstrumentQuote;

use super::super::base::Command;
use super::util::{decode_utf8_rstrip_nul, pack_code9, read_f32, read_u32};

/// 获取单个商品的五档实时行情。
#[derive(Debug, Clone)]
pub struct GetExInstrumentQuoteCmd {
    pub market: u8,
    pub code: String,
}

impl GetExInstrumentQuoteCmd {
    pub fn new(market: u8, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for GetExInstrumentQuoteCmd {
    type Response = Option<ExInstrumentQuote>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x01, 0x08, 0x02, 0x02, 0x01, 0x0c, 0x00, 0x0c, 0x00, 0xfa, 0x23,
        ];
        body.push(self.market);
        body.extend_from_slice(&pack_code9(&self.code));
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 150 {
            return Ok(None);
        }
        let market = body[0] as i32;
        let raw_code = &body[1..10];
        let pos = 14usize;

        let ctx = "ex instrument quote";
        let pre_close = read_f32(body, pos, ctx)?;
        let open = read_f32(body, pos + 4, ctx)?;
        let high = read_f32(body, pos + 8, ctx)?;
        let low = read_f32(body, pos + 12, ctx)?;
        let price = read_f32(body, pos + 16, ctx)?;
        let kaicang = read_u32(body, pos + 20, ctx)? as i64;
        let zongliang = read_u32(body, pos + 28, ctx)? as i64;
        let xianliang = read_u32(body, pos + 32, ctx)? as i64;
        let neipan = read_u32(body, pos + 40, ctx)? as i64;
        let waipan = read_u32(body, pos + 44, ctx)? as i64;
        let chicang = read_u32(body, pos + 52, ctx)? as i64;

        let bid1 = read_f32(body, pos + 56, ctx)?;
        let bid2 = read_f32(body, pos + 60, ctx)?;
        let bid3 = read_f32(body, pos + 64, ctx)?;
        let bid4 = read_f32(body, pos + 68, ctx)?;
        let bid5 = read_f32(body, pos + 72, ctx)?;
        let bid_vol1 = read_u32(body, pos + 76, ctx)? as i64;
        let bid_vol2 = read_u32(body, pos + 80, ctx)? as i64;
        let bid_vol3 = read_u32(body, pos + 84, ctx)? as i64;
        let bid_vol4 = read_u32(body, pos + 88, ctx)? as i64;
        let bid_vol5 = read_u32(body, pos + 92, ctx)? as i64;

        let ask1 = read_f32(body, pos + 96, ctx)?;
        let ask2 = read_f32(body, pos + 100, ctx)?;
        let ask3 = read_f32(body, pos + 104, ctx)?;
        let ask4 = read_f32(body, pos + 108, ctx)?;
        let ask5 = read_f32(body, pos + 112, ctx)?;
        let ask_vol1 = read_u32(body, pos + 116, ctx)? as i64;
        let ask_vol2 = read_u32(body, pos + 120, ctx)? as i64;
        let ask_vol3 = read_u32(body, pos + 124, ctx)? as i64;
        let ask_vol4 = read_u32(body, pos + 128, ctx)? as i64;
        let ask_vol5 = read_u32(body, pos + 132, ctx)? as i64;

        Ok(Some(ExInstrumentQuote {
            market,
            code: decode_utf8_rstrip_nul(raw_code),
            pre_close,
            open,
            high,
            low,
            price,
            kaicang,
            zongliang,
            xianliang,
            neipan,
            waipan,
            chicang,
            bid1,
            bid2,
            bid3,
            bid4,
            bid5,
            bid_vol1,
            bid_vol2,
            bid_vol3,
            bid_vol4,
            bid_vol5,
            ask1,
            ask2,
            ask3,
            ask4,
            ask5,
            ask_vol1,
            ask_vol2,
            ask_vol3,
            ask_vol4,
            ask_vol5,
        }))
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
        let cmd = GetExInstrumentQuoteCmd::new(47, "IFL0");
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0101080202010c000c00fa232f49464c300000000000")
        );
    }

    #[test]
    fn parse_quote() {
        let mut body = vec![0u8; 150];
        body[0] = 47;
        body[1..5].copy_from_slice(b"IFL0");
        // 头部 14 字节
        body[14..18].copy_from_slice(&1.5f32.to_le_bytes()); // pre_close
        body[18..22].copy_from_slice(&2.5f32.to_le_bytes()); // open
        body[22..26].copy_from_slice(&3.5f32.to_le_bytes()); // high
        body[26..30].copy_from_slice(&0.5f32.to_le_bytes()); // low
        body[30..34].copy_from_slice(&3.0f32.to_le_bytes()); // price
        body[34..38].copy_from_slice(&11u32.to_le_bytes()); // kaicang
        body[42..46].copy_from_slice(&22u32.to_le_bytes()); // zongliang
        body[46..50].copy_from_slice(&33u32.to_le_bytes()); // xianliang
        body[54..58].copy_from_slice(&44u32.to_le_bytes()); // neipan
        body[58..62].copy_from_slice(&55u32.to_le_bytes()); // waipan
        body[66..70].copy_from_slice(&66u32.to_le_bytes()); // chicang
        body[70..74].copy_from_slice(&9.5f32.to_le_bytes()); // bid1
        body[90..94].copy_from_slice(&7u32.to_le_bytes()); // bid_vol1
        body[110..114].copy_from_slice(&9.9f32.to_le_bytes()); // ask1
        body[130..134].copy_from_slice(&8u32.to_le_bytes()); // ask_vol1

        let quote = GetExInstrumentQuoteCmd::new(47, "IFL0")
            .parse_response(&body)
            .unwrap()
            .unwrap();
        assert_eq!(quote.market, 47);
        assert_eq!(quote.code, "IFL0");
        assert_eq!(quote.pre_close, 1.5);
        assert_eq!(quote.open, 2.5);
        assert_eq!(quote.high, 3.5);
        assert_eq!(quote.low, 0.5);
        assert_eq!(quote.price, 3.0);
        assert_eq!(quote.kaicang, 11);
        assert_eq!(quote.zongliang, 22);
        assert_eq!(quote.xianliang, 33);
        assert_eq!(quote.neipan, 44);
        assert_eq!(quote.waipan, 55);
        assert_eq!(quote.chicang, 66);
        assert_eq!(quote.bid1, 9.5);
        assert_eq!(quote.bid_vol1, 7);
        assert_eq!(quote.ask1, 9.9f32 as f64);
        assert_eq!(quote.ask_vol1, 8);
        assert_eq!(quote.bid5, 0.0);
        assert_eq!(quote.ask_vol5, 0);
    }

    #[test]
    fn parse_short_body_is_none() {
        let cmd = GetExInstrumentQuoteCmd::new(47, "IFL0");
        assert!(cmd.parse_response(&[0u8; 149]).unwrap().is_none());
    }
}
