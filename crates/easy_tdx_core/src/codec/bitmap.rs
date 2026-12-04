//! MAC 协议字段位图编解码。
//!
//! 提供 FieldBit 定义、预定义字段集合（PresetField）、字段选择器
//! （FieldSelection），以及 20 字节请求位图的构建与响应位图解析。
//!
//! 位图布局（20 字节）：
//!   字节 0..16  — 字段位图（位 0..127）
//!   字节 16..20 — 控制区（盘口深度 / 排除位 / 日内涨幅 / 控制字节）
//!
//! 字段位图只有 16 字节，所以只能表示位号 0..=127 的字段；
//! 位号 >= 128 的字段（如 `BID3_PRICE`）无法用字段位图表示，
//! 参考实现会直接抛 `OverflowError`。本实现在选择字段时就报错（见
//! [`FieldSelection::validate`]），避免静默丢字段或把字段位误写进控制区。

/// MAC 字段位定义（位号 -> 名称/格式/说明）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldBitDef {
    /// 位号（0..=150）。
    pub bit: u8,
    /// 大写下划线名，如 `PRE_CLOSE`。
    pub name: &'static str,
    /// 小写名，如 `pre_close`（= `name.lower()`）。
    pub field_name: &'static str,
    /// 格式说明符：`<f` / `<I` / `<i`。
    pub fmt: &'static str,
    /// 中文说明。
    pub desc: &'static str,
}

