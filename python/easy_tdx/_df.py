"""DataFrame 构造工具。

列名、列顺序以及 date/datetime 合并规则均与 `easy_tdx` 原实现保持一致，
使 Rust 后端产出的数据可以被 indicator / MyTT / backtest 等上层直接消费。

要点（与原实现一致）：

- K 线：日线及以上给 ``date`` 列，分钟线给 ``datetime`` 列，并丢弃
  year/month/day/hour/minute 等分散字段；
- 分时：``datetime`` + price + vol；
- 逐笔成交：``datetime`` + price + vol + buyorsell + unknown_last；
- 除权除息 / 资金流等只有年月日的数据：合并为 ``date`` 列。
"""

from __future__ import annotations

from typing import Any

import pandas as pd

from . import _fundflow

# 分钟级 K 线 category → 每根 bar 的分钟数（与原实现 _CATEGORY_MINUTES 一致）
_CATEGORY_MINUTES: dict[int, int] = {0: 5, 1: 15, 2: 30, 3: 60, 7: 1, 8: 3}

# 常用 K 线周期（与 easy_tdx.models.enums.KlineCategory 一致）
KLINE_CATEGORY_DAY = 4

BAR_TIME_START = "start"
BAR_TIME_END = "end"

QUOTE_COLUMNS: list[str] = [
    "market",
    "code",
    "price",
    "pre_close",
    "open",
    "high",
    "low",
    "vol",
    "cur_vol",
    "amount",
    "s_vol",
    "b_vol",
    "active1",
    "active2",
    "bid1",
    "bid_vol1",
    "bid2",
    "bid_vol2",
    "bid3",
    "bid_vol3",
    "bid4",
    "bid_vol4",
    "bid5",
    "bid_vol5",
    "ask1",
    "ask_vol1",
    "ask2",
    "ask_vol2",
    "ask3",
    "ask_vol3",
    "ask4",
    "ask_vol4",
    "ask5",
    "ask_vol5",
    "rise_speed",
    "limit_up",
    "limit_down",
    "decimal_point",
    "unknown_2",
    "unknown_3",
    "unknown_5",
    "unknown_6",
    "unknown_7",
    "unknown_8",
    "server_time",
    "trading_status",
    "open_amount",
]

SECURITY_LIST_COLUMNS: list[str] = [
    "market",
    "code",
    "name",
    "volunit",
    "decimal_point",
    "pre_close",
    "industry_tdx",
    "industry_sw",
]

FINANCE_COLUMNS: list[str] = [
    "market",
    "code",
    "liutong_guben",
    "zong_guben",
    "guojia_gu",
    "faqiren_faren_gu",
    "faren_gu",
    "b_gu",
    "h_gu",
    "zhigong_gu",
    "province",
    "industry",
    "updated_date",
    "ipo_date",
    "gudong_renshu",
    "zong_zichan",
    "liudong_zichan",
    "guding_zichan",
    "wuxing_zichan",
    "liudong_fuzhai",
    "changqi_fuzhai",
    "ziben_gongjijin",
    "jing_zichan",
    "zhuying_shouru",
    "zhuying_lirun",
    "yingshou_zhangkuan",
    "yingye_lirun",
    "touzi_shouyu",
    "jingying_xianjinliu",
    "zong_xianjinliu",
    "cunhuo",
    "lirun_zonghe",
    "shuihou_lirun",
    "jing_lirun",
    "weifen_lirun",
    "meigujing_zichan",
    "reserve2",
]

XDXR_COLUMNS: list[str] = [
    "market",
    "code",
    "category",
    "name",
    "fenhong",
    "peigujia",
    "songzhuangu",
    "peigu",
    "suogu",
    "xingquanjia",
    "fenshu",
    "panqian_liutong",
    "panhou_liutong",
    "qian_zongguben",
    "hou_zongguben",
]

# 历史资金流列顺序（与 _fundflow.HISTORICAL_FUND_FLOW_COLUMNS 一致）。
HISTORICAL_FUND_FLOW_COLUMNS: list[str] = [
    "super_in",
    "super_out",
    "large_in",
    "large_out",
    "medium_in",
    "medium_out",
    "small_in",
    "small_out",
]

#: 旧名（保留兼容）：历史资金流列名。
FUND_FLOW_COLUMNS: list[str] = HISTORICAL_FUND_FLOW_COLUMNS

COMPANY_CATEGORY_COLUMNS: list[str] = ["name", "filename", "start", "length"]

