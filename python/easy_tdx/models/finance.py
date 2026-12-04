"""财务与除权除息数据模型。

字段与 `easy_tdx` 原实现 `models/finance.py` 一一对应，可直接互相替换。
"""

from dataclasses import dataclass, field
from typing import Any

from ._row import normalize_row
from .enums import Market

__all__ = [
    "XDXR_CATEGORY_NAMES",
    "CompanyInfoCategory",
    "FinanceInfo",
    "FinancialFileInfo",
    "FinancialRecord",
    "TdxBlock",
    "XdxrRecord",
]


@dataclass
class XdxrRecord:
    """除权除息记录（一只股票一条分红记录）。

    ``category`` 是事件类型，取值见 :data:`XDXR_CATEGORY_NAMES`。
    """

    market: Market
    code: str
    year: int
    month: int
    day: int
    category: int  # 事件类型，见 XDXR_CATEGORY_NAMES
    name: str  # 事件名称

    # category == 1：除权除息
    fenhong: float | None = None  # 每 10 股派息（元）（原始值 / 每 10 股）
    peigujia: float | None = None  # 配股价（元/股）
    songzhuangu: float | None = None  # 每 10 股转增股数（原始值 / 每 10 股）
    peigu: float | None = None  # 每 10 股配股数（原始值 / 每 10 股）

    # category in [11, 12]：扩缩股
    suogu: float | None = None  # 缩股比例

    # category in [13, 14]：权证
    xingquanjia: float | None = None  # 行权价
    fenshu: float | None = None  # 份数

    # category in [2..10]：股本变动（单位：万股）
    panqian_liutong: float | None = None  # 盘前流通股本
    panhou_liutong: float | None = None  # 盘后流通股本
    qian_zongguben: float | None = None  # 前总股本
    hou_zongguben: float | None = None  # 后总股本

    _raw: bytes = field(default=b"", repr=False, compare=False)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "XdxrRecord":
        """由 `xdxr_info_from_bytes()` 的字典构造。

        也接受本库除权除息 DataFrame 的一行（只有 ``date`` 列），
        此时自动把 ``date`` 拆成 ``year``/``month``/``day``。
        """
        row = normalize_row(row)
        return cls(
            market=Market(row["market"]),
            code=row["code"],
            year=row["year"],
            month=row["month"],
            day=row["day"],
            category=row["category"],
            name=row["name"],
            fenhong=row.get("fenhong"),
            peigujia=row.get("peigujia"),
            songzhuangu=row.get("songzhuangu"),
            peigu=row.get("peigu"),
            suogu=row.get("suogu"),
            xingquanjia=row.get("xingquanjia"),
            fenshu=row.get("fenshu"),
            panqian_liutong=row.get("panqian_liutong"),
            panhou_liutong=row.get("panhou_liutong"),
            qian_zongguben=row.get("qian_zongguben"),
            hou_zongguben=row.get("hou_zongguben"),
        )


XDXR_CATEGORY_NAMES: dict[int, str] = {
    1: "除权除息",
    2: "送配股上市",
    3: "非流通股上市",
    4: "未知股本变动",
    5: "股本变化",
    6: "增发新股",
    7: "股份回购",
    8: "增发新股上市",
    9: "转配股上市",
    10: "可转债上市",
    11: "扩缩股",
    12: "非流通股缩股",
    13: "送认购权证",
    14: "送认沽权证",
}


