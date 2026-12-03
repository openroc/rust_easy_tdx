use crate::error::{Result, TdxError};
use crate::models::enums::Market;
use crate::models::finance::FinanceInfo;

use super::base::Command;

/// 财务数据请求头（14 字节）。
const HEADER: [u8; 14] = [
    0x0C, 0x1F, 0x18, 0x76, 0x00, 0x01, 0x0B, 0x00, 0x0B, 0x00, 0x10, 0x00, 0x01, 0x00,
];

/// 财务字段区长度：1×f32 + 2×u16 + 2×u32 + 30×f32。
const FIN_SIZE: usize = 4 + 2 + 2 + 4 + 4 + 30 * 4;

/// 财务数据单位换算（协议原值为万元 / 万股）。
const SCALE: f64 = 10_000.0;

/// 获取单只股票最新财务数据。
#[derive(Debug, Clone)]
pub struct GetFinanceInfoCmd {
    pub market: Market,
    pub code: String,
}

impl GetFinanceInfoCmd {
    pub fn new(market: Market, code: impl Into<String>) -> Self {
        Self {
            market,
            code: code.into(),
        }
    }
}

impl Command for GetFinanceInfoCmd {
    type Response = FinanceInfo;

    fn build_request(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(21);
        body.extend_from_slice(&HEADER);
        body.push(self.market as u8);

        let mut code_bytes = [0u8; 6];
        let src = self.code.as_bytes();
        let len = src.len().min(6);
        code_bytes[..len].copy_from_slice(&src[..len]);
        body.extend_from_slice(&code_bytes);
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        // 前 2 字节为记录数，随后是 market + code。
        let mut pos = 2usize;
        let market_b = *body
            .get(pos)
            .ok_or_else(|| TdxError::Decode("finance_info: 数据不足".into()))?;
        pos += 1;

        let code_bytes = body
            .get(pos..pos + 6)
            .ok_or_else(|| TdxError::Decode("finance_info: 数据不足".into()))?;
        pos += 6;

        let market = Market::from_u8(market_b)
            .ok_or_else(|| TdxError::Decode(format!("finance_info 非法 market 值: {market_b}")))?;
        let code = String::from_utf8_lossy(code_bytes)
            .trim_end_matches('\0')
            .to_string();

        if body.len() < pos + FIN_SIZE {
            return Err(TdxError::Decode(format!(
                "finance_info: 需要 {} 字节财务字段，实际 {}",
                FIN_SIZE,
                body.len().saturating_sub(pos)
            )));
        }

        let mut p = pos;
        let liutong_guben = read_f32(body, &mut p)?;
        let province = read_u16(body, &mut p)?;
        let industry = read_u16(body, &mut p)?;
        let updated_date = read_u32(body, &mut p)?;
        let ipo_date = read_u32(body, &mut p)?;

        let next_f32 = |p: &mut usize| -> Result<f32> { read_f32(body, p) };

        let zong_guben = next_f32(&mut p)?;
        let guojia_gu = next_f32(&mut p)?;
        let faqiren_faren_gu = next_f32(&mut p)?;
        let faren_gu = next_f32(&mut p)?;
        let b_gu = next_f32(&mut p)?;
        let h_gu = next_f32(&mut p)?;
        let zhigong_gu = next_f32(&mut p)?;
        let zong_zichan = next_f32(&mut p)?;
        let liudong_zichan = next_f32(&mut p)?;
        let guding_zichan = next_f32(&mut p)?;
        let wuxing_zichan = next_f32(&mut p)?;
        let gudong_renshu = next_f32(&mut p)?;
        let liudong_fuzhai = next_f32(&mut p)?;
        let changqi_fuzhai = next_f32(&mut p)?;
        let ziben_gongjijin = next_f32(&mut p)?;
        let jing_zichan = next_f32(&mut p)?;
        let zhuying_shouru = next_f32(&mut p)?;
        let zhuying_lirun = next_f32(&mut p)?;
        let yingshou_zhangkuan = next_f32(&mut p)?;
        let yingye_lirun = next_f32(&mut p)?;
        let touzi_shouyu = next_f32(&mut p)?;
        let jingying_xianjinliu = next_f32(&mut p)?;
        let zong_xianjinliu = next_f32(&mut p)?;
        let cunhuo = next_f32(&mut p)?;
        let lirun_zonghe = next_f32(&mut p)?;
        let shuihou_lirun = next_f32(&mut p)?;
        let jing_lirun = next_f32(&mut p)?;
        let weifen_lirun = next_f32(&mut p)?;
        let meigujing_zichan = next_f32(&mut p)?;
        let reserve2 = next_f32(&mut p)?;

        Ok(FinanceInfo {
            market,
            code,
            liutong_guben: liutong_guben as f64 * SCALE,
            zong_guben: zong_guben as f64 * SCALE,
            guojia_gu: guojia_gu as f64 * SCALE,
            faqiren_faren_gu: faqiren_faren_gu as f64 * SCALE,
            faren_gu: faren_gu as f64 * SCALE,
            b_gu: b_gu as f64 * SCALE,
            h_gu: h_gu as f64 * SCALE,
            zhigong_gu: zhigong_gu as f64 * SCALE,
            province,
            industry,
            updated_date,
            ipo_date,
            gudong_renshu: gudong_renshu as f64,
            zong_zichan: zong_zichan as f64 * SCALE,
            liudong_zichan: liudong_zichan as f64 * SCALE,
            guding_zichan: guding_zichan as f64 * SCALE,
            wuxing_zichan: wuxing_zichan as f64 * SCALE,
            liudong_fuzhai: liudong_fuzhai as f64 * SCALE,
            changqi_fuzhai: changqi_fuzhai as f64 * SCALE,
            ziben_gongjijin: ziben_gongjijin as f64 * SCALE,
            jing_zichan: jing_zichan as f64 * SCALE,
            zhuying_shouru: zhuying_shouru as f64 * SCALE,
            zhuying_lirun: zhuying_lirun as f64 * SCALE,
            yingshou_zhangkuan: yingshou_zhangkuan as f64 * SCALE,
            yingye_lirun: yingye_lirun as f64 * SCALE,
            touzi_shouyu: touzi_shouyu as f64 * SCALE,
            jingying_xianjinliu: jingying_xianjinliu as f64 * SCALE,
            zong_xianjinliu: zong_xianjinliu as f64 * SCALE,
            cunhuo: cunhuo as f64 * SCALE,
            lirun_zonghe: lirun_zonghe as f64 * SCALE,
            shuihou_lirun: shuihou_lirun as f64 * SCALE,
            jing_lirun: jing_lirun as f64 * SCALE,
            weifen_lirun: weifen_lirun as f64 * SCALE,
            meigujing_zichan: meigujing_zichan as f64,
            reserve2: reserve2 as f64,
        })
    }
}

