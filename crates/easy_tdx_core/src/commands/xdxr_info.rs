use crate::codec::datetime::get_datetime;
use crate::codec::volume::decode_volume;
use crate::error::{Result, TdxError};
use crate::models::enums::{KlineCategory, Market};
use crate::models::finance::{xdxr_category_name, XdxrRecord};

use super::base::Command;

const HEADER: [u8; 14] = [
    0x0C, 0x1F, 0x18, 0x76, 0x00, 0x01, 0x0B, 0x00, 0x0B, 0x00, 0x0F, 0x00, 0x01, 0x00,
];

/// 获取除权除息历史记录。
#[derive(Debug, Clone)]
pub struct GetXdxrInfoCmd {
    pub market: Market,
    pub code: String,
}

impl GetXdxrInfoCmd {
    pub fn new(market: Market, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for GetXdxrInfoCmd {
    type Response = Vec<XdxrRecord>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(21);
        body.extend_from_slice(&HEADER);
        body.push(self.market as u8);

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 11 {
            return Err(TdxError::Decode("xdxr_info body 过短".into()));
        }

        // 跳过 9 字节（market + code + 未知）
        let num = read_u16(body, 9)?;
        let mut pos = 11usize;
        let mut records = Vec::with_capacity(num as usize);

        for _ in 0..num {
            let market_b = *body
                .get(pos)
                .ok_or_else(|| TdxError::Decode("xdxr_info record: 数据不足".into()))?;
            pos += 1;
            let code_bytes = body
                .get(pos..pos + 6)
                .ok_or_else(|| TdxError::Decode("xdxr_info record: 数据不足".into()))?;
            pos += 6;
            let code = String::from_utf8_lossy(code_bytes)
                .trim_end_matches('\0')
                .to_string();
            // 1 字节未知
            pos += 1;

            let (year, month, day, _hour, _min, next) =
                get_datetime(KlineCategory::Year, body, pos)?;
            pos = next;

            let category = *body
                .get(pos)
                .ok_or_else(|| TdxError::Decode("xdxr_info record: 数据不足".into()))?;
            pos += 1;

            let chunk = body
                .get(pos..pos + 16)
                .ok_or_else(|| TdxError::Decode("xdxr_info record: 数据不足".into()))?;
            pos += 16;

            let market = Market::from_u8(market_b)
                .ok_or_else(|| TdxError::Decode(format!("xdxr_info 非法 market 值: {market_b}")))?;

            let mut rec = XdxrRecord {
                market,
                code,
                year,
                month,
                day,
                category,
                name: xdxr_category_name(category),
                fenhong: None,
                peigujia: None,
                songzhuangu: None,
                peigu: None,
                suogu: None,
                xingquanjia: None,
                fenshu: None,
                panqian_liutong: None,
                panhou_liutong: None,
                qian_zongguben: None,
                hou_zongguben: None,
            };

            match category {
                1 => {
                    rec.fenhong = Some(read_f32(chunk, 0) as f64 / 10.0);
                    rec.peigujia = Some(read_f32(chunk, 4) as f64);
                    rec.songzhuangu = Some(read_f32(chunk, 8) as f64 / 10.0);
                    rec.peigu = Some(read_f32(chunk, 12) as f64 / 10.0);
                }
                11 | 12 => {
                    rec.suogu = Some(read_f32(chunk, 8));
                }
                13 | 14 => {
                    rec.xingquanjia = Some(read_f32(chunk, 0));
                    rec.fenshu = Some(read_f32(chunk, 8));
                }
                _ => {
                    rec.panqian_liutong = Some(decode_volume(read_u32(chunk, 0)));
                    rec.qian_zongguben = Some(decode_volume(read_u32(chunk, 4)));
                    rec.panhou_liutong = Some(decode_volume(read_u32(chunk, 8)));
                    rec.hou_zongguben = Some(decode_volume(read_u32(chunk, 12)));
                }
            }

            records.push(rec);
        }

        Ok(records)
    }
}

fn read_u16(body: &[u8], pos: usize) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode("xdxr_info: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("xdxr_info: 数据不足".into()))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(chunk: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        chunk[offset],
        chunk[offset + 1],
        chunk[offset + 2],
        chunk[offset + 3],
    ])
}

fn read_f32(chunk: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        chunk[offset],
        chunk[offset + 1],
        chunk[offset + 2],
        chunk[offset + 3],
    ])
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

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/xdxr_info.hex");

    #[test]
    fn parse_fixture() {
        let cmd = GetXdxrInfoCmd::new(Market::Sh, "600000");
        let records = cmd.parse_response(&hex_bytes(FIXTURE_HEX)).unwrap();
        assert_eq!(records.len(), 87);

        let r0 = &records[0];
        assert_eq!(r0.market, Market::Sh);
        assert_eq!(r0.code, "600000");
        assert_eq!((r0.year, r0.month, r0.day), (1999, 11, 10));
        assert_eq!(r0.category, 5);
        assert_eq!(r0.name, "股本变化");
        assert!(r0.panqian_liutong.is_some());
    }

    #[test]
    fn parse_category_1_normalizes_per_10_share_fields() {
        // 构造一条 category == 1（除权除息）记录。
        let mut body = vec![0u8; 9];
        body.extend_from_slice(&1u16.to_le_bytes());
        body.push(Market::Sh as u8);
        body.extend_from_slice(b"600000");
        body.push(0);
        body.extend_from_slice(&20240101u32.to_le_bytes());
        body.push(1);
        body.extend_from_slice(&2.0f32.to_le_bytes()); // fenhong 原值（每 10 股）
        body.extend_from_slice(&8.0f32.to_le_bytes()); // peigujia
        body.extend_from_slice(&5.0f32.to_le_bytes()); // songzhuangu 原值
        body.extend_from_slice(&3.0f32.to_le_bytes()); // peigu 原值

        let cmd = GetXdxrInfoCmd::new(Market::Sh, "600000");
        let records = cmd.parse_response(&body).unwrap();
        assert_eq!(records.len(), 1);

        let r = &records[0];
        assert_eq!((r.year, r.month, r.day), (2024, 1, 1));
        assert_eq!(r.category, 1);
        assert!((r.fenhong.unwrap() - 0.2).abs() < 1e-6);
        assert!((r.peigujia.unwrap() - 8.0).abs() < 1e-6);
        assert!((r.songzhuangu.unwrap() - 0.5).abs() < 1e-6);
        assert!((r.peigu.unwrap() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn request_bytes() {
        let cmd = GetXdxrInfoCmd::new(Market::Sh, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0c1f187600010b000b000f00010001363030303030")
        );
    }

    #[test]
    fn truncated_is_error() {
        let cmd = GetXdxrInfoCmd::new(Market::Sh, "600000");
        assert!(cmd.parse_response(&[0u8; 4]).is_err());
    }
}
