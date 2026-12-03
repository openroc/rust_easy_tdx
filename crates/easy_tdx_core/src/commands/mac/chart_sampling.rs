//! 分时缩略采样命令（0x254D）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;

use super::{encode_gbk, pad_nul, read_f32, read_u16};

const MSG_ID: u16 = 0x254D;
const CODE_LEN: usize = 22;
/// 响应头长度：H(2) + 22s(22) + 9*H(18) = 42。
const RESPONSE_HEADER_SIZE: usize = 42;

/// 获取分时缩略采样价格点。
#[derive(Debug, Clone)]
pub struct ChartSamplingCmd {
    pub market: u16,
    pub code: String,
}

impl ChartSamplingCmd {
    pub fn new(market: u16, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for ChartSamplingCmd {
    type Response = Vec<f32>;

    fn build_request(&self) -> Vec<u8> {
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(37);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&20u16.to_le_bytes());
        body.extend_from_slice(&[0u8; 9]);
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < RESPONSE_HEADER_SIZE {
            return Ok(Vec::new());
        }
        let count = read_u16(body, 40, "chart_sampling count")?;
        let mut prices = Vec::with_capacity(count as usize);
        for i in 0..count {
            let pos = RESPONSE_HEADER_SIZE + i as usize * 4;
            if pos + 4 > body.len() {
                break;
            }
            prices.push(read_f32(body, pos, "chart_sampling price")?);
        }
        Ok(prices)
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
        let cmd = ChartSamplingCmd::new(0, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001270027004d2500003630303030300000000000000000000000000000000001001400000000000000000000"
            )
        );
    }

    #[test]
    fn parse_prices() {
        let cmd = ChartSamplingCmd::new(0, "600000");
        let mut body = vec![0u8; RESPONSE_HEADER_SIZE];
        body[40..42].copy_from_slice(&2u16.to_le_bytes());
        body.extend_from_slice(&10.5f32.to_le_bytes());
        body.extend_from_slice(&10.75f32.to_le_bytes());
        let prices = cmd.parse_response(&body).unwrap();
        assert_eq!(prices.len(), 2);
        assert!((prices[0] - 10.5).abs() < 1e-6);
        assert!((prices[1] - 10.75).abs() < 1e-6);
    }

    #[test]
    fn short_body_returns_empty() {
        let cmd = ChartSamplingCmd::new(0, "600000");
        assert!(cmd.parse_response(&[0u8; 10]).unwrap().is_empty());
    }
}
