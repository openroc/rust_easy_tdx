//! K线偏移查询（0x124A）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::KlineOffsetInfo;

use super::{read_u32, read_u32_be};

/// 查询K线数据偏移。
#[derive(Debug, Clone)]
pub struct KlineOffsetCmd {
    pub offset: u32,
    pub count: u32,
}

impl KlineOffsetCmd {
    pub fn new(offset: u32, count: u32) -> Self {
        Self { offset, count }
    }
}

impl Command for KlineOffsetCmd {
    type Response = KlineOffsetInfo;

    fn build_request(&self) -> Vec<u8> {
        // I:offset, I:count, 5 bytes padding
        let mut body = Vec::with_capacity(13);
        body.extend_from_slice(&self.offset.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&[0u8; 5]);
        build_mac_request_default(0x124A, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 8 {
            return Ok(KlineOffsetInfo {
                total: 0,
                returned: 0,
            });
        }
        // total 字段为大端序!
        let total = read_u32_be(body, 0, "kline_offset total")?;
        let returned = read_u32(body, 4, "kline_offset returned")?;
        Ok(KlineOffsetInfo { total, returned })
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
        let cmd = KlineOffsetCmd::new(0, 128000);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("1c00000000010f000f004a120000000000f401000000000000")
        );
    }

    #[test]
    fn parse_mixed_endian() {
        let cmd = KlineOffsetCmd::new(0, 128000);
        let mut body = Vec::new();
        body.extend_from_slice(&1000u32.to_be_bytes());
        body.extend_from_slice(&250u32.to_le_bytes());
        let info = cmd.parse_response(&body).unwrap();
        assert_eq!(info.total, 1000);
        assert_eq!(info.returned, 250);
    }

    #[test]
    fn short_body_returns_zero() {
        let cmd = KlineOffsetCmd::new(0, 128000);
        let info = cmd.parse_response(&[0u8; 4]).unwrap();
        assert_eq!(info.total, 0);
        assert_eq!(info.returned, 0);
    }
}
