//! 扩展行情（ex）协议共用的解析辅助函数。

use encoding_rs::GBK;

use crate::error::{Result, TdxError};

/// 按 GBK 解码（无效字节替换为 U+FFFD，与 Python `errors="replace"` 一致）。
pub fn decode_gbk(bytes: &[u8]) -> String {
    let (text, _, _) = GBK.decode(bytes);
    text.into_owned()
}

/// 按 GBK 解码并去掉尾部 NUL（对应 Python `decode(...).rstrip("\x00")`）。
pub fn decode_gbk_rstrip_nul(bytes: &[u8]) -> String {
    decode_gbk(bytes).trim_end_matches('\0').to_string()
}

/// 按 GBK 解码，先去掉首尾 NUL 字节再解码
/// （对应 Python `bytes.strip(b"\x00").decode(...)`）。
pub fn decode_gbk_strip_nul(bytes: &[u8]) -> String {
    let start = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| *b != 0)
        .map(|i| i + 1)
        .unwrap_or(start);
    decode_gbk(&bytes[start..end])
}

/// 按 UTF-8 解码（无效字节替换为 U+FFFD，与 Python `errors="replace"` 一致）。
pub fn decode_utf8(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// 按 UTF-8 解码并去掉尾部 NUL。
pub fn decode_utf8_rstrip_nul(bytes: &[u8]) -> String {
    decode_utf8(bytes).trim_end_matches('\0').to_string()
}

/// 把代码按 `struct` 的 `9s` 语义打包：截断到 9 字节，不足补 NUL。
pub fn pack_code9(code: &str) -> [u8; 9] {
    let src = code.as_bytes();
    let mut out = [0u8; 9];
    let len = src.len().min(9);
    out[..len].copy_from_slice(&src[..len]);
    out
}

pub fn read_u16(data: &[u8], pos: usize, ctx: &str) -> Result<u16> {
    let bytes: [u8; 2] = data
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

pub fn read_u32(data: &[u8], pos: usize, ctx: &str) -> Result<u32> {
    let bytes: [u8; 4] = data
        .get(pos..pos + 4)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u32::from_le_bytes(bytes))
}

pub fn read_i32(data: &[u8], pos: usize, ctx: &str) -> Result<i32> {
    Ok(read_u32(data, pos, ctx)? as i32)
}

/// 读取小端 4 字节单精度浮点（Python `struct` 的 `"f"`），并提升为 `f64`。
pub fn read_f32(data: &[u8], pos: usize, ctx: &str) -> Result<f64> {
    Ok(f32::from_bits(read_u32(data, pos, ctx)?) as f64)
}

/// 扩展行情 K 线时间解析。
///
/// 与 Python `easy_tdx.codec.datetime_.get_datetime` 语义一致：category 为原始整数，
/// `category < 4` 或 `category in (7, 8)` 时按 4 字节分钟格式解析，其余按 4 字节日期格式。
///
/// 返回 `(year, month, day, hour, minute, new_pos)`。
pub fn get_datetime_int(
    category: i32,
    data: &[u8],
    pos: usize,
    ctx: &str,
) -> Result<(i32, i32, i32, i32, i32, usize)> {
    if category < 4 || category == 7 || category == 8 {
        let zipday = read_u16(data, pos, ctx)?;
        let tminutes = read_u16(data, pos + 2, ctx)?;
        let year = (zipday >> 11) as i32 + 2004;
        let month = ((zipday % 2048) / 100) as i32;
        let day = ((zipday % 2048) % 100) as i32;
        let hour = (tminutes / 60) as i32;
        let minute = (tminutes % 60) as i32;
        Ok((year, month, day, hour, minute, pos + 4))
    } else {
        let zipday = read_u32(data, pos, ctx)?;
        let year = (zipday / 10000) as i32;
        let month = ((zipday % 10000) / 100) as i32;
        let day = (zipday % 100) as i32;
        Ok((year, month, day, 15, 0, pos + 4))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gbk_decode_strips_nul() {
        // "深圳" 的 GBK 编码
        let raw = [0xC9u8, 0xEE, 0xDB, 0xDA, 0x00];
        assert_eq!(decode_gbk_rstrip_nul(&raw), "深圳");
        assert_eq!(decode_gbk_strip_nul(&raw), "深圳");
    }

    #[test]
    fn gbk_strip_nul_removes_leading_nul() {
        // "深" 的 GBK 编码
        let raw = [0x00u8, 0xC9, 0xEE, 0x00];
        assert_eq!(decode_gbk_strip_nul(&raw), "深");
        assert_eq!(decode_gbk_rstrip_nul(&raw), "\u{0}深");
    }

    #[test]
    fn pack_code9_pads_and_truncates() {
        assert_eq!(pack_code9("IFL0"), *b"IFL0\0\0\0\0\0");
        assert_eq!(pack_code9("ABCDEFGHIJK"), *b"ABCDEFGHI");
    }

    #[test]
    fn datetime_int_minute_and_day() {
        let minute = [0xCEu8, 0x3C, 0xB0, 0x04];
        assert_eq!(
            get_datetime_int(3, &minute, 0, "t").unwrap(),
            (2011, 12, 30, 20, 0, 4)
        );
        assert_eq!(
            get_datetime_int(7, &minute, 0, "t").unwrap(),
            (2011, 12, 30, 20, 0, 4)
        );
        let day = 20260403u32.to_le_bytes();
        assert_eq!(
            get_datetime_int(4, &day, 0, "t").unwrap(),
            (2026, 4, 3, 15, 0, 4)
        );
    }
}
