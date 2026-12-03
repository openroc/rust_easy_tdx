"""示例：扩展行情 - 历史逐笔成交（get_history_transaction_data）。

``get_history_transaction_data(market, code, date, start=0, count=1800)``，
``date`` 为 ``YYYYMMDD`` 整数。
"""

from datetime import datetime, timedelta

from easy_tdx.ex import ExTdxClient


def main() -> None:
    day = (datetime.now() - timedelta(days=1)).strftime("%Y%m%d")

    with ExTdxClient.from_best_host() as client:
        records = client.get_history_transaction_data(
            31, "00700", int(day), start=0, count=20
        )
        if not records:
            print(f"{day} 无数据（可能是非交易日）")
            return
        print(f"{day} 共 {len(records)} 条：")
        for r in records:
            print(
                f"  {r.hour:02d}:{r.minute:02d}:{r.second:02d} "
                f"价 {r.price} 量 {r.volume} 增仓 {r.zengcang}"
            )


if __name__ == "__main__":
    main()
