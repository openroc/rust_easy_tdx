"""数据模型（与 `easy_tdx` 原实现的 models 目录对应）。

模型类与原实现字段完全一致，可直接互相替换::

    from easy_tdx.models import SecurityBar

    bar = SecurityBar.from_dict(row)   # row 来自 bars_from_bytes()
"""

from __future__ import annotations

from typing import Any, TypeVar

from .bar import SecurityBar
from .enums import KlineCategory, Market
from .finance import (
    XDXR_CATEGORY_NAMES,
    CompanyInfoCategory,
    FinanceInfo,
    FinancialFileInfo,
    FinancialRecord,
    TdxBlock,
    XdxrRecord,
)
from .quote import SecurityQuote
from .security import SecurityInfo
from .stats import FundFlow, HistoricalFundFlow, MarketStat
from .timeseries import MinuteBar, TransactionRecord

__all__ = [
    "Market",
    "KlineCategory",
    "SecurityBar",
    "SecurityQuote",
    "SecurityInfo",
    "MinuteBar",
    "TransactionRecord",
    "XdxrRecord",
    "XDXR_CATEGORY_NAMES",
    "FinanceInfo",
    "CompanyInfoCategory",
    "FinancialFileInfo",
    "FinancialRecord",
    "TdxBlock",
    "MarketStat",
    "FundFlow",
    "HistoricalFundFlow",
    "from_dataframe",
]

_T = TypeVar("_T", bound="_HasFromDict")


class _HasFromDict:
    """约束：模型类都实现 ``from_dict``。"""

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> Any:  # pragma: no cover - 类型约束
        raise NotImplementedError


def from_dataframe(df: Any, cls: type[_T]) -> list[_T]:
    """把 DataFrame 转成模型对象列表。

    Args:
        df: 含模型字段的 DataFrame（列名与模型字段一致）。
        cls: 模型类，如 ``MarketStat`` / ``FundFlow`` / ``TdxBlock``。

    Returns:
        模型对象列表，顺序与 DataFrame 行序一致。
    """
    if df is None or len(df) == 0:
        return []
    return [cls.from_dict(record) for record in df.to_dict("records")]
