"""示例：获取当日分时数据（get_minute_time_data）。

``get_minute_time_data(market, code)`` 返回当日 240 条分时（0-119 为
9:30~11:29，120-239 为 13:00~14:59），列为 ``datetime, price, vol``。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_minute_time_data(Market.SH, "600519")
        print(f"共 {len(df)} 条")
        print(df.head(10).to_string(index=False))
        print("...")
        print(df.tail(5).to_string(index=False))


if __name__ == "__main__":
    main()
