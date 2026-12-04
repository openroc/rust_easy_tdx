//! MAC 协议请求帧构建。
//!
//! MAC 协议请求帧格式（10 字节头 + body）：
//!   struct "<BIBHH"
//!   偏移 0: B (1字节) — head_flag (MAC=0x1C, 标准=0x0C)
//!   偏移 1: I (4字节) — customize（通常为 0）
//!   偏移 5: B (1字节) — version（通常为 1）
//!   偏移 6: H (2字节) — zipsize（body 长度）
//!   偏移 8: H (2字节) — unzipsize（同 zipsize，MAC 不压缩请求）
//!
//! MAC 响应复用标准 16 字节帧头（`<IIIHH`），直接使用 `frame.rs` 的
//! `parse_header` / `decompress_body`。

/// MAC 请求头长度（字节）。
pub const MAC_HEADER_FMT_SIZE: usize = 10;
/// MAC 帧头标识。
pub const MAC_HEAD_FLAG: u8 = 0x1C;
/// MAC 定制字段（通常为 0）。
pub const MAC_CUSTOMIZE: u32 = 0;
/// MAC 协议版本。
pub const MAC_VERSION: u8 = 1;

/// MAC 帧头中 zipsize / unzipsize 字段能表示的最大长度。
pub const MAC_MAX_INNER_LEN: usize = u16::MAX as usize;

/// 构建 MAC 协议请求帧：10 字节头 + 2 字节 msg_id + body。
///
/// `body` 不含 msg_id 前缀；长度与 msg_id 一起计入 zipsize / unzipsize。
///
/// 帧头的长度字段只有 16 位，因此 `body` 超过
/// [`MAC_MAX_INNER_LEN`] - 2 时会被截断（参考实现直接抛 struct.error）。
/// 常见的大请求（如批量报价）应在命令层先做数量校验。
pub fn build_mac_request(msg_id: u16, body: &[u8], head_flag: u8) -> Vec<u8> {
    let body = if body.len() + 2 > MAC_MAX_INNER_LEN {
        &body[..MAC_MAX_INNER_LEN - 2]
    } else {
        body
    };
    let inner_len = (2 + body.len()) as u16;
    let mut out = Vec::with_capacity(MAC_HEADER_FMT_SIZE + 2 + body.len());
    out.push(head_flag);
    out.extend_from_slice(&MAC_CUSTOMIZE.to_le_bytes());
    out.push(MAC_VERSION);
    out.extend_from_slice(&inner_len.to_le_bytes());
    out.extend_from_slice(&inner_len.to_le_bytes());
    out.extend_from_slice(&msg_id.to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// 使用默认 head_flag（0x1C）构建 MAC 请求帧。
pub fn build_mac_request_default(msg_id: u16, body: &[u8]) -> Vec<u8> {
    build_mac_request(msg_id, body, MAC_HEAD_FLAG)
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
    fn header_layout_matches_reference() {
        let frame = build_mac_request_default(0x122B, &[1, 2, 3]);
        assert_eq!(frame, hex_bytes("1c0000000001050005002b12010203"));
        assert_eq!(frame[0], MAC_HEAD_FLAG);
        assert_eq!(frame[5], MAC_VERSION);
        assert_eq!(
            u32::from_le_bytes([frame[1], frame[2], frame[3], frame[4]]),
            MAC_CUSTOMIZE
        );
        assert_eq!(u16::from_le_bytes([frame[6], frame[7]]), 5);
        assert_eq!(u16::from_le_bytes([frame[8], frame[9]]), 5);
        assert_eq!(u16::from_le_bytes([frame[10], frame[11]]), 0x122B);
    }

    #[test]
    fn custom_head_flag_is_used() {
        let frame = build_mac_request(0x1218, &[0u8; 4], 1);
        assert_eq!(frame[0], 1);
        assert_eq!(u16::from_le_bytes([frame[8], frame[9]]), 6);
    }

    #[test]
    fn empty_body_still_carries_msg_id() {
        let frame = build_mac_request_default(0x1231, &[]);
        assert_eq!(frame.len(), MAC_HEADER_FMT_SIZE + 2);
        assert_eq!(u16::from_le_bytes([frame[6], frame[7]]), 2);
    }
}