/// 全部字段位定义（按位号升序）。
///
/// 注意：Python 参考实现里 `0x5D` / `0x5E` / `0x88` / `0x8B` 各自有两个同值成员
/// （别名）。`IntEnum` 保留**先定义**的名字作为规范名，因此这里只保留规范名：
/// `LIMIT_UP_COUNT` / `LIMIT_DOWN_COUNT` / `UP_COUNT` / `DOWN_COUNT`。
static FIELD_BITS: &[FieldBitDef] = &[
    FieldBitDef {
        bit: 0,
        name: "PRE_CLOSE",
        field_name: "pre_close",
        fmt: "<f",
        desc: "昨收",
    },
    FieldBitDef {
        bit: 1,
        name: "OPEN",
        field_name: "open",
        fmt: "<f",
        desc: "开盘价",
    },
    FieldBitDef {
        bit: 2,
        name: "HIGH",
        field_name: "high",
        fmt: "<f",
        desc: "最高价",
    },
    FieldBitDef {
        bit: 3,
        name: "LOW",
        field_name: "low",
        fmt: "<f",
        desc: "最低价",
    },
    FieldBitDef {
        bit: 4,
        name: "CLOSE",
        field_name: "close",
        fmt: "<f",
        desc: "收盘价",
    },
    FieldBitDef {
        bit: 5,
        name: "VOL",
        field_name: "vol",
        fmt: "<I",
        desc: "成交量",
    },
    FieldBitDef {
        bit: 6,
        name: "VOL_RATIO",
        field_name: "vol_ratio",
        fmt: "<f",
        desc: "量比",
    },
    FieldBitDef {
        bit: 7,
        name: "AMOUNT",
        field_name: "amount",
        fmt: "<f",
        desc: "总金额(元)",
    },
    FieldBitDef {
        bit: 8,
        name: "INSIDE_VOLUME",
        field_name: "inside_volume",
        fmt: "<I",
        desc: "内盘",
    },
    FieldBitDef {
        bit: 9,
        name: "OUTSIDE_VOLUME",
        field_name: "outside_volume",
        fmt: "<I",
        desc: "外盘",
    },
    FieldBitDef {
        bit: 10,
        name: "TOTAL_SHARES",
        field_name: "total_shares",
        fmt: "<f",
        desc: "总股数(单位万)",
    },
    FieldBitDef {
        bit: 11,
        name: "FLOAT_SHARES",
        field_name: "float_shares",
        fmt: "<f",
        desc: "流通股(单位万)",
    },
    FieldBitDef {
        bit: 12,
        name: "EPS",
        field_name: "eps",
        fmt: "<f",
        desc: "每股收益",
    },
    FieldBitDef {
        bit: 13,
        name: "NET_ASSETS",
        field_name: "net_assets",
        fmt: "<f",
        desc: "净资产",
    },
    FieldBitDef {
        bit: 14,
        name: "SECURITY_TYPE_PRICE",
        field_name: "security_type_price",
        fmt: "<f",
        desc: "证券类型价",
    },
    FieldBitDef {
        bit: 15,
        name: "TOTAL_MARKET_CAP_AB",
        field_name: "total_market_cap_ab",
        fmt: "<f",
        desc: "AB股总市值",
    },
    FieldBitDef {
        bit: 16,
        name: "PE_DYNAMIC",
        field_name: "pe_dynamic",
        fmt: "<f",
        desc: "市盈率(动)",
    },
    FieldBitDef {
        bit: 17,
        name: "BID_PRICE",
        field_name: "bid_price",
        fmt: "<f",
        desc: "买一价",
    },
    FieldBitDef {
        bit: 18,
        name: "ASK_PRICE",
        field_name: "ask_price",
        fmt: "<f",
        desc: "卖一价",
    },
    FieldBitDef {
        bit: 19,
        name: "SERVER_UPDATE_DATE",
        field_name: "server_update_date",
        fmt: "<I",
        desc: "服务器更新日期 YYYYMMDD",
    },
    FieldBitDef {
        bit: 20,
        name: "SERVER_UPDATE_TIME",
        field_name: "server_update_time",
        fmt: "<I",
        desc: "服务器更新时间 HHMMSS",
    },
    FieldBitDef {
        bit: 21,
        name: "LOT_SIZE_INFO",
        field_name: "lot_size_info",
        fmt: "<I",
        desc: "未确定",
    },
    FieldBitDef {
        bit: 22,
        name: "BOARD_STRENGTH",
        field_name: "board_strength",
        fmt: "<f",
        desc: "板块强度(涨跌家数差)",
    },
    FieldBitDef {
        bit: 23,
        name: "DIVIDEND_YIELD",
        field_name: "dividend_yield",
        fmt: "<f",
        desc: "每股股息(元)",
    },
    FieldBitDef {
        bit: 24,
        name: "BID_VOLUME",
        field_name: "bid_volume",
        fmt: "<I",
        desc: "买量",
    },
    FieldBitDef {
        bit: 25,
        name: "ASK_VOLUME",
        field_name: "ask_volume",
        fmt: "<I",
        desc: "卖量",
    },
    FieldBitDef {
        bit: 26,
        name: "LAST_VOLUME",
        field_name: "last_volume",
        fmt: "<I",
        desc: "现量",
    },
    FieldBitDef {
        bit: 27,
        name: "TURNOVER",
        field_name: "turnover",
        fmt: "<f",
        desc: "换手",
    },
    FieldBitDef {
        bit: 28,
        name: "INDUSTRY",
        field_name: "industry",
        fmt: "<I",
        desc: "行业分类代码",
    },
    FieldBitDef {
        bit: 29,
        name: "INDUSTRY_CHANGE_UP",
        field_name: "industry_change_up",
        fmt: "<f",
        desc: "行业涨跌幅",
    },
    FieldBitDef {
        bit: 30,
        name: "STOCK_TAG_FLAGS",
        field_name: "stock_tag_flags",
        fmt: "<I",
        desc: "股票标签位图",
    },
    FieldBitDef {
        bit: 31,
        name: "DECIMAL_POINT",
        field_name: "decimal_point",
        fmt: "<I",
        desc: "数据精度",
    },
    FieldBitDef {
        bit: 32,
        name: "BUY_PRICE_LIMIT",
        field_name: "buy_price_limit",
        fmt: "<f",
        desc: "涨停价",
    },
    FieldBitDef {
        bit: 33,
        name: "SELL_PRICE_LIMIT",
        field_name: "sell_price_limit",
        fmt: "<f",
        desc: "跌停价",
    },
    FieldBitDef {
        bit: 34,
        name: "PRICE_DECIMAL_INFO",
        field_name: "price_decimal_info",
        fmt: "<I",
        desc: "价格精度标志",
    },
    FieldBitDef {
        bit: 35,
        name: "LOT_SIZE",
        field_name: "lot_size",
        fmt: "<I",
        desc: "所属地区板块/每手股数",
    },
    FieldBitDef {
        bit: 36,
        name: "PRE_IOPV",
        field_name: "pre_iopv",
        fmt: "<f",
        desc: "昨IOPV",
    },
    FieldBitDef {
        bit: 37,
        name: "SPEED_PCT",
        field_name: "speed_pct",
        fmt: "<f",
        desc: "涨速",
    },
    FieldBitDef {
        bit: 38,
        name: "AVG_PRICE",
        field_name: "avg_price",
        fmt: "<f",
        desc: "均价",
    },
    FieldBitDef {
        bit: 39,
        name: "IOPV",
        field_name: "iopv",
        fmt: "<f",
        desc: "IOPV",
    },
    FieldBitDef {
        bit: 40,
        name: "PE_TTM_VOL_RELATED",
        field_name: "pe_ttm_vol_related",
        fmt: "<f",
        desc: "前参考价(美股适用)",
    },
    FieldBitDef {
        bit: 41,
        name: "EX_PRICE_PLACEHOLDER",
        field_name: "ex_price_placeholder",
        fmt: "<f",
        desc: "前金额参考",
    },
    FieldBitDef {
        bit: 42,
        name: "OPERATING_REVENUE",
        field_name: "operating_revenue",
        fmt: "<f",
        desc: "营业收入(万)",
    },
    FieldBitDef {
        bit: 43,
        name: "FLAG_KCB",
        field_name: "flag_kcb",
        fmt: "<I",
        desc: "科创板标志",
    },
    FieldBitDef {
        bit: 44,
        name: "FLAG_BJ",
        field_name: "flag_bj",
        fmt: "<I",
        desc: "北交所标志",
    },
    FieldBitDef {
        bit: 45,
        name: "CIRCULATING_CAPITAL_Z",
        field_name: "circulating_capital_z",
        fmt: "<f",
        desc: "流通股本Z（单位：万股）",
    },
    FieldBitDef {
        bit: 46,
        name: "AFTER_HOURS_VOLUME",
        field_name: "after_hours_volume",
        fmt: "<i",
        desc: "盘后量",
    },
    FieldBitDef {
        bit: 48,
        name: "PE_TTM",
        field_name: "pe_ttm",
        fmt: "<f",
        desc: "市盈率TTM",
    },
    FieldBitDef {
        bit: 49,
        name: "PE_STATIC",
        field_name: "pe_static",
        fmt: "<f",
        desc: "市盈率静",
    },
    FieldBitDef {
        bit: 55,
        name: "INDEX_METRIC",
        field_name: "index_metric",
        fmt: "<f",
        desc: "指数指标",
    },
    FieldBitDef {
        bit: 56,
        name: "MAIN_NET_AMOUNT",
        field_name: "main_net_amount",
        fmt: "<f",
        desc: "今日主力净流入",
    },
    FieldBitDef {
        bit: 57,
        name: "BID_ASK_RATIO",
        field_name: "bid_ask_ratio",
        fmt: "<f",
        desc: "委比",
    },
    FieldBitDef {
        bit: 58,
        name: "NON_INDEX_FLAG",
        field_name: "non_index_flag",
        fmt: "<I",
        desc: "非指数标志",
    },
    FieldBitDef {
        bit: 59,
        name: "CHANGE_20D_PCT",
        field_name: "change_20d_pct",
        fmt: "<f",
        desc: "20日涨幅%",
    },
    FieldBitDef {
        bit: 60,
        name: "YTD_PCT",
        field_name: "ytd_pct",
        fmt: "<f",
        desc: "年初至今%",
    },
    FieldBitDef {
        bit: 62,
        name: "STOCK_CLASS_CODE",
        field_name: "stock_class_code",
        fmt: "<I",
        desc: "证券子分类码",
    },
    FieldBitDef {
        bit: 63,
        name: "PERCENT_BASE",
        field_name: "percent_base",
        fmt: "<I",
        desc: "百分比基底",
    },
    FieldBitDef {
        bit: 64,
        name: "MTD_PCT",
        field_name: "mtd_pct",
        fmt: "<f",
        desc: "月初至今%",
    },
    FieldBitDef {
        bit: 65,
        name: "CHANGE_1Y_PCT",
        field_name: "change_1y_pct",
        fmt: "<f",
        desc: "一年涨幅%",
    },
    FieldBitDef {
        bit: 66,
        name: "PREV_CHANGE_PCT",
        field_name: "prev_change_pct",
        fmt: "<f",
        desc: "昨涨幅%",
    },
    FieldBitDef {
        bit: 67,
        name: "CHANGE_3D_PCT",
        field_name: "change_3d_pct",
        fmt: "<f",
        desc: "3日涨幅%",
    },
    FieldBitDef {
        bit: 68,
        name: "CHANGE_60D_PCT",
        field_name: "change_60d_pct",
        fmt: "<f",
        desc: "60日涨幅%",
    },
    FieldBitDef {
        bit: 69,
        name: "CHANGE_5D_PCT",
        field_name: "change_5d_pct",
        fmt: "<f",
        desc: "5日涨幅%",
    },
    FieldBitDef {
        bit: 70,
        name: "CHANGE_10D_PCT",
        field_name: "change_10d_pct",
        fmt: "<f",
        desc: "10日涨幅%",
    },
    FieldBitDef {
        bit: 71,
        name: "PREV2_CHANGE_PCT",
        field_name: "prev2_change_pct",
        fmt: "<f",
        desc: "前日涨幅%",
    },
    FieldBitDef {
        bit: 72,
        name: "BID2_PRICE",
        field_name: "bid2_price",
        fmt: "<f",
        desc: "买二价",
    },
    FieldBitDef {
        bit: 73,
        name: "ASK2_PRICE",
        field_name: "ask2_price",
        fmt: "<f",
        desc: "卖二价",
    },
    FieldBitDef {
        bit: 74,
        name: "AH_CODE",
        field_name: "ah_code",
        fmt: "<I",
        desc: "对应A/H股code",
    },
    FieldBitDef {
        bit: 75,
        name: "UNKNOWN_CODE",
        field_name: "unknown_code",
        fmt: "<I",
        desc: "少部分有数据",
    },
    FieldBitDef {
        bit: 87,
        name: "OPEN_AMOUNT",
        field_name: "open_amount",
        fmt: "<f",
        desc: "开盘金额(元)",
    },
    FieldBitDef {
        bit: 88,
        name: "ANNUAL_LIMIT_UP_DAYS",
        field_name: "annual_limit_up_days",
        fmt: "<i",
        desc: "年涨停天数",
    },
    FieldBitDef {
        bit: 89,
        name: "ACTIVITY",
        field_name: "activity",
        fmt: "<I",
        desc: "活跃度",
    },
    FieldBitDef {
        bit: 91,
        name: "DIVIDEND_YIELD_RATE",
        field_name: "dividend_yield_rate",
        fmt: "<f",
        desc: "股息率%",
    },
    FieldBitDef {
        bit: 92,
        name: "CONSECUTIVE_UP_DAYS",
        field_name: "consecutive_up_days",
        fmt: "<i",
        desc: "连涨天",
    },
    FieldBitDef {
        bit: 93,
        name: "LIMIT_UP_COUNT",
        field_name: "limit_up_count",
        fmt: "<I",
        desc: "涨停数(板块) / 买二量(个股)",
    },
    FieldBitDef {
        bit: 94,
        name: "LIMIT_DOWN_COUNT",
        field_name: "limit_down_count",
        fmt: "<I",
        desc: "跌停数(板块) / 卖二量(个股)",
    },
    FieldBitDef {
        bit: 95,
        name: "INDUSTRY_SUB",
        field_name: "industry_sub",
        fmt: "<I",
        desc: "行业二级分类",
    },
    FieldBitDef {
        bit: 102,
        name: "AUCTION_BUY_LIMIT",
        field_name: "auction_buy_limit",
        fmt: "<f",
        desc: "连续竞价买入上限",
    },
    FieldBitDef {
        bit: 103,
        name: "AUCTION_SELL_LIMIT",
        field_name: "auction_sell_limit",
        fmt: "<f",
        desc: "连续竞价卖出下限",
    },
    FieldBitDef {
        bit: 104,
        name: "VOL_SPEED_PCT",
        field_name: "vol_speed_pct",
        fmt: "<f",
        desc: "量涨速%",
    },
    FieldBitDef {
        bit: 105,
        name: "SHORT_TURNOVER_PCT",
        field_name: "short_turnover_pct",
        fmt: "<f",
        desc: "短换手%",
    },
    FieldBitDef {
        bit: 106,
        name: "AMOUNT_2M",
        field_name: "amount_2m",
        fmt: "<f",
        desc: "2分钟金额(元)",
    },
    FieldBitDef {
        bit: 107,
        name: "MAIN_NET_AMOUNT_COPY",
        field_name: "main_net_amount_copy",
        fmt: "<f",
        desc: "今日主力净流入(副本)",
    },
    FieldBitDef {
        bit: 108,
        name: "MAIN_NET_RATIO",
        field_name: "main_net_ratio",
        fmt: "<f",
        desc: "主力净比%",
    },
    FieldBitDef {
        bit: 109,
        name: "RETAIL_NET_AMOUNT",
        field_name: "retail_net_amount",
        fmt: "<f",
        desc: "散户单增比",
    },
    FieldBitDef {
        bit: 110,
        name: "MAIN_NET_5M_AMOUNT",
        field_name: "main_net_5m_amount",
        fmt: "<f",
        desc: "5分钟主力净额",
    },
    FieldBitDef {
        bit: 111,
        name: "MAIN_NET_3D_AMOUNT",
        field_name: "main_net_3d_amount",
        fmt: "<f",
        desc: "近三日主力净额",
    },
    FieldBitDef {
        bit: 112,
        name: "MAIN_NET_5D_AMOUNT",
        field_name: "main_net_5d_amount",
        fmt: "<f",
        desc: "近五日主力净额",
    },
    FieldBitDef {
        bit: 113,
        name: "MAIN_NET_10D_AMOUNT",
        field_name: "main_net_10d_amount",
        fmt: "<f",
        desc: "近十日主买金额(待确定)",
    },
    FieldBitDef {
        bit: 114,
        name: "MAIN_BUY_NET_AMOUNT",
        field_name: "main_buy_net_amount",
        fmt: "<f",
        desc: "今日主买净额",
    },
    FieldBitDef {
        bit: 115,
        name: "DDX",
        field_name: "ddx",
        fmt: "<f",
        desc: "DDX",
    },
    FieldBitDef {
        bit: 116,
        name: "DDY",
        field_name: "ddy",
        fmt: "<f",
        desc: "DDY",
    },
    FieldBitDef {
        bit: 117,
        name: "DDZ",
        field_name: "ddz",
        fmt: "<f",
        desc: "DDZ",
    },
    FieldBitDef {
        bit: 118,
        name: "DDF",
        field_name: "ddf",
        fmt: "<f",
        desc: "DDF",
    },
    FieldBitDef {
        bit: 119,
        name: "STOCK_FLAG_A",
        field_name: "stock_flag_a",
        fmt: "<f",
        desc: "个股标志位A",
    },
    FieldBitDef {
        bit: 120,
        name: "STOCK_FLAG_B",
        field_name: "stock_flag_b",
        fmt: "<f",
        desc: "个股标志位B(副本)",
    },
    FieldBitDef {
        bit: 122,
        name: "AUCTION_VOL_RATIO",
        field_name: "auction_vol_ratio",
        fmt: "<f",
        desc: "竞价昨比",
    },
    FieldBitDef {
        bit: 123,
        name: "PREV_AMOUNT",
        field_name: "prev_amount",
        fmt: "<f",
        desc: "昨成交额(元)",
    },
    FieldBitDef {
        bit: 125,
        name: "RECENT_INDICATOR",
        field_name: "recent_indicator",
        fmt: "<f",
        desc: "近日指标提示",
    },
    FieldBitDef {
        bit: 128,
        name: "BID3_PRICE",
        field_name: "bid3_price",
        fmt: "<f",
        desc: "买三价",
    },
    FieldBitDef {
        bit: 129,
        name: "BID4_PRICE",
        field_name: "bid4_price",
        fmt: "<f",
        desc: "买四价",
    },
    FieldBitDef {
        bit: 130,
        name: "BID5_PRICE",
        field_name: "bid5_price",
        fmt: "<f",
        desc: "买五价",
    },
    FieldBitDef {
        bit: 131,
        name: "ASK3_PRICE",
        field_name: "ask3_price",
        fmt: "<f",
        desc: "卖三价",
    },
    FieldBitDef {
        bit: 132,
        name: "ASK4_PRICE",
        field_name: "ask4_price",
        fmt: "<f",
        desc: "卖四价",
    },
    FieldBitDef {
        bit: 133,
        name: "ASK5_PRICE",
        field_name: "ask5_price",
        fmt: "<f",
        desc: "卖五价",
    },
    FieldBitDef {
        bit: 134,
        name: "BID3_VOLUME",
        field_name: "bid3_volume",
        fmt: "<I",
        desc: "买三量",
    },
    FieldBitDef {
        bit: 135,
        name: "BID4_VOLUME",
        field_name: "bid4_volume",
        fmt: "<I",
        desc: "买四量",
    },
    FieldBitDef {
        bit: 136,
        name: "UP_COUNT",
        field_name: "up_count",
        fmt: "<I",
        desc: "上涨家数(板块) / 买五量(个股)",
    },
    FieldBitDef {
        bit: 137,
        name: "ASK3_VOLUME",
        field_name: "ask3_volume",
        fmt: "<I",
        desc: "卖三量",
    },
    FieldBitDef {
        bit: 138,
        name: "ASK4_VOLUME",
        field_name: "ask4_volume",
        fmt: "<I",
        desc: "卖四量",
    },
    FieldBitDef {
        bit: 139,
        name: "DOWN_COUNT",
        field_name: "down_count",
        fmt: "<I",
        desc: "下跌家数(板块) / 卖五量(个股)",
    },
    FieldBitDef {
        bit: 140,
        name: "BID_ASK_DIFF",
        field_name: "bid_ask_diff",
        fmt: "<i",
        desc: "委差",
    },
    FieldBitDef {
        bit: 141,
        name: "CHANGE_UP_TYPE",
        field_name: "change_up_type",
        fmt: "<i",
        desc: "封板状态",
    },
    FieldBitDef {
        bit: 142,
        name: "SAFETY_SCORE",
        field_name: "safety_score",
        fmt: "<f",
        desc: "安全分",
    },
    FieldBitDef {
        bit: 143,
        name: "HIGHLIGHT_COUNT",
        field_name: "highlight_count",
        fmt: "<f",
        desc: "亮点数",
    },
    FieldBitDef {
        bit: 144,
        name: "CHANGE_AT_1000",
        field_name: "change_at_1000",
        fmt: "<f",
        desc: "日内涨幅% 10:00",
    },
    FieldBitDef {
        bit: 145,
        name: "CHANGE_AT_1030",
        field_name: "change_at_1030",
        fmt: "<f",
        desc: "日内涨幅% 10:30",
    },
    FieldBitDef {
        bit: 146,
        name: "CHANGE_AT_1100",
        field_name: "change_at_1100",
        fmt: "<f",
        desc: "日内涨幅% 11:00",
    },
    FieldBitDef {
        bit: 147,
        name: "CHANGE_AT_1130",
        field_name: "change_at_1130",
        fmt: "<f",
        desc: "日内涨幅% 11:30",
    },
    FieldBitDef {
        bit: 148,
        name: "CHANGE_AT_1330",
        field_name: "change_at_1330",
        fmt: "<f",
        desc: "日内涨幅% 13:30",
    },
    FieldBitDef {
        bit: 149,
        name: "CHANGE_AT_1400",
        field_name: "change_at_1400",
        fmt: "<f",
        desc: "日内涨幅% 14:00",
    },
    FieldBitDef {
        bit: 150,
        name: "CHANGE_AT_1430",
        field_name: "change_at_1430",
        fmt: "<f",
        desc: "日内涨幅% 14:30",
    },
];

