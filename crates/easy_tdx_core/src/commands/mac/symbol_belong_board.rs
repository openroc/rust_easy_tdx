//! 个股所属板块查询（0x1218 head=1）。

use serde_json::Value;

use crate::codec::mac_frame::build_mac_request;
use crate::commands::base::Command;
use crate::error::{Result, TdxError};
use crate::models::mac::BelongBoardInfo;

use super::{encode_gbk, pad_nul};

/// head=1 用于区分 symbol_belong_board 与 symbol_capital_flow (head=2)
const HEAD_FLAG: u8 = 1;
/// 响应头长度：H:market, 12s:query_info, 5x padding, 8s:ext = 27 字节。
const RESPONSE_HEADER_SIZE: usize = 27;

/// 查询个股所属板块。
#[derive(Debug, Clone)]
pub struct SymbolBelongBoardCmd {
    pub market: u16,
    pub code: String,
}

impl SymbolBelongBoardCmd {
    pub fn new(market: u16, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

/// Python `float(value)` 语义。
pub(crate) fn to_float(value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        Value::Bool(b) => f64::from(*b),
        _ => 0.0,
    }
}

/// Python `int(float(value))` 语义。
pub(crate) fn to_int(value: &Value) -> i64 {
    to_float(value).trunc() as i64
}

/// Python `str(value)` 语义。
pub(crate) fn to_py_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else {
                n.to_string()
            }
        }
        Value::Bool(b) => (if *b { "True" } else { "False" }).to_string(),
        Value::Null => "None".to_string(),
        other => other.to_string(),
    }
}

/// Python 真值语义。
fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

impl Command for SymbolBelongBoardCmd {
    type Response = Vec<BelongBoardInfo>;

    fn build_request(&self) -> Vec<u8> {
        // H:market, 8s:code padded, 16s:padding, 21s:"Stock_GLHQ"
        let mut body = Vec::with_capacity(47);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&pad_nul(encode_gbk(&self.code), 8));
        body.extend_from_slice(&[0u8; 16]);
        body.extend_from_slice(&pad_nul(b"Stock_GLHQ".to_vec(), 21));
        build_mac_request(0x1218, &body, HEAD_FLAG)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 响应头: H:market, 12s:query_info, 5x padding, 8s:ext = 27 bytes
        if body.len() < RESPONSE_HEADER_SIZE {
            return Ok(Vec::new());
        }

        let json_bytes = &body[RESPONSE_HEADER_SIZE..];
        let text = super::decode_gbk_bytes(json_bytes, super::GbkErrorMode::Replace)?;
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| TdxError::Decode(format!("symbol_belong_board: JSON 解析失败: {e}")))?;
        let Some(python_list) = parsed.as_array() else {
            return Ok(Vec::new());
        };

        let mut results = Vec::new();
        for row in python_list {
            let Some(row) = row.as_array() else {
                continue;
            };
            let n = row.len();
            if n != 9 && n != 13 {
                continue;
            }

            let bt = to_int(&row[0]);
            let mkt = to_int(&row[1]);
            let board_code = to_py_str(&row[2]);
            let board_name = to_py_str(&row[3]);
            let close = if n > 4 && is_truthy(&row[4]) {
                to_float(&row[4])
            } else {
                0.0
            };
            let pre_close = if n > 5 && is_truthy(&row[5]) {
                to_float(&row[5])
            } else {
                0.0
            };

            results.push(BelongBoardInfo {
                board_type: bt,
                market: mkt,
                board_code,
                board_name,
                close,
                pre_close,
            });
        }

        Ok(results)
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
        let cmd = SymbolBelongBoardCmd::new(1, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "010000000001310031001812010036303030303000000000000000000000000000000000000053746f636b5f474c48510000000000000000000000"
            )
        );
    }

    #[test]
    fn short_body_returns_empty() {
        let cmd = SymbolBelongBoardCmd::new(1, "600000");
        assert!(cmd.parse_response(&[0u8; 10]).unwrap().is_empty());
    }

    #[test]
    fn parse_json_rows() {
        let cmd = SymbolBelongBoardCmd::new(1, "600000");
        let json =
            r#"[[2,1,"881001","银行",10.5,10.0,1,2,3],[2,1,"881002","地产",0,0,1,2,3,4,5,6,7]]"#;
        let (encoded, _, _) = encoding_rs::GBK.encode(json);
        let mut body = vec![0u8; RESPONSE_HEADER_SIZE];
        body.extend_from_slice(&encoded);
        let items = cmd.parse_response(&body).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].board_type, 2);
        assert_eq!(items[0].market, 1);
        assert_eq!(items[0].board_code, "881001");
        assert_eq!(items[0].board_name, "银行");
        assert!((items[0].close - 10.5).abs() < 1e-9);
        assert!((items[0].pre_close - 10.0).abs() < 1e-9);
        // 13 元素行同样被接受
        assert_eq!(items[1].board_code, "881002");
        assert_eq!(items[1].close, 0.0);
    }

    #[test]
    fn rows_with_other_length_are_skipped() {
        let cmd = SymbolBelongBoardCmd::new(1, "600000");
        let mut body = vec![0u8; RESPONSE_HEADER_SIZE];
        body.extend_from_slice(br#"[[2,1,"881001","bank"]]"#);
        assert!(cmd.parse_response(&body).unwrap().is_empty());
    }
}
