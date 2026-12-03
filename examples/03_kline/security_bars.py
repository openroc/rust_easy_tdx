"""示例：获取个股 K 线（get_security_bars）。

``get_security_bars(market, code, category, start, count)`` 按偏移量返回 K 线，
``category`` 取自 ``easy_tdx.KlineCategory``（MIN_5=0 / MIN_15=1 / MIN_30=2 /
MIN_60=3 / DAY=4 / WEEK=5 / MONTH=6 / MIN_1=7 / MIN_3=8 / YEAR=9 ...）。

返回 DataFrame 的列为 ``date, open, close, high, low, vol, amount``。

``bar_time`` 控制时间戳语义：``"start"``（默认，通达信原始的 bar 开始时间）
或 ``"end"``（右端点，与 Tushare / 同花顺对齐，仅分钟级周期生效）。
"""

from easy_tdx import KlineCategory, Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        # 日线：最近 5 根（start=0 表示从最新一根往前数）
        df = client.get_security_bars(
            Market.SH, "600519", KlineCategory.DAY, start=0, count=5
        )
        print("=== 日线 ===")
        print(df.to_string(index=False))

        # 5 分钟线
        df5 = client.get_security_bars(
            Market.SH, "600519", KlineCategory.MIN_5, start=0, count=5
        )
        print("\n=== 5 分钟线 ===")
        print(df5.to_string(index=False))

        # 分钟线右端点对齐（Tushare 风格）
        df1 = client.get_security_bars(
            Market.SH,
            "600519",
            KlineCategory.MIN_1,
            start=0,
            count=5,
            bar_time="end",
        )
        print("\n=== 1 分钟线（bar_time='end'）===")
        print(df1.to_string(index=False))


if __name__ == "__main__":
    main()
