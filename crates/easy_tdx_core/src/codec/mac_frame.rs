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
/// 帧头的长度字段只有 16 位，`body` 超过 [`MAC_MAX_INNER_LEN`] - 2 时放不下。
/// 这种情况属于调用方的编程错误（各命令的请求体长度都已在构造期校验），
/// 因此这里 **panic** 而不是静默截断——静默截断会发出一个长度自洽但内容
/// 已丢失的报文，服务端无法察觉，只会返回垃圾数据。
///
/// 需要把错误当作正常返回值处理的场景请用 [`try_build_mac_request`]。
pub fn build_mac_request(msg_id: u16, body: &[u8], head_flag: u8) -> Vec<u8> {
    match try_build_mac_request(msg_id, body, head_flag) {
        Ok(frame) => frame,
        Err(err) => panic!("{err}"),
    }
}

/// 构建 MAC 协议请求帧；请求体过长时返回错误。
///
/// 参考实现用 `struct.pack` 构造帧头，超长时抛 `struct.error`。
pub fn try_build_mac_request(
    msg_id: u16,
    body: &[u8],
    head_flag: u8,
) -> crate::error::Result<Vec<u8>> {
    if body.len() + 2 > MAC_MAX_INNER_LEN {
        return Err(crate::error::TdxError::InvalidArgument(format!(
            "MAC 请求体过长: {} 字节（帧头上限 {} 字节）",
            body.len() + 2,
            MAC_MAX_INNER_LEN
        )));
    }
    let inner_len = (2 + body.len()) as u16;
    let mut out = Vec::with_capacity(MAC_HEADER_FMT_SIZE + 2 + body.len());
    out.push(head_flag);
    out.extend_from_slice(&MAC_CUSTOMIZE.to_le_bytes());
    out.push(MAC_VERSION);
    out.extend_from_slice(&inner_len.to_le_bytes());
    out.extend_from_slice(&inner_len.to_le_bytes());
    out.extend_from_slice(&msg_id.to_le_bytes());
    out.extend_from_slice(body);
    Ok(out)
}

/// 使用默认 head_flag（0x1C）构建 MAC 请求帧。
pub fn build_mac_request_default(msg_id: u16, body: &[u8]) -> Vec<u8> {
    build_mac_request(msg_id, body, MAC_HEAD_FLAG)
}

/// 使用默认 head_flag（0x1C）构建 MAC 请求帧；请求体过长时返回错误。
pub fn try_build_mac_request_default(msg_id: u16, body: &[u8]) -> crate::error::Result<Vec<u8>> {
    try_build_mac_request(msg_id, body, MAC_HEAD_FLAG)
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

    #[test]
    fn oversized_body_is_rejected_instead_of_truncated() {
        // 参考实现用 struct.pack 构造帧头，超长时抛 struct.error；
        // 之前这里会静默截断，发出自洽但内容已丢失的报文。
        let body = vec![0u8; MAC_MAX_INNER_LEN];
        let err = try_build_mac_request_default(0x122B, &body).unwrap_err();
        assert!(err.to_string().contains("MAC 请求体过长"));

        // 刚好放得下的请求体仍然正常
        let ok_body = vec![0u8; MAC_MAX_INNER_LEN - 2];
        let frame = try_build_mac_request_default(0x122B, &ok_body).unwrap();
        assert_eq!(frame.len(), MAC_HEADER_FMT_SIZE + MAC_MAX_INNER_LEN);
    }

    #[test]
    #[should_panic(expected = "MAC 请求体过长")]
    fn oversized_body_panics_in_the_infallible_builder() {
        let body = vec![0u8; MAC_MAX_INNER_LEN];
        let _ = build_mac_request_default(0x122B, &body);
    }
}
