#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Market {
    Sz = 0,
    Sh = 1,
    Bj = 2,
}

impl Market {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Sz),
            1 => Some(Self::Sh),
            2 => Some(Self::Bj),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sz => "SZ",
            Self::Sh => "SH",
            Self::Bj => "BJ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum KlineCategory {
    Min5 = 0,
    Min15 = 1,
    Min30 = 2,
    Min60 = 3,
    Day = 4,
    Week = 5,
    Month = 6,
    Min1 = 7,
    Min3 = 8,
    Year = 9,
    Season = 10,
    YearAlt = 11,
}

impl KlineCategory {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Min5),
            1 => Some(Self::Min15),
            2 => Some(Self::Min30),
            3 => Some(Self::Min60),
            4 => Some(Self::Day),
            5 => Some(Self::Week),
            6 => Some(Self::Month),
            7 => Some(Self::Min1),
            8 => Some(Self::Min3),
            9 => Some(Self::Year),
            10 => Some(Self::Season),
            11 => Some(Self::YearAlt),
            _ => None,
        }
    }
}
