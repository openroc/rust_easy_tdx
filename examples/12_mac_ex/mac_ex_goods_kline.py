"""示例：MAC 协议扩展行情 - K 线（goods_kline）。

``goods_kline(market, code, period=Period.DAILY, start=0, count=800,
adjust=Adjust.NONE)``。

``market`` 取 ``easy_tdx.ExMarket`` 枚举值，``period`` 取
``easy_tdx.Period``，``adjust`` 取 ``easy_tdx.Adjust``。
"""

from easy_tdx import Adjust, ExMarket, MacExClient, Period


def main() -> None:
    with MacExClient.from_best_host() as client:
        # 港股日线
        df = client.goods_kline(
            ExMarket.HK_MAIN_BOARD, "00700", Period.DAILY, count=5
        )
        print("=== 港股 00700 日线 ===")
        print(df.to_string(index=False))

        # 美股前复权日线
        print("\n=== 美股 AAPL 日线（前复权）===")
        df = client.goods_kline(
            ExMarket.US_STOCK, "AAPL", Period.DAILY, count=5, adjust=Adjust.QFQ
        )
        print(df.to_string(index=False))

        # 期货日线
        print("\n=== 中金所 IFL0 日线 ===")
        df = client.goods_kline(
            ExMarket.CFFEX_FUTURES, "IFL0", Period.DAILY, count=5
        )
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
