//! 通达信 TCP 的两种时间字段解码。
//!
//! **不做日期合法性校验**：与参考实现 `easy_tdx.codec.datetime_` 保持一致，
//! 服务器返回的年月日时分原样交给上层（pandas 层再按需处理）。
//!
//! 之前这里会校验「月份 1-12 / 日 1-31 / 时 0-23」，看似更安全，实际有两个
//! 问题：
//!
//! 1. 与参考实现不一致：参考实现会原样返回这些字段（例如「2 月 30 日」），
//!    我们却直接报错，模型层（`as_models=True`）拿不到数据；
//! 2. 更糟的是，K 线解析把「解码失败」当成「响应被截断」，会**静默丢掉**
//!    该条之后的全部记录（参考实现只在数据真的不够时才丢尾条）。

use crate::error::{Result, TdxError};
use crate::models::enums::KlineCategory;

fn read_u16(data: &[u8], pos: usize, ctx: &str) -> Result<u16> {
    let bytes: [u8; 2] = data
        .get(pos..pos + 2)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(data: &[u8], pos: usize, ctx: &str) -> Result<u32> {
    let bytes: [u8; 4] = data
        .get(pos..pos + 4)
        .ok_or_else(|| TdxError::Decode(format!("{ctx}: 数据不足")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("{ctx}: 数据不足")))?;
    Ok(u32::from_le_bytes(bytes))
}

fn get_datetime_minute(data: &[u8], pos: usize) -> Result<(i32, u32, u32, u32, u32, usize)> {
    let zipday = read_u16(data, pos, "minute datetime")?;
    let tminutes = read_u16(data, pos + 2, "minute datetime")?;
    let year = (zipday >> 11) as i32 + 2004;
    let month = ((zipday % 2048) / 100) as u32;
    let day = ((zipday % 2048) % 100) as u32;
    let hour = (tminutes / 60) as u32;
    let minute = (tminutes % 60) as u32;
    Ok((year, month, day, hour, minute, pos + 4))
}

fn get_datetime_day(data: &[u8], pos: usize) -> Result<(i32, u32, u32, u32, u32, usize)> {
    let zipday = read_u32(data, pos, "day datetime")?;
    let year = (zipday / 10000) as i32;
    let month = ((zipday % 10000) / 100) as u32;
    let day = (zipday % 100) as u32;
    Ok((year, month, day, 15, 0, pos + 4))
}

/// 解析 2 字节时间（自 00:00 起的分钟数）。
pub fn get_time(data: &[u8], pos: usize) -> Result<(u32, u32, usize)> {
    let tminutes = read_u16(data, pos, "trade time")?;
    Ok((tminutes as u32 / 60, tminutes as u32 % 60, pos + 2))
}

/// 按 `KlineCategory` 解析 K 线时间字段。
pub fn get_datetime(
    category: KlineCategory,
    data: &[u8],
    pos: usize,
) -> Result<(i32, u32, u32, u32, u32, usize)> {
    if (category as u8) < 4 || matches!(category, KlineCategory::Min1 | KlineCategory::Min3) {
        get_datetime_minute(data, pos)
    } else {
        get_datetime_day(data, pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minute_datetime() {
        // zipday 0x3CCE -> year 2011, month 12, day 30; tminutes 0x04B0 -> 20:00
        let data = [0xCE, 0x3C, 0xB0, 0x04];
        assert_eq!(
            get_datetime(KlineCategory::Min5, &data, 0).unwrap(),
            (2011, 12, 30, 20, 0, 4)
        );
    }

    #[test]
    fn day_datetime() {
        let data = 20260403u32.to_le_bytes();
        assert_eq!(
            get_datetime(KlineCategory::Day, &data, 0).unwrap(),
            (2026, 4, 3, 15, 0, 4)
        );
    }

    #[test]
    fn truncated() {
        assert!(get_datetime(KlineCategory::Day, &[0, 0], 0).is_err());
    }

    #[test]
    fn trade_time() {
        // 0x04B0 = 1200 分钟 = 20:00
        let data = [0xB0, 0x04];
        assert_eq!(get_time(&data, 0).unwrap(), (20, 0, 2));
    }

    #[test]
    fn invalid_calendar_dates_are_passed_through() {
        // 2026-02-30（假日期）与 2026-00-00（零日期）：与参考实现一致，
        // 原样返回，不在解码阶段报错（否则会静默丢掉后续 K 线记录）。
        let fake = 20260230u32.to_le_bytes();
        assert_eq!(
            get_datetime(KlineCategory::Day, &fake, 0).unwrap(),
            (2026, 2, 30, 15, 0, 4)
        );
        let zero = 0u32.to_le_bytes();
        assert_eq!(
            get_datetime(KlineCategory::Day, &zero, 0).unwrap(),
            (0, 0, 0, 15, 0, 4)
        );
    }

    #[test]
    fn out_of_range_hour_is_passed_through() {
        // 分钟格式：tminutes = 0xFFFF -> 65535 分钟 = 1092 小时。
        let data = [0xCE, 0x3C, 0xFF, 0xFF];
        assert_eq!(
            get_datetime(KlineCategory::Min5, &data, 0).unwrap(),
            (2011, 12, 30, 1092, 15, 4)
        );
    }
}
