"""分时与逐笔成交数据模型。

字段与 `easy_tdx` 原实现 `models/timeseries.py` 一一对应，可直接互相替换。
"""

from dataclasses import dataclass, field
from typing import Any

from ._row import normalize_row

__all__ = ["MinuteBar", "TransactionRecord"]


@dataclass
class MinuteBar:
    """当前/历史分时，每分钟一条（共 240 条）。"""

    price: float  # 现价
    vol: int  # 成交量

    # pytdx 兼容字段（含义未完全确认）
    _unknown_1: int = field(default=0, repr=False)  # 原 reversed1

    _raw: bytes = field(default=b"", repr=False, compare=False)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "MinuteBar":
        """由 `minute_time_from_bytes()` 的字典构造。"""
        return cls(
            price=row["price"],
            vol=row["vol"],
            _unknown_1=row.get("unknown_1", 0),
        )


@dataclass
class TransactionRecord:
    """逐笔成交记录。"""

    hour: int
    minute: int
    price: float
    vol: int
    buyorsell: int  # 0=买, 1=卖, 2=中性/未知, 8=竞价交易

    # pytdx 兼容字段
    unknown_last: int = field(default=0, repr=False)

    _raw: bytes = field(default=b"", repr=False, compare=False)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "TransactionRecord":
        """由 `transaction_data_from_bytes()` 的字典构造。

        也接受本库逐笔成交 DataFrame 的一行（只有 ``datetime`` 列），
        此时自动从时间戳还原 ``hour``/``minute``。
        """
        row = normalize_row(row)
        return cls(
            hour=row["hour"],
            minute=row["minute"],
            price=row["price"],
            vol=row["vol"],
            buyorsell=row["buyorsell"],
            unknown_last=row.get("unknown_last", 0),
        )
