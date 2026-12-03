"""示例：扩展行情 - 当日逐笔成交（get_transaction_data）。

``get_transaction_data(market, code, start=0, count=1800)`` 返回当日逐笔成交，
每项是 ``ExTransactionRecord``（``hour, minute, second, price, volume,
zengcang(增仓), nature``）。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        records = client.get_transaction_data(31, "00700", start=0, count=20)
        print(f"共 {len(records)} 条：")
        for r in records:
            print(
                f"  {r.hour:02d}:{r.minute:02d}:{r.second:02d} "
                f"价 {r.price} 量 {r.volume} 增仓 {r.zengcang} 性质 {r.nature}"
            )


if __name__ == "__main__":
    main()
