"""示例：获取历史某日逐笔成交（get_history_transaction_data）。

``get_history_transaction_data(market, code, date, start=0, count=800)``，
``date`` 为 ``YYYYMMDD`` 整数。
"""

from datetime import datetime, timedelta

from easy_tdx import Market, TdxClient


def main() -> None:
    day = (datetime.now() - timedelta(days=1)).strftime("%Y%m%d")

    with TdxClient.from_best_host() as client:
        df = client.get_history_transaction_data(
            Market.SH, "600519", int(day), start=0, count=20
        )
        if df.empty:
            print(f"{day} 无数据（可能是非交易日）")
            return
        print(f"{day} 共 {len(df)} 条")
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
