//! 个股资金流向查询（0x1218 head=2）。

use serde_json::Value;

use crate::codec::mac_frame::build_mac_request;
use crate::commands::base::Command;
use crate::error::{Result, TdxError};
use crate::models::mac::CapitalFlowData;

use super::symbol_belong_board::to_float;
use super::{encode_gbk, pad_nul};

/// head=2 用于区分 symbol_capital_flow 与 symbol_belong_board (head=1)
const HEAD_FLAG: u8 = 2;
/// 响应头长度：H:market, 12s:query_info, 5x padding, 8s:ext = 27 字节。
const RESPONSE_HEADER_SIZE: usize = 27;

/// 查询个股资金流向。
#[derive(Debug, Clone)]
pub struct SymbolCapitalFlowCmd {
    pub market: u16,
    pub code: String,
}

impl SymbolCapitalFlowCmd {
    pub fn new(market: u16, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for SymbolCapitalFlowCmd {
    type Response = Option<CapitalFlowData>;

    fn build_request(&self) -> Vec<u8> {
        // H:market, 8s:code padded, 16s:padding, 21s:"Stock_ZJLX"
        let mut body = Vec::with_capacity(47);
        body.extend_from_slice(&self.market.to_le_bytes());
        body.extend_from_slice(&pad_nul(encode_gbk(&self.code), 8));
        body.extend_from_slice(&[0u8; 16]);
        body.extend_from_slice(&pad_nul(b"Stock_ZJLX".to_vec(), 21));
        build_mac_request(0x1218, &body, HEAD_FLAG)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 响应头: H:market, 12s:query_info, 5x padding, 8s:ext = 27 bytes
        if body.len() < RESPONSE_HEADER_SIZE {
            return Ok(None);
        }

        let json_bytes = &body[RESPONSE_HEADER_SIZE..];
        let text = super::decode_gbk_bytes(json_bytes, super::GbkErrorMode::Strict)?;
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| TdxError::Decode(format!("symbol_capital_flow: JSON 解析失败: {e}")))?;
        let Some(python_list) = parsed.as_array() else {
            return Ok(None);
        };
        if python_list.len() < 2 {
            return Ok(None);
        }

        let today_data = python_list[0]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        let five_days_data = python_list[1]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[]);

        // today_data: [main_in, main_out, retail_in, retail_out]
        // five_days_data: [buy_5d, sell_5d, super_large, large, mid, small]
        let main_in = get_float(today_data, 0);
        let main_out = get_float(today_data, 1);
        let retail_in = get_float(today_data, 2);
        let retail_out = get_float(today_data, 3);

        let mid_net_5d = get_float(five_days_data, 4);
        let large_net_5d = get_float(five_days_data, 3);

        Ok(Some(CapitalFlowData {
            date: String::new(),
            main_in,
            main_out,
            main_net: main_in - main_out,
            small_in: retail_in,
            small_out: retail_out,
            small_net: retail_in - retail_out,
            mid_in: 0.0,
            mid_out: 0.0,
            mid_net: mid_net_5d,
            large_in: 0.0,
            large_out: 0.0,
            large_net: large_net_5d,
        }))
    }
}

/// 取数组第 `index` 项并转 float，越界返回 0。
fn get_float(items: &[Value], index: usize) -> f64 {
    items.get(index).map(to_float).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::mac::symbol_belong_board::to_py_str;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex = hex.trim();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn request_bytes_match_reference() {
        let cmd = SymbolCapitalFlowCmd::new(1, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "020000000001310031001812010036303030303000000000000000000000000000000000000053746f636b5f5a4a4c580000000000000000000000"
            )
        );
    }

    #[test]
    fn short_body_returns_none() {
        let cmd = SymbolCapitalFlowCmd::new(1, "600000");
        assert!(cmd.parse_response(&[0u8; 10]).unwrap().is_none());
    }

    #[test]
    fn parse_json_payload() {
        let cmd = SymbolCapitalFlowCmd::new(1, "600000");
        let json = r#"[[100.5,50.5,20.0,10.0],[1,2,3,4,5,6]]"#;
        let (encoded, _, _) = encoding_rs::GBK.encode(json);
        let mut body = vec![0u8; RESPONSE_HEADER_SIZE];
        body.extend_from_slice(&encoded);
        let data = cmd.parse_response(&body).unwrap().unwrap();
        assert!((data.main_in - 100.5).abs() < 1e-9);
        assert!((data.main_out - 50.5).abs() < 1e-9);
        assert!((data.main_net - 50.0).abs() < 1e-9);
        assert!((data.small_in - 20.0).abs() < 1e-9);
        assert!((data.small_out - 10.0).abs() < 1e-9);
        assert!((data.small_net - 10.0).abs() < 1e-9);
        assert!((data.mid_net - 5.0).abs() < 1e-9);
        assert!((data.large_net - 4.0).abs() < 1e-9);
    }

    #[test]
    fn short_json_list_returns_none() {
        let cmd = SymbolCapitalFlowCmd::new(1, "600000");
        let mut body = vec![0u8; RESPONSE_HEADER_SIZE];
        body.extend_from_slice(b"[[1,2,3,4]]");
        assert!(cmd.parse_response(&body).unwrap().is_none());
    }

    #[test]
    fn py_str_helper() {
        assert_eq!(to_py_str(&serde_json::json!("abc")), "abc");
        assert_eq!(to_py_str(&serde_json::json!(881001)), "881001");
        assert_eq!(to_py_str(&serde_json::json!(null)), "None");
    }
}
