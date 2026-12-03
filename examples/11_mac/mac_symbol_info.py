"""示例：MAC 协议 - 个股概要（get_symbol_info）。

``get_symbol_info(market, code)`` 返回个股的关键指标快照：最新价、均价、
内外盘、换手率、活跃度等。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_symbol_info(Market.SH, "600519")
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
