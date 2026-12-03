"""示例：获取历史资金流（get_history_fund_flow）。

``get_history_fund_flow(market, code, start=0, count=800)`` 返回历史各日的
资金流统计，列为 ``date`` + 8 个流入/流出字段（单位：万元）。

部分股票可以直接从服务器拿到历史资金流；取不到时会自动退化为
“日 K 线 + 历史逐笔成交”自行统计。
"""

from easy_tdx import HistoricalFundFlow, Market, TdxClient, from_dataframe


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_history_fund_flow(Market.SH, "600519", start=0, count=10)
        print(df.to_string(index=False))

        # 转成模型对象
        flows = from_dataframe(df, HistoricalFundFlow)
        for flow in flows[:5]:
            print(
                f"{flow.year}-{flow.month:02d}-{flow.day:02d} "
                f"主力净流入 {flow.main_net_inflow:.2f} 万元"
            )


if __name__ == "__main__":
    main()