@dataclass
class FinanceInfo:
    """最新财务数据（单只股票）。"""

    market: Market
    code: str

    # 股本（万股）
    liutong_guben: float  # 流通股本
    zong_guben: float  # 总股本
    guojia_gu: float  # 国家股
    faqiren_faren_gu: float  # 发起人法人股
    faren_gu: float  # 法人股
    b_gu: float  # B股
    h_gu: float  # H股
    zhigong_gu: float  # 职工股

    # 基本信息
    province: int  # 所属省份代码
    industry: int  # 所属行业代码
    updated_date: int  # 财务更新日期 YYYYMMDD
    ipo_date: int  # 上市日期 YYYYMMDD
    gudong_renshu: float  # 股东人数

    # 资产负债（元）
    zong_zichan: float  # 总资产
    liudong_zichan: float  # 流动资产
    guding_zichan: float  # 固定资产
    wuxing_zichan: float  # 无形资产
    liudong_fuzhai: float  # 流动负债
    changqi_fuzhai: float  # 长期负债
    ziben_gongjijin: float  # 资本公积金
    jing_zichan: float  # 净资产

    # 利润（元）
    zhuying_shouru: float  # 主营收入
    zhuying_lirun: float  # 主营利润
    yingshou_zhangkuan: float  # 应收账款
    yingye_lirun: float  # 营业利润
    touzi_shouyu: float  # 投资收益
    jingying_xianjinliu: float  # 经营现金流
    zong_xianjinliu: float  # 总现金流
    cunhuo: float  # 存货
    lirun_zonghe: float  # 利润总额
    shuihou_lirun: float  # 税后利润
    jing_lirun: float  # 净利润
    weifen_lirun: float  # 未分配利润

    # 每股指标
    meigujing_zichan: float  # 每股净资产

    # 隐藏字段（含义未完全确认）
    reserve2: float = field(default=0.0, repr=False)  # 原 baoliu2

    _raw: bytes = field(default=b"", repr=False, compare=False)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "FinanceInfo":
        """由 `finance_info_from_bytes()` 的字典构造。"""
        return cls(
            market=Market(row["market"]),
            code=row["code"],
            liutong_guben=row["liutong_guben"],
            zong_guben=row["zong_guben"],
            guojia_gu=row["guojia_gu"],
            faqiren_faren_gu=row["faqiren_faren_gu"],
            faren_gu=row["faren_gu"],
            b_gu=row["b_gu"],
            h_gu=row["h_gu"],
            zhigong_gu=row["zhigong_gu"],
            province=row["province"],
            industry=row["industry"],
            updated_date=row["updated_date"],
            ipo_date=row["ipo_date"],
            gudong_renshu=row["gudong_renshu"],
            zong_zichan=row["zong_zichan"],
            liudong_zichan=row["liudong_zichan"],
            guding_zichan=row["guding_zichan"],
            wuxing_zichan=row["wuxing_zichan"],
            liudong_fuzhai=row["liudong_fuzhai"],
            changqi_fuzhai=row["changqi_fuzhai"],
            ziben_gongjijin=row["ziben_gongjijin"],
            jing_zichan=row["jing_zichan"],
            zhuying_shouru=row["zhuying_shouru"],
            zhuying_lirun=row["zhuying_lirun"],
            yingshou_zhangkuan=row["yingshou_zhangkuan"],
            yingye_lirun=row["yingye_lirun"],
            touzi_shouyu=row["touzi_shouyu"],
            jingying_xianjinliu=row["jingying_xianjinliu"],
            zong_xianjinliu=row["zong_xianjinliu"],
            cunhuo=row["cunhuo"],
            lirun_zonghe=row["lirun_zonghe"],
            shuihou_lirun=row["shuihou_lirun"],
            jing_lirun=row["jing_lirun"],
            weifen_lirun=row["weifen_lirun"],
            meigujing_zichan=row["meigujing_zichan"],
            reserve2=row.get("reserve2", 0.0),
        )


@dataclass
class CompanyInfoCategory:
    """公司信息目录条目。"""

    name: str = ""  # 目录名称（如"公司概况"）
    filename: str = ""  # 文件名（如 '600000.txt'）
    start: int = 0  # 内容起始偏移
    length: int = 0  # 内容长度（字节）

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "CompanyInfoCategory":
        """由 `company_info_category_from_bytes()` 的字典构造。"""
        return cls(
            name=row["name"],
            filename=row["filename"],
            start=row["start"],
            length=row["length"],
        )


@dataclass
class FinancialFileInfo:
    """财报 zip 文件索引条目（如 tdxfin/gpcw.txt）。"""

    filename: str  # "gpcw20260331.zip"
    hash: str  # MD5 hex digest
    filesize: int  # 文件大小

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "FinancialFileInfo":
        """由 `get_financial_file_list()` 的字典构造。"""
        return cls(
            filename=row["filename"],
            hash=row["hash"],
            filesize=row["filesize"],
        )


@dataclass
class FinancialRecord:
    """单只股票的一条历史专业财报记录。"""

    code: str  # 6 位股票代码
    market: Market  # 市场
    report_date: int  # 报告期 YYYYMMDD
    fields: list[float]  # N 个财务字段（N = report_size / 4）

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "FinancialRecord":
        """由 `get_financial_records()` 的字典构造。"""
        return cls(
            code=row["code"],
            market=Market(row["market"]),
            report_date=row["report_date"],
            fields=list(row["fields"]),
        )


@dataclass
class TdxBlock:
    """通达信板块信息（行业、概念、风格等）。"""

    name: str  # 板块名称（如“房地产”）
    category: int  # 板块分类（0=行业, 1=地域, 2=概念, 3=风格, 等）
    count: int  # 板块包含股票数量
    codes: list[str]  # 股票代码列表（6位数字代码）

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "TdxBlock":
        """由 `get_block_info()` 的字典构造。"""
        return cls(
            name=row["name"],
            category=row["category"],
            count=row["count"],
            codes=list(row["codes"]),
        )