/// 全部字段位定义。
pub fn all_field_bits() -> &'static [FieldBitDef] {
    FIELD_BITS
}

/// 按位号查字段定义（同名别名已按 Python `IntEnum` 规则归一）。
pub fn field_bit(bit: u8) -> Option<&'static FieldBitDef> {
    FIELD_BITS.iter().find(|f| f.bit == bit)
}

/// 按规范名查字段定义。
pub fn field_bit_by_name(name: &str) -> Option<&'static FieldBitDef> {
    FIELD_BITS.iter().find(|f| f.name == name)
}

/// 控制字节起始位（152）。
pub const CTRL_BYTE: u32 = 152;
/// 非 0 = 扩展模式（含北交所等），0 = 标准模式（仅 A 股）。
pub const CTRL_EXTENDED: u32 = 1;

/// 预定义字段集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetField {
    None,
    Ohlc,
    Basic,
    Quote,
    Volume,
    Fundamental,
    Enhanced,
    AhCodeFields,
    BoardStats,
    Handicap,
    Common,
    /// 调试用全字段：位图为 20 字节 0xFF。
    Debug,
    All,
}

impl PresetField {
    /// 预设的位号列表（`Debug` 无对应位列表，返回空）。
    pub fn bits(&self) -> Vec<u8> {
        match self {
            PresetField::None => vec![],
            PresetField::Ohlc => vec![1, 2, 3, 4],
            PresetField::Basic => vec![1, 2, 3, 4, 0, 5],
            PresetField::Quote => vec![17, 18, 24, 25, 26],
            PresetField::Volume => vec![5, 7, 27, 6],
            PresetField::Fundamental => vec![10, 11, 12, 13],
            PresetField::Enhanced => vec![1, 2, 3, 4, 5, 11, 89],
            PresetField::AhCodeFields => vec![1, 2, 3, 4, 5, 74, 35, 28],
            PresetField::BoardStats => vec![93, 94, 136, 139],
            PresetField::Handicap => vec![
                17, 72, 128, 129, 130, 18, 73, 131, 132, 133, 24, 93, 134, 135, 136, 25, 94, 137,
                138, 139,
            ],
            PresetField::Common => vec![
                0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 15, 16, 21, 23, 26, 27, 30, 31, 32, 33,
                34, 35, 36, 37, 43, 48, 49, 56, 104, 105, 45,
            ],
            PresetField::Debug => vec![],
            PresetField::All => FIELD_BITS.iter().map(|f| f.bit).collect(),
        }
    }

