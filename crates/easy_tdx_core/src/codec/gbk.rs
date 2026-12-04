//! GBK 编解码。
//!
//! 通达信协议里的中文名称、板块名称、公司信息等都是 GBK 编码。
//! 本模块统一提供与 CPython `gbk` 编解码器**行为一致**的解码实现，
//! 供 A 股 / 扩展行情 / MAC 行情各协议共用，避免出现多套解码器导致
//! 同样的字节在不同接口上解出不同文本。
//!
//! 各调用点的「NUL 清理」策略不一样，这里用不同函数名显式区分，
//! 每个函数都在文档里写明对应的 Python 写法。

use crate::error::{Result, TdxError};

/// GBK 解码的错误处理策略，语义对齐 Python `bytes.decode("gbk", errors=...)`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GbkErrorMode {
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
pub fn decode_gbk_bytes(bytes: &[u8], mode: GbkErrorMode) -> Result<String> {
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

/// GBK 解码，非法字节替换成 `U+FFFD`（对应 Python `decode("gbk", errors="replace")`）。
pub fn decode_gbk(bytes: &[u8]) -> String {
    decode_gbk_bytes(bytes, GbkErrorMode::Replace).unwrap_or_default()
}

/// GBK 解码，非法字节被丢弃（对应 Python `decode("gbk", errors="ignore")`）。
pub fn decode_gbk_ignore(bytes: &[u8]) -> String {
    decode_gbk_bytes(bytes, GbkErrorMode::Ignore).unwrap_or_default()
}

/// GBK 解码并去掉**尾部**的 NUL 填充
/// （对应 Python `decode("gbk", errors="replace").rstrip("\x00")`）。
pub fn decode_gbk_rstrip(bytes: &[u8]) -> String {
    decode_gbk(bytes).trim_end_matches('\0').to_string()
}

/// GBK 解码（忽略非法字节）并删除**所有** NUL 字符
/// （对应 Python `decode("gbk", errors="ignore").replace("\x00", "")`）。
pub fn decode_gbk_ignore_strip_nul(bytes: &[u8]) -> String {
    decode_gbk_ignore(bytes).replace('\0', "")
}

/// 先去掉首尾的 NUL 字节，再做 GBK 解码（非法字节替换成 `U+FFFD`）
/// （对应 Python `bytes.strip(b"\x00").decode("gbk", errors="replace")`）。
pub fn decode_gbk_strip_nul(bytes: &[u8]) -> String {
    let start = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| *b != 0)
        .map(|i| i + 1)
        .unwrap_or(start);
    decode_gbk(&bytes[start..end])
}

/// GBK 编码（对应 Python `text.encode("gbk", errors="replace")`）。
pub fn encode_gbk(text: &str) -> Vec<u8> {
    let (bytes, _, _) = encoding_rs::GBK.encode(text);
    bytes.into_owned()
}

/// GBK 编码，字符无法用 CPython 的 `gbk` 编码时返回 `None`
/// （对应 Python `text.encode("gbk")` 抛出 `UnicodeEncodeError`）。
///
/// `encoding_rs` 的 GBK 编码器是 WHATWG 版本：例如 U+20AC（欧元符号）会被
/// 编成 `0x80`，而 CPython 的 `gbk` 直接拒绝该字符。这里用「编码后再用
/// CPython 兼容的解码器解回来」的方式判断，保证发出去的字节与参考实现一致。
pub fn encode_gbk_checked(text: &str) -> Option<Vec<u8>> {
    let bytes = encode_gbk(text);
    if decode_gbk(&bytes) == text {
        Some(bytes)
    } else {
        None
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

    #[test]
    fn gbk_decode_matches_cpython() {
        for (name, hex, expect_replace, expect_ignore, expect_strict_ok) in GBK_CASES {
            let raw = hex_bytes(hex);
            assert_eq!(
                decode_gbk_bytes(&raw, GbkErrorMode::Replace).unwrap(),
                *expect_replace,
                "replace 模式: {name}"
            );
            assert_eq!(
                decode_gbk_bytes(&raw, GbkErrorMode::Ignore).unwrap(),
                *expect_ignore,
                "ignore 模式: {name}"
            );
            assert_eq!(
                decode_gbk_bytes(&raw, GbkErrorMode::Strict).is_ok(),
                *expect_strict_ok,
                "strict 模式: {name}"
            );
        }
    }

    #[test]
    fn gbk_helpers() {
        // "浦发" 的 GBK 编码
        let raw = [0xC6u8, 0xD6, 0xB7, 0xA2];
        assert_eq!(decode_gbk_rstrip(&raw), "浦发");
        assert_eq!(decode_gbk_ignore_strip_nul(&raw), "浦发");
        assert_eq!(encode_gbk("浦发"), vec![0xC6, 0xD6, 0xB7, 0xA2]);
    }

    #[test]
    fn nul_cleaning_strategies() {
        let raw = [0x00u8, 0xC6, 0xD6, 0x00];
        // rstrip 只清尾部
        assert_eq!(decode_gbk_rstrip(&raw), "\u{0}浦");
        // ignore + replace 清掉所有 NUL
        assert_eq!(decode_gbk_ignore_strip_nul(&raw), "浦");
        // strip(b"\x00") 清掉首尾
        assert_eq!(decode_gbk_strip_nul(&raw), "浦");
    }

    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }
}
