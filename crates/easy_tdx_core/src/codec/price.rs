use crate::error::{Result, TdxError};

/// 价格变长整数最多允许的续字节数量。
///
/// 首个字节占 6 位，之后每个续字节占 7 位；8 个续字节共 62 位，仍在 `i64`
/// 范围内。超过这个上限说明数据已损坏，必须报错而不是继续左移（否则会 panic
/// 或在 release 构建下静默算出错误价格）。
const MAX_CONTINUATION_BYTES: u32 = 8;

pub fn get_price(data: &[u8], pos: usize) -> Result<(i64, usize)> {
    let start = pos;
    let mut p = pos;
    let first = *data
        .get(p)
        .ok_or_else(|| TdxError::Decode(format!("price varint 截断: offset={start}")))?;
    p += 1;
    let mut value = (first & 0x3F) as i64;
    let negative = first & 0x40 != 0;
    let mut bit_shift = 6u32;

    if first & 0x80 != 0 {
        let mut continuation = 0u32;
        loop {
            let b = *data
                .get(p)
                .ok_or_else(|| TdxError::Decode(format!("price varint 截断: offset={start}")))?;
            p += 1;
            continuation += 1;
            if continuation > MAX_CONTINUATION_BYTES {
                return Err(TdxError::Decode(format!(
                    "price varint 过长: offset={start}"
                )));
            }
            let shifted = ((b & 0x7F) as i64)
                .checked_shl(bit_shift)
                .ok_or_else(|| TdxError::Decode(format!("price varint 溢出: offset={start}")))?;
            value |= shifted;
            bit_shift += 7;
            if b & 0x80 == 0 {
                break;
            }
        }
    }
    Ok((if negative { -value } else { value }, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_single_byte() {
        assert_eq!(get_price(&[0x0A], 0).unwrap(), (10, 1));
        assert_eq!(get_price(&[0x4A], 0).unwrap(), (-10, 1));
    }

    #[test]
    fn decode_multi_byte() {
        // 1000 = 0b1111101000 -> low 6 bits=0x28, next 7 bits=0x0F
        assert_eq!(get_price(&[0xA8, 0x0F], 0).unwrap(), (1000, 2));
    }

    #[test]
    fn truncated() {
        assert!(get_price(&[0x80], 0).is_err());
    }

    #[test]
    fn too_long_varint_is_error() {
        // 10 个续字节：旧实现会 panic（debug）或静默算错（release）。
        let data = [0x80u8; 12];
        assert!(get_price(&data, 0).is_err());
    }

    #[test]
    fn long_but_valid_varint_is_accepted() {
        // 8 个续字节仍在 i64 范围内，应正常解析。
        let mut data = vec![0x80u8; 8];
        data.push(0x01);
        let (value, pos) = get_price(&data, 0).unwrap();
        assert_eq!(pos, 9);
        assert_eq!(value, 1i64 << 55);
    }
}
