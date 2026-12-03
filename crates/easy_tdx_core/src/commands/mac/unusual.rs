//! 异动数据查询（0x1237）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacTime, UnusualItem};

use super::{decode_gbk_rstrip, read_u16, read_u8};

const MSG_ID: u16 = 0x1237;
/// 单条异动记录长度。
const RECORD_SIZE: usize = 32;

/// 查询异动数据。
#[derive(Debug, Clone)]
pub struct UnusualCmd {
    pub market: u16,
    pub start: u16,
    pub count: u16,
}

impl UnusualCmd {
    /// 构造命令；`count` 最大 600。
    pub fn new(market: u16, start: u16, count: u16) -> Self {
        Self {
            market,
            start,
            count: count.min(600),
        }
    }
}

/// 根据异动类型解析描述和数值（对应 Python `_describe_unusual`）。
fn describe_unusual(unusual_type: u8, data: &[u8]) -> (String, String) {
    if data.len() < 13 {
        return (String::new(), String::new());
    }
    let v1 = data[0];
    let v2 = f32::from_le_bytes([data[1], data[2], data[3], data[4]]);
    let v3 = f32::from_le_bytes([data[5], data[6], data[7], data[8]]);
    let v4 = u32::from_le_bytes([data[9], data[10], data[11], data[12]]);

    match unusual_type {
        0x03 => (
            format!("主力{}", if v1 == 0x00 { "买入" } else { "卖出" }),
            format!("{v2:.2}/{v3:.2}"),
        ),
        0x04 => ("加速拉升".to_string(), format!("{:.2}%", v2 * 100.0)),
        0x05 => ("加速下跌".to_string(), String::new()),
        0x06 => ("低位反弹".to_string(), format!("{:.2}%", v2 * 100.0)),
        0x07 => ("高位回落".to_string(), format!("{:.2}%", v2 * 100.0)),
        0x08 => ("撑杆跳高".to_string(), format!("{:.2}%", v2 * 100.0)),
        0x09 => ("平台跳水".to_string(), format!("{:.2}%", v2 * 100.0)),
        0x0A => (
            format!("单笔冲{}", if v2 < 0.0 { "跌" } else { "涨" }),
            format!("{:.2}%", v2 * 100.0),
        ),
        0x0B => {
            let direction = if v3 == 0.0 {
                "平"
            } else if v3 < 0.0 {
                "跌"
            } else {
                "涨"
            };
            let val = if v3 == 0.0 {
                format!("{v2:.1}倍")
            } else {
                format!("{v2:.1}倍{:.2}%", v3 * 100.0)
            };
            (format!("区间放量{direction}"), val)
        }
        0x0C => ("区间缩量".to_string(), String::new()),
        0x10 => ("大单托盘".to_string(), format!("{v4:.2}/{v3:.2}")),
        0x11 => ("大单压盘".to_string(), format!("{v2:.2}/{v3:.2}")),
        0x12 => ("大单锁盘".to_string(), String::new()),
        0x13 => ("竞价试买".to_string(), format!("{v2:.2}/{v3:.2}")),
        0x14 => {
            let direction = if v1 == 0x00 { "涨" } else { "跌" };
            let (sub_type, v2_alt, v3_alt) = if data.len() >= 10 {
                (
                    data[1],
                    f32::from_le_bytes([data[2], data[3], data[4], data[5]]),
                    f32::from_le_bytes([data[6], data[7], data[8], data[9]]),
                )
            } else {
                (0, 0.0f32, 0.0f32)
            };
            let desc = match sub_type {
                0x01 => format!("逼近{direction}停"),
                0x02 => format!("封{direction}停板"),
                0x04 => format!("封{direction}大减"),
                0x05 => format!("打开{direction}停"),
                _ => format!("涨跌停({direction})"),
            };
            (desc, format!("{v2_alt:.2}/{v3_alt:.2}"))
        }
        _ => (format!("异动类型{unusual_type:#04x}"), String::new()),
    }
}

impl Command for UnusualCmd {
    type Response = Vec<UnusualItem>;

