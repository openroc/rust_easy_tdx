//! 扩展行情商品列表行情（GetInstrumentQuoteList）。

use crate::error::{Result, TdxError};
use crate::models::ex::{ExQuoteListRow, ExQuoteValue};

use super::super::base::Command;
use super::util::{decode_gbk_strip_nul, read_f32, read_u16, read_u32};

/// 期货类别。
pub const EX_CATEGORY_FUTURES: i32 = 3;
/// 港股类别。
pub const EX_CATEGORY_HK_STOCKS: i32 = 2;

/// 按类别获取商品行情列表（期货/港股等）。
#[derive(Debug, Clone, Copy)]
pub struct GetExInstrumentQuoteListCmd {
    pub market: u8,
    pub category: i32,
    pub start: u16,
    pub count: u16,
}

impl GetExInstrumentQuoteListCmd {
    pub fn new(market: u8, category: i32, start: u16, count: u16) -> Self {
        Self {
            market,
            category,
            start,
            count,
        }
    }
}

/// 构造一条有序字段记录。
fn row(fields: Vec<(&str, ExQuoteValue)>) -> ExQuoteListRow {
    ExQuoteListRow {
        fields: fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    }
}

fn int(v: u32) -> ExQuoteValue {
    ExQuoteValue::Int(v as i64)
}

fn float(v: f64) -> ExQuoteValue {
    ExQuoteValue::Float(v)
}

impl Command for GetExInstrumentQuoteListCmd {
    type Response = Vec<ExQuoteListRow>;

    fn build_request(&self) -> Vec<u8> {
        let mut body = vec![
            0x01, 0xc1, 0x06, 0x0b, 0x00, 0x02, 0x0b, 0x00, 0x0b, 0x00, 0x00, 0x24,
        ];
        body.push(self.market);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&self.start.to_le_bytes());
        body.extend_from_slice(&self.count.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body
    }

    fn parse_response(&self, body: &[u8]) -> Result<Self::Response> {
        if body.len() < 2 {
            return Ok(Vec::new());
        }
        let num = read_u16(body, 0, "ex quote list count")?;
        let mut pos = 2usize;
        let mut results: Vec<ExQuoteListRow> = Vec::new();
        for _ in 0..num {
            if pos + 10 > body.len() {
                break;
            }
            let market = body[pos] as i32;
            let code = decode_gbk_strip_nul(&body[pos + 1..pos + 10]);
            pos += 10;
            match self.category {
                EX_CATEGORY_FUTURES => {
                    pos = parse_futures(market, &code, body, pos, &mut results)?;
                }
                EX_CATEGORY_HK_STOCKS => {
                    pos = parse_hk_stocks(market, &code, body, pos, &mut results)?;
                }
                other => {
                    return Err(TdxError::Command(format!("不支持的扩展行情类别: {other}")));
                }
            }
        }
        Ok(results)
    }
}

