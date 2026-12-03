"""示例：批量获取实时行情（get_security_quotes）。

``get_security_quotes(stocks)`` 一次最多查询 80 只股票，
``stocks`` 是 ``[(market, code), ...]``。

返回 DataFrame 的主要列：``market, code, price, pre_close, open, high, low,
vol, cur_vol, amount, s_vol, b_vol, bid1..bid5, ask1..ask5, rise_speed,
limit_up, limit_down, ...``（与原实现列名/列序一致）。
"""

from easy_tdx import Market, TdxClient

STOCKS = [
    (Market.SH, "600519"),  # 贵州茅台
    (Market.SH, "601318"),  # 中国平安
    (Market.SZ, "000858"),  # 五粮液
    (Market.SZ, "300750"),  # 宁德时代
]


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_security_quotes(STOCKS)
        print(df.to_string(index=False))

        # 只看关心的几列
        print()
        print(
            df[["market", "code", "price", "pre_close", "rise_speed"]].to_string(
                index=False
            )
        )


if __name__ == "__main__":
    main()
