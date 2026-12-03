"""证券基本信息模型。

字段与 `easy_tdx` 原实现 `models/security.py` 一一对应，可直接互相替换。
"""

from dataclasses import dataclass, field
from typing import Any

from .enums import Market

__all__ = ["SecurityInfo"]


@dataclass
class SecurityInfo:
    """证券的基础信息（来自 `get_security_list`）。"""

    market: Market
    code: str
    name: str  # 股票名称（GBK 解码，含替换字符时保留）
    volunit: int  # 成交量单位（手 = volunit 股）
    decimal_point: int  # 价格小数位
    pre_close: float  # 昨收（普通行情自动复权时用到）

    # 行业分类字段，由 `get_security_list_all` 读取 tdxhy.cfg 补充
    industry_tdx: str = ""  # 通达信行业分类 (如 T1001)
    industry_sw: str = ""  # 申万行业分类 (如 X500102)

    _raw: bytes = field(default=b"", repr=False, compare=False)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "SecurityInfo":
        """由 `security_list_from_bytes()` 的字典构造。"""
        return cls(
            market=Market(row["market"]),
            code=row["code"],
            name=row["name"],
            volunit=row["volunit"],
            decimal_point=row["decimal_point"],
            pre_close=row["pre_close"],
            industry_tdx=row.get("industry_tdx", ""),
            industry_sw=row.get("industry_sw", ""),
        )