/// 解析期货行情记录。
///
/// 参考实现的格式串 `"<IfffffIIIIfIIfIfIIIIIIIIIfIIIIIIIII"` 共 35 个字段，
/// 但解包时只命名了 34 个（Python 会抛 `too many values to unpack`）。
/// Rust 侧按位置映射前 34 个字段，末尾多出的一个整型字段被丢弃。
fn parse_futures(
    market: i32,
    code: &str,
    body: &[u8],
    pos: usize,
    results: &mut Vec<ExQuoteListRow>,
) -> Result<usize> {
    if pos + 140 > body.len() {
        return Ok(pos + 290);
    }
    let ctx = "ex futures quote";
    let bi_shu = read_u32(body, pos, ctx)?;
    let zuo_jie = read_f32(body, pos + 4, ctx)?;
    let jin_kai = read_f32(body, pos + 8, ctx)?;
    let zui_gao = read_f32(body, pos + 12, ctx)?;
    let zui_di = read_f32(body, pos + 16, ctx)?;
    let mai_chu = read_f32(body, pos + 20, ctx)?;
    let kai_cang = read_u32(body, pos + 24, ctx)?;
    let zong_liang = read_u32(body, pos + 32, ctx)?;
    let xian_liang = read_u32(body, pos + 36, ctx)?;
    let zong_jin_e = read_f32(body, pos + 40, ctx)?;
    let nei_pan = read_u32(body, pos + 44, ctx)?;
    let wai_pan = read_u32(body, pos + 48, ctx)?;
    let chi_cang_liang = read_u32(body, pos + 56, ctx)?;
    let mai_ru_jia = read_f32(body, pos + 60, ctx)?;
    let mai_ru_liang = read_u32(body, pos + 80, ctx)?;
    let mai_chu_jia = read_f32(body, pos + 100, ctx)?;
    let mai_chu_liang = read_u32(body, pos + 120, ctx)?;
    // 末尾第 35 个字段（整型）无对应名称，按参考实现约定丢弃。

    results.push(row(vec![
        ("market", ExQuoteValue::Int(market as i64)),
        ("code", ExQuoteValue::Str(code.to_string())),
        ("BiShu", int(bi_shu)),
        ("ZuoJie", float(zuo_jie)),
        ("JinKai", float(jin_kai)),
        ("ZuiGao", float(zui_gao)),
        ("ZuiDi", float(zui_di)),
        ("MaiChu", float(mai_chu)),
        ("KaiCang", int(kai_cang)),
        ("ZongLiang", int(zong_liang)),
        ("XianLiang", int(xian_liang)),
        ("ZongJinE", float(zong_jin_e)),
        ("NeiPan", int(nei_pan)),
        ("WaiPan", int(wai_pan)),
        ("ChiCangLiang", int(chi_cang_liang)),
        ("MaiRuJia", float(mai_ru_jia)),
        ("MaiRuLiang", int(mai_ru_liang)),
        ("MaiChuJia", float(mai_chu_jia)),
        ("MaiChuLiang", int(mai_chu_liang)),
    ]));
    Ok(pos + 290)
}

