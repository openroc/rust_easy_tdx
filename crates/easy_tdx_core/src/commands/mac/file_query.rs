//! 文件查询与下载命令（0x1215 / 0x1217）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::FileMeta;

use super::{encode_gbk, pad_nul, read_u32};

const FILELIST_MSG_ID: u16 = 0x1215;
const FILEDL_MSG_ID: u16 = 0x1217;

const FILENAME_LEN: usize = 70;
const FILENAME_PAD: usize = 30;

/// 查询远程文件元信息（大小、哈希等）。
#[derive(Debug, Clone)]
pub struct FileListCmd {
    pub filename: String,
    pub offset: u32,
}

impl FileListCmd {
    pub fn new(filename: impl Into<String>, offset: u32) -> Self {
        Self {
            filename: filename.into(),
            offset,
        }
    }
}

impl Command for FileListCmd {
    type Response = FileMeta;

    fn build_request(&self) -> Vec<u8> {
        let padded = pad_nul(encode_gbk(&self.filename), FILENAME_LEN);
        let mut body = Vec::with_capacity(4 + FILENAME_LEN + FILENAME_PAD);
        body.extend_from_slice(&self.offset.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&[0u8; FILENAME_PAD]);
        build_mac_request_default(FILELIST_MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let offset = read_u32(body, 0, "FileListCmd meta")?;
        let size = read_u32(body, 4, "FileListCmd meta")?;
        let flag = *body
            .get(8)
            .ok_or_else(|| crate::error::TdxError::Decode("FileListCmd: 数据不足".to_string()))?
            as i8;
        let raw_hash = body
            .get(9..41)
            .ok_or_else(|| crate::error::TdxError::Decode("FileListCmd: 数据不足".to_string()))?;
        let hash = super::decode_ascii_replace(raw_hash)
            .trim_end_matches('\0')
            .to_string();
        Ok(FileMeta {
            offset,
            size,
            flag,
            hash,
        })
    }
}

/// 分段下载远程文件内容。
#[derive(Debug, Clone)]
pub struct FileDownloadCmd {
    pub filename: String,
    pub index: u32,
    pub offset: u32,
    pub size: u32,
}

impl FileDownloadCmd {
    pub fn new(filename: impl Into<String>, index: u32, offset: u32, size: u32) -> Self {
        Self {
            filename: filename.into(),
            index,
            offset,
            size,
        }
    }
}

impl Command for FileDownloadCmd {
    type Response = Vec<u8>;

    fn build_request(&self) -> Vec<u8> {
        let padded = pad_nul(encode_gbk(&self.filename), FILENAME_LEN);
        let mut body = Vec::with_capacity(12 + FILENAME_LEN + FILENAME_PAD);
        body.extend_from_slice(&self.index.to_le_bytes());
        body.extend_from_slice(&self.offset.to_le_bytes());
        body.extend_from_slice(&self.size.to_le_bytes());
        body.extend_from_slice(&padded);
        body.extend_from_slice(&[0u8; FILENAME_PAD]);
        build_mac_request_default(FILEDL_MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 8 {
            return Ok(Vec::new());
        }
        Ok(body[8..].to_vec())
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
    fn file_list_request_matches_reference() {
        let cmd = FileListCmd::new("test.dat", 0);
        let expected = hex_bytes(
            "1c00000000016a006a00151200000000746573742e6461740000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        );
        assert_eq!(cmd.build_request(), expected);
    }

    #[test]
    fn file_download_request_matches_reference() {
        let cmd = FileDownloadCmd::new("test.dat", 1, 0, 30000);
        let expected = hex_bytes(
            "1c0000000001720072001712010000000000000030750000746573742e6461740000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        );
        assert_eq!(cmd.build_request(), expected);
    }

    #[test]
    fn parse_file_meta() {
        let cmd = FileListCmd::new("test.dat", 0);
        let mut body = Vec::new();
        body.extend_from_slice(&16u32.to_le_bytes());
        body.extend_from_slice(&4096u32.to_le_bytes());
        body.push(1);
        let mut hash = vec![0u8; 32];
        hash[..8].copy_from_slice(b"deadbeef");
        body.extend_from_slice(&hash);
        let meta = cmd.parse_response(&body).unwrap();
        assert_eq!(meta.offset, 16);
        assert_eq!(meta.size, 4096);
        assert_eq!(meta.flag, 1);
        assert_eq!(meta.hash, "deadbeef");
    }

    #[test]
    fn parse_download_payload_skips_header() {
        let cmd = FileDownloadCmd::new("test.dat", 1, 0, 30000);
        let mut body = vec![0u8; 8];
        body.extend_from_slice(b"payload");
        assert_eq!(cmd.parse_response(&body).unwrap(), b"payload".to_vec());
        assert!(cmd.parse_response(&[0u8; 4]).unwrap().is_empty());
    }
}
