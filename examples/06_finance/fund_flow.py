"""示例：获取个股当日资金流（get_fund_flow）。

``get_fund_flow(market, code)`` 抓取当日逐笔成交后按单笔金额分档统计，
返回单行 DataFrame，列为
``super_in, large_in, medium_in, small_in, super_out, large_out,
medium_out, small_out``（单位：元）。

分档规则：超大单 >100 万，大单 20~100 万，中单 4~20 万，小单 ≤4 万。
"""

from easy_tdx import FundFlow, Market, TdxClient, from_dataframe


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_fund_flow(Market.SH, "600519")
        print(df.to_string(index=False))

        # 转成模型对象方便取派生属性
        flow = from_dataframe(df, FundFlow)[0]
        print(f"\n主力净流入: {flow.main_net_inflow / 1e4:.2f} 万元")
        print(f"全部净流入: {flow.total_net_inflow / 1e4:.2f} 万元")


if __name__ == "__main__":
    main()
