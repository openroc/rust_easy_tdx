use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::finance::CompanyInfoCategory;

use super::base::Command;

const CATEGORY_HEADER: [u8; 12] = [
    0x0C, 0x0F, 0x10, 0x9B, 0x00, 0x01, 0x0E, 0x00, 0x0E, 0x00, 0xCF, 0x02,
];

const CONTENT_HEADER: [u8; 12] = [
    0x0C, 0x07, 0x10, 0x9C, 0x00, 0x01, 0x68, 0x00, 0x68, 0x00, 0xD0, 0x02,
];

/// 公司信息目录单条记录长度：64 字节名称 + 80 字节文件名 + 4 字节偏移 + 4 字节长度。
const RECORD_SIZE: usize = 152;

/// 获取公司信息文件目录（文件名列表 + 每段偏移/长度）。
#[derive(Debug, Clone)]
pub struct GetCompanyInfoCategoryCmd {
    pub market: Market,
    pub code: String,
}

impl GetCompanyInfoCategoryCmd {
    pub fn new(market: Market, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for GetCompanyInfoCategoryCmd {
    type Response = Vec<CompanyInfoCategory>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(24);
        body.extend_from_slice(&CATEGORY_HEADER);
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&0u32.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let num = read_u16(body, 0)?;
        let mut pos = 2usize;
        let mut results = Vec::with_capacity(num as usize);

        for _ in 0..num {
            let raw = body
                .get(pos..pos + RECORD_SIZE)
                .ok_or_else(|| TdxError::Decode("company_info_category record: 数据不足".into()))?;
            pos += RECORD_SIZE;

            let name = decode_gbk(&raw[0..64]);
            let filename = decode_gbk(&raw[64..144]);
            let start = u32::from_le_bytes([raw[144], raw[145], raw[146], raw[147]]);
            let length = u32::from_le_bytes([raw[148], raw[149], raw[150], raw[151]]);

            results.push(CompanyInfoCategory {
                name,
                filename,
                start,
                length,
            });
        }

        Ok(results)
    }
}

/// 按文件名、偏移、长度读取公司信息文本（GBK 编码）。
#[derive(Debug, Clone)]
pub struct GetCompanyInfoContentCmd {
    pub market: Market,
    pub code: String,
    pub filename: String,
    pub offset: u32,
    pub length: u32,
}

impl GetCompanyInfoContentCmd {
    pub fn new(
        market: Market,
        code: impl Into<String>,
        filename: impl Into<String>,
        offset: u32,
        length: u32,
    ) -> Self {
        Self {
            market,
            code: code.into(),
            filename: filename.into(),
            offset,
            length,
        }
    }
}

impl Command for GetCompanyInfoContentCmd {
    type Response = String;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(114);
        body.extend_from_slice(&CONTENT_HEADER);
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&0u16.to_le_bytes());

        // 文件名按 GBK 编码后补零至 80 字节。
        let encoded = crate::codec::gbk::encode_gbk(&self.filename);
        let mut fname = [0u8; 80];
        let len = encoded.len().min(80);
        fname[..len].copy_from_slice(&encoded[..len]);
        body.extend_from_slice(&fname);

        body.extend_from_slice(&self.offset.to_le_bytes());
        body.extend_from_slice(&self.length.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body
    }

    /// 文件名无法用 GBK 编码时提前报错（与参考实现 `encode("gbk")` 抛错一致）。
    fn validate(&self) -> Result<()> {
        if crate::codec::gbk::encode_gbk_checked(&self.filename).is_none() {
            return Err(TdxError::Decode(format!(
                "公司信息文件名无法用 GBK 编码: {}",
                self.filename
            )));
        }
        Ok(())
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 前 12 字节：10 字节未知 + 2 字节长度。
        if body.len() < 12 {
            return Err(TdxError::Decode("company_info_content body 过短".into()));
        }
        let length = u16::from_le_bytes([body[10], body[11]]) as usize;
        let content = body
            .get(12..12 + length)
            .ok_or_else(|| TdxError::Decode("company_info_content body: 数据不足".into()))?;

        // 与参考实现一致：`content.decode("gbk", errors="replace")`。
        // 不能直接用 encoding_rs 的 GBK 解码器：它会把 CPython 视为非法的
        // 双字节序列解成私用区字符，而参考实现会替换成 U+FFFD。
        Ok(crate::codec::gbk::decode_gbk(content))
    }
}

