//! MAC EX 扩展行情登录命令（msg_id=0x2454）。

use crate::error::Result;

use super::super::base::Command;

/// 消息 ID。
const MSG_ID: u16 = 0x2454;
/// 帧头标志位。
const HEAD_FLAG: u8 = 0x01;

/// 80 字节 Login body，来自 opentdx 参考实现，已通过实际测试验证。
const LOGIN_BODY: [u8; 80] = [
    0xe5, 0xbb, 0x1c, 0x2f, 0xaf, 0xe5, 0x25, 0x94, 0x1f, 0x32, 0xc6, 0xe5, 0xd5, 0x3d, 0xfb, 0x41,
    0x5b, 0x73, 0x4c, 0xc9, 0xcd, 0xbf, 0x0a, 0xc9, 0x20, 0x21, 0xbf, 0xdd, 0x1e, 0xb0, 0x6d, 0x22,
    0xd0, 0x08, 0x88, 0x4c, 0x16, 0x11, 0xcb, 0x13, 0x78, 0xf6, 0xab, 0xd8, 0x24, 0xd8, 0x99, 0xd2,
    0x1f, 0x32, 0xc6, 0xe5, 0xd5, 0x3d, 0xfb, 0x41, 0x1f, 0x32, 0xc6, 0xe5, 0xd5, 0x3d, 0xfb, 0x41,
    0xa9, 0x32, 0x5a, 0xc9, 0x35, 0xdc, 0x08, 0x37, 0x33, 0x5a, 0x16, 0xe4, 0xce, 0x17, 0xc1, 0xbb,
];

/// MAC EX 扩展行情登录命令。
#[derive(Debug, Clone, Copy, Default)]
pub struct MacExLoginCmd;

impl Command for MacExLoginCmd {
    type Response = bool;

    fn build_request(&self) -> Vec<u8> {
        let inner_len = (2 + LOGIN_BODY.len()) as u16;
        let mut body = Vec::with_capacity(10 + 2 + LOGIN_BODY.len());
        // EX 协议帧头: head_flag(1B) + customize(4B) + version(1B) + zipsize(2B) + unzipsize(2B)
        body.push(HEAD_FLAG);
        body.extend_from_slice(&0u32.to_le_bytes());
        body.push(1);
        body.extend_from_slice(&inner_len.to_le_bytes());
        body.extend_from_slice(&inner_len.to_le_bytes());
        body.extend_from_slice(&MSG_ID.to_le_bytes());
        body.extend_from_slice(&LOGIN_BODY);
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // Login 响应 body 非空即视为成功
        Ok(body.len() >= 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn request_bytes() {
        assert_eq!(
            MacExLoginCmd.build_request(),
            hex_bytes(
                "010000000001520052005424e5bb1c2fafe525941f32c6e5d53dfb415b734cc9cdbf0ac9\
                 2021bfdd1eb06d22d008884c1611cb1378f6abd824d899d21f32c6e5d53dfb41\
                 1f32c6e5d53dfb41a9325ac935dc0837335a16e4ce17c1bb"
            )
        );
    }

    #[test]
    fn parse_response() {
        assert!(MacExLoginCmd.parse_response(&[0u8; 2]).unwrap());
        assert!(!MacExLoginCmd.parse_response(&[0u8; 1]).unwrap());
    }
}
