"""A 股涨跌幅限制规则。

与 `easy_tdx` 原实现的 ``codec/price_rules.py`` 保持一致。市场编号沿用
``Market`` 枚举的数值：0=深市、1=沪市、2=北交所。
"""

from __future__ import annotations

from typing import Any

__all__ = [
    "compute_price_limits",
    "get_no_limit_window_days",
    "is_index_like",
]

# 市场编号（与 easy_tdx.models.enums.Market 一致）
SZ = 0
SH = 1
BJ = 2


def is_index_like(market: int, code: str, name: str) -> bool:
    """判断是否为指数/板块类代码（通常无涨跌幅限制）。"""
    if market == SH and code.startswith(("000", "880", "881", "882", "883", "884", "885", "999")):
        return True
    if market == SZ and code.startswith(("395", "399")):
        return True
    return "指数" in name or "板块" in name


def get_no_limit_window_days(market: int, code: str, name: str) -> int:
    """返回上市初期不设涨跌幅限制的交易日窗口。

    Returns:
        0: 默认按常规涨跌幅限制处理
        1: 北交所上市首日不设涨跌幅限制
        5: 沪深主板/创业板/科创板上市前 5 个交易日不设涨跌幅限制
    """
    if is_index_like(market, code, name):
        return 0

    if code.startswith(("43", "83", "87", "92")):
        return 1

    if market == SH and code.startswith(("60", "68")):
        return 5
    if market == SZ and code.startswith(("00", "30")):
        return 5

    return 0


def compute_price_limits(
    market: int,
    code: str,
    name: str,
    pre_close: float,
    finance_info: Any | None = None,
    listed_days: int | None = None,
) -> tuple[float | None, float | None]:
    """根据板块规则计算涨跌停价。

    Args:
        listed_days: 已上市交易天数（按交易日计，首日=1）。
            若提供该值且落在上市初期无涨跌幅限制窗口内，返回 ``(None, None)``。

    Returns:
        ``(limit_up, limit_down)``；无涨跌幅限制时返回 ``(None, None)``。
    """
    # finance_info 在原实现中也未用于判定，保留参数以保持调用兼容。
    _ = finance_info

    if pre_close <= 0:
        return None, None

    upper_name = name.upper()

    # 指数/板块类代码通常无涨跌停。
    if is_index_like(market, code, name):
        return None, None

    no_limit_window_days = get_no_limit_window_days(market, code, name)
    if listed_days is not None and 0 < listed_days <= no_limit_window_days:
        return None, None

    limit_pct = 0.10  # 默认 10%

    # ST / *ST 判断
    if "ST" in upper_name:
        limit_pct = 0.05
    # 科创板 (688) / 创业板 (300, 301)
    elif code.startswith("688") or code.startswith("300") or code.startswith("301"):
        limit_pct = 0.20
    # 北交所 (43, 83, 87, 92)
    elif code.startswith(("43", "83", "87", "92")):
        limit_pct = 0.30

    def _round_price(p: float) -> float:
        return round(p + 0.00001, 2)

    limit_up = _round_price(pre_close * (1 + limit_pct))
    limit_down = _round_price(pre_close * (1 - limit_pct))

    return limit_up, limit_down
