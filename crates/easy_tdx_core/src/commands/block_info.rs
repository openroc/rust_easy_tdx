use crate::error::{Result, TdxError};

use super::base::Command;

/// 板块文件元数据请求头（12 字节）。
const META_HEADER: [u8; 12] = [
    0x0C, 0x39, 0x18, 0x69, 0x00, 0x01, 0x2A, 0x00, 0x2A, 0x00, 0xC5, 0x02,
];

/// 文件分片请求头（12 字节），板块文件与报表文件共用。
pub(super) const CHUNK_HEADER: [u8; 12] = [
    0x0C, 0x37, 0x18, 0x6A, 0x00, 0x01, 0x6E, 0x00, 0x6E, 0x00, 0xB9, 0x06,
];

/// 构造文件分片请求（板块文件 / 报表文件通用）。
pub(super) fn build_chunk_request(filename: &str, start: u32, length: u32) -> Vec<u8> {
    let mut body = Vec::with_capacity(120);
    body.extend_from_slice(&CHUNK_HEADER);
    body.extend_from_slice(&start.to_le_bytes());
    body.extend_from_slice(&length.to_le_bytes());

    let mut name = [0u8; 100];
    let src = filename.as_bytes();
    let len = src.len().min(100);
    name[..len].copy_from_slice(&src[..len]);
    body.extend_from_slice(&name);
    body
}

/// 解析文件分片响应：前 4 字节为头，其余为文件内容。
pub(super) fn parse_chunk(body: &[u8]) -> Vec<u8> {
    if body.len() < 4 {
        return Vec::new();
    }
    body[4..].to_vec()
}

/// 板块文件元数据（大小与 MD5 哈希）。
#[derive(Debug, Clone, PartialEq)]
pub struct BlockInfoMeta {
    /// 文件大小（字节）
    pub size: u32,
    /// MD5 哈希（ASCII）
    pub hash: String,
}

/// 获取板块文件的元数据（大小与 MD5 哈希）。
#[derive(Debug, Clone)]
pub struct GetBlockInfoMetaCmd {
    pub filename: String,
}

impl GetBlockInfoMetaCmd {
    pub fn new(filename: impl Into<String>) -> Self {
        Self {
            filename: filename.into(),
        }
    }
}

impl Command for GetBlockInfoMetaCmd {
    type Response = BlockInfoMeta;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(52);
        body.extend_from_slice(&META_HEADER);

        let mut name = [0u8; 40];
        let src = self.filename.as_bytes();
        let len = src.len().min(40);
        name[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&name);
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 38 {
            return Err(TdxError::Decode(format!(
                "GetBlockInfoMeta 响应过短: {}",
                body.len()
            )));
        }

        let size = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
        // 与参考实现一致：严格 ASCII 解码（非法字节报错），并去掉两端的 NUL。
        let hash_bytes = &body[5..37];
        if let Some(bad) = hash_bytes.iter().position(|b| !b.is_ascii()) {
            return Err(TdxError::Decode(format!(
                "GetBlockInfoMeta hash 含非 ASCII 字节: 0x{:02X} (偏移 {bad})",
                hash_bytes[bad]
            )));
        }
        let hash = std::str::from_utf8(hash_bytes)
            .map_err(|e| TdxError::Decode(format!("GetBlockInfoMeta hash 解码失败: {e}")))?
            .trim_matches('\0')
            .to_string();

        Ok(BlockInfoMeta { size, hash })
    }
}

/// 分段获取板块文件二进制内容。
#[derive(Debug, Clone)]
pub struct GetBlockInfoCmd {
    pub filename: String,
    pub start: u32,
    pub length: u32,
}

impl GetBlockInfoCmd {
    pub fn new(filename: impl Into<String>, start: u32, length: u32) -> Self {
        Self {
            filename: filename.into(),
            start,
            length,
        }
    }
}

impl Command for GetBlockInfoCmd {
    type Response = Vec<u8>;

    fn build_request(&self) -> Vec<u8> {
        build_chunk_request(&self.filename, self.start, self.length)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        Ok(parse_chunk(body))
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
    fn meta_request_bytes() {
        let cmd = GetBlockInfoMetaCmd::new("block_zs.dat");
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "0c39186900012a002a00c502626c6f636b5f7a732e64617400000000000000000000000000000000000000000000000000000000"
            )
        );
    }

    #[test]
    fn chunk_request_bytes() {
        let cmd = GetBlockInfoCmd::new("block_zs.dat", 0, 30000);
        let req = cmd.build_request();
        assert_eq!(req.len(), 120);
        assert!(req.starts_with(&hex_bytes("0c37186a00016e006e00b906")));
        assert_eq!(&req[12..16], &0u32.to_le_bytes());
        assert_eq!(&req[16..20], &30000u32.to_le_bytes());
        assert_eq!(&req[20..30], b"block_zs.d");
    }

    #[test]
    fn parse_meta() {
        let mut body = vec![0u8; 38];
        body[0..4].copy_from_slice(&1234u32.to_le_bytes());
        body[5..37].copy_from_slice(b"0123456789abcdef0123456789abcdef");
        let cmd = GetBlockInfoMetaCmd::new("block_zs.dat");
        let meta = cmd.parse_response(&body).unwrap();
        assert_eq!(meta.size, 1234);
        assert_eq!(meta.hash, "0123456789abcdef0123456789abcdef");
    }

    #[test]
    fn parse_meta_strips_nul_on_both_ends() {
        let mut body = vec![0u8; 38];
        body[0..4].copy_from_slice(&7u32.to_le_bytes());
        body[5..37].copy_from_slice(b"\x00abcdef0123456789abcdef01234501\x00");
        let cmd = GetBlockInfoMetaCmd::new("block_zs.dat");
        let meta = cmd.parse_response(&body).unwrap();
        assert_eq!(meta.hash, "abcdef0123456789abcdef01234501");
    }

    #[test]
    fn parse_meta_rejects_non_ascii_hash() {
        let mut body = vec![0u8; 38];
        body[5..37].copy_from_slice(b"0123456789abcdef0123456789abcde\xff");
        let cmd = GetBlockInfoMetaCmd::new("block_zs.dat");
        assert!(cmd.parse_response(&body).is_err());
    }

    #[test]
    fn parse_chunk_strips_header() {
        let cmd = GetBlockInfoCmd::new("block_zs.dat", 0, 4);
        assert_eq!(
            cmd.parse_response(&[0, 0, 0, 0, 1, 2, 3, 4]).unwrap(),
            vec![1, 2, 3, 4]
        );
        assert!(cmd.parse_response(&[0, 1]).unwrap().is_empty());
    }
}
