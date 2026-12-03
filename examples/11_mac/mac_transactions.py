"""示例：MAC 协议 - 逐笔成交（get_transactions）。

``get_transactions(market, code, count=2000, start=0, date=None)``，
``date`` 为 ``YYYYMMDD`` 整数，``None`` 表示当天。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_transactions(Market.SH, "600519", count=20)
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
