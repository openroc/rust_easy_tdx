"""实时行情数据模型。

字段与 `easy_tdx` 原实现 `models/quote.py` 一一对应，可直接互相替换。
"""

from dataclasses import dataclass, field
from typing import Any

from .enums import Market

__all__ = ["SecurityQuote"]


@dataclass
class SecurityQuote:
    """单只股票实时行情。

    带 ``unknown_`` 前缀的字段是原始响应里的未知字段：

    * ``unknown_2``: 指数为昨成交量/100，个股为委买量；
    * ``unknown_3``: 指数为昨成交量/100，个股为买价/现价；
    * ``unknown_5-8``: 未知字段，实测均为 0。
    """

    market: Market
    code: str

    # 价格
    price: float  # 现价
    pre_close: float  # 昨收
    open: float  # 今开
    high: float  # 最高
    low: float  # 最低

    # 成交
    vol: float  # 总成交量（股）
    cur_vol: float  # 当前成交量
    amount: float  # 成交额（元）
    s_vol: float  # 内盘（主买）
    b_vol: float  # 外盘（主卖）

    # 活跃度指标（保留字段，参考实现未解析）
    active1: int
    active2: int

    # 买盘
    bid1: float
    bid_vol1: float
    bid2: float
    bid_vol2: float
    bid3: float
    bid_vol3: float
    bid4: float
    bid_vol4: float
    bid5: float
    bid_vol5: float

    # 卖盘
    ask1: float
    ask_vol1: float
    ask2: float
    ask_vol2: float
    ask3: float
    ask_vol3: float
    ask4: float
    ask_vol4: float
    ask5: float
    ask_vol5: float

    # 涨速指标
    rise_speed: float  # 涨速（原始值 / 100）
    limit_up: float | None  # 涨停价（行业规则计算）
    limit_down: float | None  # 跌停价（行业规则计算）

    # 价格有效小数位（2=股票，3=指数/ETF/基金/可转债/债券等）
    decimal_point: int = field(default=2, repr=False)

    # 若干原始值（含义未完全确认，保留以便逻辑对齐）
    unknown_2: int = field(default=0, repr=False)  # 指数: IndexOpenAmount/100; 个股: 委买量
    unknown_3: int = field(default=0, repr=False)  # 指数: StockOpenAmount/100; 个股: 买价

    # 四个未知字段
    unknown_5: int = field(default=0, repr=False)
    unknown_6: int = field(default=0, repr=False)
    unknown_7: int = field(default=0, repr=False)
    unknown_8: int = field(default=0, repr=False)

    # 服务器时间戳字符串（原始格式 HH:MM:SS.mmm）
    server_time: str = field(default="", repr=True)

    # 交易状态与开盘成交额
    trading_status: int = field(default=0, repr=False)  # 交易状态标志（0x8020=停牌）
    open_amount: float = field(default=0.0, repr=False)  # 开盘成交额（元）

    # 原始字节（单只股票记录切片）
    _raw: bytes = field(default=b"", repr=False, compare=False)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "SecurityQuote":
        """由 `quotes_from_bytes()` 的字典构造。"""
        return cls(
            market=Market(row["market"]),
            code=row["code"],
            price=row["price"],
            pre_close=row["pre_close"],
            open=row["open"],
            high=row["high"],
            low=row["low"],
            vol=row["vol"],
            cur_vol=row["cur_vol"],
            amount=row["amount"],
            s_vol=row["s_vol"],
            b_vol=row["b_vol"],
            active1=row["active1"],
            active2=row["active2"],
            bid1=row["bid1"],
            bid_vol1=row["bid_vol1"],
            bid2=row["bid2"],
            bid_vol2=row["bid_vol2"],
            bid3=row["bid3"],
            bid_vol3=row["bid_vol3"],
            bid4=row["bid4"],
            bid_vol4=row["bid_vol4"],
            bid5=row["bid5"],
            bid_vol5=row["bid_vol5"],
            ask1=row["ask1"],
            ask_vol1=row["ask_vol1"],
            ask2=row["ask2"],
            ask_vol2=row["ask_vol2"],
            ask3=row["ask3"],
            ask_vol3=row["ask_vol3"],
            ask4=row["ask4"],
            ask_vol4=row["ask_vol4"],
            ask5=row["ask5"],
            ask_vol5=row["ask_vol5"],
            rise_speed=row["rise_speed"],
            limit_up=row["limit_up"],
            limit_down=row["limit_down"],
            decimal_point=row.get("decimal_point", 2),
            unknown_2=row.get("unknown_2", 0),
            unknown_3=row.get("unknown_3", 0),
            unknown_5=row.get("unknown_5", 0),
            unknown_6=row.get("unknown_6", 0),
            unknown_7=row.get("unknown_7", 0),
            unknown_8=row.get("unknown_8", 0),
            server_time=row.get("server_time", ""),
            trading_status=row.get("trading_status", 0),
            open_amount=row.get("open_amount", 0.0),
        )
