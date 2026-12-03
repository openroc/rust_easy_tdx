//! 扩展行情（EX）协议命令集合（端口 7727）。
//!
//! 对应 Python 参考实现 `easy_tdx.ex.commands`，请求字节与解析语义保持一致。
//! 所有命令都复用标准 TDX 的 16 字节帧头（`crate::codec::frame`），
//! 与 A 股协议共用同一套传输层，仅报文内容不同。

pub mod history_bars_range;
pub mod instrument_bars;
pub mod instrument_count;
pub mod instrument_info;
pub mod instrument_quote;
pub mod instrument_quote_list;
pub mod login;
pub mod markets;
pub mod minute_time;
pub mod transaction;

pub(crate) mod util;

pub use history_bars_range::GetExHistoryInstrumentBarsRangeCmd;
pub use instrument_bars::GetExInstrumentBarsCmd;
pub use instrument_count::GetExInstrumentCountCmd;
pub use instrument_info::GetExInstrumentInfoCmd;
pub use instrument_quote::GetExInstrumentQuoteCmd;
pub use instrument_quote_list::{
    GetExInstrumentQuoteListCmd, EX_CATEGORY_FUTURES, EX_CATEGORY_HK_STOCKS,
};
pub use login::MacExLoginCmd;
pub use markets::GetExMarketsCmd;
pub use minute_time::{GetExHistoryMinuteTimeDataCmd, GetExMinuteTimeDataCmd};
pub use transaction::{GetExHistoryTransactionDataCmd, GetExTransactionDataCmd};
