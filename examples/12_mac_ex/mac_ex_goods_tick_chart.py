"""示例：MAC 协议扩展行情 - 分时图（goods_tick_chart）。

``goods_tick_chart(market, code, query_date=None)``，``query_date`` 为
``YYYYMMDD`` 整数，``None`` 表示当天。
"""

from easy_tdx import ExMarket, MacExClient


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_tick_chart(ExMarket.HK_MAIN_BOARD, "00700")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(10).to_string(index=False))


if __name__ == "__main__":
    main()
