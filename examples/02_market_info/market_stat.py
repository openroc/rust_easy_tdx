"""示例：全市场涨跌统计（get_market_stat）。

返回单行 DataFrame，列为
``up_count, down_count, neutral_count, suspended_count, total_count,
total_amount, total_volume, total_market_cap, limit_up_count, limit_down_count``。
"""

from easy_tdx import TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_market_stat()
        print(df.to_string(index=False))

        row = df.iloc[0]
        print(f"\n上涨 {row['up_count']} / 下跌 {row['down_count']} / 平盘 {row['neutral_count']}")
        print(f"涨停 {row['limit_up_count']} / 跌停 {row['limit_down_count']}")
        print(f"总成交额 {row['total_amount'] / 1e8:.2f} 亿元")


if __name__ == "__main__":
    main()
