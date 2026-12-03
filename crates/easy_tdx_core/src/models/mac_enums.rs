//! MAC 协议枚举常量（对应 Python `easy_tdx.mac.enums`）。
//!
//! 所有枚举的数值与 Python `IntEnum` 完全一致；未知数值用 `from_*` 返回 `None`。

macro_rules! int_enum {
    ($name:ident, $repr:ty, { $( $variant:ident = $value:expr ),* $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr($repr)]
        pub enum $name {
            $( $variant = $value ),*
        }

        impl $name {
            /// 枚举的原始数值。
            pub fn value(self) -> $repr {
                self as $repr
            }
        }
    };
}

int_enum!(Period, u16, {
    Min5 = 0,
    Min15 = 1,
    Min30 = 2,
    Min60 = 3,
    Daily = 4,
    Weekly = 5,
    Monthly = 6,
    Min1 = 7,
    Mins = 8,
    Days = 9,
    Quarterly = 10,
    Yearly = 11,
    Seconds = 13,
});

impl Period {
    /// 由数值构造。
    pub fn from_u16(value: u16) -> Option<Self> {
        Some(match value {
            0 => Period::Min5,
            1 => Period::Min15,
            2 => Period::Min30,
            3 => Period::Min60,
            4 => Period::Daily,
            5 => Period::Weekly,
            6 => Period::Monthly,
            7 => Period::Min1,
            8 => Period::Mins,
            9 => Period::Days,
            10 => Period::Quarterly,
            11 => Period::Yearly,
            13 => Period::Seconds,
            _ => return None,
        })
    }
}

int_enum!(Adjust, u8, {
    None = 0,
    Qfq = 1,
    Hfq = 2,
});

impl Adjust {
    /// 由数值构造。
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => Adjust::None,
            1 => Adjust::Qfq,
            2 => Adjust::Hfq,
            _ => return None,
        })
    }
}

int_enum!(BoardType, u8, {
    Hy = 0,
    Hy2 = 1,
    Gn = 3,
    Fg = 4,
    Dq = 5,
    Other = 6,
    YjLevel1 = 7,
    YjLevel2 = 8,
    YjLevel3 = 9,
    All = 255,
});

impl BoardType {
    /// 由数值构造。
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => BoardType::Hy,
            1 => BoardType::Hy2,
            3 => BoardType::Gn,
            4 => BoardType::Fg,
            5 => BoardType::Dq,
            6 => BoardType::Other,
            7 => BoardType::YjLevel1,
            8 => BoardType::YjLevel2,
            9 => BoardType::YjLevel3,
            255 => BoardType::All,
            _ => return None,
        })
    }
}

int_enum!(ExBoardType, u8, {
    HkAll = 0,
    HkGn = 1,
    HkHy = 2,
    UsAll = 3,
    UsGn = 4,
    UsHy = 5,
});

impl ExBoardType {
    /// 由数值构造。
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => ExBoardType::HkAll,
            1 => ExBoardType::HkGn,
            2 => ExBoardType::HkHy,
            3 => ExBoardType::UsAll,
            4 => ExBoardType::UsGn,
            5 => ExBoardType::UsHy,
            _ => return None,
        })
    }
}

int_enum!(Category, u32, {
    Sh = 0,
    Sz = 2,
    A = 6,
    B = 7,
    Kcb = 8,
    Bj = 12,
    Cyb = 14,
    BoardAll = 10000,
    BoardHy = 10001,
    BoardHy2 = 10002,
    BoardGn = 10004,
    BoardFg = 10005,
    BoardDq = 10006,
    BoardOther = 10007,
    BoardYjLevel1 = 10008,
    BoardYjLevel2 = 10009,
    BoardYjLevel3 = 10010,
    Hgt = 0x2AF9,
    Sgt = 0x2B01,
    Fxjs = 0x2AFF,
    Etf = 0x2AFD,
    Lof = 0x2B04,
    Zs = 0x2B2C,
});

