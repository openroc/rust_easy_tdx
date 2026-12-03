"""示例：扩展行情 - 历史分时（get_history_minute_time_data）。

``get_history_minute_time_data(market, code, date)``，``date`` 为 ``YYYYMMDD``
整数；返回 ``list[ExMinuteBar]``。
"""

from datetime import datetime, timedelta

from easy_tdx.ex import ExTdxClient


def main() -> None:
    day = (datetime.now() - timedelta(days=1)).strftime("%Y%m%d")

    with ExTdxClient.from_best_host() as client:
        bars = client.get_history_minute_time_data(31, "00700", int(day))
        if not bars:
            print(f"{day} 无数据（可能是非交易日）")
            return
        print(f"{day} 共 {len(bars)} 条：")
        for bar in bars[:10]:
            print(
                f"  {bar.hour:02d}:{bar.minute:02d} 价 {bar.price} "
                f"均 {bar.avg_price} 量 {bar.volume}"
            )


if __name__ == "__main__":
    main()
