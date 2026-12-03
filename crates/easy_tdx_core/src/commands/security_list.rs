use crate::codec::volume::decode_volume;
use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::security::SecurityInfo;

use super::base::Command;

const HEADER: [u8; 12] = [
    0x0C, 0x01, 0x18, 0x64, 0x01, 0x01, 0x06, 0x00, 0x06, 0x00, 0x50, 0x04,
];
const RECORD_SIZE: usize = 29;

#[derive(Debug, Clone)]
pub struct GetSecurityListCmd {
    pub market: Market,
    pub start: u16,
}

impl GetSecurityListCmd {
    pub fn new(market: Market, start: u16) -> Self {
        Self { market, start }
    }
}

fn read_u16(body: &[u8], pos: usize, ctx: &str) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

fn decode_gbk(bytes: &[u8]) -> String {
    let (text, _, _) = encoding_rs::GBK.decode(bytes);
    text.trim_end_matches('\0').to_string()
}

fn decode_code(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches('\0')
        .to_string()
}

impl Command for GetSecurityListCmd {
    type Response = Vec<SecurityInfo>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(18);
        body.extend_from_slice(&HEADER);
        body.extend_from_slice(&(self.market as u16).to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let num = read_u16(body, 0, "security_list header")?;
        let mut pos = 2;
        let mut results = Vec::with_capacity(num as usize);

        for _ in 0..num {
            let raw = body
                .get(pos..pos + RECORD_SIZE)
                .ok_or_else(|| TdxError::Decode("security_list record: 数据不足".into()))?;

            let code = decode_code(&raw[0..6]);
            let volunit = u16::from_le_bytes([raw[6], raw[7]]);
            let name = decode_gbk(&raw[8..16]);
            let decimal_point = raw[20];
            let pre_close_raw = u32::from_le_bytes([raw[21], raw[22], raw[23], raw[24]]);
            let pre_close = decode_volume(pre_close_raw);

            results.push(SecurityInfo {
                market: self.market,
                code,
                name,
                volunit,
                decimal_point,
                pre_close,
            });
            pos += RECORD_SIZE;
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

    fn synthetic_record() -> Vec<u8> {
        let mut body = 1u16.to_le_bytes().to_vec();
        body.extend_from_slice(b"600000");
        body.extend_from_slice(&100u16.to_le_bytes());
        let mut name = [0u8; 8];
        name[..4].copy_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2]);
        body.extend_from_slice(&name);
        body.extend_from_slice(&[0u8; 4]);
        body.push(2);
        body.extend_from_slice(&0x411B851Fu32.to_le_bytes());
        body.extend_from_slice(&[0u8; 4]);
        body
    }

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/security_list.hex");

    #[test]
    fn parse_fixture() {
        let cmd = GetSecurityListCmd::new(Market::Sh, 0);
        let records = cmd.parse_response(&hex_bytes(FIXTURE_HEX)).unwrap();
        assert_eq!(records.len(), 1000);
        let r0 = &records[0];
        assert_eq!(r0.code, "999999");
        assert_eq!(r0.name, "上证指数");
        assert_eq!(r0.volunit, 100);
        assert_eq!(r0.decimal_point, 2);
        assert!((r0.pre_close - 3966.171142578125).abs() < 1e-9);
    }

    #[test]
    fn parse_synthetic_record() {
        let cmd = GetSecurityListCmd::new(Market::Sh, 24000);
        let records = cmd.parse_response(&synthetic_record()).unwrap();
        assert_eq!(records.len(), 1);
        let r = &records[0];
        assert_eq!(r.market, Market::Sh);
        assert_eq!(r.code, "600000");
        assert_eq!(r.name, "浦发");
        assert_eq!(r.volunit, 100);
        assert_eq!(r.decimal_point, 2);
        assert!((r.pre_close - 9.72).abs() < 0.01);
    }

    #[test]
    fn request_bytes() {
        let cmd = GetSecurityListCmd::new(Market::Sh, 0);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0c0118640101060006005004010000000000")
        );
    }

    #[test]
    fn truncated_record() {
        let cmd = GetSecurityListCmd::new(Market::Sh, 0);
        let mut body = 1u16.to_le_bytes().to_vec();
        body.extend_from_slice(&[0u8; 10]);
        assert!(cmd.parse_response(&body).is_err());
    }
}
