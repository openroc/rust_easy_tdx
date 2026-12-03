"""示例：MAC 协议 - 集合竞价（get_auction）。

``get_auction(market, code)`` 返回当天集合竞价的逐笔数据，列包含
``time``（时间）、``price``（竞价价格）、``matched``（匹配量）、
``unmatched``（未匹配量）。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_auction(Market.SH, "600519")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
