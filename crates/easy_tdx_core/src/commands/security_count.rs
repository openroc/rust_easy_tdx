use crate::error::{Result, TdxError};
use crate::models::enums::Market;

use super::base::Command;

const HEADER: [u8; 12] = [
    0x0C, 0x0C, 0x18, 0x6C, 0x00, 0x01, 0x08, 0x00, 0x08, 0x00, 0x4E, 0x04,
];

#[derive(Debug, Clone)]
pub struct GetSecurityCountCmd {
    pub market: Market,
}

impl GetSecurityCountCmd {
    pub fn new(market: Market) -> Self {
        Self { market }
    }
}

impl Command for GetSecurityCountCmd {
    type Response = u16;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(18);
        body.extend_from_slice(&HEADER);
        body.extend_from_slice(&(self.market as u16).to_le_bytes());
        body.extend_from_slice(&[0x75, 0xC7, 0x33, 0x01]);
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let bytes: [u8; 2] = body
            .get(0..2)
            .ok_or_else(|| TdxError::Decode("security_count: 数据不足".into()))?
            .try_into()
            .map_err(|_| TdxError::Decode("security_count: 数据不足".into()))?;
        Ok(u16::from_le_bytes(bytes))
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

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/security_count.hex");

    #[test]
    fn parse_fixture() {
        let cmd = GetSecurityCountCmd::new(Market::Sh);
        assert_eq!(cmd.parse_response(&hex_bytes(FIXTURE_HEX)).unwrap(), 26885);
    }

    #[test]
    fn request_bytes() {
        let cmd = GetSecurityCountCmd::new(Market::Sh);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0c0c186c0001080008004e04010075c73301")
        );
    }

    #[test]
    fn truncated() {
        let cmd = GetSecurityCountCmd::new(Market::Sh);
        assert!(cmd.parse_response(b"").is_err());
        assert!(cmd.parse_response(&[1]).is_err());
    }
}
