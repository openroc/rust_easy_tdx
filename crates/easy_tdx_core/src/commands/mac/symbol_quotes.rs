//! MAC 批量报价命令（0x122B）。
//!
//! 根据字段位图请求多只股票的自定义字段报价。

use crate::codec::bitmap::{get_active_fields, post_ah_code, FieldSelection, PresetField};
use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::{Result, TdxError};
use crate::models::mac::{MacFieldValue, MacQuoteField};

use super::{
    decode_gbk_ignore_strip_nul, encode_gbk, pad_nul, parse_field_value, read_u16, read_u32,
};

/// AH_CODE 字段位（值 0x4A），需要按市场补齐位数。
const AH_CODE_BIT: u8 = 0x4A;

/// 批量获取自定义字段报价。
#[derive(Debug, Clone)]
pub struct SymbolQuotesCmd {
    stocks: Vec<(u16, String)>,
    fields: FieldSelection,
    bitmap: Vec<u8>,
}

impl SymbolQuotesCmd {
    /// 构造命令；`fields` 为 `None` 时使用 `PresetField::Common`。
    pub fn new(stocks: Vec<(u16, String)>, fields: Option<FieldSelection>) -> Result<Self> {
        if stocks.is_empty() {
            return Err(TdxError::InvalidArgument("stocks 不能为空".to_string()));
        }
        let fields = fields.unwrap_or_else(|| FieldSelection::from_preset(PresetField::Common));
        // 位图只有 16 字节，位号 >= 128 的字段无法表达（参考实现同样会报错）。
        fields.validate()?;
        // 帧头长度字段只有 16 位，股票数过多会超出可表示范围。
        let body_len = 20 + 2 + stocks.len() * 24;
        if body_len + 2 > crate::codec::mac_frame::MAC_MAX_INNER_LEN {
            return Err(TdxError::InvalidArgument(format!(
                "股票数量过多（{}），请分批请求（每次最多 {} 只）",
                stocks.len(),
                (crate::codec::mac_frame::MAC_MAX_INNER_LEN - 24) / 24
            )));
        }
        let bitmap = fields.build(0);
        Ok(Self {
            stocks,
            fields,
            bitmap,
        })
    }

    /// 已选字段。
    pub fn fields(&self) -> &FieldSelection {
        &self.fields
    }
}

impl Command for SymbolQuotesCmd {
    type Response = Vec<MacQuoteField>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(self.bitmap.len() + 2 + self.stocks.len() * 24);
        body.extend_from_slice(&self.bitmap);
        body.extend_from_slice(&(self.stocks.len() as u16).to_le_bytes());
        for (market, code) in &self.stocks {
            body.extend_from_slice(&market.to_le_bytes());
            body.extend_from_slice(&pad_nul(encode_gbk(code), 22));
        }
        build_mac_request_default(0x122B, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let field_bitmap = body.get(..20).unwrap_or(&[]);
        let pos = 20;

        let _total_stocks = read_u32(body, pos, "symbol_quotes header")?;
        let row_count = read_u16(body, pos + 4, "symbol_quotes header")?;
        let mut pos = pos + 6;

        let active = get_active_fields(field_bitmap.get(..16).unwrap_or(&[]));
        let field_count = active.len();
        let row_len = 68 + 4 * field_count;

        let mut results = Vec::with_capacity(row_count as usize);
        for _ in 0..row_count {
            let row_end = pos + row_len;
            if row_end > body.len() {
                break;
            }
            let row_data = &body[pos..row_end];
            pos = row_end;

            let market = read_u16(row_data, 0, "symbol_quotes row")?;
            let code_raw = &row_data[2..24];
            let name_raw = &row_data[24..68];

            let mut fields = Vec::with_capacity(field_count);
            if field_count > 0 {
                for (idx, (field_bit, fmt)) in active.iter().enumerate() {
                    let start = 68 + idx * 4;
                    let end = start + 4;
                    if end > row_data.len() {
                        break;
                    }
                    let mut value = parse_field_value(fmt, &row_data[start..end])
                        .unwrap_or(MacFieldValue::U32(0));
                    if field_bit.bit == AH_CODE_BIT {
                        let raw = match value {
                            MacFieldValue::U32(v) => v,
                            _ => 0,
                        };
                        value = MacFieldValue::Str(post_ah_code(raw, market));
                    }
                    fields.push((field_bit.field_name.to_string(), value));
                }
            }

            results.push(MacQuoteField {
                market,
                code: decode_gbk_ignore_strip_nul(code_raw),
                name: decode_gbk_ignore_strip_nul(name_raw),
                fields,
            });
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

    #[test]
    fn request_bytes_common_match_reference() {
        let cmd = SymbolQuotesCmd::new(
            vec![(1, "600000".to_string()), (0, "000001".to_string())],
            Some(FieldSelection::from_preset(PresetField::Common)),
        )
        .unwrap();
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001480048002b12fffca1cc3f2803010000000000030000000000000200010036303030303000000000000000000000000000000000000030303030303100000000000000000000000000000000"
            )
        );
    }