    /// 预设名（与 Python 枚举名一致）。
    pub fn name(&self) -> &'static str {
        match self {
            PresetField::None => "NONE",
            PresetField::Ohlc => "OHLC",
            PresetField::Basic => "BASIC",
            PresetField::Quote => "QUOTE",
            PresetField::Volume => "VOLUME",
            PresetField::Fundamental => "FUNDAMENTAL",
            PresetField::Enhanced => "ENHANCED",
            PresetField::AhCodeFields => "AH_CODE_FIELDS",
            PresetField::BoardStats => "BOARD_STATS",
            PresetField::Handicap => "HANDICAP",
            PresetField::Common => "COMMON",
            PresetField::Debug => "DEBUG",
            PresetField::All => "ALL",
        }
    }
}

/// 字段选择器：支持预设 + 单字段组合（对应 Python 的 `FieldSelection`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FieldSelection {
    bits: Vec<u8>,
    debug: bool,
}

impl FieldSelection {
    /// 空选择。
    pub fn none() -> Self {
        Self {
            bits: Vec::new(),
            debug: false,
        }
    }

    /// 由预设构造。
    pub fn from_preset(preset: PresetField) -> Self {
        if preset == PresetField::Debug {
            return Self {
                bits: Vec::new(),
                debug: true,
            };
        }
        Self {
            bits: preset.bits(),
            debug: false,
        }
    }

