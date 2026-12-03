"""示例：MAC 协议扩展行情 - 全部逐笔成交（goods_transaction_all）。

``goods_transaction_all(market, code, query_date=None)`` 一次拉取指定日期的
全部逐笔成交（自动翻页），适合做日内成交统计。
"""

from easy_tdx import ExMarket, MacExClient


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_transaction_all(ExMarket.HK_MAIN_BOARD, "00700")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(10).to_string(index=False))
        print("...")
        print(df.tail(5).to_string(index=False))


if __name__ == "__main__":
    main()
