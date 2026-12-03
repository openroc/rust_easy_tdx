"""示例：MAC 协议扩展行情 - 逐笔成交（goods_transaction）。

``goods_transaction(market, code, query_date=None, start=0, count=2000)``
返回指定日期的逐笔成交（可分页）。
"""

from easy_tdx import ExMarket, MacExClient


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_transaction(
            ExMarket.HK_MAIN_BOARD, "00700", count=20
        )
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
