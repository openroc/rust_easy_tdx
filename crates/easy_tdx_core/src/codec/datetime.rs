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
    check_ymdhm(year, month, day, hour, minute, "minute datetime")?;
    Ok((year, month, day, hour, minute, pos + 4))
}

fn get_datetime_day(data: &[u8], pos: usize) -> Result<(i32, u32, u32, u32, u32, usize)> {
    let zipday = read_u32(data, pos, "day datetime")?;
    let year = (zipday / 10000) as i32;
    let month = ((zipday % 10000) / 100) as u32;
    let day = (zipday % 100) as u32;
    check_ymdhm(year, month, day, 15, 0, "day datetime")?;
    Ok((year, month, day, 15, 0, pos + 4))
}

/// 校验解析出的日期/时间在合理范围内。
///
/// 服务器返回的时间字段有时会异常（如月份为 0），
/// 直接传给 pandas 会得到无法解释的日期，这里提前报错。
fn check_ymdhm(year: i32, month: u32, day: u32, hour: u32, minute: u32, ctx: &str) -> Result<()> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return Err(TdxError::Decode(format!(
            "{ctx}: 日期/时间非法 ({year}-{month}-{day} {hour}:{minute})"
        )));
    }
    Ok(())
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
}
