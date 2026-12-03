"""示例：MAC 协议扩展行情 - 实时行情（goods_quotes）。

``goods_quotes(stocks, fields=None)``，``stocks`` 是
``[(market, code), ...]``，``market`` 取 ``easy_tdx.ExMarket`` 枚举值。
"""

from easy_tdx import ExMarket, MacExClient

STOCKS = [
    (ExMarket.HK_MAIN_BOARD, "00700"),  # 腾讯控股
    (ExMarket.US_STOCK, "AAPL"),  # 苹果
    (ExMarket.US_STOCK, "TSLA"),  # 特斯拉
]


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_quotes(STOCKS)
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