# 单只股票当日资金流（与原实现 FundFlow 字段顺序一致）
# 直接复用 _fundflow 里的定义，避免两处重复保持同步。
FUND_FLOW_STAT_COLUMNS: list[str] = list(_fundflow.FUND_FLOW_COLUMNS)

# 全市场涨跌统计（与原实现 MarketStat 字段顺序一致）
MARKET_STAT_COLUMNS: list[str] = [
    "up_count",
    "down_count",
    "neutral_count",
    "suspended_count",
    "total_count",
    "total_amount",
    "total_volume",
    "total_market_cap",
    "limit_up_count",
    "limit_down_count",
]

# 板块信息
BLOCK_COLUMNS: list[str] = ["name", "category", "count", "codes"]

# 专业财报文件索引
FINANCIAL_FILE_COLUMNS: list[str] = ["filename", "hash", "filesize"]

# 专业财报记录
FINANCIAL_RECORD_COLUMNS: list[str] = ["code", "market", "report_date", "fields"]


def today() -> int:
    """上海时区的今天（YYYYMMDD）。"""
    return int(pd.Timestamp.now(tz="Asia/Shanghai").strftime("%Y%m%d"))


def _merge_datetime_fields(d: dict[str, Any]) -> dict[str, Any]:
    """将仅含 year/month/day（无 hour/minute）的模型合并为 date 列。"""
    if all(k in d for k in ("year", "month", "day")) and not all(
        k in d for k in ("hour", "minute")
    ):
        dt = pd.Timestamp(year=d["year"], month=d["month"], day=d["day"])
        result: dict[str, Any] = {"date": dt}
        result.update({k: v for k, v in d.items() if k not in {"year", "month", "day"}})
        return result
    return d


def _clean_dict(item: Any) -> dict[str, Any]:
    """dataclass / dict → dict，丢弃 ``_`` 开头的内部字段并合并日期字段。"""
    from dataclasses import asdict

    if isinstance(item, dict):
        d = dict(item)
    else:
        d = asdict(item)
    d = {k: v for k, v in d.items() if not k.startswith("_")}
    return _merge_datetime_fields(d)


def to_df(data: Any) -> pd.DataFrame:
    """将 list[dataclass] / list[dict] 或单个对象转为 DataFrame。

    自动丢弃以 ``_`` 开头的内部字段（如 ``_raw``），并按原实现规则把
    仅含 year/month/day 的模型合并为 ``date`` 列。
    """
    from dataclasses import is_dataclass

    if isinstance(data, list):
        if not data:
            return pd.DataFrame()
        return pd.DataFrame([_clean_dict(item) for item in data])
    if isinstance(data, dict) or (is_dataclass(data) and not isinstance(data, type)):
        return pd.DataFrame([_clean_dict(data)])
    raise TypeError(f"不支持转换为 DataFrame 的类型: {type(data)}")


def _frame(records: list[dict[str, Any]]) -> pd.DataFrame:
    if not records:
        return pd.DataFrame()
    return pd.DataFrame(records)


def _reindex(df: pd.DataFrame, columns: list[str]) -> pd.DataFrame:
    """按目标列顺序重排；缺失列补空。"""
    for col in columns:
        if col not in df.columns:
            df[col] = pd.NA
    return df[columns]


def _date_str(df: pd.DataFrame) -> pd.Series:
    return (
        df["year"].astype(str)
        + "-"
        + df["month"].astype(str).str.zfill(2)
        + "-"
        + df["day"].astype(str).str.zfill(2)
    )


