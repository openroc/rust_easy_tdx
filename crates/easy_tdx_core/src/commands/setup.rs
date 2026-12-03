pub const SETUP_CMD1: &[u8] = &hex_array::<13>("0c0218930001030003000d0001");
pub const SETUP_CMD2: &[u8] = &hex_array::<13>("0c0218940001030003000d0002");
/// 引擎版本上报报文。
///
/// 多数服务器收到该报文后会关闭 K 线/行情供数（响应体只剩 2 字节），
/// 因此默认不发送；需要时通过 `EASY_TDX_SETUP_CMD3=1` 启用。
pub const SETUP_CMD3: &[u8] = &hex_array::<42>(
    "0c031899000120002000db0fd5d0c9ccd6a4a8af0000008fc22540130000d500c9ccbdf0d7ea00000002",
);
/// 握手默认只发送 cmd1 + cmd2。
pub const SETUP_COMMANDS: [&[u8]; 2] = [SETUP_CMD1, SETUP_CMD2];

const fn hex_array<const N: usize>(s: &str) -> [u8; N] {
    let bytes = s.as_bytes();
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        let hi = hex_nibble(bytes[i * 2]);
        let lo = hex_nibble(bytes[i * 2 + 1]);
        out[i] = (hi << 4) | lo;
        i += 1;
    }
    out
}

const fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => panic!("invalid hex"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_commands_match_python() {
        assert_eq!(SETUP_CMD1.len(), 13);
        assert_eq!(SETUP_CMD2.len(), 13);
        assert_eq!(SETUP_CMD3.len(), 42);
        assert_eq!(&SETUP_CMD3[40..], &[0x00, 0x02]);
        // 默认握手只发 cmd1 + cmd2，cmd3 会导致部分服务器关闭行情供数。
        assert_eq!(SETUP_COMMANDS, [SETUP_CMD1, SETUP_CMD2]);
    }
}