/// 解析港股行情记录。
fn parse_hk_stocks(
    market: i32,
    code: &str,
    body: &[u8],
    pos: usize,
    results: &mut Vec<ExQuoteListRow>,
) -> Result<usize> {
    if pos + 140 > body.len() {
        return Ok(pos + 290);
    }
    let ctx = "ex hk stocks quote";
    let huo_yue_du = read_u32(body, pos, ctx)?;
    let zuo_shou = read_f32(body, pos + 4, ctx)?;
    let jin_kai = read_f32(body, pos + 8, ctx)?;
    let zui_gao = read_f32(body, pos + 12, ctx)?;
    let zui_di = read_f32(body, pos + 16, ctx)?;
    let xian_jia = read_f32(body, pos + 20, ctx)?;
    let mai_ru_jia = read_f32(body, pos + 28, ctx)?;
    let zong_liang = read_u32(body, pos + 32, ctx)?;
    let xian_liang = read_u32(body, pos + 36, ctx)?;
    let zong_jin_e = read_f32(body, pos + 40, ctx)?;
    let nei = read_u32(body, pos + 52, ctx)?;
    let wai = read_u32(body, pos + 56, ctx)?;

    let mut fields: Vec<(&str, ExQuoteValue)> = vec![
        ("market", ExQuoteValue::Int(market as i64)),
        ("code", ExQuoteValue::Str(code.to_string())),
        ("HuoYueDu", int(huo_yue_du)),
        ("ZuoShou", float(zuo_shou)),
        ("JinKai", float(jin_kai)),
        ("ZuiGao", float(zui_gao)),
        ("ZuiDi", float(zui_di)),
        ("XianJia", float(xian_jia)),
        ("MaiRuJia", float(mai_ru_jia)),
        ("ZongLiang", int(zong_liang)),
        ("XianLiang", int(xian_liang)),
        ("ZongJinE", float(zong_jin_e)),
        ("Nei", int(nei)),
        ("Wai", int(wai)),
    ];
    for i in 0..5 {
        fields.push((
            [
                "MaiRuJia1",
                "MaiRuJia2",
                "MaiRuJia3",
                "MaiRuJia4",
                "MaiRuJia5",
            ][i],
            float(read_f32(body, pos + 60 + i * 4, ctx)?),
        ));
    }
    for i in 0..5 {
        fields.push((
            [
                "MaiRuLiang1",
                "MaiRuLiang2",
                "MaiRuLiang3",
                "MaiRuLiang4",
                "MaiRuLiang5",
            ][i],
            int(read_u32(body, pos + 80 + i * 4, ctx)?),
        ));
    }
    for i in 0..5 {
        fields.push((
            [
                "MaiChuJia1",
                "MaiChuJia2",
                "MaiChuJia3",
                "MaiChuJia4",
                "MaiChuJia5",
            ][i],
            float(read_f32(body, pos + 100 + i * 4, ctx)?),
        ));
    }
    for i in 0..5 {
        fields.push((
            [
                "MaiChuLiang1",
                "MaiChuLiang2",
                "MaiChuLiang3",
                "MaiChuLiang4",
                "MaiChuLiang5",
            ][i],
            int(read_u32(body, pos + 120 + i * 4, ctx)?),
        ));
    }

    results.push(row(fields));
    Ok(pos + 290)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn request_bytes() {
        let cmd = GetExInstrumentQuoteListCmd::new(30, EX_CATEGORY_FUTURES, 0, 80);
        assert_eq!(
            cmd.build_request(),
            hex_bytes("01c1060b00020b000b0000241e0000000050000100")
        );
    }

    #[test]
    fn unsupported_category_is_error() {
        let cmd = GetExInstrumentQuoteListCmd::new(30, 9, 0, 80);
        let mut body = 1u16.to_le_bytes().to_vec();
        body.extend_from_slice(&[0u8; 10]);
        let err = cmd.parse_response(&body).unwrap_err();
        assert!(matches!(&err, TdxError::Command(msg) if msg == "不支持的扩展行情类别: 9"));
    }

    #[test]
    fn parse_futures_discards_trailing_field() {
        // 构造一条期货记录：10 字节代码 + 140 字节字段 + 150 字节填充
        let mut body = 1u16.to_le_bytes().to_vec();
        body.push(30); // market
        body.extend_from_slice(b"IFL0\0\0\0\0\0");
        let base = body.len();
        body.resize(base + 290, 0);
        let data = &mut body[base..base + 140];
        data[0..4].copy_from_slice(&11u32.to_le_bytes()); // BiShu
        data[4..8].copy_from_slice(&1.5f32.to_le_bytes()); // ZuoJie
        data[8..12].copy_from_slice(&2.5f32.to_le_bytes()); // JinKai
        data[12..16].copy_from_slice(&3.5f32.to_le_bytes()); // ZuiGao
        data[16..20].copy_from_slice(&0.5f32.to_le_bytes()); // ZuiDi
        data[20..24].copy_from_slice(&3.0f32.to_le_bytes()); // MaiChu
        data[24..28].copy_from_slice(&77u32.to_le_bytes()); // KaiCang
        data[32..36].copy_from_slice(&88u32.to_le_bytes()); // ZongLiang
        data[36..40].copy_from_slice(&99u32.to_le_bytes()); // XianLiang
        data[40..44].copy_from_slice(&1234.5f32.to_le_bytes()); // ZongJinE
        data[44..48].copy_from_slice(&12u32.to_le_bytes()); // NeiPan
        data[48..52].copy_from_slice(&13u32.to_le_bytes()); // WaiPan
        data[56..60].copy_from_slice(&14u32.to_le_bytes()); // ChiCangLiang
        data[60..64].copy_from_slice(&9.9f32.to_le_bytes()); // MaiRuJia
        data[80..84].copy_from_slice(&15u32.to_le_bytes()); // MaiRuLiang
        data[100..104].copy_from_slice(&8.8f32.to_le_bytes()); // MaiChuJia
        data[120..124].copy_from_slice(&16u32.to_le_bytes()); // MaiChuLiang
                                                              // 第 35 个字段（偏移 136）
        data[136..140].copy_from_slice(&0xDEADBEEFu32.to_le_bytes());

        let cmd = GetExInstrumentQuoteListCmd::new(30, EX_CATEGORY_FUTURES, 0, 80);
        let rows = cmd.parse_response(&body).unwrap();
        assert_eq!(rows.len(), 1);
        let keys: Vec<&str> = rows[0].fields.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "market",
                "code",
                "BiShu",
                "ZuoJie",
                "JinKai",
                "ZuiGao",
                "ZuiDi",
                "MaiChu",
                "KaiCang",
                "ZongLiang",
                "XianLiang",
                "ZongJinE",
                "NeiPan",
                "WaiPan",
                "ChiCangLiang",
                "MaiRuJia",
                "MaiRuLiang",
                "MaiChuJia",
                "MaiChuLiang"
            ]
        );
        assert_eq!(rows[0].fields[0].1, ExQuoteValue::Int(30));
        assert_eq!(rows[0].fields[1].1, ExQuoteValue::Str("IFL0".to_string()));
        assert_eq!(rows[0].fields[2].1, ExQuoteValue::Int(11));
        assert_eq!(rows[0].fields[3].1, ExQuoteValue::Float(1.5));
        assert_eq!(rows[0].fields[11].1, ExQuoteValue::Float(1234.5));
        assert_eq!(rows[0].fields[17].1, ExQuoteValue::Float(8.8f32 as f64));
        assert_eq!(rows[0].fields[18].1, ExQuoteValue::Int(16));
    }

    #[test]
    fn parse_hk_stocks() {
        let mut body = 1u16.to_le_bytes().to_vec();
        body.push(31); // market
        body.extend_from_slice(b"00700\0\0\0\0");
        let base = body.len();
        body.resize(base + 290, 0);
        let data = &mut body[base..base + 140];
        data[0..4].copy_from_slice(&21u32.to_le_bytes()); // HuoYueDu
        data[4..8].copy_from_slice(&1.0f32.to_le_bytes()); // ZuoShou
        data[8..12].copy_from_slice(&2.0f32.to_le_bytes()); // JinKai
        data[12..16].copy_from_slice(&3.0f32.to_le_bytes()); // ZuiGao
        data[16..20].copy_from_slice(&0.5f32.to_le_bytes()); // ZuiDi
        data[20..24].copy_from_slice(&2.5f32.to_le_bytes()); // XianJia
        data[28..32].copy_from_slice(&2.4f32.to_le_bytes()); // MaiRuJia
        data[32..36].copy_from_slice(&31u32.to_le_bytes()); // ZongLiang
        data[36..40].copy_from_slice(&41u32.to_le_bytes()); // XianLiang
        data[40..44].copy_from_slice(&51.5f32.to_le_bytes()); // ZongJinE
        data[52..56].copy_from_slice(&61u32.to_le_bytes()); // nei
        data[56..60].copy_from_slice(&71u32.to_le_bytes()); // wai

        let cmd = GetExInstrumentQuoteListCmd::new(31, EX_CATEGORY_HK_STOCKS, 0, 80);
        let rows = cmd.parse_response(&body).unwrap();
        assert_eq!(rows.len(), 1);
        let keys: Vec<&str> = rows[0].fields.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys.len(), 14 + 20);
        assert_eq!(keys[0], "market");
        assert_eq!(keys[1], "code");
        assert_eq!(keys[2], "HuoYueDu");
        assert_eq!(keys[12], "Nei");
        assert_eq!(keys[13], "Wai");
        assert_eq!(keys[14], "MaiRuJia1");
        assert_eq!(keys[18], "MaiRuJia5");
        assert_eq!(keys[19], "MaiRuLiang1");
        assert_eq!(keys[24], "MaiChuJia1");
        assert_eq!(keys[29], "MaiChuLiang1");
        assert_eq!(keys[33], "MaiChuLiang5");
        assert_eq!(rows[0].fields[2].1, ExQuoteValue::Int(21));
        assert_eq!(rows[0].fields[12].1, ExQuoteValue::Int(61));
    }
}
