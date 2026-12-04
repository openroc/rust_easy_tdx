use crate::codec::volume::decode_volume;
use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::stats::HistoricalFundFlow;

use super::base::Command;

/// 资金流向对应的 K 线类别。
const CATEGORY_HISTORY_FUND_FLOW: u16 = 22;

/// 获取历史日线资金流向序列。
///
/// 请求包与 K 线完全一致，仅类别为 22。
#[derive(Debug, Clone)]
pub struct GetHistoryFundFlowCmd {
    pub market: Market,
    pub code: String,
    pub start: u16,
    pub count: u16,
}

impl GetHistoryFundFlowCmd {
    pub fn new(market: Market, code: impl Into<String>, start: u16, count: u16) -> Self {
        Self {
            market,
            code: code.into(),
            start,
            count,
        }
    }
}

impl Command for GetHistoryFundFlowCmd {
    type Response = Vec<HistoricalFundFlow>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(38);
        body.extend_from_slice(&0x010Cu16.to_le_bytes());
        body.extend_from_slice(&0x01016408u32.to_le_bytes());
        body.extend_from_slice(&0x001Cu16.to_le_bytes());
        body.extend_from_slice(&0x001Cu16.to_le_bytes());
        body.extend_from_slice(&0x052Du16.to_le_bytes());
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&CATEGORY_HISTORY_FUND_FLOW.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 响应格式：9 字节头 + 2 字节数量 + 每条记录 36 字节。
        if body.len() < 11 {
            return Ok(Vec::new());
        }

        let num = read_u16(body, 9)?;
        let mut pos = 11usize;
        let mut results = Vec::with_capacity(num as usize);

        for _ in 0..num {
            if body.len() < pos + 36 {
                break;
            }

            let raw_date = read_u32(body, pos)?;
            let year = (raw_date / 10000) as i32;
            let month = (raw_date / 100) % 100;
            let day = raw_date % 100;

            let word = |i: usize| read_u32(body, pos + 4 * i);

            results.push(HistoricalFundFlow {
                year,
                month,
                day,
                super_in: decode_volume(word(1)?),
                large_in: decode_volume(word(2)?),
                medium_in: decode_volume(word(3)?),
                small_in: decode_volume(word(4)?),
                super_out: decode_volume(word(5)?),
                large_out: decode_volume(word(6)?),
                medium_out: decode_volume(word(7)?),
                small_out: decode_volume(word(8)?),
            });
            pos += 36;
        }

        Ok(results)
    }
}

fn read_u16(body: &[u8], pos: usize) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode("fund_flow: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("fund_flow: 数据不足".into()))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(body: &[u8], pos: usize) -> Result<u32> {
    let bytes: [u8; 4] = body
        .get(pos..pos + 4)
        .ok_or_else(|| TdxError::Decode("fund_flow: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("fund_flow: 数据不足".into()))?;
    Ok(u32::from_le_bytes(bytes))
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
    fn request_bytes_match_kline_layout() {
        let cmd = GetHistoryFundFlowCmd::new(Market::Sh, "600000", 0, 10);
        let req = cmd.build_request();
        assert_eq!(req.len(), 38);
        assert_eq!(
            req,
            hex_bytes(
                "0c01086401011c001c002d0501003630303030301600010000000a0000000000000000000000"
            )
        );
    }

    #[test]
    fn parse_synthetic_record() {
        // 9 字节头 + 条数 + 1 条记录（日期 20240102 + 8 个自定义浮点）。
        let mut body = vec![0u8; 9];
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&20240102u32.to_le_bytes());
        for _ in 0..8 {
            body.extend_from_slice(&0u32.to_le_bytes());
        }

        let cmd = GetHistoryFundFlowCmd::new(Market::Sh, "600000", 0, 10);
        let flows = cmd.parse_response(&body).unwrap();
        assert_eq!(flows.len(), 1);
        assert_eq!((flows[0].year, flows[0].month, flows[0].day), (2024, 1, 2));
        assert_eq!(flows[0].super_in, 0.0);
    }

    #[test]
    fn short_body_is_empty() {
        let cmd = GetHistoryFundFlowCmd::new(Market::Sh, "600000", 0, 10);
        assert!(cmd.parse_response(&[0u8; 4]).unwrap().is_empty());
    }
}
