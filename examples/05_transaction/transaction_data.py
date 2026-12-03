"""示例：获取当日逐笔成交（get_transaction_data）。

``get_transaction_data(market, code, start=0, count=800)`` 返回当日逐笔成交，
列为 ``datetime, price, vol, buyorsell, unknown_last``。

``buyorsell`` 取值：``0``=买、``1``=卖、``2``=中性/未知、``8``=竞价交易。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_transaction_data(Market.SH, "600519", start=0, count=20)
        print(f"共 {len(df)} 条")
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
