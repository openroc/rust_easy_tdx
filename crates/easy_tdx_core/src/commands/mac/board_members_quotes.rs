//! 板块成分报价查询（0x122C）。
//!
//! 响应格式与 symbol_quotes (0x122B) 相同：20 字节位图 + 总数 + 行数 + N 条记录。
//! 每条记录：market(2) + code(22) + name(44) + active_fields × 4 字节。

use crate::codec::bitmap::{build_bitmap, get_active_fields, FieldSelection, PresetField};
use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::MacQuoteField;
use crate::models::mac_enums::{FilterType, SortOrder, SortType};

use super::{decode_gbk_rstrip, parse_field_value, read_u16, read_u32};

/// 查询板块成分股报价。
#[derive(Debug, Clone)]
pub struct BoardMembersQuotesCmd {
    pub board_code: u32,
    pub sort_type: SortType,
    pub start: u32,
    pub page_size: u16,
    pub sort_order: SortOrder,
    pub fields: FieldSelection,
    pub exclude_flags: Vec<FilterType>,
}

impl BoardMembersQuotesCmd {
    pub fn new(board_code: u32, sort_type: SortType, start: u32, page_size: u16) -> Self {
        Self {
            board_code,
            sort_type,
            start,
            page_size,
            sort_order: SortOrder::None,
            fields: FieldSelection::from_preset(PresetField::None),
            exclude_flags: Vec::new(),
        }
    }

    /// 设置字段选择。
    pub fn with_fields(mut self, fields: FieldSelection) -> Self {
        self.fields = fields;
        self
    }

    /// 设置排除条件。
    pub fn with_exclude_flags(mut self, flags: Vec<FilterType>) -> Self {
        self.exclude_flags = flags;
        self
    }
}

impl Command for BoardMembersQuotesCmd {
    type Response = Vec<MacQuoteField>;

    fn build_request(&self) -> Vec<u8> {
        // I:board_code, 9x padding, H:sort_type, I:start, H:page_size, B:sort_order, B:pad
        let mut body = Vec::with_capacity(43);
        body.extend_from_slice(&self.board_code.to_le_bytes());
        body.extend_from_slice(&[0u8; 9]);
        body.extend_from_slice(&(self.sort_type as u16).to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.page_size.to_le_bytes());
        body.push(self.sort_order as u8);
        body.push(0);

        // 16 字节字段位图
        let bitmap = build_bitmap(&self.fields.bits(), 0);
        body.extend_from_slice(&bitmap[..16]);

        // 4 字节控制区: byte0=盘口, byte1=排除位, byte2=日内, byte3=控制(CTRL_EXTENDED=1)
        let b1 = self
            .exclude_flags
            .iter()
            .fold(0u32, |acc, f| acc + *f as u32);
        // validate() 已保证 b1 <= 0xFF；这里兜底避免回绕成错误的过滤字节。
        debug_assert!(b1 <= 0xFF, "排除标志之和溢出，validate() 未被调用");
        body.push(0);
        body.push((b1 & 0xFF) as u8);
        body.push(0);
        body.push(1);

        build_mac_request_default(0x122C, &body)
    }

