"""K 线数据模型。

字段与 `easy_tdx` 原实现 `models/bar.py` 一一对应，可直接互相替换。
"""

from dataclasses import dataclass, field
from typing import Any

__all__ = ["SecurityBar"]


@dataclass
class SecurityBar:
    """单根 K 线（支持 1m/5m/15m/30m/60m/日/周/月/季/年等）。"""

    open: float
    close: float
    high: float
    low: float
    vol: float  # 成交量（股）
    amount: float  # 成交额（元）

    year: int
    month: int
    day: int
    hour: int
    minute: int

    # 原始字节（解析用，字段级对比时使用）
    _raw: bytes = field(default=b"", repr=False, compare=False)

    @property
    def datetime_str(self) -> str:
        return f"{self.year}-{self.month:02d}-{self.day:02d} {self.hour:02d}:{self.minute:02d}"

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "SecurityBar":
        """由 `bars_from_bytes()` / `index_bars_from_bytes()` 的字典构造。"""
        return cls(
            open=row["open"],
            close=row["close"],
            high=row["high"],
            low=row["low"],
            vol=row["vol"],
            amount=row["amount"],
            year=row["year"],
            month=row["month"],
            day=row["day"],
            hour=row["hour"],
            minute=row["minute"],
        )
