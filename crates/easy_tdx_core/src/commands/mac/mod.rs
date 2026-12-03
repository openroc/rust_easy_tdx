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

/// GBK 解码的错误处理策略，语义对齐 Python `bytes.decode("gbk", errors=...)`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GbkErrorMode {
    /// `errors="replace"`：非法字节替换成 `U+FFFD`。
    Replace,
    /// `errors="ignore"`：非法字节被丢弃。
    Ignore,
    /// 默认严格模式：遇到非法字节直接报错（对应 Python 的 `UnicodeDecodeError`）。
    Strict,
}

/// CPython `gbk` 编解码表中**未映射**的双字节序列（首字节, 次字节起, 次字节止）。
///
/// 这些序列在 Python 里会抛出 `UnicodeDecodeError`，因此在 Rust 侧也必须当作
/// **单字节**非法数据处理（而不是解码成 WHATWG gb18030 的私用区字符）。
/// 表由 CPython 的 `gbk` 编解码器逐对枚举生成。
static UNMAPPED_GBK_PAIRS: &[(u8, u8, u8)] = &[
    (0xA1, 0x40, 0x7E),
    (0xA1, 0x80, 0xA0),
    (0xA2, 0x40, 0x7E),
    (0xA2, 0x80, 0xA0),
    (0xA2, 0xAB, 0xB0),
    (0xA2, 0xE3, 0xE4),
    (0xA2, 0xEF, 0xF0),
    (0xA2, 0xFD, 0xFE),
    (0xA3, 0x40, 0x7E),
    (0xA3, 0x80, 0xA0),
    (0xA4, 0x40, 0x7E),
    (0xA4, 0x80, 0xA0),
    (0xA4, 0xF4, 0xFE),
    (0xA5, 0x40, 0x7E),
    (0xA5, 0x80, 0xA0),
    (0xA5, 0xF7, 0xFE),
    (0xA6, 0x40, 0x7E),
    (0xA6, 0x80, 0xA0),
    (0xA6, 0xB9, 0xC0),
    (0xA6, 0xD9, 0xDF),
    (0xA6, 0xEC, 0xED),
    (0xA6, 0xF3, 0xF3),
    (0xA6, 0xF6, 0xFE),
    (0xA7, 0x40, 0x7E),
    (0xA7, 0x80, 0xA0),
    (0xA7, 0xC2, 0xD0),
    (0xA7, 0xF2, 0xFE),
    (0xA8, 0x96, 0xA0),
    (0xA8, 0xBC, 0xBC),
    (0xA8, 0xBF, 0xBF),
    (0xA8, 0xC1, 0xC4),
    (0xA8, 0xEA, 0xFE),
    (0xA9, 0x58, 0x58),
    (0xA9, 0x5B, 0x5B),
    (0xA9, 0x5D, 0x5F),
    (0xA9, 0x89, 0x95),
    (0xA9, 0x97, 0xA3),
    (0xA9, 0xF0, 0xFE),
    (0xAA, 0xA1, 0xFE),
    (0xAB, 0xA1, 0xFE),
    (0xAC, 0xA1, 0xFE),
    (0xAD, 0xA1, 0xFE),
    (0xAE, 0xA1, 0xFE),
    (0xAF, 0xA1, 0xFE),
    (0xD7, 0xFA, 0xFE),
    (0xF8, 0xA1, 0xFE),
    (0xF9, 0xA1, 0xFE),
    (0xFA, 0xA1, 0xFE),
    (0xFB, 0xA1, 0xFE),
    (0xFC, 0xA1, 0xFE),
    (0xFD, 0xA1, 0xFE),
    (0xFE, 0x50, 0x7E),
    (0xFE, 0x80, 0xFE),
];

/// 判断双字节序列是否在 CPython 的 `gbk` 表中未映射。
fn is_unmapped_gbk_pair(lead: u8, trail: u8) -> bool {
    UNMAPPED_GBK_PAIRS
        .iter()
        .any(|&(l, start, end)| l == lead && trail >= start && trail <= end)
}