impl Category {
    /// 由数值构造。
    pub fn from_u32(value: u32) -> Option<Self> {
        Some(match value {
            0 => Category::Sh,
            2 => Category::Sz,
            6 => Category::A,
            7 => Category::B,
            8 => Category::Kcb,
            12 => Category::Bj,
            14 => Category::Cyb,
            10000 => Category::BoardAll,
            10001 => Category::BoardHy,
            10002 => Category::BoardHy2,
            10004 => Category::BoardGn,
            10005 => Category::BoardFg,
            10006 => Category::BoardDq,
            10007 => Category::BoardOther,
            10008 => Category::BoardYjLevel1,
            10009 => Category::BoardYjLevel2,
            10010 => Category::BoardYjLevel3,
            0x2AF9 => Category::Hgt,
            0x2B01 => Category::Sgt,
            0x2AFF => Category::Fxjs,
            0x2AFD => Category::Etf,
            0x2B04 => Category::Lof,
            0x2B2C => Category::Zs,
            _ => return None,
        })
    }
}

int_enum!(SortType, u16, {
    Code = 0x00,
    Name = 0x01,
    PreClose = 0x02,
    Open = 0x03,
    High = 0x04,
    Low = 0x05,
    Price = 0x06,
    Bid = 0x07,
    Ask = 0x08,
    Volume = 0x09,
    TotalAmount = 0x0A,
    LastVolume = 0x0B,
    Change = 0x0C,
    ChangePct = 0x0E,
    AmplitudePct = 0x0F,
    Avg = 0x10,
    PeDynamic = 0x11,
    EntrustRatio = 0x12,
    InsideVolume = 0x13,
    OutsideVolume = 0x14,
    InOutRatio = 0x15,
    BidVolume = 0x17,
    AskVolume = 0x18,
    LockedRatio = 0x1B,
    LockedAmount = 0x1C,
    OpenAmount = 0x1D,
    OpenTurnoverPct = 0x1E,
    VolRatio = 0x23,
    TurnoverRate = 0x24,
    FloatShares = 0x25,
    FloatMarketCap = 0x26,
    TotalMarketCapAb = 0x27,
    UnmatchedVolume = 0x2A,
    StrengthPct = 0x2D,
    SpeedPct = 0x2E,
    Activity = 0x2F,
    ShortTurnoverPct = 0xCC,
    VolSpeedPct = 0xD0,
    MainNetAmount = 0xD4,
    MainNetRatio = 0xD7,
    AuctionLimitBuy = 0x102,
    Amount2M = 0x10C,
    OpenSnatchPct = 0x10A,
    OpenPct = 0x119,
    HighPct = 0x11A,
    LowPct = 0x11B,
    AvgChangePct = 0x11C,
    DrawdownPct = 0x11E,
    AttackPct = 0x11F,
});

impl SortType {
    /// 由数值构造。
    pub fn from_u16(value: u16) -> Option<Self> {
        Some(match value {
            0x00 => SortType::Code,
            0x01 => SortType::Name,
            0x02 => SortType::PreClose,
            0x03 => SortType::Open,
            0x04 => SortType::High,
            0x05 => SortType::Low,
            0x06 => SortType::Price,
            0x07 => SortType::Bid,
            0x08 => SortType::Ask,
            0x09 => SortType::Volume,
            0x0A => SortType::TotalAmount,
            0x0B => SortType::LastVolume,
            0x0C => SortType::Change,
            0x0E => SortType::ChangePct,
            0x0F => SortType::AmplitudePct,
            0x10 => SortType::Avg,
            0x11 => SortType::PeDynamic,
            0x12 => SortType::EntrustRatio,
            0x13 => SortType::InsideVolume,
            0x14 => SortType::OutsideVolume,
            0x15 => SortType::InOutRatio,
            0x17 => SortType::BidVolume,
            0x18 => SortType::AskVolume,
            0x1B => SortType::LockedRatio,
            0x1C => SortType::LockedAmount,
            0x1D => SortType::OpenAmount,
            0x1E => SortType::OpenTurnoverPct,
            0x23 => SortType::VolRatio,
            0x24 => SortType::TurnoverRate,
            0x25 => SortType::FloatShares,
            0x26 => SortType::FloatMarketCap,
            0x27 => SortType::TotalMarketCapAb,
            0x2A => SortType::UnmatchedVolume,
            0x2D => SortType::StrengthPct,
            0x2E => SortType::SpeedPct,
            0x2F => SortType::Activity,
            0xCC => SortType::ShortTurnoverPct,
            0xD0 => SortType::VolSpeedPct,
            0xD4 => SortType::MainNetAmount,
            0xD7 => SortType::MainNetRatio,
            0x102 => SortType::AuctionLimitBuy,
            0x10A => SortType::OpenSnatchPct,
            0x10C => SortType::Amount2M,
            0x119 => SortType::OpenPct,
            0x11A => SortType::HighPct,
            0x11B => SortType::LowPct,
            0x11C => SortType::AvgChangePct,
            0x11E => SortType::DrawdownPct,
            0x11F => SortType::AttackPct,
            _ => return None,
        })
    }
}

