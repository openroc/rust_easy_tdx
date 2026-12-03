//! 板块列表查询（0x1231）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::error::Result;
use crate::models::mac::BoardInfo;
use crate::models::mac_enums::BoardType;

use super::{decode_gbk_rstrip, read_f32, read_u16};
use crate::commands::base::Command;

/// 单条记录长度：板块信息 + 领涨股信息，每组 80 字节，共 160 字节。
const RECORD_SIZE: usize = 160;
/// 记录内板块代码长度。
const CODE_LEN: usize = 6;
/// 记录内名称长度。
const NAME_LEN: usize = 44;

/// 查询板块列表。
#[derive(Debug, Clone)]
pub struct BoardListCmd {
    pub board_type: BoardType,
    pub start: u16,
    pub page_size: u16,
}

impl BoardListCmd {
    pub fn new(board_type: BoardType, start: u16, page_size: u16) -> Self {
        Self {
            board_type,
            start,
            page_size,
        }
    }
}

impl Command for BoardListCmd {
    type Response = Vec<BoardInfo>;

    fn build_request(&self) -> Vec<u8> {
        // <HHBBHH8x: page_size, board_type, sort_col(0), sort_order(0), start, flag(1)
        let mut body = Vec::with_capacity(18);
        body.extend_from_slice(&self.page_size.to_le_bytes());
        body.extend_from_slice(&(self.board_type as u16).to_le_bytes());
        body.push(0); // sort_column: 0 = rise_speed
        body.push(0); // sort_order
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&[0u8; 8]);
        build_mac_request_default(0x1231, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let count_all = read_u16(body, 0, "board_list header")?;
        // 服务器返回 count_all = 2 * actual_count（board_info + symbol_info 各一份）
        let count = count_all / 2;

        let mut results = Vec::with_capacity(count as usize);
        for i in 0..count {
            let offset = 4 + i as usize * RECORD_SIZE;

            let market = read_u16(body, offset, "board_list record")?;
            let code_raw = body.get(offset + 2..offset + 2 + CODE_LEN).ok_or_else(|| {
                crate::error::TdxError::Decode(format!("board_list record[{i}]: 数据不足"))
            })?;
            let name_raw = body
                .get(offset + 24..offset + 24 + NAME_LEN)
                .ok_or_else(|| {
                    crate::error::TdxError::Decode(format!("board_list record[{i}]: 数据不足"))
                })?;

            let price = read_f32(body, offset + 68, "board_list record")?;
            let rise_speed = read_f32(body, offset + 72, "board_list record")?;
            let pre_close = read_f32(body, offset + 76, "board_list record")?;

            let symbol_market = read_u16(body, offset + 80, "board_list record")?;
            let symbol_code_raw =
                body.get(offset + 82..offset + 82 + CODE_LEN)
                    .ok_or_else(|| {
                        crate::error::TdxError::Decode(format!("board_list record[{i}]: 数据不足"))
                    })?;
            let symbol_name_raw =
                body.get(offset + 104..offset + 104 + NAME_LEN)
                    .ok_or_else(|| {
                        crate::error::TdxError::Decode(format!("board_list record[{i}]: 数据不足"))
                    })?;

            let symbol_price = read_f32(body, offset + 148, "board_list record")?;
            let symbol_rise_speed = read_f32(body, offset + 152, "board_list record")?;
            let symbol_pre_close = read_f32(body, offset + 156, "board_list record")?;

            results.push(BoardInfo {
                market,
                code: decode_gbk_rstrip(code_raw),
                name: decode_gbk_rstrip(name_raw),
                price,
                rise_speed,
                pre_close,
                symbol_market,
                symbol_code: decode_gbk_rstrip(symbol_code_raw),
                symbol_name: decode_gbk_rstrip(symbol_name_raw),
                symbol_price,
                symbol_rise_speed,
                symbol_pre_close,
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
    fn request_bytes_match_reference() {
        let cmd = BoardListCmd::new(BoardType::All, 0, 150);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("1c00000000011400140031129600ff000000000001000000000000000000")
        );
    }

    #[test]
    fn request_bytes_hy_match_reference() {
        let cmd = BoardListCmd::new(BoardType::Hy, 10, 20);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("1c00000000011400140031121400000000000a0001000000000000000000")
        );
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&2u16.to_le_bytes()); // count_all = 2 * 1
        body.extend_from_slice(&1u16.to_le_bytes()); // total
        let mut record = vec![0u8; RECORD_SIZE];
        record[0..2].copy_from_slice(&1u16.to_le_bytes()); // market
        record[2..8].copy_from_slice(b"881001"); // code
        record[24..24 + 4].copy_from_slice(&[0xD2, 0xF8, 0xD0, 0xD0]); // "银行"
        record[68..72].copy_from_slice(&1234.5f32.to_le_bytes());
        record[72..76].copy_from_slice(&1.25f32.to_le_bytes());
        record[76..80].copy_from_slice(&1200.0f32.to_le_bytes());
        record[80..82].copy_from_slice(&1u16.to_le_bytes()); // symbol_market
        record[82..88].copy_from_slice(b"600000");
        record[104..112].copy_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]); // "浦发银行"
        record[148..152].copy_from_slice(&10.5f32.to_le_bytes());
        record[152..156].copy_from_slice(&0.5f32.to_le_bytes());
        record[156..160].copy_from_slice(&10.0f32.to_le_bytes());
        body.extend_from_slice(&record);
        body
    }

    #[test]
    fn parse_synthetic_record() {
        let cmd = BoardListCmd::new(BoardType::All, 0, 150);
        let items = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(items.len(), 1);
        let b = &items[0];
        assert_eq!(b.market, 1);
        assert_eq!(b.code, "881001");
        assert_eq!(b.name, "银行");
        assert!((b.price - 1234.5).abs() < 1e-6);
        assert!((b.rise_speed - 1.25).abs() < 1e-6);
        assert!((b.pre_close - 1200.0).abs() < 1e-6);
        assert_eq!(b.symbol_market, 1);
        assert_eq!(b.symbol_code, "600000");
        assert_eq!(b.symbol_name, "浦发银行");
        assert!((b.symbol_price - 10.5).abs() < 1e-6);
        assert!((b.symbol_rise_speed - 0.5).abs() < 1e-6);
        assert!((b.symbol_pre_close - 10.0).abs() < 1e-6);
    }

    #[test]
    fn empty_response_yields_empty_list() {
        let cmd = BoardListCmd::new(BoardType::All, 0, 150);
        assert!(cmd.parse_response(&[0u8, 0, 0, 0]).unwrap().is_empty());
    }
}
