"""示例：MAC 协议 - 分类行情列表（get_stock_quotes_list）。

``get_stock_quotes_list(category, start=0, count=80, sort_type=...,,
sort_order=..., exclude_flags=None, fields=None)``。

``Category`` 常用取值：

- ``SH=0`` 沪证 A、``SZ=2`` 深证 A、``A=6`` 全部 A 股；
- ``B=7`` B 股、``KCB=8`` 科创板、``BJ=12`` 北证 A、``CYB=14`` 创业板；
- ``HGT`` / ``SGT`` 沪深港通、``ETF`` / ``LOF`` 基金。

``SortType`` / ``SortOrder`` 控制排序（默认按涨跌幅降序）。
"""

from easy_tdx import Category, MacClient, SortOrder, SortType


def main() -> None:
    with MacClient.from_best_host() as client:
        # 全部 A 股涨跌幅前 10
        print("=== 全部 A 股涨跌幅前 10 ===")
        df = client.get_stock_quotes_list(
            Category.A,
            count=10,
            sort_type=SortType.CHANGE_PCT,
            sort_order=SortOrder.DESC,
        )
        print(df.to_string(index=False))

        # 科创板
        print("\n=== 科创板涨跌幅前 10 ===")
        df = client.get_stock_quotes_list(
            Category.KCB,
            count=10,
            sort_type=SortType.CHANGE_PCT,
            sort_order=SortOrder.DESC,
        )
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