def _base_timestamp(date: int) -> pd.Timestamp:
    return pd.Timestamp(year=date // 10000, month=(date // 100) % 100, day=date % 100)


def minute_offsets(count: int) -> list[int]:
    """分时数据的分钟偏移（从 9:30 起算）。

    A 股交易日共 240 分钟：0-119 = 9:30~11:29，120-239 = 13:00~14:59。
    超过 240 条时按顺序继续延长（不再拉到下一个交易日）。
    """
    minutes = list(range(9 * 60 + 30, 9 * 60 + 30 + 120)) + list(
        range(13 * 60, 13 * 60 + 120)
    )
    if count <= len(minutes):
        return minutes[:count]
    extra = count - len(minutes)
    minutes.extend(range(15 * 60, 15 * 60 + extra))
    return minutes


def bars_df(
    records: list[dict[str, Any]],
    category: int,
    bar_time: str = BAR_TIME_START,
) -> pd.DataFrame:
    """K 线 DataFrame（个股 / 指数通用）。

    Args:
        category: K 线周期；分钟级（0/1/2/3/7/8）给 datetime 列，其余给 date 列。
        bar_time: ``"start"``（默认，通达信原始）或 ``"end"``（右端点，对齐 Tushare）。
    """
    df = _frame(records)
    if df.empty:
        return df

    if bar_time not in (BAR_TIME_START, BAR_TIME_END):
        raise ValueError(f"bar_time 必须是 {BAR_TIME_START!r} 或 {BAR_TIME_END!r}，得到: {bar_time!r}")

    delta = _CATEGORY_MINUTES.get(int(category))
    intraday = delta is not None
    if bar_time == BAR_TIME_END and intraday and delta:
        total = df["hour"] * 60 + df["minute"] + delta
        df = df.copy()
        df["hour"] = (total // 60) % 24
        df["minute"] = total % 60

    date_str = _date_str(df)
    if intraday:
        full_str = (
            date_str
            + " "
            + df["hour"].astype(str).str.zfill(2)
            + ":"
            + df["minute"].astype(str).str.zfill(2)
        )
        df.insert(0, "datetime", pd.to_datetime(full_str))
        columns = ["datetime", "open", "close", "high", "low", "vol", "amount"]
    else:
        df.insert(0, "date", pd.to_datetime(date_str))
        columns = ["date", "open", "close", "high", "low", "vol", "amount"]
    return _reindex(df, columns)


def minute_df(records: list[dict[str, Any]], date: int | None = None) -> pd.DataFrame:
    """分时 DataFrame（今日 / 历史分时通用）。"""
    df = _frame(records)
    if df.empty:
        return df

    df = df.drop(columns=[c for c in ("datetime", "date") if c in df.columns])
    base = _base_timestamp(date if date is not None else today())
    minutes = minute_offsets(len(df))
    df.insert(0, "datetime", base + pd.to_timedelta(minutes, unit="m"))
    return _reindex(df, ["datetime", "price", "vol"])


def transaction_df(records: list[dict[str, Any]], date: int | None = None) -> pd.DataFrame:
    """逐笔成交 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df

    df = df.drop(columns=[c for c in ("datetime", "date") if c in df.columns])
    base = _base_timestamp(date if date is not None else today())
    offsets = pd.to_timedelta(df["hour"] * 3600 + df["minute"] * 60, unit="s")
    df.insert(0, "datetime", base + offsets)
    return _reindex(df, ["datetime", "price", "vol", "buyorsell", "unknown_last"])


def quotes_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """实时行情 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df
    return _reindex(df, QUOTE_COLUMNS)


def security_list_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """证券列表 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df
    return _reindex(df, SECURITY_LIST_COLUMNS)


def finance_df(record: dict[str, Any]) -> pd.DataFrame:
    """财务信息 DataFrame（单行）。"""
    if not record:
        return pd.DataFrame()
    return _reindex(pd.DataFrame([record]), FINANCE_COLUMNS)


def xdxr_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """除权除息 DataFrame（年月日合并为 date 列）。"""
    df = _frame(records)
    if df.empty:
        return df
    df.insert(0, "date", pd.to_datetime(_date_str(df)))
    return _reindex(df, ["date", *XDXR_COLUMNS])


def fund_flow_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """历史资金流 DataFrame（年月日合并为 date 列）。"""
    df = _frame(records)
    if df.empty:
        return df
    df.insert(0, "date", pd.to_datetime(_date_str(df)))
    return _reindex(df, ["date", *HISTORICAL_FUND_FLOW_COLUMNS])


def company_category_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """公司信息目录 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df
    return _reindex(df, COMPANY_CATEGORY_COLUMNS)


def fund_flow_stat_df(record: dict[str, Any]) -> pd.DataFrame:
    """个股当日资金流 DataFrame（单行）。"""
    if not record:
        return pd.DataFrame()
    return _reindex(pd.DataFrame([record]), FUND_FLOW_STAT_COLUMNS)


def market_stat_df(record: dict[str, Any]) -> pd.DataFrame:
    """全市场涨跌统计 DataFrame（单行）。"""
    if not record:
        return pd.DataFrame()
    return _reindex(pd.DataFrame([record]), MARKET_STAT_COLUMNS)


def block_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """板块信息 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df
    return _reindex(df, BLOCK_COLUMNS)


def financial_file_list_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """专业财报文件索引 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df
    return _reindex(df, FINANCIAL_FILE_COLUMNS)


def financial_records_df(records: list[dict[str, Any]]) -> pd.DataFrame:
    """专业财报记录 DataFrame。"""
    df = _frame(records)
    if df.empty:
        return df
    return _reindex(df, FINANCIAL_RECORD_COLUMNS)


# --------------------------------------------------------------------------
# bar 时间戳对齐（与原实现 _df.py 保持一致，供 ex / mac 协议复用）
# --------------------------------------------------------------------------

_VALID_BAR_TIMES = (BAR_TIME_START, BAR_TIME_END)

# MAC 协议 Period → 每根 bar 的分钟数（与原实现一致）。
_MAC_INTRADAY_MINUTES: dict[int, int] = {
    0: 5,  # MIN_5
    1: 15,  # MIN_15
    2: 30,  # MIN_30
    3: 60,  # MIN_60
    7: 1,  # MIN_1
    8: 5,  # MINS（×times）
}


def check_bar_time(bar_time: str) -> None:
    """校验 bar_time 取值，非法值立即抛错（fail-fast）。"""
    if bar_time not in _VALID_BAR_TIMES:
        raise ValueError(
            f"bar_time 必须是 {BAR_TIME_START!r} 或 {BAR_TIME_END!r}，得到: {bar_time!r}"
        )


def category_to_minutes(category: int) -> int | None:
    """分钟级 KlineCategory → 每根 bar 的分钟数；日线及以上返回 None。"""
    return _CATEGORY_MINUTES.get(int(category))


def period_to_minutes(period: int, times: int = 1) -> int | None:
    """MAC 协议 Period → 每根 bar 的分钟数；日线及以上 / 秒级返回 None。"""
    base = _MAC_INTRADAY_MINUTES.get(int(period))
    if base is None:
        return None
    if int(period) == 8:  # MINS：多分钟，乘以倍数
        return base * max(int(times), 1)
    return base


def _align_minutes_df(df: pd.DataFrame, delta_minutes: int) -> pd.DataFrame:
    """对含 hour/minute 列的 DataFrame 做分钟级偏移（向量化，跨小时自动进位）。"""
    total = df["hour"] * 60 + df["minute"] + delta_minutes
    df = df.copy()
    df["hour"] = (total // 60) % 24
    df["minute"] = total % 60
    return df


def _align_datetime_df(df: pd.DataFrame, delta_minutes: int) -> pd.DataFrame:
    """对含 datetime 列的 DataFrame 做分钟级偏移（MAC 路径用）。"""
    if "datetime" not in df.columns:
        return df
    df = df.copy()
    # 用 offset 而非 `+ pd.Timedelta(...)`：后者在 numpy>=2.5 会触发
    # "generic unit for NumPy timedelta is deprecated" 警告。
    df["datetime"] = df["datetime"] + pd.offsets.Minute(delta_minutes)
    return df


def apply_bar_time_align_df(
    df: pd.DataFrame,
    *,
    is_intraday: bool,
    delta_minutes: int | None,
    bar_time: str,
    has_time_columns: bool,
) -> pd.DataFrame:
    """对 K 线 DataFrame 应用 bar 时间对齐。

    Args:
        is_intraday: 是否分钟级周期（False 时恒不偏移）。
        delta_minutes: 每根 bar 的分钟数。
        bar_time: ``"start"``（通达信原始）或 ``"end"``（右端点，对齐 Tushare）。
        has_time_columns: True=仍是分散的 hour/minute 列；False=已是 datetime 列。
    """
    if bar_time == BAR_TIME_START:
        return df
    check_bar_time(bar_time)
    if not is_intraday or delta_minutes is None or delta_minutes <= 0:
        return df
    if df.empty:
        return df
    if has_time_columns:
        if "hour" not in df.columns or "minute" not in df.columns:
            return df
        return _align_minutes_df(df, delta_minutes)
    return _align_datetime_df(df, delta_minutes)


def apply_bar_time_align_bars(
    bars: list[Any],
    *,
    is_intraday: bool,
    delta_minutes: int | None,
    bar_time: str,
) -> list[Any]:
    """对 K 线对象列表应用 bar 时间对齐（扩展行情 ex client 用）。

    用 dataclasses.replace 重建，保持 dataclass 不可变语义。
    """
    if bar_time == BAR_TIME_START:
        return bars
    check_bar_time(bar_time)
    if not is_intraday or delta_minutes is None or delta_minutes <= 0:
        return bars
    from dataclasses import replace

    result: list[Any] = []
    for b in bars:
        total = b.hour * 60 + b.minute + delta_minutes
        result.append(replace(b, hour=(total // 60) % 24, minute=total % 60))
    return result

