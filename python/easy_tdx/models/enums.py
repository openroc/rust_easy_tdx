"""市场代码与 K 线周期枚举。

与 `easy_tdx` 原实现同名同值（``IntEnum``），可直接传给客户端方法：

    from easy_tdx.models.enums import KlineCategory, Market
    client.get_security_bars(Market.SH, "600000", KlineCategory.DAY, 0, 100)
"""

from enum import IntEnum

__all__ = ["KlineCategory", "Market"]


class Market(IntEnum):
    """市场代码。"""

    SZ = 0  # 深圳
    SH = 1  # 上海
    BJ = 2  # 北京


class KlineCategory(IntEnum):
    """K 线周期。"""

    MIN_5 = 0
    MIN_15 = 1
    MIN_30 = 2
    MIN_60 = 3
    DAY = 4
    WEEK = 5
    MONTH = 6
    MIN_1 = 7
    MIN_3 = 8  # 通达信内部用，实际同 MIN_1
    YEAR = 9
    SEASON = 10
    YEAR_ALT = 11
