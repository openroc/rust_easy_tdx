pub mod async_conn;
pub mod async_ex;
pub mod ex;
pub mod sync;

use std::time::Duration;

use crate::error::{Result, TdxError};

/// 把用户传入的超时秒数转换为 [`Duration`]。
///
/// `Duration::from_secs_f64` 对负数 / NaN / 溢出值会 panic，这里统一拦截并返回
/// `InvalidArgument`，避免把用户配置（`config.json` / 环境变量 / Python 参数）里的
/// 非法值变成 panic。
pub fn timeout_duration(timeout: f64) -> Result<Duration> {
    if !timeout.is_finite() || timeout <= 0.0 {
        return Err(TdxError::InvalidArgument(format!(
            "无效的超时值: {timeout}"
        )));
    }
    Duration::try_from_secs_f64(timeout)
        .map_err(|_| TdxError::InvalidArgument(format!("无效的超时值: {timeout}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_timeout_is_accepted() {
        assert_eq!(timeout_duration(1.5).unwrap(), Duration::from_secs_f64(1.5));
    }

    #[test]
    fn invalid_timeout_is_rejected_instead_of_panicking() {
        for bad in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0] {
            let err = timeout_duration(bad).unwrap_err();
            assert!(
                matches!(err, TdxError::InvalidArgument(_)),
                "expected InvalidArgument for {bad}, got {err:?}"
            );
        }
    }
}