    /// 由位号列表构造（自动去重，保持首次出现顺序）。
    pub fn from_bits<I>(bits: I) -> Self
    where
        I: IntoIterator<Item = u8>,
    {
        let mut sel = Self::none();
        for b in bits {
            sel = sel.add_bit(b);
        }
        sel
    }

    /// 追加一个字段位。
    pub fn add_bit(mut self, bit: u8) -> Self {
        if !self.bits.contains(&bit) {
            self.bits.push(bit);
        }
        self
    }

    /// 追加一个预设。
    pub fn add_preset(mut self, preset: PresetField) -> Self {
        if preset == PresetField::Debug {
            self.debug = true;
            return self;
        }
        for b in preset.bits() {
            self = self.add_bit(b);
        }
        self
    }

    /// 已选字段位。
    /// 已选字段位号（升序、去重）。
    pub fn bits(&self) -> Vec<u8> {
        let mut bits = self.bits.clone();
        bits.sort_unstable();
        bits.dedup();
        bits
    }

    /// 是否是调试全字段模式。
    pub fn is_debug(&self) -> bool {
        self.debug
    }

    /// 校验字段选择是否可表示。
    ///
    /// 字段位图只有 16 字节，位号 >= 128 的字段无法由位图表示；
    /// 参考实现会在这种情况下抛 `OverflowError`。
    pub fn validate(&self) -> crate::error::Result<()> {
        validate_field_bits(&self.bits)
    }

