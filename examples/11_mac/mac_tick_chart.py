"""示例：MAC 协议 - 分时图（get_tick_chart）。

``get_tick_chart(market, code, date=None)`` 返回当天的分时图，
列为 ``time, price, avg, vol, momentum``。

``date`` 为 ``YYYYMMDD`` 整数，``None`` 表示当天。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_tick_chart(Market.SH, "600519")
        print(f"共 {len(df)} 个点：")
        print(df.head(10).to_string(index=False))
        print("...")
        print(df.tail(5).to_string(index=False))


if __name__ == "__main__":
    main()
