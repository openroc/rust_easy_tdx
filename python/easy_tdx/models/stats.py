"""市场统计与资金流数据模型。

字段与 `easy_tdx` 原实现 `models/stats.py` 一一对应，可直接互相替换。
"""

from dataclasses import dataclass
from typing import Any

from ._row import normalize_row

__all__ = ["FundFlow", "HistoricalFundFlow", "MarketStat"]


@dataclass
class MarketStat:
    """全市场涨跌统计。"""

    up_count: int  # 上涨家数
    down_count: int  # 下跌家数
    neutral_count: int  # 平盘家数
    suspended_count: int  # 停牌家数（= total-(up+down+neutral)，部分股票未显示停牌/未开市状态）
    total_count: int  # 总家数
    total_amount: float  # 总成交额
    total_volume: float  # 总成交量
    total_market_cap: float  # 总市值（亿元），880001 板块统计，单位 100 万元
    limit_up_count: int  # 涨停家数（880006 close）
    limit_down_count: int  # 跌停家数（880006 open）

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "MarketStat":
        """由 `get_market_stat()` 的单行字典构造。"""
        return cls(**{k: row[k] for k in cls.__dataclass_fields__ if k in row})


@dataclass
class FundFlow:
    """个股当日资金流统计（由 Tick 数据加权得到）。"""

    # 流入（Buy）
    super_in: float  # 超大单流入（>100万）
    large_in: float  # 大单流入（>20万 且 <=100万）
    medium_in: float  # 中单流入（>4万 且 <=20万）
    small_in: float  # 小单流入（<=4万）

    # 流出（Sell）
    super_out: float
    large_out: float
    medium_out: float
    small_out: float

    @property
    def main_net_inflow(self) -> float:
        """主力净流入（大单 + 超大单）。"""
        return (self.super_in + self.large_in) - (self.super_out + self.large_out)

    @property
    def total_net_inflow(self) -> float:
        """全部净流入。"""
        return (self.super_in + self.large_in + self.medium_in + self.small_in) - (
            self.super_out + self.large_out + self.medium_out + self.small_out
        )

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "FundFlow":
        """由 `get_fund_flow()` 的单行字典构造。"""
        return cls(**{k: row[k] for k in cls.__dataclass_fields__ if k in row})


@dataclass
class HistoricalFundFlow:
    """历史资金流统计条目。"""

    year: int
    month: int
    day: int

    # 流入（单位：万元）
    super_in: float
    super_out: float
    large_in: float
    large_out: float
    medium_in: float
    medium_out: float
    small_in: float
    small_out: float

    @property
    def main_net_inflow(self) -> float:
        """主力净流入。"""
        return (self.super_in + self.large_in) - (self.super_out + self.large_out)

    @classmethod
    def from_dict(cls, row: dict[str, Any]) -> "HistoricalFundFlow":
        """由 `history_fund_flow_from_bytes()` 的字典构造。

        也接受本库历史资金流 DataFrame 的一行（只有 ``date`` 列），
        此时自动把 ``date`` 拆成 ``year``/``month``/``day``。
        """
        row = normalize_row(row)
        return cls(**{k: row[k] for k in cls.__dataclass_fields__ if k in row})
