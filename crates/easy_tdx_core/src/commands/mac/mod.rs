//! MAC 协议命令集合（对应 Python `easy_tdx.mac.commands`）。
//!
//! 所有命令复用标准 TDX 传输层（`crate::transport::sync::TdxConnection`），
//! 只是**请求帧**使用 MAC 的 10 字节头（见 `crate::codec::mac_frame`）。

pub mod board_list;
pub mod board_members_quotes;
pub mod chart_sampling;
pub mod file_query;
pub mod goods_list;
pub mod kline_offset;
pub mod server_info;
pub mod symbol_auction;
pub mod symbol_bar;
pub mod symbol_belong_board;
pub mod symbol_capital_flow;
pub mod symbol_info;
pub mod symbol_quotes;
pub mod symbol_tick_chart;
pub mod symbol_transaction;
pub mod tick_charts;
pub mod unusual;

use crate::error::{Result, TdxError};

/// 读取小端 u16。
pub(crate) fn read_u16(body: &[u8], pos: usize, ctx: &str) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

/// 读取小端 u32。
pub(crate) fn read_u32(body: &[u8], pos: usize, ctx: &str) -> Result<u32> {
    let bytes: [u8; 4] = body
        .get(pos..pos + 4)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u32::from_le_bytes(bytes))
}

/// 读取小端 i32。
pub(crate) fn read_i32(body: &[u8], pos: usize, ctx: &str) -> Result<i32> {
    Ok(read_u32(body, pos, ctx)? as i32)
}

/// 读取小端 f32。
pub(crate) fn read_f32(body: &[u8], pos: usize, ctx: &str) -> Result<f32> {
    Ok(f32::from_bits(read_u32(body, pos, ctx)?))
}

/// 读取单字节。
pub(crate) fn read_u8(body: &[u8], pos: usize, ctx: &str) -> Result<u8> {
    body.get(pos)
        .copied()
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))
}

/// 读取大端 u32。
pub(crate) fn read_u32_be(body: &[u8], pos: usize, ctx: &str) -> Result<u32> {
    let bytes: [u8; 4] = body
        .get(pos..pos + 4)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u32::from_be_bytes(bytes))
}

// GBK 编解码统一放在 crate::codec::gbk，A 股 / 扩展行情 / MAC 行情共用同一套实现。
pub(crate) use crate::codec::gbk::{
    decode_gbk_bytes, decode_gbk_ignore_strip_nul, decode_gbk_rstrip, encode_gbk, GbkErrorMode,
};

/// ASCII 解码，非法字节替换成 `U+FFFD`（对应 Python `.decode("ascii", errors="replace")`）。
pub(crate) fn decode_ascii_replace(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b < 0x80 { b as char } else { '\u{FFFD}' })
        .collect()
}

/// 右侧补 NUL 到固定长度（超长则截断），对应 Python 的
/// `(raw + b"\x00" * n)[:n]`。
pub(crate) fn pad_nul(mut bytes: Vec<u8>, len: usize) -> Vec<u8> {
    if bytes.len() > len {
        bytes.truncate(len);
    } else {
        bytes.resize(len, 0);
    }
    bytes
}

/// 按字段格式说明符解析 4 字节值（`<f` / `<I` / `<i`）。
pub(crate) fn parse_field_value(
    fmt: &str,
    bytes: &[u8],
) -> Option<crate::models::mac::MacFieldValue> {
    use crate::models::mac::MacFieldValue;
    if bytes.len() < 4 {
        return None;
    }
    let raw = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    match fmt {
        "<f" => Some(MacFieldValue::F32(f32::from_bits(raw))),
        "<I" => Some(MacFieldValue::U32(raw)),
        "<i" => Some(MacFieldValue::I32(raw as i32)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_nul_pads_and_truncates() {
        assert_eq!(pad_nul(vec![1, 2], 4), vec![1, 2, 0, 0]);
        assert_eq!(pad_nul(vec![1, 2, 3, 4], 2), vec![1, 2]);
    }

    #[test]
    fn field_values_by_format() {
        let bytes = [0x00, 0x00, 0x80, 0x3F];
        assert_eq!(
            parse_field_value("<f", &bytes),
            Some(crate::models::mac::MacFieldValue::F32(1.0))
        );
        assert_eq!(
            parse_field_value("<I", &bytes),
            Some(crate::models::mac::MacFieldValue::U32(0x3F800000))
        );
        assert_eq!(
            parse_field_value("<i", &bytes),
            Some(crate::models::mac::MacFieldValue::I32(0x3F800000u32 as i32))
        );
        assert!(parse_field_value("<x", &bytes).is_none());
    }
}
