//! 编解码热点路径基准。
//!
//! 用例基于 `tests/fixtures/*.hex` 里的真实响应体，覆盖各协议的
//! `parse_response` 与 `build_request`。
//!
//! ```bash
//! cargo bench -p easy_tdx_core
//! ```

use criterion::{criterion_group, criterion_main, Criterion};

use easy_tdx_core::commands::base::Command;
use easy_tdx_core::commands::finance_info::GetFinanceInfoCmd;
use easy_tdx_core::commands::minute_time::{GetHistoryMinuteTimeDataCmd, GetMinuteTimeDataCmd};
use easy_tdx_core::commands::security_bars::GetSecurityBarsCmd;
use easy_tdx_core::commands::security_list::GetSecurityListCmd;
use easy_tdx_core::commands::security_quotes::GetSecurityQuotesCmd;
use easy_tdx_core::commands::transaction::{GetHistoryTransactionDataCmd, GetTransactionDataCmd};
use easy_tdx_core::commands::xdxr_info::GetXdxrInfoCmd;
use easy_tdx_core::models::enums::{KlineCategory, Market};

fn hex_bytes(hex: &str) -> Vec<u8> {
    let hex = hex.trim();
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

const QUOTES_HEX: &str = include_str!("../../../tests/fixtures/security_quotes.hex");
const BARS_HEX: &str = include_str!("../../../tests/fixtures/security_bars.hex");
const LIST_HEX: &str = include_str!("../../../tests/fixtures/security_list.hex");
const XDXR_HEX: &str = include_str!("../../../tests/fixtures/xdxr_info.hex");
const FINANCE_HEX: &str = include_str!("../../../tests/fixtures/finance_info.hex");
const MINUTE_HEX: &str = include_str!("../../../tests/fixtures/minute_time.hex");
const HISTORY_MINUTE_HEX: &str = include_str!("../../../tests/fixtures/history_minute_time.hex");
const TRANSACTION_HEX: &str = include_str!("../../../tests/fixtures/transaction.hex");
const HISTORY_TRANSACTION_HEX: &str =
    include_str!("../../../tests/fixtures/history_transaction.hex");

fn bench_parse(c: &mut Criterion) {
    let quotes = hex_bytes(QUOTES_HEX);
    let quotes_cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
    c.bench_function("parse/security_quotes", |b| {
        b.iter(|| quotes_cmd.parse_response(&quotes).unwrap())
    });

    let bars = hex_bytes(BARS_HEX);
    let bars_cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 5);
    c.bench_function("parse/security_bars", |b| {
        b.iter(|| bars_cmd.parse_response(&bars).unwrap())
    });

    let list = hex_bytes(LIST_HEX);
    let list_cmd = GetSecurityListCmd::new(Market::Sh, 0);
    c.bench_function("parse/security_list_1000", |b| {
        b.iter(|| list_cmd.parse_response(&list).unwrap())
    });

    let xdxr = hex_bytes(XDXR_HEX);
    let xdxr_cmd = GetXdxrInfoCmd::new(Market::Sh, "600000");
    c.bench_function("parse/xdxr_info", |b| {
        b.iter(|| xdxr_cmd.parse_response(&xdxr).unwrap())
    });

    let finance = hex_bytes(FINANCE_HEX);
    let finance_cmd = GetFinanceInfoCmd::new(Market::Sh, "600000");
    c.bench_function("parse/finance_info", |b| {
        b.iter(|| finance_cmd.parse_response(&finance).unwrap())
    });

    let minute = hex_bytes(MINUTE_HEX);
    let minute_cmd = GetMinuteTimeDataCmd::new(Market::Sh, "600000");
    c.bench_function("parse/minute_time_240", |b| {
        b.iter(|| minute_cmd.parse_response(&minute).unwrap())
    });

    let history_minute = hex_bytes(HISTORY_MINUTE_HEX);
    let history_minute_cmd = GetHistoryMinuteTimeDataCmd::new(Market::Sh, "600000", 20260403);
    c.bench_function("parse/history_minute_time", |b| {
        b.iter(|| history_minute_cmd.parse_response(&history_minute).unwrap())
    });

    let transaction = hex_bytes(TRANSACTION_HEX);
    let transaction_cmd = GetTransactionDataCmd::new(Market::Sh, "600000", 0, 100);
    c.bench_function("parse/transaction_data", |b| {
        b.iter(|| transaction_cmd.parse_response(&transaction).unwrap())
    });

    let history_transaction = hex_bytes(HISTORY_TRANSACTION_HEX);
    let history_transaction_cmd =
        GetHistoryTransactionDataCmd::new(Market::Sh, "600000", 20260403, 0, 100);
    c.bench_function("parse/history_transaction_data", |b| {
        b.iter(|| {
            history_transaction_cmd
                .parse_response(&history_transaction)
                .unwrap()
        })
    });
}

fn bench_build_request(c: &mut Criterion) {
    let quotes_cmd = GetSecurityQuotesCmd::new(vec![(Market::Sh, "600000".into())]).unwrap();
    c.bench_function("build/security_quotes", |b| {
        b.iter(|| quotes_cmd.build_request())
    });

    let bars_cmd = GetSecurityBarsCmd::new(Market::Sh, "600000", KlineCategory::Day, 0, 800);
    c.bench_function("build/security_bars", |b| {
        b.iter(|| bars_cmd.build_request())
    });

    let list_cmd = GetSecurityListCmd::new(Market::Sh, 0);
    c.bench_function("build/security_list", |b| {
        b.iter(|| list_cmd.build_request())
    });

    let xdxr_cmd = GetXdxrInfoCmd::new(Market::Sh, "600000");
    c.bench_function("build/xdxr_info", |b| b.iter(|| xdxr_cmd.build_request()));
}

criterion_group!(benches, bench_parse, bench_build_request);
criterion_main!(benches);
