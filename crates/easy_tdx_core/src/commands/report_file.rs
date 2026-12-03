use crate::error::Result;

use super::base::Command;
use super::block_info::{build_chunk_request, parse_chunk};

/// 分段获取服务器上的报表或基础信息文件（如 `base_info.zip`、`gpcw.txt`）。
///
/// 报文格式与板块文件分片一致。
#[derive(Debug, Clone)]
pub struct GetReportFileCmd {
    pub filename: String,
    pub start: u32,
    pub length: u32,
}

impl GetReportFileCmd {
    pub fn new(filename: impl Into<String>, start: u32, length: u32) -> Self {
        Self {
            filename: filename.into(),
            start,
            length,
        }
    }
}

impl Command for GetReportFileCmd {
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
    fn request_bytes_match_block_chunk() {
        let cmd = GetReportFileCmd::new("base_info.zip", 0, 30000);
        let req = cmd.build_request();
        assert_eq!(req.len(), 120);
        assert!(req.starts_with(&hex_bytes("0c37186a00016e006e00b906")));
        assert_eq!(&req[12..16], &0u32.to_le_bytes());
        assert_eq!(&req[16..20], &30000u32.to_le_bytes());
        assert_eq!(&req[20..33], b"base_info.zip");
    }

    #[test]
    fn parse_strips_header() {
        let cmd = GetReportFileCmd::new("base_info.zip", 0, 4);
        assert_eq!(cmd.parse_response(&[0, 0, 0, 0, 9, 8]).unwrap(), vec![9, 8]);
        assert!(cmd.parse_response(&[0]).unwrap().is_empty());
    }
}
