"""示例：扩展行情 - K 线（get_instrument_bars）。

``get_instrument_bars(category, market, code, start=0, count=700)``，
``category`` 取值与 ``easy_tdx.KlineCategory`` 一致（DAY=4 / MIN_5=0 ...）。

返回 ``list[ExInstrumentBar]``，字段为
``open, high, low, close, position(持仓量), trade(成交量), amount,
year, month, day, hour, minute``。

``bar_time="end"`` 可把分钟线时间戳对齐到右端点（Tushare / 同花顺口径）。
"""

from easy_tdx import KlineCategory
from easy_tdx.ex import ExTdxClient


def _fmt(bar) -> str:
    if bar.hour or bar.minute:
        stamp = f"{bar.year}-{bar.month:02d}-{bar.day:02d} {bar.hour:02d}:{bar.minute:02d}"
    else:
        stamp = f"{bar.year}-{bar.month:02d}-{bar.day:02d}"
    return (
        f"  {stamp} O={bar.open} H={bar.high} L={bar.low} C={bar.close} "
        f"量={bar.trade} 额={bar.amount}"
    )


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        # 港股日线
        bars = client.get_instrument_bars(
            KlineCategory.DAY, 31, "00700", start=0, count=5
        )
        print("=== 港股 00700 日线 ===")
        for bar in bars:
            print(_fmt(bar))

        # 港股 5 分钟线（右端点对齐）
        bars5 = client.get_instrument_bars(
            KlineCategory.MIN_5, 31, "00700", start=0, count=5, bar_time="end"
        )
        print("\n=== 港股 00700 5 分钟线（bar_time='end'）===")
        for bar in bars5:
            print(_fmt(bar))


if __name__ == "__main__":
    main()
