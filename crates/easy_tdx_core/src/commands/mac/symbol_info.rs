//! MAC 个股简要特征命令（0x122A）。
//!
//! 获取单只股票的实时快照信息。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacDateTime, MacSymbolInfo};

use super::{decode_gbk_ignore_strip_nul, encode_gbk, pad_nul, read_f32, read_u16, read_u32};

const MSG_ID: u16 = 0x122A;
const CODE_LEN: usize = 22;

/// 获取个股简要特征。
#[derive(Debug, Clone)]
pub struct SymbolInfoCmd {
    pub market: u16,
    pub code: String,
}

impl SymbolInfoCmd {
    pub fn new(market: u16, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for SymbolInfoCmd {
    type Response = MacSymbolInfo;

    fn build_request(&self) -> Vec<u8> {
        let padded = pad_nul(encode_gbk(&self.code), CODE_LEN);
        let mut body = Vec::with_capacity(40);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&[0u8; 12]);
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // data[0:8]  padding (zeros)
        // data[8:74] market(2) + code(22) + name(44)
        let market = read_u16(body, 8, "symbol_info identity")?;
        let code_raw = body.get(10..32).ok_or_else(|| {
            crate::error::TdxError::Decode("symbol_info identity: 数据不足".into())
        })?;
        let name_raw = body.get(32..76).ok_or_else(|| {
            crate::error::TdxError::Decode("symbol_info identity: 数据不足".into())
        })?;

        // data[76:96] padding (zeros)
        // data[96:..] core fields
        let date_raw = read_u32(body, 96, "symbol_info core")?;
        let time_raw = read_u32(body, 100, "symbol_info core")?;
        let activity = read_u32(body, 104, "symbol_info core")?;
        let pre_close = read_f32(body, 108, "symbol_info core")?;
        let open = read_f32(body, 112, "symbol_info core")?;
        let high = read_f32(body, 116, "symbol_info core")?;
        let low = read_f32(body, 120, "symbol_info core")?;
        let close = read_f32(body, 124, "symbol_info core")?;
        let momentum = read_f32(body, 128, "symbol_info core")?;
        let vol = read_u32(body, 132, "symbol_info core")?;
        let amount = read_f32(body, 136, "symbol_info core")?;
        let inside_volume = read_u32(body, 140, "symbol_info core")?;
        let outside_volume = read_u32(body, 144, "symbol_info core")?;

        // data[148:..]
        let _decimal = read_u16(body, 148, "symbol_info extra")?;
        let _a = read_u32(body, 150, "symbol_info extra")?;
        let _b = read_f32(body, 154, "symbol_info extra")?;
        let _c = read_u32(body, 178, "symbol_info extra")?;
        let _vr = read_f32(body, 182, "symbol_info extra")?;
        let turnover = read_f32(body, 186, "symbol_info extra")?;
        let avg = read_f32(body, 190, "symbol_info extra")?;

        let dt = MacDateTime::new(
            date_raw / 10000,
            (date_raw % 10000) / 100,
            date_raw % 100,
            time_raw / 10000,
            (time_raw % 10000) / 100,
            time_raw % 100,
        );

        Ok(MacSymbolInfo {
            market,
            code: decode_gbk_ignore_strip_nul(code_raw),
            name: decode_gbk_ignore_strip_nul(name_raw),
            time: Some(dt),
            activity,
            pre_close,
            open,
            high,
            low,
            close,
            momentum,
            vol,
            amount,
            inside_volume,
            outside_volume,
            turnover,
            avg,
        })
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
        let cmd = SymbolInfoCmd::new(1, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c00000000012a002a002a1201003630303030300000000000000000000000000000000001000000000000000000000000000000"
            )
        );
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = vec![0u8; 194];
        body[8..10].copy_from_slice(&1u16.to_le_bytes()); // market
        body[10..16].copy_from_slice(b"600000");
        body[32..40].copy_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]);
        body[96..100].copy_from_slice(&20260403u32.to_le_bytes());
        body[100..104].copy_from_slice(&150000u32.to_le_bytes());
        body[104..108].copy_from_slice(&77u32.to_le_bytes());
        body[108..112].copy_from_slice(&10.0f32.to_le_bytes());
        body[112..116].copy_from_slice(&10.2f32.to_le_bytes());
        body[116..120].copy_from_slice(&10.5f32.to_le_bytes());
        body[120..124].copy_from_slice(&9.9f32.to_le_bytes());
        body[124..128].copy_from_slice(&10.12f32.to_le_bytes());
        body[128..132].copy_from_slice(&0.5f32.to_le_bytes());
        body[132..136].copy_from_slice(&41151820u32.to_le_bytes());
        body[136..140].copy_from_slice(&417211968.0f32.to_le_bytes());
        body[140..144].copy_from_slice(&1000u32.to_le_bytes());
        body[144..148].copy_from_slice(&2000u32.to_le_bytes());
        body[186..190].copy_from_slice(&0.75f32.to_le_bytes());
        body[190..194].copy_from_slice(&10.1f32.to_le_bytes());
        body
    }

    #[test]
    fn parse_synthetic_info() {
        let cmd = SymbolInfoCmd::new(1, "600000");
        let info = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(info.market, 1);
        assert_eq!(info.code, "600000");
        assert_eq!(info.name, "浦发银行");
        assert_eq!(info.time, Some(MacDateTime::new(2026, 4, 3, 15, 0, 0)));
        assert_eq!(info.activity, 77);
        assert!((info.pre_close - 10.0).abs() < 1e-6);
        assert!((info.open - 10.2).abs() < 1e-6);
        assert!((info.high - 10.5).abs() < 1e-6);
        assert!((info.low - 9.9).abs() < 1e-6);
        assert!((info.close - 10.12).abs() < 1e-6);
        assert!((info.momentum - 0.5).abs() < 1e-6);
        assert_eq!(info.vol, 41151820);
        assert!((info.amount - 417211968.0).abs() < 1.0);
        assert_eq!(info.inside_volume, 1000);
        assert_eq!(info.outside_volume, 2000);
        assert!((info.turnover - 0.75).abs() < 1e-6);
        assert!((info.avg - 10.1).abs() < 1e-6);
    }

    #[test]
    fn truncated_body_is_error() {
        let cmd = SymbolInfoCmd::new(1, "600000");
        assert!(cmd.parse_response(&[0u8; 20]).is_err());
    }
}
