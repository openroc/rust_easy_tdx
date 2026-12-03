"""示例：MAC 协议扩展行情 - 分时采样（goods_chart_sampling）。

``goods_chart_sampling(market, code)`` 返回分时采样数据（240 个采样点）。
"""

from easy_tdx import ExMarket, MacExClient


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_chart_sampling(ExMarket.HK_MAIN_BOARD, "00700")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(10).to_string(index=False))


if __name__ == "__main__":
    main()
