//! 扩展行情商品数量（GetInstrumentCount）。

use crate::error::Result;

use super::super::base::Command;
use super::util::read_u32;

/// 获取扩展行情市场中商品总数。
#[derive(Debug, Clone, Copy, Default)]
pub struct GetExInstrumentCountCmd;

impl Command for GetExInstrumentCountCmd {
    type Response = u32;

    fn build_request(&self) -> Vec<u8> {
        vec![
            0x01, 0x03, 0x48, 0x66, 0x00, 0x01, 0x02, 0x00, 0x02, 0x00, 0xf0, 0x23,
        ]
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 23 {
            return Ok(0);
        }
        read_u32(body, 19, "ex instrument count")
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
            GetExInstrumentCountCmd.build_request(),
            hex_bytes("01034866000102000200f023")
        );
    }

    #[test]
    fn parse_count() {
        let mut body = vec![0u8; 23];
        body[19..23].copy_from_slice(&1234u32.to_le_bytes());
        assert_eq!(GetExInstrumentCountCmd.parse_response(&body).unwrap(), 1234);
    }

    #[test]
    fn parse_short_body_is_zero() {
        assert_eq!(
            GetExInstrumentCountCmd.parse_response(&[0u8; 22]).unwrap(),
            0
        );
    }
}