    /// 生成 20 字节请求位图。
    pub fn build(&self, exclude_flags: u32) -> Vec<u8> {
        if self.debug {
            return vec![0xFF; 20];
        }
        build_bitmap(&self.bits, exclude_flags)
    }
}

/// 字段位图可以表示的最大位号（128 起的位图无法表示）。
pub const MAX_FIELD_BIT: u8 = 127;

/// 将字段位选择转换为 20 字节请求位图：16 字节字段位 + 4 字节控制区。
///
/// 位 0..=127 落在前 16 字节；控制区只用于 `exclude_flags`（盘口深度 / 排除位 / 日内涨幅 / 控制字节）。
///
/// 位号 >= 128 的字段不会被写入任何区域（参考实现在这种情况下会抛
/// `OverflowError`），请先用 [`FieldSelection::validate`] 做校验。
pub fn build_bitmap(bits: &[u8], exclude_flags: u32) -> Vec<u8> {
    let mut out = vec![0u8; 20];
    for &bit in bits {
        if bit > MAX_FIELD_BIT {
            // 低层辅助函数按"忽略"处理（对应既有单测）；是否合法由
            // FieldSelection::validate() / Command::validate() 判定。
            continue;
        }
        out[bit as usize / 8] |= 1 << (bit % 8);
    }
    out[16..20].copy_from_slice(&exclude_flags.to_le_bytes());
    out
}

