use crate::error::{Result, TdxError};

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
        loop {
            let b = *data
                .get(p)
                .ok_or_else(|| TdxError::Decode(format!("price varint 截断: offset={start}")))?;
            p += 1;
            value |= ((b & 0x7F) as i64) << bit_shift;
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
}
