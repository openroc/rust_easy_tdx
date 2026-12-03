"""MAC 协议支持。

对外提供同步客户端 ``MacClient``、协议枚举与数据模型。

    >>> from easy_tdx.mac import MacClient, Period
    >>> with MacClient.from_best_host() as c:
    ...     df = c.get_stock_kline(0, "600000", Period.DAILY, count=100)
"""

from __future__ import annotations

from .adjust import apply_forward_adjust, compute_forward_factor, has_bad_prices
from .client import MacClient
from .enums import (
    Adjust,
    BoardType,
    Category,
    ExBoardType,
    ExMarket,
    FieldBit,
    FieldSelection,
    FilterType,
    Period,
    PresetField,
    SortOrder,
    SortType,
    normalize_fields,
)
from .models import (
    AuctionItem,
    BelongBoardInfo,
    BoardInfo,
    CapitalFlowData,
    FileMeta,
    GoodsItem,
    KlineOffsetInfo,
    MacBar,
    MacMultiTickChart,
    MacMultiTickDay,
    MacQuoteField,
    MacSession,
    MacSymbolInfo,
    MacTick,
    MacTickChart,
    MacTransaction,
    ServerSession,
    UnusualItem,
)

__all__ = [
    "MacClient",
    # 枚举
    "Period",
    "Adjust",
    "BoardType",
    "ExBoardType",
    "Category",
    "SortType",
    "SortOrder",
    "FilterType",
    "ExMarket",
    "FieldBit",
    "PresetField",
    "FieldSelection",
    "normalize_fields",
    # 模型
    "MacQuoteField",
    "MacSymbolInfo",
    "MacBar",
    "MacTick",
    "MacTickChart",
    "MacMultiTickDay",
    "MacMultiTickChart",
    "MacTransaction",
    "BoardInfo",
    "AuctionItem",
    "UnusualItem",
    "CapitalFlowData",
    "BelongBoardInfo",
    "MacSession",
    "ServerSession",
    "KlineOffsetInfo",
    "FileMeta",
    "GoodsItem",
    # 复权辅助
    "apply_forward_adjust",
    "compute_forward_factor",
    "has_bad_prices",
]
