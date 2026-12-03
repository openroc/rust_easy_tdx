use crate::error::{Result, TdxError};

fn pow2(exp: i32) -> f64 {
    2f64.powi(exp)
}

pub fn decode_volume(ivol: u32) -> f64 {
    if ivol == 0 {
        return 0.0;
    }
    let logpoint = ((ivol >> 24) & 0xFF) as i32;
    let hleax = (ivol >> 16) & 0xFF;
    let lheax = (ivol >> 8) & 0xFF;
    let lleax = ivol & 0xFF;

    let base = pow2(logpoint * 2 - 0x7F);
    let exp_h = logpoint * 2 - 0x86;
    let hi = if hleax > 0x80 {
        pow2(exp_h) * 128.0 + (hleax & 0x7F) as f64 * pow2(exp_h + 1)
    } else {
        pow2(exp_h) * hleax as f64
    };
    let mut mid = pow2(logpoint * 2 - 0x8E) * lheax as f64;
    let mut lo = pow2(logpoint * 2 - 0x96) * lleax as f64;
    if hleax & 0x80 != 0 {
        mid *= 2.0;
        lo *= 2.0;
    }
    base + hi + mid + lo
}

pub fn get_volume(data: &[u8], pos: usize) -> Result<(f64, usize)> {
    let bytes: [u8; 4] = data
        .get(pos..pos + 4)
        .ok_or_else(|| TdxError::Decode(format!("volume: 需要 4 字节，偏移 {pos}")))?
        .try_into()
        .map_err(|_| TdxError::Decode(format!("volume: 需要 4 字节，偏移 {pos}")))?;
    Ok((decode_volume(u32::from_le_bytes(bytes)), pos + 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero() {
        assert_eq!(get_volume(&[0, 0, 0, 0], 0).unwrap(), (0.0, 4));
    }

    #[test]
    fn non_zero() {
        let (v, p) = get_volume(&[0x60, 0x00, 0x00, 0x00], 0).unwrap();
        assert!(v > 0.0);
        assert_eq!(p, 4);
    }
}
