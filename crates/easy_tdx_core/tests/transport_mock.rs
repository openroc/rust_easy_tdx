use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use easy_tdx_core::client::TdxClient;
use easy_tdx_core::commands::security_quotes::GetSecurityQuotesCmd;
use easy_tdx_core::commands::setup::{SETUP_CMD1, SETUP_CMD2};
use easy_tdx_core::models::enums::Market;
use easy_tdx_core::transport::sync::TdxConnection;

const QUOTE_BODY_HEX: &str = include_str!("../../../tests/fixtures/security_quotes.hex");

fn write_frame(stream: &mut TcpStream, body: &[u8]) {
    let mut header = [0u8; 16];
    header[0..4].copy_from_slice(&7654321u32.to_le_bytes());
    header[12..14].copy_from_slice(&(body.len() as u16).to_le_bytes());
    header[14..16].copy_from_slice(&(body.len() as u16).to_le_bytes());
    stream.write_all(&header).unwrap();
    stream.write_all(body).unwrap();
}

fn read_exact(stream: &mut TcpStream, len: usize) {
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).unwrap();
}

#[test]
fn full_round_trip_against_local_mock() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body: Vec<u8> = {
        let hex = QUOTE_BODY_HEX.trim();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    };

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        for len in [SETUP_CMD1.len(), SETUP_CMD2.len()] {
            read_exact(&mut stream, len);
            write_frame(&mut stream, &[]);
        }
        read_exact(&mut stream, 29); // one-stock quote request
        write_frame(&mut stream, &body);
    });

    let mut client = TdxClient::new("127.0.0.1", addr.port(), 2.0).unwrap();
    let cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
    let quotes = client.execute(&cmd).unwrap();
    assert_eq!(quotes.len(), 1);
    assert_eq!(quotes[0].code, "600000");
    assert_eq!(quotes[0].pre_close, 9.93);
    server.join().unwrap();
}

#[test]
fn io_error_marks_connection_broken() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        for len in [SETUP_CMD1.len(), SETUP_CMD2.len()] {
            read_exact(&mut stream, len);
            write_frame(&mut stream, &[]);
        }
        // 握手完成后立刻断开，模拟服务器掉线
        drop(stream);
    });

    let conn = TdxConnection::connect("127.0.0.1", addr.port(), 2.0).unwrap();
    assert!(conn.is_connected());
    let cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
    let err = conn.execute(&cmd).unwrap_err();
    assert!(
        matches!(err, easy_tdx_core::TdxError::Connection(_)),
        "unexpected error: {err:?}"
    );
    // 发生过 IO 错误后连接必须被标记为损坏，交由上层重连。
    assert!(!conn.is_connected());
    server.join().unwrap();
}

#[test]
fn invalid_timeout_is_rejected_without_panicking() {
    match TdxConnection::connect("127.0.0.1", 9, -1.0) {
        Err(easy_tdx_core::TdxError::InvalidArgument(_)) => {}
        Err(other) => panic!("unexpected error: {other:?}"),
        Ok(_) => panic!("negative timeout must not connect"),
    }
}