/// 校验字段位号是否能由 16 字节字段位图表示。
pub fn validate_field_bits(bits: &[u8]) -> crate::error::Result<()> {
    for &bit in bits {
        if bit > MAX_FIELD_BIT {
            return Err(crate::error::TdxError::InvalidArgument(format!(
                "MAC 字段位 {bit} 超出位图可表示范围（0..={MAX_FIELD_BIT}）"
            )));
        }
    }
    Ok(())
}

/// 构建 4 字节控制区。
pub fn build_exclude_flags(exclude_flags: u32) -> [u8; 4] {
    exclude_flags.to_le_bytes()
}

/// 从响应位图解析活跃字段（按位序升序）。
///
/// 只返回字段表中存在的位；未知位号被忽略。
pub fn get_active_fields(bitmap: &[u8]) -> Vec<(&'static FieldBitDef, &'static str)> {
    let mut active = Vec::new();
    for (i, &byte) in bitmap.iter().enumerate() {
        let base = i * 8;
        if base > 255 {
            break;
        }
        for bit in 0..8 {
            if byte & (1 << bit) == 0 {
                continue;
            }
            let pos = base + bit;
            if pos > 255 {
                break;
            }
            if let Some(def) = field_bit(pos as u8) {
                active.push((def, def.fmt));
            }
        }
    }
    active
}

