use crate::codec::datetime::get_time;
use crate::codec::price::get_price;
use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::timeseries::TransactionRecord;

use super::base::Command;

const TRANSACTION_HEADER: [u8; 12] = [
    0x0C, 0x17, 0x08, 0x01, 0x01, 0x01, 0x0E, 0x00, 0x0E, 0x00, 0xC5, 0x0F,
];

const HISTORY_HEADER: [u8; 12] = [
    0x0C, 0x01, 0x30, 0x01, 0x00, 0x01, 0x12, 0x00, 0x12, 0x00, 0xB5, 0x0F,
];

/// 获取当日逐笔成交（分页，每次最多 800 条）。
#[derive(Debug, Clone)]
pub struct GetTransactionDataCmd {
    pub market: Market,
    pub code: String,
    pub start: u16,
    pub count: u16,
}

impl GetTransactionDataCmd {
    pub fn new(market: Market, code: impl Into<String>, start: u16, count: u16) -> Self {
        Self {
            market,
            code: code.into(),
            start,
            count,
        }
    }
}

impl Command for GetTransactionDataCmd {
    type Response = Vec<TransactionRecord>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(24);
        body.extend_from_slice(&TRANSACTION_HEADER);
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        parse_transaction_body(body, true)
    }
}

/// 获取历史某日逐笔成交（date 格式 YYYYMMDD，分页）。
#[derive(Debug, Clone)]
pub struct GetHistoryTransactionDataCmd {
    pub market: Market,
    pub code: String,
    pub date: u32,
    pub start: u16,
    pub count: u16,
}

impl GetHistoryTransactionDataCmd {
    pub fn new(market: Market, code: impl Into<String>, date: u32, start: u16, count: u16) -> Self {
        Self {
            market,
            code: code.into(),
            date,
            start,
            count,
        }
    }
}

impl Command for GetHistoryTransactionDataCmd {
    type Response = Vec<TransactionRecord>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(27);
        body.extend_from_slice(&HISTORY_HEADER);
        body.extend_from_slice(&self.date.to_le_bytes());
        body.extend_from_slice(&(self.market as u16).to_le_bytes());

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);

        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        parse_transaction_body(body, false)
    }
}

/// `with_num_orders` 为真时解析当日逐笔（多一个“成交笔数”字段）。
fn parse_transaction_body(body: &[u8], with_num_orders: bool) -> Result<Vec<TransactionRecord>> {
    let num = read_u16(body, 0)?;
    let mut pos = if with_num_orders { 2 } else { 6 };
    let mut last_price = 0i64;
    let mut records = Vec::with_capacity(num as usize);

    for _ in 0..num {
        let (hour, minute, next) = get_time(body, pos)?;
        let (price_diff, next) = get_price(body, next)?;
        let (vol, next) = get_price(body, next)?;
        let (buyorsell, next) = if with_num_orders {
            // 跳过“成交笔数”字段
            let (_, next) = get_price(body, next)?;
            let (buyorsell, next) = get_price(body, next)?;
            (buyorsell, next)
        } else {
            get_price(body, next)?
        };
        let (unknown_last, next) = get_price(body, next)?;
        pos = next;

        last_price += price_diff;
        records.push(TransactionRecord {
            hour,
            minute,
            price: last_price as f64 / 100.0,
            vol,
            buyorsell,
            unknown_last,
        });
    }

    Ok(records)
}

fn read_u16(body: &[u8], pos: usize) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode("transaction: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("transaction: 数据不足".into()))?;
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

    const TXN_HEX: &str = include_str!("../../../../tests/fixtures/transaction.hex");
    const HIST_TXN_HEX: &str = include_str!("../../../../tests/fixtures/history_transaction.hex");

    #[test]
    fn parse_transaction_fixture() {
        let cmd = GetTransactionDataCmd::new(Market::Sh, "600000", 0, 10);
        let records = cmd.parse_response(&hex_bytes(TXN_HEX)).unwrap();
        assert_eq!(records.len(), 10);

        let r0 = &records[0];
        assert_eq!((r0.hour, r0.minute), (14, 59));
        assert!((r0.price - 9.9).abs() < 0.01);
        assert_eq!(r0.vol, 0);
    }

    #[test]
    fn parse_history_transaction_fixture() {
        let cmd = GetHistoryTransactionDataCmd::new(Market::Sh, "600000", 20250108, 0, 10);
        let records = cmd.parse_response(&hex_bytes(HIST_TXN_HEX)).unwrap();
        assert_eq!(records.len(), 10);

        let r0 = &records[0];
        assert_eq!((r0.hour, r0.minute), (14, 56));
        assert!((r0.price - 10.3).abs() < 0.01);
        assert_eq!(r0.vol, 50);
    }

    #[test]
    fn request_bytes() {
        let txn = GetTransactionDataCmd::new(Market::Sh, "600000", 0, 10);
        assert_eq!(
            txn.build_request(),
            hex_bytes("0c17080101010e000e00c50f010036303030303000000a00")
        );

        let hist = GetHistoryTransactionDataCmd::new(Market::Sh, "600000", 20250108, 0, 10);
        assert_eq!(
            hist.build_request(),
            hex_bytes("0c013001000112001200b50ffcfd3401010036303030303000000a00")
        );
    }

    #[test]
    fn truncated_is_error() {
        let cmd = GetTransactionDataCmd::new(Market::Sh, "600000", 0, 10);
        assert!(cmd.parse_response(&[0x01]).is_err());
    }
}