    fn build_request(&self) -> Vec<u8> {
        // H:market, H:start, 2x padding, H:count, 2x padding, 5×H monitoring params
        let mut body = Vec::with_capacity(22);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&[0u8; 2]);
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&[0u8; 2]);
        for v in [1u16, 200, 30, 40, 50, 200] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        build_mac_request_default(MSG_ID, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        let count = read_u16(body, 0, "unusual count")?;

        let mut results = Vec::with_capacity(count as usize);
        for i in 0..count {
            let offset = 2 + i as usize * RECORD_SIZE;
            if offset + RECORD_SIZE > body.len() {
                break;
            }
            let market = read_u16(body, offset, "unusual record")?;
            let code_raw = body
                .get(offset + 2..offset + 8)
                .ok_or_else(|| crate::error::TdxError::Decode("unusual record: 数据不足".into()))?;
            let unusual_type = read_u8(body, offset + 9, "unusual record")?;
            let index = read_u16(body, offset + 11, "unusual record")?;

            let (desc, value) = describe_unusual(unusual_type, &body[offset + 15..offset + 28]);

            let hour = read_u8(body, offset + 29, "unusual time")? as u32;
            let minute_sec = read_u16(body, offset + 30, "unusual time")? as u32;

            results.push(UnusualItem {
                index,
                market,
                code: decode_gbk_rstrip(code_raw),
                name: String::new(), // 下面从文本区填充
                time: MacTime::new(hour, minute_sec / 100, minute_sec % 100),
                desc,
                value,
                unusual_type,
            });
        }

        // Text section: stock names in GBK, comma-separated
        let binary_length = 2 + count as usize * RECORD_SIZE;
        let text_bytes = body.get(binary_length..).unwrap_or(&[]);
        let text = super::decode_gbk_bytes(text_bytes, super::GbkErrorMode::Ignore)?;
        let text = text.trim_matches(',');
        let text_list: Vec<&str> = text.split(',').collect();

        let mut populated = Vec::with_capacity(results.len());
        for (i, item) in results.into_iter().enumerate() {
            let name = text_list.get(i).copied().unwrap_or("");
            populated.push(UnusualItem {
                index: item.index,
                market: item.market,
                code: item.code,
                name: name.to_string(),
                time: item.time,
                desc: item.desc,
                value: item.value,
                unusual_type: item.unusual_type,
            });
        }

        Ok(populated)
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
    fn request_bytes_match_reference() {
        let cmd = UnusualCmd::new(1, 0, 600);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("1c0000000001180018003712010000000000580200000100c8001e0028003200c800")
        );
    }

    #[test]
    fn count_is_capped_at_600() {
        assert_eq!(UnusualCmd::new(1, 0, 1000).count, 600);
    }

    fn synthetic_body() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&1u16.to_le_bytes()); // count
        let mut record = vec![0u8; RECORD_SIZE];
        record[0..2].copy_from_slice(&1u16.to_le_bytes()); // market
        record[2..8].copy_from_slice(b"600000");
        record[9] = 0x03; // unusual_type
        record[11..13].copy_from_slice(&42u16.to_le_bytes()); // index
                                                              // data[15..28]: v1, v2, v3, v4
        record[15] = 0x00; // v1 -> 主力买入
        record[16..20].copy_from_slice(&1.5f32.to_le_bytes()); // v2
        record[20..24].copy_from_slice(&2.5f32.to_le_bytes()); // v3
        record[24..28].copy_from_slice(&99u32.to_le_bytes()); // v4
        record[29] = 9; // hour
        record[30..32].copy_from_slice(&3030u16.to_le_bytes()); // minute_sec
        body.extend_from_slice(&record);
        // 文本区（GBK 编码的股票名）
        body.extend_from_slice(&[0xC6, 0xD6, 0xB7, 0xA2, 0xD2, 0xF8, 0xD0, 0xD0]);
        body
    }

    #[test]
    fn parse_synthetic_item() {
        let cmd = UnusualCmd::new(1, 0, 600);
        let items = cmd.parse_response(&synthetic_body()).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.market, 1);
        assert_eq!(it.code, "600000");
        assert_eq!(it.index, 42);
        assert_eq!(it.unusual_type, 0x03);
        assert_eq!(it.desc, "主力买入");
        assert_eq!(it.value, "1.50/2.50");
        assert_eq!(it.time, MacTime::new(9, 30, 30));
        assert_eq!(it.name, "浦发银行");
    }

    #[test]
    fn describe_variants() {
        assert_eq!(describe_unusual(0x05, &[0u8; 13]).0, "加速下跌");
        assert_eq!(describe_unusual(0x05, &[0u8; 13]).1, "");
        assert_eq!(describe_unusual(0x99, &[0u8; 13]).0, "异动类型0x99");
        let (desc, _) = describe_unusual(0x14, &[0x00, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(desc, "封涨停板");
    }
}
