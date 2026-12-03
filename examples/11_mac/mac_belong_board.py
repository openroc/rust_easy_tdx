"""示例：MAC 协议 - 个股所属板块（get_belong_board）。

``get_belong_board(market, code)`` 返回该股票所属的板块列表
（行业、概念、风格等）。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_belong_board(Market.SH, "600519")
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