    fn validate(&self) -> Result<()> {
        // 位图只有 16 字节，位号 >= 128 的字段无法表达（参考实现会抛
        // OverflowError）；静默丢弃会让服务端少返回字段且调用方无感知。
        self.fields.validate()?;
        // 排除位只占 1 字节，和超过 255 时参考实现会抛 struct.error，
        // 回绕则会向服务端表达另一种过滤条件。
        let sum = self
            .exclude_flags
            .iter()
            .fold(0u32, |acc, f| acc + *f as u32);
        if sum > 0xFF {
            return Err(crate::error::TdxError::InvalidArgument(format!(
                "排除标志之和 {sum} 超出 1 字节可表示范围（0..=255）"
            )));
        }
        Ok(())
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 响应位图（20 字节）
        let resp_bitmap = body.get(..20).unwrap_or(&[]);

        let total = read_u32(body, 20, "board_members header")?;
        let row_count = read_u16(body, 24, "board_members header")?;
        let _ = total;

        let active_fields = get_active_fields(resp_bitmap.get(..16).unwrap_or(&[]));
        let field_count = active_fields.len();

        // 每行: market(2) + code(22) + name(44) = 68 + field_count * 4
        let row_len = 68 + field_count * 4;

        let mut results = Vec::with_capacity(row_count as usize);
        for i in 0..row_count {
            let row_start = 26 + i as usize * row_len;
            if row_start + 68 > body.len() {
                return Err(crate::error::TdxError::Decode(
                    "board_members row: 数据不足".into(),
                ));
            }
            let market = read_u16(body, row_start, "board_members row")?;
            let code_raw = &body[row_start + 2..row_start + 24];
            let name_raw = &body[row_start + 24..row_start + 68];

            let mut fields = Vec::with_capacity(field_count);
            for (idx, (field_bit, fmt)) in active_fields.iter().enumerate() {
                let start = row_start + 68 + idx * 4;
                let end = start + 4;
                if end > body.len() {
                    break;
                }
                if let Some(value) = parse_field_value(fmt, &body[start..end]) {
                    fields.push((field_bit.field_name.to_string(), value));
                }
            }

            results.push(MacQuoteField {
                market,
                code: decode_gbk_rstrip(code_raw),
                name: decode_gbk_rstrip(name_raw),
                fields,
            });
        }

        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::mac::MacFieldValue;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex = hex.trim();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn request_bytes_match_reference() {
        let cmd = BoardMembersQuotesCmd::new(881001, SortType::ChangePct, 0, 80)
            .with_fields(FieldSelection::from_preset(PresetField::Basic))
            .with_exclude_flags(vec![FilterType::Kc]);
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c00000000012d002d002c1269710d000000000000000000000e0000000000500000003f00000000000000000000000000000000020001"
            )
        );
    }

    #[test]
    fn request_bytes_none_fields_match_reference() {
        let cmd = BoardMembersQuotesCmd::new(10004, SortType::Volume, 5, 40)
            .with_fields(FieldSelection::from_preset(PresetField::None));
        let mut cmd = cmd;
        cmd.sort_order = SortOrder::Desc;
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c00000000012d002d002c1214270000000000000000000000090005000000280001000000000000000000000000000000000000000001"
            )
        );
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = Vec::new();
        // 20 字节位图：PRE_CLOSE(0) + CLOSE(4) + VOL(5)
        let mut bitmap = [0u8; 20];
        bitmap[0] = 0b0011_0001;
        body.extend_from_slice(&bitmap);
        body.extend_from_slice(&1u32.to_le_bytes()); // total
        body.extend_from_slice(&1u16.to_le_bytes()); // row_count
        body.extend_from_slice(&1u16.to_le_bytes()); // market
        body.extend_from_slice(b"600000");
        body.extend_from_slice(&[0u8; 16]);
        body.extend_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]); // "浦发银行"
        body.extend_from_slice(&[0u8; 36]);
        body.extend_from_slice(&10.5f32.to_le_bytes()); // pre_close
        body.extend_from_slice(&10.75f32.to_le_bytes()); // close
        body.extend_from_slice(&123456u32.to_le_bytes()); // vol
        body
    }

    #[test]
    fn parse_synthetic_row() {
        let cmd = BoardMembersQuotesCmd::new(881001, SortType::ChangePct, 0, 80);
        let rows = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.market, 1);
        assert_eq!(r.code, "600000");
        assert_eq!(r.name, "浦发银行");
        assert_eq!(r.fields.len(), 3);
        assert_eq!(r.fields[0].0, "pre_close");
        assert_eq!(r.fields[0].1, MacFieldValue::F32(10.5));
        assert_eq!(r.fields[1].0, "close");
        assert_eq!(r.fields[1].1, MacFieldValue::F32(10.75));
        assert_eq!(r.fields[2].0, "vol");
        assert_eq!(r.fields[2].1, MacFieldValue::U32(123456));
    }

    #[test]
    fn validate_rejects_high_field_bits() {
        // 位图只有 16 字节，位号 >= 128 的字段无法表达；静默丢弃会让服务端
        // 少返回字段且调用方无感知（参考实现会抛 OverflowError）。
        let cmd = BoardMembersQuotesCmd::new(881001, SortType::ChangePct, 0, 80)
            .with_fields(FieldSelection::from_bits([128u8]));
        let err = cmd.validate().unwrap_err();
        assert!(err.to_string().contains("128"), "unexpected error: {err}");
    }

    #[test]
    fn validate_rejects_exclude_flags_overflow() {
        // 排除位只占 1 字节：Registration(128) × 2 = 256，回绕会向服务端
        // 表达另一种过滤条件（参考实现会抛 struct.error）。
        let cmd = BoardMembersQuotesCmd::new(881001, SortType::ChangePct, 0, 80)
            .with_exclude_flags(vec![FilterType::Registration, FilterType::Registration]);
        let err = cmd.validate().unwrap_err();
        assert!(err.to_string().contains("256"), "unexpected error: {err}");

        // 全部排除位之和恰好 255 时仍然合法
        let cmd = BoardMembersQuotesCmd::new(881001, SortType::ChangePct, 0, 80)
            .with_exclude_flags(vec![
                FilterType::New,
                FilterType::Kc,
                FilterType::St,
                FilterType::Cy,
                FilterType::HkConnect,
                FilterType::Bj,
                FilterType::Approval,
                FilterType::Registration,
            ]);
        assert!(cmd.validate().is_ok());
    }
}
