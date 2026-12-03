"""示例：MAC 协议扩展行情 - 行情列表（goods_quotes_list）。

``goods_quotes_list(market, start=0, count=100, sort_type=None,
sort_order=None)`` 返回某个市场的行情列表，可指定排序方式。
"""

from easy_tdx import ExMarket, MacExClient, SortOrder, SortType


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_quotes_list(
            ExMarket.HK_MAIN_BOARD,
            count=20,
            sort_type=SortType.CHANGE_PCT,
            sort_order=SortOrder.DESC,
        )
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
