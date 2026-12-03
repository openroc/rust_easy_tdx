"""示例：MAC 协议 - 多日分时图（get_tick_charts）。

``get_tick_charts(market, code, date=None, days=5)`` 返回最近 ``days`` 天的
分时图数据（每个交易日一组）。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_tick_charts(Market.SH, "600519", days=5)
        print(f"共 {len(df)} 行")
        print(df.head(10).to_string(index=False))
        if "date" in df.columns:
            print("\n覆盖交易日:", df["date"].unique().tolist())


if __name__ == "__main__":
    main()
