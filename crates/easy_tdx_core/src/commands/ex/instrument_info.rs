//! 扩展行情商品信息（GetInstrumentInfo）。

use crate::error::Result;
use crate::models::ex::ExInstrumentInfo;

use super::super::base::Command;
use super::util::{decode_gbk_rstrip_nul, read_u16};

/// 获取扩展行情市场中的商品信息列表。
#[derive(Debug, Clone, Copy)]
pub struct GetExInstrumentInfoCmd {
    pub start: u32,
    pub count: u16,
}

impl GetExInstrumentInfoCmd {
    pub fn new(start: u32, count: u16) -> Self {
        Self { start, count }
    }
}

impl Command for GetExInstrumentInfoCmd {
    type Response = Vec<ExInstrumentInfo>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0x04, 0x48, 0x67, 0x00, 0x01, 0x08, 0x00, 0x08, 0x00, 0xf5, 0x23,
        ];
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 6 {
            return Ok(Vec::new());
        }
        let count = read_u16(body, 4, "ex instrument info count")?;
        let mut pos = 6usize;
        let mut results = Vec::new();
        for _ in 0..count {
            if pos + 64 > body.len() {
                break;
            }
            let raw = &body[pos..pos + 64];
            let category = raw[0] as i32;
            let market = raw[1] as i32;
            let raw_code = &raw[5..14];
            let raw_name = &raw[14..31];
            let raw_desc = &raw[31..40];
            pos += 64;
            results.push(ExInstrumentInfo {
                category,
                market,
                code: decode_gbk_rstrip_nul(raw_code),
                name: decode_gbk_rstrip_nul(raw_name),
                desc: decode_gbk_rstrip_nul(raw_desc),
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
        let cmd = GetExInstrumentInfoCmd::new(5, 10);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("01044867000108000800f523050000000a00")
        );
    }

    #[test]
    fn parse_instrument_info() {
        let mut body = 5u32.to_le_bytes().to_vec();
        body.extend_from_slice(&1u16.to_le_bytes());
        let mut entry = vec![0u8; 64];
        entry[0] = 3; // category
        entry[1] = 30; // market
        entry[5..8].copy_from_slice(b"IFL");
        entry[14..18].copy_from_slice(&[0xBB, 0xA6, 0xC9, 0xEE]); // "沪深"
        entry[31..33].copy_from_slice(&[0xB1, 0xEA]); // "标"
        body.extend_from_slice(&entry);
        body.extend_from_slice(&[0u8; 64]);

        let infos = GetExInstrumentInfoCmd::new(5, 1)
            .parse_response(&body)
            .unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].category, 3);
        assert_eq!(infos[0].market, 30);
        assert_eq!(infos[0].code, "IFL");
        assert_eq!(infos[0].name, "沪深");
        assert_eq!(infos[0].desc, "标");
    }

    #[test]
    fn parse_short_body_is_empty() {
        assert!(GetExInstrumentInfoCmd::new(0, 1)
            .parse_response(&[0u8; 5])
            .unwrap()
            .is_empty());
    }
}