/// 按 Python 的写法解码：先在第一个 NUL 处截断，再按 GBK 解码
/// （非法字节替换成 `U+FFFD`）。
fn decode_gbk(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    crate::codec::gbk::decode_gbk(&bytes[..end])
}

fn read_u16(body: &[u8], pos: usize) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode("company_info_category: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("company_info_category: 数据不足".into()))?;
    Ok(u16::from_le_bytes(bytes))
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

    const CATEGORY_HEX: &str = include_str!("../../../../tests/fixtures/company_info_category.hex");
    const CONTENT_HEX: &str = include_str!("../../../../tests/fixtures/company_info_content.hex");

    #[test]
    fn parse_category_fixture() {
        let cmd = GetCompanyInfoCategoryCmd::new(Market::Sh, "600000");
        let records = cmd.parse_response(&hex_bytes(CATEGORY_HEX)).unwrap();
        assert_eq!(records.len(), 16);

        let r0 = &records[0];
        assert_eq!(r0.filename, "600000.txt");
        assert_eq!(r0.start, 0);
        assert_eq!(r0.length, 11426);
    }

    #[test]
    fn parse_content_fixture() {
        let cmd = GetCompanyInfoContentCmd::new(Market::Sh, "600000", "600000.txt", 0, 8070);
        let text = cmd.parse_response(&hex_bytes(CONTENT_HEX)).unwrap();
        assert!(text.starts_with("☆最新提示☆ ◇600000 浦发银行 更新日期："));
        assert!(text.len() >= 100);
    }

    #[test]
    fn content_replaces_unmapped_gbk_pairs() {
        // 0xA1 0x40 在 CPython 的 gbk 编解码器里是未映射序列：
        // 参考实现解成 U+FFFD，而 WHATWG 解码器会解成私用区字符。
        let mut body = vec![0u8; 12];
        let payload = [0xA1u8, 0x40, 0x61u8, 0x62u8];
        body[10..12].copy_from_slice(&(payload.len() as u16).to_le_bytes());
        body.extend_from_slice(&payload);

        let cmd = GetCompanyInfoContentCmd::new(Market::Sh, "600000", "600000.txt", 0, 4);
        let text = cmd.parse_response(&body).unwrap();
        assert_eq!(text, "\u{FFFD}@ab");
    }

    #[test]
    fn request_bytes() {
        let cat = GetCompanyInfoCategoryCmd::new(Market::Sh, "600000");
        assert_eq!(
            cat.build_request(),
            hex_bytes("0c0f109b00010e000e00cf02010036303030303000000000")
        );

        let content = GetCompanyInfoContentCmd::new(Market::Sh, "600000", "600000.txt", 100, 50);
        let mut expected = hex_bytes("0c07109c000168006800d00201003630303030300000");
        expected.extend_from_slice(b"600000.txt");
        expected.extend_from_slice(&[0u8; 70]);
        expected.extend_from_slice(&100u32.to_le_bytes());
        expected.extend_from_slice(&50u32.to_le_bytes());
        expected.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(content.build_request(), expected);
    }

    #[test]
    fn validate_rejects_filename_that_is_not_gbk_encodable() {
        // U+20AC（欧元符号）不在 GBK 码表内。
        let cmd = GetCompanyInfoContentCmd::new(Market::Sh, "600000", "a\u{20AC}.txt", 0, 10);
        assert!(cmd.validate().is_err());
        let ok = GetCompanyInfoContentCmd::new(Market::Sh, "600000", "600000.txt", 0, 10);
        assert!(ok.validate().is_ok());
    }

    #[test]
    fn truncated_is_error() {
        let cmd = GetCompanyInfoCategoryCmd::new(Market::Sh, "600000");
        assert!(cmd.parse_response(&[0x01]).is_err());

        let content = GetCompanyInfoContentCmd::new(Market::Sh, "600000", "600000.txt", 0, 10);
        assert!(content.parse_response(&[0u8; 5]).is_err());
    }
}
