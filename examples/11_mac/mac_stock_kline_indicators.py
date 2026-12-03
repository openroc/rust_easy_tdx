"""示例：MAC 协议 - K 线 + 指标（get_stock_kline_with_indicators）。

``get_stock_kline_with_indicators(market, code, indicators, period=...,,
count=30, adjust=..., params=None)`` 会自动多取历史数据用于指标预热
（例如 EMA 需要 120 根），再返回最后 ``count`` 行并附带指标列。

``indicators`` 是指标名列表（``"MACD"`` / ``"KDJ"`` / ``"RSI"`` / ``"BOLL"``
等），``params`` 可以传每个指标的参数，例如
``{"MACD": {"short": 12, "long": 26, "mid": 9}}``。
"""

from easy_tdx import Adjust, MacClient, Market, Period


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_stock_kline_with_indicators(
            Market.SH,
            "600519",
            indicators=["MACD", "KDJ"],
            period=Period.DAILY,
            count=30,
            adjust=Adjust.QFQ,
        )
        print(df.columns.tolist())
        print(df.tail(10).to_string(index=False))


if __name__ == "__main__":
    main()
