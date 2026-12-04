use flate2::read::ZlibDecoder;
use std::io::Read;

use crate::error::{Result, TdxError};

pub const HEADER_SIZE: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub magic: u32,
    pub seq_id: u32,
    pub method: u32,
    pub zipsize: u16,
    pub unzipsize: u16,
}

fn read_u32_le(buf: &[u8], offset: usize, context: &str) -> Result<u32> {
    let bytes: [u8; 4] = buf
        .get(offset..offset + 4)
        .ok_or_else(|| TdxError::Decode(format!("{context}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{context}: 数据不足")))?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u16_le(buf: &[u8], offset: usize, context: &str) -> Result<u16> {
    let bytes: [u8; 2] = buf
        .get(offset..offset + 2)
        .ok_or_else(|| TdxError::Decode(format!("{context}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{context}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

pub fn parse_header(buf: &[u8]) -> Result<FrameHeader> {
    if buf.len() < HEADER_SIZE {
        return Err(TdxError::Decode(format!(
            "frame header: 需要 {HEADER_SIZE} 字节，实际 {} 字节",
            buf.len()
        )));
    }
    Ok(FrameHeader {
        magic: read_u32_le(buf, 0, "frame magic")?,
        seq_id: read_u32_le(buf, 4, "frame seq_id")?,
        method: read_u32_le(buf, 8, "frame method")?,
        zipsize: read_u16_le(buf, 12, "frame zipsize")?,
        unzipsize: read_u16_le(buf, 14, "frame unzipsize")?,
    })
}

pub fn decompress_body(header: FrameHeader, raw_body: &[u8]) -> Result<Vec<u8>> {
    if raw_body.len() != header.zipsize as usize {
        return Err(TdxError::Decode(format!(
            "frame body 长度不符: header={}, actual={}",
            header.zipsize,
            raw_body.len()
        )));
    }
    let body = if header.zipsize == header.unzipsize {
        raw_body.to_vec()
    } else {
        // 限制解压输出上限：unzipsize 是 u16（<= 64 KiB），但 zlib 的压缩比可达
        // 1000:1，若不限制则一个畸形响应就能把内存打满（解压炸弹）。
        // 多读 1 字节用于检测「实际解压长度超过声明值」的情况。
        let limit = header.unzipsize as u64 + 1;
        let mut decoder = ZlibDecoder::new(raw_body).take(limit);
        let mut out = Vec::with_capacity(header.unzipsize as usize);
        decoder
            .read_to_end(&mut out)
            .map_err(|e| TdxError::Decode(format!("frame body zlib 解压失败: {e}")))?;
        out
    };
    if body.len() != header.unzipsize as usize {
        return Err(TdxError::Decode(format!(
            "frame body 解压后长度不符: header={}, actual={}",
            header.unzipsize,
            body.len()
        )));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_uncompressed_header() {
        let mut buf = vec![0u8; HEADER_SIZE];
        buf[0..4].copy_from_slice(&7654321u32.to_le_bytes());
        buf[12..14].copy_from_slice(&42u16.to_le_bytes());
        buf[14..16].copy_from_slice(&42u16.to_le_bytes());
        let header = parse_header(&buf).unwrap();
        assert_eq!(header.magic, 7654321);
        assert_eq!(header.zipsize, 42);
        assert_eq!(header.unzipsize, 42);
        assert_eq!(decompress_body(header, &[7u8; 42]).unwrap().len(), 42);
    }

    #[test]
    fn reject_short_header() {
        assert!(parse_header(&[0u8; 15]).is_err());
    }

    #[test]
    fn oversized_decompression_is_rejected() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        // 构造一个「声明 16 字节、实际可解压出 4096 字节」的响应（解压炸弹）。
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&[7u8; 4096]).unwrap();
        let compressed = encoder.finish().unwrap();

        let header = FrameHeader {
            magic: 7654321,
            seq_id: 0,
            method: 0,
            zipsize: compressed.len() as u16,
            unzipsize: 16,
        };
        let err = decompress_body(header, &compressed).unwrap_err();
        assert!(matches!(err, TdxError::Decode(_)), "got {err:?}");
    }
}