/// A/H 股代码补齐位数（对应 Python 的 `_post_ah_code`）。
///
/// 沪深北（market 0/1）补齐 5 位，其他补齐 6 位；值为 0 时返回空串。
pub fn post_ah_code(value: u32, market: u16) -> String {
    if value == 0 {
        return String::new();
    }
    let width = if market == 0 || market == 1 { 5 } else { 6 };
    format!("{value:0width$}")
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
    fn field_table_has_122_canonical_members() {
        assert_eq!(all_field_bits().len(), 122);
        // 别名已归一：位号 -> 规范名
        assert_eq!(field_bit(0x5D).unwrap().name, "LIMIT_UP_COUNT");
        assert_eq!(field_bit(0x5E).unwrap().name, "LIMIT_DOWN_COUNT");
        assert_eq!(field_bit(0x88).unwrap().name, "UP_COUNT");
        assert_eq!(field_bit(0x8B).unwrap().name, "DOWN_COUNT");
        // 别名不再作为独立成员存在
        assert!(field_bit_by_name("BID2_VOLUME").is_none());
        assert!(field_bit_by_name("ASK2_VOLUME").is_none());
        assert!(field_bit_by_name("BID5_VOLUME").is_none());
        assert!(field_bit_by_name("ASK5_VOLUME").is_none());
    }

    #[test]
    fn field_names_are_lowercase() {
        for f in all_field_bits() {
            assert_eq!(f.field_name, f.name.to_lowercase());
        }
    }

    #[test]
    fn max_bit_is_150() {
        assert_eq!(all_field_bits().iter().map(|f| f.bit).max().unwrap(), 150);
    }

    #[test]
    fn build_bitmap_matches_reference_presets() {
        assert_eq!(
            build_bitmap(&PresetField::None.bits(), 0),
            hex_bytes("0000000000000000000000000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Ohlc.bits(), 0),
            hex_bytes("1e00000000000000000000000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Basic.bits(), 0),
            hex_bytes("3f00000000000000000000000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Quote.bits(), 0),
            hex_bytes("0000060700000000000000000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Volume.bits(), 0),
            hex_bytes("e000000800000000000000000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Fundamental.bits(), 0),
            hex_bytes("003c000000000000000000000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Enhanced.bits(), 0),
            hex_bytes("3e08000000000000000000020000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::AhCodeFields.bits(), 0),
            hex_bytes("3e00001008000000000400000000000000000000")
        );
        assert_eq!(
            build_bitmap(&PresetField::Common.bits(), 0),
            hex_bytes("fffca1cc3f280301000000000003000000000000")
        );
    }

    #[test]
    fn debug_preset_is_all_ones() {
        assert_eq!(
            FieldSelection::from_preset(PresetField::Debug).build(0),
            vec![0xFF; 20]
        );
    }

    #[test]
    fn control_area_only_holds_exclude_flags() {
        // 位 >= 128 不会被写进控制区（否则会污染 exclude_flags）
        let bm = build_bitmap(&[128, 130], 0);
        assert_eq!(bm[0], 0);
        assert_eq!(&bm[16..20], &[0, 0, 0, 0]);
        // exclude_flags 原样写入控制区
        let bm = build_bitmap(&[128], 0x0000_0002);
        assert_eq!(&bm[16..20], &[0b0000_0010, 0, 0, 0]);
    }

    #[test]
    fn high_field_bits_are_rejected() {
        assert!(validate_field_bits(&[0, 127]).is_ok());
        let err = validate_field_bits(&[128]).unwrap_err();
        assert!(err.to_string().contains("128"));
    }

    #[test]
    fn exclude_flags_builder_is_little_endian() {
        assert_eq!(build_exclude_flags(0), [0, 0, 0, 0]);
        assert_eq!(build_exclude_flags(0x0102_0304), [4, 3, 2, 1]);
    }

    #[test]
    fn active_fields_are_ascending_and_skip_unknown() {
        let bm = build_bitmap(&[0, 4, 5, 30, 200], 0);
        let active = get_active_fields(&bm[..16]);
        let names: Vec<&str> = active.iter().map(|(f, _)| f.name).collect();
        assert_eq!(names, vec!["PRE_CLOSE", "CLOSE", "VOL", "STOCK_TAG_FLAGS"]);
        assert_eq!(active[0].1, "<f");
        assert_eq!(active[1].1, "<f");
        assert_eq!(active[2].1, "<I");
    }

    #[test]
    fn active_fields_round_trip_for_common_preset() {
        let bm = build_bitmap(&PresetField::Common.bits(), 0);
        let active = get_active_fields(&bm[..16]);
        let names: Vec<&str> = active.iter().map(|(f, _)| f.name).collect();
        assert_eq!(
            names,
            vec![
                "PRE_CLOSE",
                "OPEN",
                "HIGH",
                "LOW",
                "CLOSE",
                "VOL",
                "VOL_RATIO",
                "AMOUNT",
                "TOTAL_SHARES",
                "FLOAT_SHARES",
                "EPS",
                "NET_ASSETS",
                "SECURITY_TYPE_PRICE",
                "TOTAL_MARKET_CAP_AB",
                "PE_DYNAMIC",
                "LOT_SIZE_INFO",
                "DIVIDEND_YIELD",
                "LAST_VOLUME",
                "TURNOVER",
                "STOCK_TAG_FLAGS",
                "DECIMAL_POINT",
                "BUY_PRICE_LIMIT",
                "SELL_PRICE_LIMIT",
                "PRICE_DECIMAL_INFO",
                "LOT_SIZE",
                "PRE_IOPV",
                "SPEED_PCT",
                "FLAG_KCB",
                "CIRCULATING_CAPITAL_Z",
                "PE_TTM",
                "PE_STATIC",
                "MAIN_NET_AMOUNT",
                "VOL_SPEED_PCT",
                "SHORT_TURNOVER_PCT",
            ]
        );
    }

    #[test]
    fn field_selection_merges_presets_and_bits() {
        let sel = FieldSelection::from_preset(PresetField::Basic).add_bit(7);
        assert_eq!(sel.bits(), vec![0, 1, 2, 3, 4, 5, 7]);
        let sel = FieldSelection::from_preset(PresetField::Basic).add_preset(PresetField::Volume);
        assert_eq!(sel.bits(), vec![0, 1, 2, 3, 4, 5, 6, 7, 27]);
    }

    #[test]
    fn ah_code_postprocess_pads_digits() {
        assert_eq!(post_ah_code(0, 1), "");
        assert_eq!(post_ah_code(1234, 1), "01234");
        assert_eq!(post_ah_code(1234, 2), "001234");
    }
}
