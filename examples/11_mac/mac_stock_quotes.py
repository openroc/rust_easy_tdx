"""示例：MAC 协议 - 查询指定股票的实时行情（get_stock_quotes）。

``MacClient`` 走通达信 MAC 协议（端口 7709），一次最多查询 80 只股票，
``stocks`` 是 ``[(market, code), ...]``。

``fields`` 为字段选择集，``None`` 表示默认的 ``PresetField.COMMON``。
"""

from easy_tdx import MacClient, Market

STOCKS = [
    (Market.SH, "600519"),  # 贵州茅台
    (Market.SZ, "000858"),  # 五粮液
]


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_stock_quotes(STOCKS)
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
