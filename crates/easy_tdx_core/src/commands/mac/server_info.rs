//! 服务器交易时段查询（0x120F）。

use crate::codec::mac_frame::build_mac_request_default;
use crate::commands::base::Command;
use crate::error::Result;
use crate::models::mac::{MacSession, ServerSession};

use super::read_u16;

/// 查询服务器交易时段信息。
#[derive(Debug, Clone, Default)]
pub struct ServerInfoCmd;

impl ServerInfoCmd {
    pub fn new() -> Self {
        Self
    }
}

impl Command for ServerInfoCmd {
    type Response = ServerSession;

    fn build_request(&self) -> Vec<u8> {
        // 固定 68 字节请求体
        let mut body = Vec::with_capacity(68);
        body.extend_from_slice(&[0x04, 0x00, 0x2d, 0x31]);
        body.extend_from_slice(&[0u8; 8]);
        body.extend_from_slice(&[0x00, 0x27, 0x06, 0x0e]);
        body.extend_from_slice(&[0u8; 52]);
        build_mac_request_default(0x120F, &body)
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 87 {
            return Ok(ServerSession {
                today: String::new(),
                last_trading_day: String::new(),
                sessions_1: Vec::new(),
                sessions_2: Vec::new(),
                market_param_1: 0,
                market_param_2: 0,
            });
        }

        let mut pos = 0usize;
        let _count = read_u16(body, pos, "server_info count")?;
        pos += 2;
        // 8 bytes flags
        pos += 8;
        // 3 bytes tag ("-1")
        pos += 3;
        // 9 bytes reserved
        pos += 9;

        let (today, next) = parse_date(body, pos, "server_info date")?;
        pos = next + 4; // ts1

        let (sessions_1, next) = parse_session(body, pos)?;
        pos = next;
        let (sessions_2, next) = parse_session(body, pos)?;
        pos = next;

        pos += 1; // flag byte

        let (last_trading_day, next) = parse_date(body, pos, "server_info date")?;
        pos = next + 4; // ts2

        let mut market_param_1 = 0u32;
        let mut market_param_2 = 0u32;
        if pos + 8 <= body.len() {
            market_param_1 = super::read_u32(body, pos, "server_info param1")?;
            pos += 4;
            market_param_2 = super::read_u32(body, pos, "server_info param2")?;
        }

        Ok(ServerSession {
            today,
            last_trading_day,
            sessions_1,
            sessions_2,
            market_param_1,
            market_param_2,
        })
    }
}

/// 解析 `YYYYMMDD` 整数为 `YYYY-MM-DD`。
fn parse_date(body: &[u8], pos: usize, ctx: &str) -> Result<(String, usize)> {
    let d = super::read_u32(body, pos, ctx)?;
    Ok((
        format!("{}-{:02}-{:02}", d / 10000, (d % 10000) / 100, d % 100),
        pos + 4,
    ))
}

/// 解析 4 个交易时段（8 个 u16）。
fn parse_session(body: &[u8], pos: usize) -> Result<(Vec<MacSession>, usize)> {
    let mut sessions = Vec::with_capacity(4);
    for i in (0..8).step_by(2) {
        let open = read_u16(body, pos + i * 2, "server_info session")?;
        let close = read_u16(body, pos + (i + 1) * 2, "server_info session")?;
        sessions.push(MacSession {
            open: format!("{}:{:02}", open / 60, open % 60),
            close: format!("{}:{:02}", close / 60, close % 60),
        });
    }
    Ok((sessions, pos + 16))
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
        let cmd = ServerInfoCmd::new();
        assert_eq!(
            cmd.build_request(),
            hex_bytes(
                "1c0000000001460046000f1204002d3100000000000000000027060e00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"
            )
        );
    }

    #[test]
    fn short_body_returns_empty_session() {
        let cmd = ServerInfoCmd::new();
        let info = cmd.parse_response(&[0u8; 10]).unwrap();
        assert_eq!(info.today, "");
        assert_eq!(info.last_trading_day, "");
        assert!(info.sessions_1.is_empty());
    }

    #[test]
    fn parse_synthetic_session() {
        let cmd = ServerInfoCmd::new();
        let mut body = vec![0u8; 100];
        body[0..2].copy_from_slice(&2u16.to_le_bytes()); // count
        body[22..26].copy_from_slice(&20260403u32.to_le_bytes()); // today
                                                                  // sessions_1: 4 组 (open, close)
        let s1: [(u16, u16); 4] = [(570, 690), (780, 900), (0, 0), (0, 0)];
        for (i, (o, c)) in s1.iter().enumerate() {
            let base = 30 + i * 4;
            body[base..base + 2].copy_from_slice(&o.to_le_bytes());
            body[base + 2..base + 4].copy_from_slice(&c.to_le_bytes());
        }
        // sessions_2
        let s2: [(u16, u16); 4] = [(930, 1130), (1300, 1500), (0, 0), (0, 0)];
        for (i, (o, c)) in s2.iter().enumerate() {
            let base = 46 + i * 4;
            body[base..base + 2].copy_from_slice(&o.to_le_bytes());
            body[base + 2..base + 4].copy_from_slice(&c.to_le_bytes());
        }
        body[63..67].copy_from_slice(&20260402u32.to_le_bytes()); // last trading day
        body[71..75].copy_from_slice(&111u32.to_le_bytes());
        body[75..79].copy_from_slice(&222u32.to_le_bytes());

        let info = cmd.parse_response(&body).unwrap();
        assert_eq!(info.today, "2026-04-03");
        assert_eq!(info.last_trading_day, "2026-04-02");
        assert_eq!(info.sessions_1.len(), 4);
        assert_eq!(info.sessions_1[0].open, "9:30");
        assert_eq!(info.sessions_1[0].close, "11:30");
        assert_eq!(info.sessions_2[0].open, "15:30");
        assert_eq!(info.sessions_2[0].close, "18:50");
        assert_eq!(info.market_param_1, 111);
        assert_eq!(info.market_param_2, 222);
    }
}