    #[test]
    fn request_bytes_basic_match_reference() {
        let cmd = SymbolQuotesCmd::new(
            vec![(1, "600000".to_string())],
            Some(FieldSelection::from_preset(PresetField::Basic)),
        )
        .unwrap();
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001300030002b123f000000000000000000000000000000000000000100010036303030303000000000000000000000000000000000"
            )
        );
    }

    #[test]
    fn empty_stocks_is_error() {
        assert!(SymbolQuotesCmd::new(Vec::new(), None).is_err());
    }

    #[test]
    fn request_bytes_debug_preset_requests_all_fields() {
        // 调试预设 = 位图 20 字节全 0xFF（与参考实现一致）。
        let cmd = SymbolQuotesCmd::new(
            vec![(1, "600000".to_string())],
            Some(FieldSelection::from_preset(PresetField::Debug)),
        )
        .unwrap();
        let req = cmd.build_request();
        // 10 字节 MAC 帧头 + 2 字节 msg_id 之后就是 20 字节字段位图。
        assert_eq!(&req[12..32], &vec![0xFFu8; 20]);
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = Vec::new();
        let mut bitmap = [0u8; 20];
        bitmap[0] = 0b0011_0001; // PRE_CLOSE(0), CLOSE(4), VOL(5)
        body.extend_from_slice(&bitmap);
        body.extend_from_slice(&1u32.to_le_bytes()); // total
        body.extend_from_slice(&1u16.to_le_bytes()); // row_count
        body.extend_from_slice(&1u16.to_le_bytes()); // market
        body.extend_from_slice(b"600000");
        body.extend_from_slice(&[0u8; 16]);
        body.extend_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]); // "浦发银行"
        body.extend_from_slice(&[0u8; 36]);
        body.extend_from_slice(&10.5f32.to_le_bytes());
        body.extend_from_slice(&10.75f32.to_le_bytes());
        body.extend_from_slice(&123456u32.to_le_bytes());
        body
    }

    #[test]
    fn parse_synthetic_row() {
        let cmd = SymbolQuotesCmd::new(vec![(1, "600000".to_string())], None).unwrap();
        let rows = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.market, 1);
        assert_eq!(r.code, "600000");
        assert_eq!(r.name, "浦发银行");
        assert_eq!(r.fields.len(), 3);
        assert_eq!(r.fields[0].0, "pre_close");
        assert_eq!(r.fields[0].1, MacFieldValue::F32(10.5));
        assert_eq!(r.fields[2].0, "vol");
        assert_eq!(r.fields[2].1, MacFieldValue::U32(123456));
    }

    #[test]
    fn ah_code_field_is_post_processed() {
        let cmd = SymbolQuotesCmd::new(vec![(1, "600000".to_string())], None).unwrap();
        let mut body = Vec::new();
        let mut bitmap = [0u8; 20];
        bitmap[9] = 0b0000_0100; // AH_CODE = bit 74 -> byte 9 bit 2
        body.extend_from_slice(&bitmap);
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(b"600000");
        body.extend_from_slice(&[0u8; 16]);
        body.extend_from_slice(&[0u8; 44]);
        body.extend_from_slice(&1234u32.to_le_bytes());
        let rows = cmd.parse_response(&body).unwrap();
        assert_eq!(rows[0].fields.len(), 1);
        assert_eq!(rows[0].fields[0].0, "ah_code");
        assert_eq!(rows[0].fields[0].1, MacFieldValue::Str("01234".into()));
    }
}
