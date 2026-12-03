//! 扩展行情客户端的登录行为：连接建立后必须先发一次 Login（msg 0x2454）。
//!
//! 未登录的会话里服务器只应答 `get_instrument_count`，其余命令既不返回也不
//! 报错，因此登录必须发生在连接阶段（而不是首次业务命令之前）。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use easy_tdx_core::client::ex::ExTdxClient;
use easy_tdx_core::commands::base::Command;
use easy_tdx_core::commands::ex::login::MacExLoginCmd;

fn write_frame(stream: &mut TcpStream, body: &[u8]) {
    let mut header = [0u8; 16];
    header[0..4].copy_from_slice(&7654321u32.to_le_bytes());
    header[12..14].copy_from_slice(&(body.len() as u16).to_le_bytes());
    header[14..16].copy_from_slice(&(body.len() as u16).to_le_bytes());
    stream.write_all(&header).unwrap();
    stream.write_all(body).unwrap();
}

fn read_exact(stream: &mut TcpStream, len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).unwrap();
    buf
}

#[test]
fn connect_sends_login_first() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let login = MacExLoginCmd.build_request();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // 连接后的第一个包必须就是登录命令
        let received = read_exact(&mut stream, login.len());
        assert_eq!(received, login, "连接后第一个包必须是 Login(0x2454)");
        // Login 响应 body 非空即视为成功
        write_frame(&mut stream, &[0x01, 0x00, 0x00, 0x00]);
    });

    let mut client = ExTdxClient::new("127.0.0.1", addr.port(), 5.0).unwrap();
    client.close();
    server.join().unwrap();
}

#[test]
fn login_failure_makes_connect_fail() {
    // 服务器接受连接后立刻断开：登录失败应当让 connect() 报错。
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        drop(stream);
    });

    let result = ExTdxClient::with_full_options("127.0.0.1", addr.port(), 2.0, false, false);
    let err = match result {
        Ok(_) => panic!("登录失败时 connect() 应当报错"),
        Err(err) => err,
    };
    assert!(
        matches!(err, easy_tdx_core::error::TdxError::Connection(_)),
        "期望连接类错误，实际 {err:?}"
    );
    server.join().unwrap();
}
