use crate::models::enums::Market;

/// 除权除息记录（一只股票可有多条）。
#[derive(Debug, Clone, PartialEq)]
pub struct XdxrRecord {
    pub market: Market,
    pub code: String,
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 事件类型（见 `xdxr_category_name`）
    pub category: u8,
    /// 事件类型名称
    pub name: String,

    // category == 1（除权除息）
    pub fenhong: Option<f64>,
    pub peigujia: Option<f64>,
    pub songzhuangu: Option<f64>,
    pub peigu: Option<f64>,

    // category 11 / 12（扩缩股）
    pub suogu: Option<f32>,

    // category 13 / 14（权证）
    pub xingquanjia: Option<f32>,
    pub fenshu: Option<f32>,

    // 股本变动类（单位：万股）
    pub panqian_liutong: Option<f64>,
    pub panhou_liutong: Option<f64>,
    pub qian_zongguben: Option<f64>,
    pub hou_zongguben: Option<f64>,
}

/// 除权除息事件类型名称。
pub fn xdxr_category_name(category: u8) -> String {
    let name = match category {
        1 => "除权除息",
        2 => "送配股上市",
        3 => "非流通股上市",
        4 => "未知股本变动",
        5 => "股本变化",
        6 => "增发新股",
        7 => "股份回购",
        8 => "增发新股上市",
        9 => "转配股上市",
        10 => "可转债上市",
        11 => "扩缩股",
        12 => "非流通股缩股",
        13 => "送认购权证",
        14 => "送认沽权证",
        _ => return category.to_string(),
    };
    name.to_string()
}

/// 公司信息文件目录条目。
#[derive(Debug, Clone, PartialEq)]
pub struct CompanyInfoCategory {
    /// 目录名（如“最新提示”）
    pub name: String,
    /// 文件名（如 `600000.txt`）
    pub filename: String,
    /// 内容起始偏移
    pub start: u32,
    /// 内容长度（字节）
    pub length: u32,
}

/// 最新财务数据（单只股票）。
///
/// 股本 / 资产 / 利润类字段协议原单位为万元 / 万股，解析时已乘以 10000。
#[derive(Debug, Clone, PartialEq)]
pub struct FinanceInfo {
    pub market: Market,
    pub code: String,

    // 股本（万股）
    pub liutong_guben: f64,
    pub zong_guben: f64,
    pub guojia_gu: f64,
    pub faqiren_faren_gu: f64,
    pub faren_gu: f64,
    pub b_gu: f64,
    pub h_gu: f64,
    pub zhigong_gu: f64,

    // 基本信息
    pub province: u16,
    pub industry: u16,
    pub updated_date: u32,
    pub ipo_date: u32,
    pub gudong_renshu: f64,

    // 资产负债（元）
    pub zong_zichan: f64,
    pub liudong_zichan: f64,
    pub guding_zichan: f64,
    pub wuxing_zichan: f64,
    pub liudong_fuzhai: f64,
    pub changqi_fuzhai: f64,
    pub ziben_gongjijin: f64,
    pub jing_zichan: f64,

    // 利润（元）
    pub zhuying_shouru: f64,
    pub zhuying_lirun: f64,
    pub yingshou_zhangkuan: f64,
    pub yingye_lirun: f64,
    pub touzi_shouyu: f64,
    pub jingying_xianjinliu: f64,
    pub zong_xianjinliu: f64,
    pub cunhuo: f64,
    pub lirun_zonghe: f64,
    pub shuihou_lirun: f64,
    pub jing_lirun: f64,
    pub weifen_lirun: f64,

    // 每股指标
    pub meigujing_zichan: f64,

    /// 协议保留字段（含义未完全确认）
    pub reserve2: f64,
}