int_enum!(SortOrder, u8, {
    None = 0,
    Desc = 1,
    Asc = 2,
});

impl SortOrder {
    /// 由数值构造。
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => SortOrder::None,
            1 => SortOrder::Desc,
            2 => SortOrder::Asc,
            _ => return None,
        })
    }
}

int_enum!(FilterType, u8, {
    New = 1,
    Kc = 2,
    St = 4,
    Cy = 8,
    HkConnect = 16,
    Bj = 32,
    Approval = 64,
    Registration = 128,
});

impl FilterType {
    /// 由数值构造。
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            1 => FilterType::New,
            2 => FilterType::Kc,
            4 => FilterType::St,
            8 => FilterType::Cy,
            16 => FilterType::HkConnect,
            32 => FilterType::Bj,
            64 => FilterType::Approval,
            128 => FilterType::Registration,
            _ => return None,
        })
    }
}

int_enum!(ExMarket, u16, {
    TempStock = 1,
    ZzFuturesOption = 4,
    DlFuturesOption = 5,
    ShFuturesOption = 6,
    CffexOption = 7,
    ShStockOption = 8,
    SzStockOption = 9,
    BasicFx = 10,
    CrossFx = 11,
    IntlIndex = 12,
    ComexFutures = 16,
    NymexFutures = 17,
    CbotFutures = 18,
    HkFinancialFutures = 23,
    HkFinancialOptions = 24,
    HkStockFutures = 25,
    HkStockOptions = 26,
    HkIndex = 27,
    ZzFutures = 28,
    DlFutures = 29,
    ShFutures = 30,
    HkMainBoard = 31,
    OpenEndFund = 33,
    MonetaryFund = 34,
    MacroIndicator = 38,
    FuturesIndex = 42,
    BToH = 43,
    Neeq = 44,
    ShGold = 46,
    CffexFutures = 47,
    HkGem = 48,
    HkFund = 49,
    TreasuryValuation = 54,
    SunshinePrivateFund = 56,
    BrokerCollectiveFinance = 57,
    BrokerMonetaryFinance = 58,
    MainFuturesContract = 60,
    CsiIndex = 62,
    GzArbitrageFutures = 65,
    GzFutures = 66,
    GzOptions = 67,
    RiskControlIndex = 68,
    HuazhengIndex = 69,
    ExtendedSectorIndex = 70,
    HkStockGgt = 71,
    GeStock = 73,
    UsStock = 74,
    SgStock = 78,
    MoneyMarket = 91,
    FundValuation = 93,
    HkDarkPool = 98,
    CodeMirror = 100,
    SzseIndex = 102,
});

