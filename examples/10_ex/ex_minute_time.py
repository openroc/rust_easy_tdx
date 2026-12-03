"""示例：扩展行情 - 当日分时（get_minute_time_data）。

``get_minute_time_data(market, code)`` 返回当日分时，
每项是 ``ExMinuteBar``（``hour, minute, price, avg_price, volume,
open_interest``）。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        bars = client.get_minute_time_data(31, "00700")
        print(f"共 {len(bars)} 条：")
        for bar in bars[:10]:
            print(
                f"  {bar.hour:02d}:{bar.minute:02d} 价 {bar.price} "
                f"均 {bar.avg_price} 量 {bar.volume} 持仓 {bar.open_interest}"
            )


if __name__ == "__main__":
    main()
