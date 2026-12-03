"""示例：MAC 协议 - 分时采样（get_chart_sampling）。

``get_chart_sampling(market, code)`` 返回分时采样数据（240 个采样点），
用于画当日的分时走势。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_chart_sampling(Market.SH, "600519")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(10).to_string(index=False))


if __name__ == "__main__":
    main()