/// 按 CPython `gbk` 编解码器的规则切分字节流：
///
/// * `0x00..=0x7F` 为单字节 ASCII；
/// * `0x81..=0xFE` + `0x40..=0xFE`（不含 `0x7F`）为双字节 GBK 序列；
/// * 其余字节（包括 CPython 未映射的双字节序列的首字节）为非法字节，
///   且**以单字节**为最小出错单位。
///
/// 双字节序列的字符映射交给 `encoding_rs` 完成；CPython 未映射的序列在
/// [`UNMAPPED_GBK_PAIRS`] 中单独列出，从而与 Python 的 `errors="replace"` /
/// `errors="ignore"` 行为完全一致。
pub(crate) fn decode_gbk_bytes(bytes: &[u8], mode: GbkErrorMode) -> Result<String> {
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            out.push(b as char);
            i += 1;
            continue;
        }
        let is_pair = (0x81..=0xFE).contains(&b)
            && i + 1 < bytes.len()
            && (0x40..=0xFE).contains(&bytes[i + 1])
            && bytes[i + 1] != 0x7F
            && !is_unmapped_gbk_pair(b, bytes[i + 1]);
        if is_pair {
            let (text, _, _) = encoding_rs::GBK.decode(&bytes[i..i + 2]);
            out.push_str(&text);
            i += 2;
            continue;
        }
        match mode {
            GbkErrorMode::Replace => out.push('\u{FFFD}'),
            GbkErrorMode::Ignore => {}
            GbkErrorMode::Strict => {
                return Err(TdxError::Decode(format!(
                    "GBK 解码失败：非法字节 0x{b:02X}（偏移 {i}）"
                )));
            }
        }
        i += 1;
    }
    Ok(out)
}

/// GBK 解码并去掉**尾部**的 NUL 填充（对应 Python `.rstrip("\x00")`）。
pub(crate) fn decode_gbk_rstrip(bytes: &[u8]) -> String {
    decode_gbk_bytes(bytes, GbkErrorMode::Replace)
        .unwrap_or_default()
        .trim_end_matches('\0')
        .to_string()
}

/// GBK 解码并删除**所有** NUL 字符（对应 Python `.replace("\x00", "")`）。
pub(crate) fn decode_gbk_strip_null(bytes: &[u8]) -> String {
    decode_gbk_bytes(bytes, GbkErrorMode::Ignore)
        .unwrap_or_default()
        .replace('\0', "")
}

/// ASCII 解码，非法字节替换成 `U+FFFD`（对应 Python `.decode("ascii", errors="replace")`）。
pub(crate) fn decode_ascii_replace(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b < 0x80 { b as char } else { '\u{FFFD}' })
        .collect()
}

/// GBK 编码。
pub(crate) fn encode_gbk(text: &str) -> Vec<u8> {
    let (bytes, _, _) = encoding_rs::GBK.encode(text);
    bytes.into_owned()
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

    /// 由 CPython 的 `gbk` 编解码器生成的期望值（`replace` / `ignore` / 严格模式）。
    const GBK_CASES: &[(&str, &str, &str, &str, bool)] = &[
        ("ascii", "363030303030", "600000", "600000", true),
        (
            "chinese",
            "c6d6b7a2d2f8d0d0",
            "\u{6d66}\u{53d1}\u{94f6}\u{884c}",
            "\u{6d66}\u{53d1}\u{94f6}\u{884c}",
            true,
        ),
        (
            "nul_padding",
            "c6d6b7a20000",
            "\u{6d66}\u{53d1}\0\0",
            "\u{6d66}\u{53d1}\0\0",
            true,
        ),
        ("euro_byte", "80", "\u{fffd}", "", false),
        (
            "invalid_lead_byte",
            "8130616263",
            "\u{fffd}0abc",
            "0abc",
            false,
        ),
        (
            "invalid_single_byte",
            "6162ff6364",
            "ab\u{fffd}cd",
            "abcd",
            false,
        ),
        ("unmapped_pair", "a140616263", "\u{fffd}@abc", "@abc", false),
        (
            "unmapped_pair_tail",
            "fefe616263",
            "\u{fffd}\u{fffd}abc",
            "abc",
            false,
        ),
        ("truncated_pair", "6162c6", "ab\u{fffd}", "ab", false),
        (
            "gb18030_four_bytes",
            "95328236",
            "\u{fffd}2\u{fffd}6",
            "26",
            false,
        ),
    ];

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex = hex.trim();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn gbk_decode_matches_cpython() {
        for (name, hex, expect_replace, expect_ignore, expect_strict_ok) in GBK_CASES {
            let raw = hex_bytes(hex);
            assert_eq!(
                decode_gbk_bytes(&raw, GbkErrorMode::Replace).unwrap(),
                *expect_replace,
                "replace: {name}"
            );
            assert_eq!(
                decode_gbk_bytes(&raw, GbkErrorMode::Ignore).unwrap(),
                *expect_ignore,
                "ignore: {name}"
            );
            assert_eq!(
                decode_gbk_bytes(&raw, GbkErrorMode::Strict).is_ok(),
                *expect_strict_ok,
                "strict: {name}"
            );
        }
    }

    #[test]
    fn gbk_helpers() {
        let raw = [0xC6, 0xD6, 0xB7, 0xA2, 0x00, 0x00];
        assert_eq!(decode_gbk_rstrip(&raw), "浦发");
        assert_eq!(decode_gbk_strip_null(&raw), "浦发");
        assert_eq!(encode_gbk("浦发"), vec![0xC6, 0xD6, 0xB7, 0xA2]);
    }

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