impl ExMarket {
    /// 由数值构造。
    pub fn from_u16(value: u16) -> Option<Self> {
        Some(match value {
            1 => ExMarket::TempStock,
            4 => ExMarket::ZzFuturesOption,
            5 => ExMarket::DlFuturesOption,
            6 => ExMarket::ShFuturesOption,
            7 => ExMarket::CffexOption,
            8 => ExMarket::ShStockOption,
            9 => ExMarket::SzStockOption,
            10 => ExMarket::BasicFx,
            11 => ExMarket::CrossFx,
            12 => ExMarket::IntlIndex,
            16 => ExMarket::ComexFutures,
            17 => ExMarket::NymexFutures,
            18 => ExMarket::CbotFutures,
            23 => ExMarket::HkFinancialFutures,
            24 => ExMarket::HkFinancialOptions,
            25 => ExMarket::HkStockFutures,
            26 => ExMarket::HkStockOptions,
            27 => ExMarket::HkIndex,
            28 => ExMarket::ZzFutures,
            29 => ExMarket::DlFutures,
            30 => ExMarket::ShFutures,
            31 => ExMarket::HkMainBoard,
            33 => ExMarket::OpenEndFund,
            34 => ExMarket::MonetaryFund,
            38 => ExMarket::MacroIndicator,
            42 => ExMarket::FuturesIndex,
            43 => ExMarket::BToH,
            44 => ExMarket::Neeq,
            46 => ExMarket::ShGold,
            47 => ExMarket::CffexFutures,
            48 => ExMarket::HkGem,
            49 => ExMarket::HkFund,
            54 => ExMarket::TreasuryValuation,
            56 => ExMarket::SunshinePrivateFund,
            57 => ExMarket::BrokerCollectiveFinance,
            58 => ExMarket::BrokerMonetaryFinance,
            60 => ExMarket::MainFuturesContract,
            62 => ExMarket::CsiIndex,
            65 => ExMarket::GzArbitrageFutures,
            66 => ExMarket::GzFutures,
            67 => ExMarket::GzOptions,
            68 => ExMarket::RiskControlIndex,
            69 => ExMarket::HuazhengIndex,
            70 => ExMarket::ExtendedSectorIndex,
            71 => ExMarket::HkStockGgt,
            73 => ExMarket::GeStock,
            74 => ExMarket::UsStock,
            78 => ExMarket::SgStock,
            91 => ExMarket::MoneyMarket,
            93 => ExMarket::FundValuation,
            98 => ExMarket::HkDarkPool,
            100 => ExMarket::CodeMirror,
            102 => ExMarket::SzseIndex,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_match_reference() {
        assert_eq!(Period::Daily.value(), 4);
        assert_eq!(Period::Seconds.value(), 13);
        assert_eq!(Adjust::Qfq.value(), 1);
        assert_eq!(BoardType::All.value(), 255);
        assert_eq!(Category::Sh.value(), 0);
        assert_eq!(Category::A.value(), 6);
        assert_eq!(Category::BoardGn.value(), 10004);
        assert_eq!(Category::Hgt.value(), 0x2AF9);
        assert_eq!(Category::Zs.value(), 0x2B2C);
        assert_eq!(SortType::ChangePct.value(), 0x0E);
        assert_eq!(SortType::AttackPct.value(), 0x11F);
        assert_eq!(SortOrder::Desc.value(), 1);
        assert_eq!(FilterType::Registration.value(), 128);
        assert_eq!(ExMarket::SzseIndex.value(), 102);
        assert_eq!(ExBoardType::UsHy.value(), 5);
    }

    #[test]
    fn from_value_round_trips() {
        for p in [
            Period::Min5,
            Period::Min15,
            Period::Min30,
            Period::Min60,
            Period::Daily,
            Period::Weekly,
            Period::Monthly,
            Period::Min1,
            Period::Mins,
            Period::Days,
            Period::Quarterly,
            Period::Yearly,
            Period::Seconds,
        ] {
            assert_eq!(Period::from_u16(p.value()), Some(p));
        }
        assert_eq!(Period::from_u16(12), None);
        assert_eq!(Category::from_u32(0x2AFF), Some(Category::Fxjs));
        assert_eq!(Category::from_u32(999), None);
        assert_eq!(SortType::from_u16(0x102), Some(SortType::AuctionLimitBuy));
        assert_eq!(SortType::from_u16(0x0D), None);
    }
}