fn read_f32(body: &[u8], pos: &mut usize) -> Result<f32> {
    let bytes: [u8; 4] = body
        .get(*pos..*pos + 4)
        .ok_or_else(|| TdxError::Decode("finance_info: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("finance_info: 数据不足".into()))?;
    *pos += 4;
    Ok(f32::from_le_bytes(bytes))
}

fn read_u16(body: &[u8], pos: &mut usize) -> Result<u16> {
    let bytes: [u8; 2] = body
        .get(*pos..*pos + 2)
        .ok_or_else(|| TdxError::Decode("finance_info: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("finance_info: 数据不足".into()))?;
    *pos += 2;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(body: &[u8], pos: &mut usize) -> Result<u32> {
    let bytes: [u8; 4] = body
        .get(*pos..*pos + 4)
        .ok_or_else(|| TdxError::Decode("finance_info: 数据不足".into()))?
        .try_into()
        .map_err(|_| TdxError::Decode("finance_info: 数据不足".into()))?;
    *pos += 4;
    Ok(u32::from_le_bytes(bytes))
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

    const FIXTURE_HEX: &str = include_str!("../../../../tests/fixtures/finance_info.hex");

    #[test]
    fn parse_fixture() {
        let cmd = GetFinanceInfoCmd::new(Market::Sh, "600000");
        let info = cmd.parse_response(&hex_bytes(FIXTURE_HEX)).unwrap();

        assert_eq!(info.market, Market::Sh);
        assert_eq!(info.code, "600000");
        assert!((info.liutong_guben - 33_305_837_500.0).abs() < 1e6);
        assert!((info.zong_guben - 33_305_837_500.0).abs() < 1e6);
        assert!((info.meigujing_zichan - 22.13).abs() < 0.1);
    }

    #[test]
    fn request_bytes() {
        let cmd = GetFinanceInfoCmd::new(Market::Sh, "600000");
        assert_eq!(
            cmd.build_request(),
            hex_bytes("0c1f187600010b000b001000010001363030303030")
        );
    }

    #[test]
    fn truncated_is_error() {
        let cmd = GetFinanceInfoCmd::new(Market::Sh, "600000");
        assert!(cmd.parse_response(&[0x01, 0x00, 0x01]).is_err());
    }
}
